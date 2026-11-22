use crate::model::Reaction;
use crate::store::StoreError;
use rusqlite::{Connection, params, params_from_iter};
use std::collections::HashMap;

/// Adds a reaction; repeating it is a no-op (first timestamp wins).
pub fn add(
    c: &Connection,
    msg_id: &str,
    author: &str,
    emoji: &str,
    ts: i64,
) -> Result<(), StoreError> {
    c.execute(
        "INSERT OR IGNORE INTO reactions (msg_id, author, emoji, ts) VALUES (?1, ?2, ?3, ?4)",
        params![msg_id, author, emoji, ts],
    )?;
    Ok(())
}

pub fn remove(c: &Connection, msg_id: &str, author: &str, emoji: &str) -> Result<bool, StoreError> {
    Ok(c.execute(
        "DELETE FROM reactions WHERE msg_id=?1 AND author=?2 AND emoji=?3",
        params![msg_id, author, emoji],
    )? > 0)
}

/// Reactions of the given messages, grouped by message, oldest first.
pub fn for_messages(
    c: &Connection,
    msg_ids: &[&str],
) -> Result<HashMap<String, Vec<Reaction>>, StoreError> {
    let mut out: HashMap<String, Vec<Reaction>> = HashMap::new();
    if msg_ids.is_empty() {
        return Ok(out);
    }
    let marks = vec!["?"; msg_ids.len()].join(",");
    let mut stmt = c.prepare(&format!(
        "SELECT msg_id, author, emoji, ts FROM reactions WHERE msg_id IN ({marks}) ORDER BY ts, rowid"
    ))?;
    let rows = stmt.query_map(params_from_iter(msg_ids), |r| {
        Ok(Reaction {
            msg_id: r.get(0)?,
            author: r.get(1)?,
            emoji: r.get(2)?,
            ts: r.get(3)?,
        })
    })?;
    for r in rows {
        let r = r?;
        out.entry(r.msg_id.clone()).or_default().push(r);
    }
    Ok(out)
}
