//! Past searches and opened URLs.

use rusqlite::{Connection, params};

use crate::{
    Result,
    model::{Action, Icon, Item},
    text::escape_like,
};

const KEEP: i64 = 200;

fn record(db: &Connection, table: &str, column: &str, value: &str, now: i64) -> Result<()> {
    db.execute(
        &format!("INSERT OR REPLACE INTO {table} ({column}, used_at) VALUES (?, ?)"),
        params![value, now],
    )?;
    db.execute(
        &format!(
            "DELETE FROM {table} WHERE {column} NOT IN
             (SELECT {column} FROM {table} ORDER BY used_at DESC LIMIT {KEEP})"
        ),
        [],
    )?;
    Ok(())
}

pub fn record_query(db: &Connection, query: &str, now: i64) -> Result<()> {
    let query = query.trim_end();
    if query.trim().is_empty() {
        return Ok(());
    }
    record(db, "query_history", "query", query, now)
}

pub fn record_url(db: &Connection, url: &str, now: i64) -> Result<()> {
    record(db, "url_history", "url", url, now)
}

/// Newest first.
pub fn queries(db: &Connection) -> Result<Vec<String>> {
    Ok(db
        .prepare_cached("SELECT query FROM query_history ORDER BY used_at DESC LIMIT 50")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn search_urls(db: &Connection, query: &str) -> Result<Vec<Item>> {
    if query.trim().chars().count() < 3 {
        return Ok(Vec::new());
    }
    Ok(db
        .prepare_cached(
            "SELECT url FROM url_history WHERE url LIKE '%' || ? || '%' ESCAPE '\\'
             ORDER BY used_at DESC LIMIT 5",
        )?
        .query_map([escape_like(query.trim())], |r| {
            let url: String = r.get(0)?;
            Ok(Item {
                id: format!("url:{url}"),
                title: url.clone(),
                subtitle: "Opened before".into(),
                icon: Icon::Symbol("web"),
                action: Action::OpenUrl(url),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn clear(db: &Connection) -> Result<()> {
    db.execute_batch("DELETE FROM query_history; DELETE FROM url_history;")?;
    Ok(())
}
