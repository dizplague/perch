//! Clipboard history rules and storage.

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    Error, Result,
    error::IoContext,
    model::{Action, Content, Icon, Item},
    settings::ClipboardSettings,
    text::{escape_like, preview},
};

const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_IMAGE: usize = 30 * 1024 * 1024;

/// New clipboard contents, as reported by the platform.
pub enum Capture {
    Text(String),
    /// PNG data.
    Image(Vec<u8>),
    Files(Vec<String>),
}

/// What is known about a copy before reading its contents.
#[derive(Debug, Default, Clone)]
pub struct Origin {
    /// The source application asked for it not to be recorded.
    pub concealed: bool,
    /// Executable name of the source application.
    pub app: String,
}

/// Decides from the origin alone, so that private contents are never read.
#[must_use]
pub fn should_read(settings: &ClipboardSettings, origin: &Origin) -> bool {
    (settings.text || settings.images || settings.files)
        && !(settings.ignore_concealed && origin.concealed)
        && !settings.ignored_apps.iter().any(|a| {
            let without_extension =
                |s: &str| s.trim().to_lowercase().trim_end_matches(".exe").to_owned();
            !a.trim().is_empty() && without_extension(a) == without_extension(&origin.app)
        })
}

fn hash(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:016x}-{}", hasher.finish(), bytes.len())
}

/// Stores a capture if its kind is enabled. Copying the same thing again moves it to the top.
pub fn record(
    db: &Connection,
    folder: &Path,
    settings: &ClipboardSettings,
    capture: &Capture,
    origin: &Origin,
    now: i64,
) -> Result<bool> {
    let (kind, body, search, hash) = match capture {
        Capture::Text(text) if settings.text => {
            if text.trim().is_empty() || text.len() > MAX_TEXT {
                return Ok(false);
            }
            ("text", text.clone(), text.clone(), hash(text.as_bytes()))
        }
        Capture::Image(png) if settings.images => {
            if png.is_empty() || png.len() > MAX_IMAGE {
                return Ok(false);
            }
            let hash = hash(png);
            fs::create_dir_all(folder).at(folder)?;
            let name = format!("{hash}.png");
            let path = folder.join(&name);
            fs::write(&path, png).at(&path)?;
            ("image", name, "image".to_owned(), hash)
        }
        Capture::Files(files) if settings.files && !files.is_empty() => {
            let body = serde_json::to_string(files)?;
            let hash = hash(body.as_bytes());
            ("files", body, files.join("\n"), hash)
        }
        _ => return Ok(false),
    };
    db.execute(
        "INSERT INTO clips (kind, body, search, hash, source, copied_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (kind, hash) DO UPDATE SET copied_at = ?6, source = ?5",
        params![kind, body, search, hash, origin.app, now],
    )?;
    Ok(true)
}

/// Newest first.
pub fn search(db: &Connection, folder: &Path, query: &str, now: i64) -> Result<Vec<Item>> {
    let mut statement = db.prepare_cached(
        "SELECT id, kind, body, source, copied_at FROM clips WHERE search LIKE ? ESCAPE '\\'
         ORDER BY copied_at DESC, id DESC LIMIT 100",
    )?;
    let mut rows = statement.query([format!("%{}%", escape_like(query.trim()))])?;
    let mut items = Vec::new();
    while let Some(r) = rows.next()? {
        let (id, kind, body): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let (source, copied_at): (String, i64) = (r.get(3)?, r.get(4)?);
        let (title, icon) = match kind.as_str() {
            "text" => (preview(&body, 120), Icon::Symbol("text")),
            "image" => (
                "Image".to_owned(),
                Icon::Target(folder.join(&body).to_string_lossy().into_owned()),
            ),
            _ => (file_title(&body), Icon::Symbol("files")),
        };
        let age = age(now - copied_at);
        items.push(Item {
            id: format!("clip:{id}"),
            title,
            subtitle: if source.is_empty() {
                age
            } else {
                format!("{age}  ·  {source}")
            },
            icon,
            action: Action::PasteClip(id),
        });
    }
    Ok(items)
}

fn file_title(body: &str) -> String {
    let files: Vec<String> = serde_json::from_str(body).unwrap_or_default();
    let name = files
        .first()
        .map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f).to_owned())
        .unwrap_or_default();
    match files.len() {
        0 | 1 => name,
        n => format!("{name} and {} more", n - 1),
    }
}

fn age(seconds: i64) -> String {
    match seconds {
        ..60 => "Just now".into(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        86_400..172_800 => "Yesterday".into(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

pub fn get(db: &Connection, folder: &Path, id: i64) -> Result<Content> {
    let (kind, body): (String, String) = db
        .query_row("SELECT kind, body FROM clips WHERE id = ?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?
        .ok_or(Error::NotFound("The clipboard entry"))?;
    Ok(match kind.as_str() {
        "text" => Content::Text(body),
        "image" => Content::Image(folder.join(body)),
        _ => Content::Files(serde_json::from_str(&body)?),
    })
}

pub fn delete(db: &Connection, folder: &Path, id: i64) -> Result<()> {
    remove(db, folder, "id = ?1", params![id])
}

pub fn clear(db: &Connection, folder: &Path) -> Result<()> {
    remove(db, folder, "1", params![])
}

/// Applies the retention period of each kind.
pub fn prune(db: &Connection, folder: &Path, settings: &ClipboardSettings, now: i64) -> Result<()> {
    for (kind, keep) in [
        ("text", settings.text_retention),
        ("image", settings.image_retention),
        ("files", settings.file_retention),
    ] {
        remove(
            db,
            folder,
            "kind = ?1 AND copied_at <= ?2",
            params![kind, now - keep.seconds()],
        )?;
    }
    Ok(())
}

/// Deletes rows together with their image files. `condition` is always a constant from this module.
fn remove(
    db: &Connection,
    folder: &Path,
    condition: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<()> {
    let images: Vec<PathBuf> = db
        .prepare(&format!(
            "DELETE FROM clips WHERE {condition} RETURNING kind, body"
        ))?
        .query_map(values, |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .filter_map(|row| match row {
            Ok((kind, body)) => (kind == "image").then(|| Ok(folder.join(body))),
            Err(e) => Some(Err(e)),
        })
        .collect::<rusqlite::Result<_>>()?;
    for image in images {
        if let Err(e) = fs::remove_file(&image) {
            log::warn!("cannot delete {}: {e}", image.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    const NOW: i64 = 1_800_000_000;

    fn enabled() -> ClipboardSettings {
        ClipboardSettings {
            text: true,
            images: true,
            files: true,
            ..Default::default()
        }
    }

    fn origin(app: &str, concealed: bool) -> Origin {
        Origin {
            app: app.into(),
            concealed,
        }
    }

    #[test]
    fn respects_opt_in_concealed_data_and_ignored_apps() {
        assert!(!should_read(
            &ClipboardSettings::default(),
            &origin("a.exe", false)
        ));
        assert!(should_read(&enabled(), &origin("a.exe", false)));
        assert!(!should_read(&enabled(), &origin("a.exe", true)));
        assert!(!should_read(&enabled(), &origin("BITWARDEN.EXE", false)));
    }

    #[test]
    fn repeated_text_moves_to_the_top() {
        let db = open_in_memory();
        let dir = Path::new("unused");
        for (i, text) in ["one", "two", "one", " "].into_iter().enumerate() {
            let at = NOW + i64::try_from(i).unwrap();
            record(
                &db,
                dir,
                &enabled(),
                &Capture::Text(text.into()),
                &Origin::default(),
                at,
            )
            .unwrap();
        }
        let titles: Vec<_> = search(&db, dir, "", NOW)
            .unwrap()
            .into_iter()
            .map(|i| i.title)
            .collect();
        assert_eq!(titles, ["one", "two"]);
    }

    #[test]
    fn retention_removes_rows_and_image_files() {
        let db = open_in_memory();
        let dir = tempfile::tempdir().unwrap();
        let old = NOW - 2 * 86_400;
        let add =
            |c: Capture| record(&db, dir.path(), &enabled(), &c, &Origin::default(), old).unwrap();
        add(Capture::Text("kept a week".into()));
        add(Capture::Image(vec![1, 2, 3]));
        add(Capture::Files(vec!["C:\\a\\b.txt".into(), "c".into()]));
        assert_eq!(
            search(&db, dir.path(), "b.txt", NOW).unwrap()[0].title,
            "b.txt and 1 more"
        );
        prune(&db, dir.path(), &enabled(), NOW).unwrap();
        assert_eq!(search(&db, dir.path(), "", NOW).unwrap().len(), 1);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn disabled_kinds_are_not_stored() {
        let db = open_in_memory();
        let settings = ClipboardSettings {
            text: true,
            ..Default::default()
        };
        let stored = record(
            &db,
            Path::new("x"),
            &settings,
            &Capture::Image(vec![1]),
            &Origin::default(),
            NOW,
        );
        assert!(!stored.unwrap());
    }
}
