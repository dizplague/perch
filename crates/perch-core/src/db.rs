use std::{path::Path, time::Duration};

use rusqlite::Connection;

use crate::Result;

/// Each entry upgrades the schema by one version. Never edit a released entry.
const MIGRATIONS: &[&str] = &["
CREATE TABLE apps (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL,
    name_norm TEXT NOT NULL, initials TEXT NOT NULL, alternates TEXT NOT NULL,
    last_used INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;

CREATE TABLE files (
    path TEXT PRIMARY KEY, name_norm TEXT NOT NULL, is_dir INTEGER NOT NULL,
    modified INTEGER NOT NULL, last_used INTEGER NOT NULL DEFAULT 0, generation INTEGER NOT NULL
) WITHOUT ROWID;
-- Holds everything a search needs, so that the much larger table is not read.
CREATE INDEX files_order ON files (last_used DESC, modified DESC, name_norm);

CREATE TABLE usage (item TEXT NOT NULL, keyword TEXT NOT NULL, used_at INTEGER NOT NULL);
CREATE INDEX usage_item ON usage (item, used_at);
CREATE INDEX usage_time ON usage (used_at);
CREATE TABLE latch (keyword TEXT PRIMARY KEY, item TEXT NOT NULL, strength INTEGER NOT NULL) WITHOUT ROWID;

CREATE TABLE clips (
    id INTEGER PRIMARY KEY, kind TEXT NOT NULL, body TEXT NOT NULL, search TEXT NOT NULL,
    hash TEXT NOT NULL, source TEXT NOT NULL, copied_at INTEGER NOT NULL, UNIQUE (kind, hash)
);
CREATE INDEX clips_time ON clips (copied_at DESC);

CREATE TABLE snippets (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, keyword TEXT NOT NULL, content TEXT NOT NULL
);
CREATE UNIQUE INDEX snippets_keyword ON snippets (keyword) WHERE keyword <> '';

CREATE TABLE query_history (query TEXT PRIMARY KEY, used_at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE url_history (url TEXT PRIMARY KEY, used_at INTEGER NOT NULL) WITHOUT ROWID;
"];

/// Opens the database and brings its schema up to date.
pub fn open(path: &Path) -> Result<Connection> {
    prepare(Connection::open(path)?)
}

#[cfg(test)]
pub fn open_in_memory() -> Connection {
    prepare(Connection::open_in_memory().unwrap()).unwrap()
}

fn prepare(mut db: Connection) -> Result<Connection> {
    db.busy_timeout(Duration::from_secs(5))?;
    // `secure_delete` overwrites removed rows, so deleted clips do not linger in the file.
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA secure_delete = ON;",
    )?;
    let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (next, sql) in (1u32..).zip(MIGRATIONS).skip(version as usize) {
        let tx = db.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", next)?;
        tx.commit()?;
    }
    Ok(db)
}
