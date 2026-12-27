use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    model::{Action, Icon, Item},
    text::{escape_like, preview},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    /// 0 for a new snippet.
    pub id: i64,
    pub name: String,
    /// Typed text that is replaced. Empty means search only.
    pub keyword: String,
    pub content: String,
}

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Snippet> {
    Ok(Snippet {
        id: r.get(0)?,
        name: r.get(1)?,
        keyword: r.get(2)?,
        content: r.get(3)?,
    })
}

pub fn list(db: &Connection) -> Result<Vec<Snippet>> {
    Ok(db
        .prepare_cached(
            "SELECT id, name, keyword, content FROM snippets ORDER BY name COLLATE NOCASE",
        )?
        .query_map([], from_row)?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn get(db: &Connection, id: i64) -> Result<Snippet> {
    db.query_row(
        "SELECT id, name, keyword, content FROM snippets WHERE id = ?",
        [id],
        from_row,
    )
    .optional()?
    .ok_or(Error::NotFound("The snippet"))
}

/// Creates or updates a snippet and returns its ID.
pub fn save(db: &Connection, snippet: &Snippet) -> Result<i64> {
    let name = snippet.name.trim();
    let keyword = snippet.keyword.trim();
    if name.is_empty() || snippet.content.is_empty() {
        return Err(Error::invalid("A snippet needs a name and some text."));
    }
    if keyword.contains(char::is_whitespace) {
        return Err(Error::invalid("A snippet keyword cannot contain spaces."));
    }
    if keyword.chars().count() == 1 {
        return Err(Error::invalid(
            "Use at least two characters, so the snippet does not expand while you type normally.",
        ));
    }
    let taken = db
        .prepare_cached("SELECT 1 FROM snippets WHERE keyword = ? AND keyword <> '' AND id <> ?")?
        .exists(params![keyword, snippet.id])?;
    if taken {
        return Err(Error::invalid(format!(
            "Another snippet already uses “{keyword}”."
        )));
    }
    if snippet.id == 0 {
        db.execute(
            "INSERT INTO snippets (name, keyword, content) VALUES (?, ?, ?)",
            params![name, keyword, snippet.content],
        )?;
        return Ok(db.last_insert_rowid());
    }
    let changed = db.execute(
        "UPDATE snippets SET name = ?, keyword = ?, content = ? WHERE id = ?",
        params![name, keyword, snippet.content, snippet.id],
    )?;
    if changed == 0 {
        return Err(Error::NotFound("The snippet"));
    }
    Ok(snippet.id)
}

pub fn delete(db: &Connection, id: i64) -> Result<()> {
    db.execute("DELETE FROM snippets WHERE id = ?", [id])?;
    Ok(())
}

pub fn search(db: &Connection, query: &str) -> Result<Vec<Item>> {
    db.prepare_cached(
            "SELECT id, name, keyword, content FROM snippets
             WHERE name LIKE ?1 ESCAPE '\\' OR keyword LIKE ?1 ESCAPE '\\' OR content LIKE ?1 ESCAPE '\\'
             ORDER BY name COLLATE NOCASE LIMIT 40",
        )?
        .query_map([format!("%{}%", escape_like(query.trim()))], from_row)?
        .map(|snippet| {
            let snippet = snippet?;
            let text = preview(&snippet.content, 90);
            Ok(Item {
                id: format!("snippet:{}", snippet.id),
                title: snippet.name,
                subtitle: if snippet.keyword.is_empty() {
                    text
                } else {
                    format!("{}  ·  {text}", snippet.keyword)
                },
                icon: Icon::Symbol("snippet"),
                action: Action::PasteSnippet(snippet.id),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    fn snippet(name: &str, keyword: &str) -> Snippet {
        Snippet {
            id: 0,
            name: name.into(),
            keyword: keyword.into(),
            content: "text".into(),
        }
    }

    #[test]
    fn saves_updates_and_rejects_duplicates() {
        let db = open_in_memory();
        let id = save(&db, &snippet("Mail", ";mail")).unwrap();
        save(&db, &snippet("A", "")).unwrap();
        save(&db, &snippet("B", "")).unwrap();
        assert!(matches!(
            save(&db, &snippet("Other", ";mail")),
            Err(Error::Invalid(_))
        ));
        assert!(save(&db, &snippet("Short", "a")).is_err());
        save(
            &db,
            &Snippet {
                id,
                ..snippet("Mail 2", ";mail")
            },
        )
        .unwrap();
        assert_eq!(get(&db, id).unwrap().name, "Mail 2");
        assert_eq!(search(&db, ";MAIL").unwrap().len(), 1);
        delete(&db, id).unwrap();
        assert!(matches!(get(&db, id), Err(Error::NotFound(_))));
    }
}
