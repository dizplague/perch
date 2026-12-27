//! A name index of the folders the user chose.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, UNIX_EPOCH},
};

use notify::{RecursiveMode, Watcher};
use rusqlite::{Connection, params};
use walkdir::{DirEntry, WalkDir};

use crate::{
    Result,
    model::{Action, Icon, Item},
    text::{escape_like, normalise},
};

const LIMIT: usize = 40;
const BATCH: usize = 1_000;
/// Keeps the index and search time bounded if someone adds a whole drive.
const MAX_FILES: usize = 500_000;
const SKIPPED: &[&str] = &[
    "node_modules",
    "target",
    "__pycache__",
    "$RECYCLE.BIN",
    "System Volume Information",
    "AppData",
];

#[cfg(windows)]
fn is_hidden(entry: &DirEntry) -> bool {
    use walkdir::os::windows::MetadataExt;
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    entry.file_name().to_string_lossy().starts_with('.')
        || entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0)
}

#[cfg(not(windows))]
fn is_hidden(entry: &DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

fn is_indexed(entry: &DirEntry) -> bool {
    !is_hidden(entry)
        && !SKIPPED
            .iter()
            .any(|s| entry.file_name().eq_ignore_ascii_case(s))
}

/// Everything below `root`, at most `depth` levels down.
fn walk(root: &Path, depth: usize) -> impl Iterator<Item = DirEntry> {
    WalkDir::new(root)
        .max_depth(depth)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || is_indexed(e))
        .filter_map(std::result::Result::ok)
        .filter(|e| e.depth() > 0)
}

fn insert(db: &Connection, entry: &DirEntry, generation: i64) -> Result<()> {
    let name = entry.file_name().to_string_lossy();
    let modified = entry
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    db.prepare_cached(
        "INSERT INTO files (path, name_norm, is_dir, modified, generation)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (path) DO UPDATE SET modified = ?4, is_dir = ?3, generation = ?5",
    )?
    .execute(params![
        entry.path().to_string_lossy(),
        normalise(&name),
        entry.file_type().is_dir(),
        modified,
        generation
    ])?;
    Ok(())
}

/// Scans `roots` and removes entries that were not found. Returns `false` if stopped early.
pub fn scan(db: &mut Connection, roots: &[PathBuf], stop: &AtomicBool) -> Result<bool> {
    let generation: i64 = db.query_row(
        "SELECT COALESCE(MAX(generation), 0) + 1 FROM files",
        [],
        |r| r.get(0),
    )?;
    let mut entries = roots
        .iter()
        .flat_map(|r| walk(r, usize::MAX))
        .take(MAX_FILES)
        .peekable();
    // Small transactions let searches and other writers in between.
    while entries.peek().is_some() {
        let tx = db.transaction()?;
        for entry in entries.by_ref().take(BATCH) {
            insert(&tx, &entry, generation)?;
        }
        tx.commit()?;
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
    }
    db.execute("DELETE FROM files WHERE generation <> ?", [generation])?;
    Ok(true)
}

/// Brings one changed path up to date.
fn update(db: &Connection, roots: &[PathBuf], path: &Path) -> Result<()> {
    let text = path.to_string_lossy();
    let below = format!(
        "{}{}%",
        escape_like(&text),
        escape_like(std::path::MAIN_SEPARATOR_STR)
    );
    if !path.exists() {
        db.execute(
            "DELETE FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'",
            params![text, below],
        )?;
        return Ok(());
    }
    let Some((root, relative)) = roots
        .iter()
        .find_map(|r| Some((r, path.strip_prefix(r).ok()?)))
    else {
        return Ok(());
    };
    // Apply the same rules as a full scan to every level between the root and the path.
    let mut current = root.clone();
    let mut found = None;
    for part in relative {
        let child = current.join(part);
        found = walk_one(&child);
        if found.is_none() {
            return Ok(());
        }
        current = child;
    }
    let Some(entry) = found else {
        return Ok(());
    };
    let generation: i64 =
        db.query_row("SELECT COALESCE(MAX(generation), 1) FROM files", [], |r| {
            r.get(0)
        })?;
    let is_new = !db
        .prepare_cached("SELECT 1 FROM files WHERE path = ?")?
        .exists([&text])?;
    insert(db, &entry, generation)?;
    // A folder that was moved or restored brings its contents along without further events.
    if is_new && entry.file_type().is_dir() {
        for entry in walk(path, usize::MAX).take(MAX_FILES) {
            insert(db, &entry, generation)?;
        }
    }
    Ok(())
}

/// The entry for a single path, unless the indexing rules exclude it.
fn walk_one(path: &Path) -> Option<DirEntry> {
    WalkDir::new(path)
        .max_depth(0)
        .into_iter()
        .next()?
        .ok()
        .filter(is_indexed)
}

pub enum IndexCommand {
    /// Index these folders from now on.
    SetRoots(Vec<PathBuf>),
}

/// Runs the indexer until the command channel closes.
pub fn run_indexer(
    mut db: Connection,
    commands: &Receiver<IndexCommand>,
    stop: &AtomicBool,
    on_state: impl Fn(bool),
) {
    while let Ok(IndexCommand::SetRoots(roots)) = commands.recv() {
        let mut next = Some(roots);
        while let Some(roots) = next.take() {
            next = index_roots(&mut db, roots, commands, stop, &on_state);
        }
    }
}

/// Scans, then follows changes until new folders arrive.
fn index_roots(
    db: &mut Connection,
    roots: Vec<PathBuf>,
    commands: &Receiver<IndexCommand>,
    stop: &AtomicBool,
    on_state: &impl Fn(bool),
) -> Option<Vec<PathBuf>> {
    let (sender, events) = channel();
    // Watch before scanning so that changes made during the scan are not lost.
    let mut watcher = notify::recommended_watcher(sender)
        .inspect_err(|e| log::warn!("file watching is unavailable: {e}"))
        .ok();
    if let Some(watcher) = &mut watcher {
        for root in &roots {
            if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                log::warn!("cannot watch {}: {e}", root.display());
            }
        }
    }
    stop.store(false, Ordering::Relaxed);
    on_state(true);
    if let Err(e) = scan(db, &roots, stop) {
        log::error!("file scan failed: {e}");
    }
    on_state(false);

    let mut changed = HashSet::new();
    loop {
        match commands.try_recv() {
            Ok(IndexCommand::SetRoots(roots)) => return Some(roots),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        match events.recv_timeout(Duration::from_secs(1)) {
            Ok(Ok(event)) if !event.kind.is_access() => {
                // The system dropped events, so individual changes are no longer reliable.
                if event.need_rescan() {
                    return Some(roots);
                }
                changed.extend(event.paths);
                if changed.len() < 5_000 {
                    continue;
                }
            }
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => log::warn!("file watching: {e}"),
            Err(RecvTimeoutError::Timeout) => {}
            // No watcher: wait for the next command instead of spinning.
            Err(RecvTimeoutError::Disconnected) => {
                return commands.recv().ok().map(|IndexCommand::SetRoots(r)| r);
            }
        }
        // A quiet second has passed; bursts such as an unzip are handled together.
        for path in changed.drain() {
            if let Err(e) = update(db, &roots, &path) {
                log::warn!("cannot index {}: {e}", path.display());
            }
        }
    }
}

/// Every word must appear in the name. Most recently used first, then most recently modified.
pub fn search(db: &Connection, query: &str) -> Result<Vec<Item>> {
    let query = normalise(query);
    let mut words = query.split(' ').map(|w| format!("%{}%", escape_like(w)));
    let Some(first) = words.next().filter(|_| !query.is_empty()) else {
        return Ok(Vec::new());
    };
    let rest: Vec<String> = words.take(7).collect();
    let mut sql = String::from("SELECT path FROM files WHERE name_norm LIKE ? ESCAPE '\\'");
    for _ in &rest {
        sql.push_str(" AND name_norm LIKE ? ESCAPE '\\'");
    }
    sql.push_str(" ORDER BY last_used DESC, modified DESC LIMIT ");
    sql.push_str(&LIMIT.to_string());
    let items = db
        .prepare_cached(&sql)?
        .query_map(
            rusqlite::params_from_iter(std::iter::once(&first).chain(&rest)),
            |r| {
                let path: String = r.get(0)?;
                Ok(Item {
                    id: format!("file:{path}"),
                    title: file_name(&path),
                    subtitle: Path::new(&path)
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    icon: Icon::Target(path.clone()),
                    action: Action::OpenPath(path),
                })
            },
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(items)
}

fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name();
    name.map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

pub fn mark_used(db: &Connection, path: &str, now: i64) -> Result<()> {
    db.execute(
        "UPDATE files SET last_used = ? WHERE path = ?",
        params![now, path],
    )?;
    Ok(())
}

pub fn count(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use std::fs;

    fn names(db: &Connection, query: &str) -> Vec<String> {
        search(db, query)
            .unwrap()
            .into_iter()
            .map(|i| i.title)
            .collect()
    }

    fn sample() -> (tempfile::TempDir, PathBuf, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        for folder in ["docs", "node_modules", ".secret"] {
            fs::create_dir_all(root.join(folder)).unwrap();
            fs::write(root.join(folder).join("Annual Report.txt"), "").unwrap();
        }
        let mut db = open_in_memory();
        assert!(
            scan(
                &mut db,
                std::slice::from_ref(&root),
                &AtomicBool::new(false)
            )
            .unwrap()
        );
        (dir, root, db)
    }

    #[test]
    fn finds_words_in_any_order_and_skips_noise_folders() {
        let (_dir, _root, db) = sample();
        assert_eq!(names(&db, "report ann"), ["Annual Report.txt"]);
        assert!(names(&db, "secret").is_empty());
        assert!(names(&db, "").is_empty());
    }

    #[test]
    fn follows_changes() {
        let (_dir, root, db) = sample();
        let roots = [root.clone()];
        fs::create_dir(root.join("new")).unwrap();
        fs::write(root.join("new/inner.md"), "").unwrap();
        update(&db, &roots, &root.join("new")).unwrap();
        assert_eq!(names(&db, "inner"), ["inner.md"]);

        update(&db, &roots, &root.join("node_modules/Annual Report.txt")).unwrap();
        assert_eq!(names(&db, "annual").len(), 1);

        fs::remove_dir_all(root.join("new")).unwrap();
        update(&db, &roots, &root.join("new")).unwrap();
        assert!(names(&db, "inner").is_empty());
    }

    #[test]
    fn rescan_removes_missing_files_and_keeps_last_used() {
        let (_dir, root, mut db) = sample();
        fs::write(root.join("docs/newer report.txt"), "").unwrap();
        let old = root.join("docs/Annual Report.txt");
        mark_used(&db, &old.to_string_lossy(), 9).unwrap();
        scan(
            &mut db,
            std::slice::from_ref(&root),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            names(&db, "report"),
            ["Annual Report.txt", "newer report.txt"]
        );
        fs::remove_file(old).unwrap();
        scan(&mut db, &[root], &AtomicBool::new(false)).unwrap();
        assert_eq!(names(&db, "report"), ["newer report.txt"]);
    }
}
