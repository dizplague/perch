//! Learns which item the user means by a keyword.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::{Result, model::Item};

const DAY: i64 = 86_400;
const KEEP: i64 = 31 * DAY;
const RECENT: i64 = 7 * DAY;
const FULL_STRENGTH: i64 = 2;

fn key(query: &str) -> String {
    query.trim().to_lowercase()
}

/// Stores that `item` was chosen for `query`.
pub fn record(db: &Connection, item: &str, query: &str, now: i64) -> Result<()> {
    let keyword = key(query);
    db.prepare_cached("INSERT INTO usage (item, keyword, used_at) VALUES (?, ?, ?)")?
        .execute(params![item, keyword, now])?;
    if keyword.is_empty() {
        return Ok(());
    }
    let latch: Option<(String, i64)> = db
        .query_row(
            "SELECT item, strength FROM latch WHERE keyword = ?",
            [&keyword],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // A different choice first weakens the latch, and replaces it the next time.
    let (item, strength) = match &latch {
        Some((held, strength)) if held != item && *strength > 1 => (held.as_str(), strength - 1),
        _ => (item, FULL_STRENGTH),
    };
    db.execute(
        "INSERT OR REPLACE INTO latch (keyword, item, strength) VALUES (?, ?, ?)",
        params![keyword, item, strength],
    )?;
    Ok(())
}

/// Orders by latch, uses for this exact keyword, uses in the last 7 days, then original position.
pub fn sort(db: &Connection, items: &mut [Item], query: &str, now: i64) -> Result<()> {
    if items.len() < 2 {
        return Ok(());
    }
    let keyword = key(query);
    let latched: Option<String> = db
        .prepare_cached("SELECT item FROM latch WHERE keyword = ?")?
        .query_row([&keyword], |r| r.get(0))
        .optional()?;
    let mut statement = db.prepare_cached(
        "SELECT COALESCE(SUM(keyword = ?2), 0), COALESCE(SUM(used_at > ?3), 0)
         FROM usage WHERE item = ?1 AND used_at > ?4",
    )?;
    let mut scores = HashMap::with_capacity(items.len());
    for item in items.iter() {
        let (exact, recent): (i64, i64) = statement
            .query_row(params![item.id, keyword, now - RECENT, now - KEEP], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let latch = latched.as_deref() == Some(&item.id);
        scores.insert(item.id.clone(), (latch, exact, recent));
    }
    // The sort is stable, so ties keep their original position.
    items.sort_by(|a, b| scores[&b.id].cmp(&scores[&a.id]));
    Ok(())
}

/// Deletes usage older than 31 days.
pub fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM usage WHERE used_at <= ?", [now - KEEP])?;
    Ok(())
}

/// Forgets everything learned.
pub fn clear(db: &Connection) -> Result<()> {
    db.execute_batch(
        "DELETE FROM usage; DELETE FROM latch;
         UPDATE apps SET last_used = 0; UPDATE files SET last_used = 0;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::open_in_memory,
        model::{Action, Icon},
    };

    const NOW: i64 = 1_800_000_000;

    fn order(db: &Connection, query: &str, now: i64) -> String {
        let mut items: Vec<Item> = ["a", "b", "c"]
            .map(|id| Item {
                id: id.into(),
                title: id.into(),
                subtitle: String::new(),
                icon: Icon::Symbol("app"),
                action: Action::None,
            })
            .into();
        sort(db, &mut items, query, now).unwrap();
        items.into_iter().map(|i| i.id).collect()
    }

    #[test]
    fn unknown_items_keep_their_position() {
        assert_eq!(order(&open_in_memory(), "x", NOW), "abc");
    }

    #[test]
    fn exact_keyword_beats_recent_use() {
        let db = open_in_memory();
        for _ in 0..3 {
            record(&db, "b", "other", NOW).unwrap();
        }
        record(&db, "c", "X ", NOW).unwrap();
        assert_eq!(order(&db, "x", NOW), "cba");
    }

    #[test]
    fn latch_weakens_before_it_moves() {
        let db = open_in_memory();
        for _ in 0..5 {
            record(&db, "a", "x", NOW).unwrap();
        }
        record(&db, "b", "x", NOW).unwrap();
        assert_eq!(order(&db, "x", NOW), "abc");
        record(&db, "b", "x", NOW).unwrap();
        assert_eq!(order(&db, "x", NOW), "bac");
    }

    #[test]
    fn usage_expires_after_31_days() {
        let db = open_in_memory();
        record(&db, "c", "", NOW - 32 * DAY).unwrap();
        prune(&db, NOW).unwrap();
        let left: i64 = db
            .query_row("SELECT COUNT(*) FROM usage", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }
}
