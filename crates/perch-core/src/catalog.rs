//! Installed applications and Windows settings pages.

use rusqlite::{Connection, params};

use crate::{
    Result,
    model::{Action, Icon, Item},
    text::{escape_like, initials, normalise},
};

const LIMIT: i64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    App,
    Setting,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Platform launch target, or a URL for a settings page.
    pub target: String,
    pub alternates: Vec<String>,
}

/// Replaces the catalog and keeps the last-used times of entries that remain.
pub fn replace(db: &mut Connection, entries: &[Entry]) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS seen (id TEXT PRIMARY KEY); DELETE FROM seen;",
    )?;
    {
        let mut upsert = tx.prepare(
            "INSERT INTO apps (id, name, kind, target, name_norm, initials, alternates)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET name = ?2, target = ?4, name_norm = ?5,
                 initials = ?6, alternates = ?7",
        )?;
        let mut seen = tx.prepare("INSERT OR IGNORE INTO seen VALUES (?)")?;
        for entry in entries {
            let kind = match entry.kind {
                Kind::App => "app",
                Kind::Setting => "setting",
            };
            let id = format!("{kind}:{}", entry.target.to_lowercase());
            // A leading space lets one LIKE pattern match the start of any word.
            let alternates: String = entry
                .alternates
                .iter()
                .map(|a| format!(" {}", normalise(a)))
                .collect();
            upsert.execute(params![
                id,
                entry.name,
                kind,
                entry.target,
                normalise(&entry.name),
                initials(&entry.name),
                alternates
            ])?;
            seen.execute([&id])?;
        }
    }
    tx.execute("DELETE FROM apps WHERE id NOT IN (SELECT id FROM seen)", [])?;
    tx.commit()?;
    Ok(())
}

pub fn search(db: &Connection, query: &str) -> Result<Vec<Item>> {
    let query = normalise(query);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let like = escape_like(&query);
    let compact = escape_like(&query.replace(' ', ""));
    let mut statement = db.prepare_cached(
        "SELECT id, name, kind, target FROM apps
         WHERE name_norm LIKE ?1 || '%' ESCAPE '\\' OR name_norm LIKE '% ' || ?1 || '%' ESCAPE '\\'
            OR initials LIKE ?2 || '%' ESCAPE '\\' OR alternates LIKE '% ' || ?1 || '%' ESCAPE '\\'
         ORDER BY last_used DESC, name_norm = ?1 DESC, name_norm LIKE ?1 || '%' ESCAPE '\\' DESC,
                  kind, length(name), name
         LIMIT ?3",
    )?;
    let items = statement
        .query_map(params![like, compact, LIMIT], |r| {
            let kind: String = r.get(2)?;
            let target: String = r.get(3)?;
            let is_app = kind == "app";
            Ok(Item {
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: if is_app { "App" } else { "Windows Settings" }.into(),
                icon: if is_app {
                    Icon::Target(target.clone())
                } else {
                    Icon::Symbol("settings")
                },
                action: if is_app {
                    Action::LaunchApp(target)
                } else {
                    Action::OpenUrl(target)
                },
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(items)
}

pub fn mark_used(db: &Connection, id: &str, now: i64) -> Result<()> {
    db.execute(
        "UPDATE apps SET last_used = ? WHERE id = ?",
        params![now, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    fn app(name: &str, alternates: &[&str]) -> Entry {
        Entry {
            name: name.into(),
            kind: Kind::App,
            target: name.into(),
            alternates: alternates.iter().map(ToString::to_string).collect(),
        }
    }

    fn titles(db: &Connection, query: &str) -> Vec<String> {
        search(db, query)
            .unwrap()
            .into_iter()
            .map(|i| i.title)
            .collect()
    }

    fn sample() -> Connection {
        let mut db = open_in_memory();
        replace(
            &mut db,
            &[
                app("Visual Studio Code", &["editor"]),
                app("Visual Studio 2026", &[]),
                app("Notepad", &["text editor"]),
                app("100% Tool", &[]),
            ],
        )
        .unwrap();
        db
    }

    #[test]
    fn matches_prefix_words_initials_and_alternates() {
        let db = sample();
        assert_eq!(titles(&db, "note"), ["Notepad"]);
        assert_eq!(titles(&db, "studio c"), ["Visual Studio Code"]);
        assert_eq!(titles(&db, "vsc"), ["Visual Studio Code"]);
        assert_eq!(titles(&db, "editor"), ["Notepad", "Visual Studio Code"]);
        assert!(titles(&db, "otepad").is_empty());
        assert!(titles(&db, "%").is_empty());
    }

    #[test]
    fn last_used_comes_first_and_survives_a_refresh() {
        let mut db = sample();
        mark_used(&db, "app:visual studio 2026", 5).unwrap();
        replace(
            &mut db,
            &[
                app("Visual Studio Code", &[]),
                app("Visual Studio 2026", &[]),
            ],
        )
        .unwrap();
        assert_eq!(titles(&db, "visual")[0], "Visual Studio 2026");
        assert!(titles(&db, "note").is_empty());
    }
}
