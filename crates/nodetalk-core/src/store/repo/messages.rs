use super::non_empty;
use crate::model::{Direction, Message, MessageKind, MessageStatus};
use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str =
    "id, peer_id, direction, body, ts, status, kind, format, reply_to, edited_at, deleted_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        peer_id: r.get(1)?,
        direction: r.get(2)?,
        body: r.get(3)?,
        ts: r.get(4)?,
        status: r.get(5)?,
        kind: r.get(6)?,
        format: r.get(7)?,
        reply_to: non_empty(r.get(8)?),
        edited_at: r.get(9)?,
        deleted_at: r.get(10)?,
        reactions: Vec::new(),
    })
}

/// Fills `reactions` for the given messages in one query.
fn with_reactions(c: &Connection, mut rows: Vec<Message>) -> Result<Vec<Message>, StoreError> {
    let ids: Vec<&str> = rows.iter().map(|m| m.id.as_str()).collect();
    let mut found = super::reactions::for_messages(c, &ids)?;
    for m in &mut rows {
        m.reactions = found.remove(&m.id).unwrap_or_default();
    }
    Ok(rows)
}

fn insert_sql(verb: &str) -> String {
    format!("{verb} INTO messages ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)")
}

macro_rules! bind {
    ($m:expr) => {
        params![
            $m.id,
            $m.peer_id,
            $m.direction,
            $m.body,
            $m.ts,
            $m.status,
            $m.kind,
            $m.format,
            $m.reply_to,
            $m.edited_at,
            $m.deleted_at
        ]
    };
}

/// Inserts a message; a duplicate id is an error.
pub fn insert(c: &Connection, m: &Message) -> Result<(), StoreError> {
    c.execute(&insert_sql("INSERT"), bind!(m))?;
    Ok(())
}

/// Inserts unless the id exists (incoming retransmissions). Returns
/// whether a row was written.
pub fn insert_if_absent(c: &Connection, m: &Message) -> Result<bool, StoreError> {
    Ok(c.execute(&insert_sql("INSERT OR IGNORE"), bind!(m))? > 0)
}

pub fn get(c: &Connection, id: &str) -> Result<Option<Message>, StoreError> {
    let row = c
        .query_row(
            &format!("SELECT {COLUMNS} FROM messages WHERE id=?1"),
            [id],
            from_row,
        )
        .optional()?;
    Ok(match row {
        Some(m) => with_reactions(c, vec![m])?.pop(),
        None => None,
    })
}

pub fn set_status(c: &Connection, id: &str, status: MessageStatus) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE messages SET status=?2 WHERE id=?1",
        params![id, status],
    )? > 0)
}

/// Up to `limit` messages of a chat immediately before message `before`
/// (or the newest ones), returned oldest first. Ordered by `(ts, rowid)`
/// so equal timestamps page deterministically.
pub fn page(
    c: &Connection,
    peer_id: &str,
    before: Option<&str>,
    limit: u32,
) -> Result<Vec<Message>, StoreError> {
    let cursor: (i64, i64) = match before {
        Some(id) => c
            .query_row("SELECT ts, rowid FROM messages WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("message {id}")))?,
        None => (i64::MAX, i64::MAX),
    };
    let mut stmt = c.prepare(&format!(
        "SELECT {COLUMNS} FROM messages
         WHERE peer_id=?1 AND (ts < ?2 OR (ts = ?2 AND rowid < ?3))
         ORDER BY ts DESC, rowid DESC LIMIT ?4"
    ))?;
    let mut rows: Vec<Message> = stmt
        .query_map(params![peer_id, cursor.0, cursor.1, limit], from_row)?
        .collect::<rusqlite::Result<_>>()?;
    rows.reverse();
    with_reactions(c, rows)
}

/// Queued messages for a peer, oldest first (offline queue, FR-C5).
pub fn queued(c: &Connection, peer_id: &str) -> Result<Vec<Message>, StoreError> {
    let mut stmt = c.prepare(&format!(
        "SELECT {COLUMNS} FROM messages WHERE peer_id=?1 AND status=?2 ORDER BY ts, rowid"
    ))?;
    let rows = stmt.query_map(params![peer_id, MessageStatus::Queued], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Texts to `peer_id` that went out but were never acknowledged, oldest
/// first: a peer that did not trust us yet dropped them (T-1606).
pub fn unacked(c: &Connection, peer_id: &str) -> Result<Vec<Message>, StoreError> {
    let mut stmt = c.prepare(&format!(
        "SELECT {COLUMNS} FROM messages
         WHERE peer_id=?1 AND direction=?2 AND status=?3 AND kind=?4 AND deleted_at IS NULL
         ORDER BY ts, rowid"
    ))?;
    let rows = stmt.query_map(
        params![
            peer_id,
            Direction::Outgoing,
            MessageStatus::Sent,
            MessageKind::Text
        ],
        from_row,
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn edit(c: &Connection, id: &str, body: &str, edited_at: i64) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE messages SET body=?2, edited_at=?3 WHERE id=?1",
        params![id, body, edited_at],
    )? > 0)
}

/// `read_upto` (T-910): outgoing messages to `peer_id` with `ts` up to the
/// given one that were sent or delivered become read. Returns them.
pub fn mark_read_upto(c: &Connection, peer_id: &str, ts: i64) -> Result<Vec<Message>, StoreError> {
    let mut stmt = c.prepare(&format!(
        "SELECT {COLUMNS} FROM messages
         WHERE peer_id=?1 AND direction=?2 AND ts<=?3 AND status IN (?4, ?5)
         ORDER BY ts, rowid"
    ))?;
    let rows: Vec<Message> = stmt
        .query_map(
            params![
                peer_id,
                crate::model::Direction::Outgoing,
                ts,
                MessageStatus::Sent,
                MessageStatus::Delivered
            ],
            from_row,
        )?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for mut m in rows {
        set_status(c, &m.id, MessageStatus::Read)?;
        m.status = MessageStatus::Read;
        out.push(m);
    }
    with_reactions(c, out)
}

/// "Deleted for everyone": keeps a tombstone row with an empty body.
pub fn mark_deleted(c: &Connection, id: &str, at: i64) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE messages SET body='', deleted_at=?2 WHERE id=?1",
        params![id, at],
    )? > 0)
}

/// "Deleted for me": removes the row.
pub fn delete(c: &Connection, id: &str) -> Result<bool, StoreError> {
    Ok(c.execute("DELETE FROM messages WHERE id=?1", [id])? > 0)
}

/// Full-text search (FTS5, prefix match per word), newest first. Input
/// without word characters falls back to a substring match. Deleted
/// messages are never returned.
pub fn search(
    c: &Connection,
    peer_id: Option<&str>,
    query: &str,
    limit: u32,
) -> Result<Vec<Message>, StoreError> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let terms: Vec<String> = query
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    let cols = COLUMNS
        .split(", ")
        .map(|c| format!("m.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    let (sql, needle) = if terms.is_empty() {
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        (
            format!(
                "SELECT {cols} FROM messages m
                 WHERE m.body LIKE ?1 ESCAPE '\\' AND m.deleted_at IS NULL
                   AND (?2 IS NULL OR m.peer_id = ?2)
                 ORDER BY m.ts DESC, m.rowid DESC LIMIT ?3"
            ),
            format!("%{escaped}%"),
        )
    } else {
        (
            format!(
                "SELECT {cols} FROM messages_fts f JOIN messages m ON m.rowid = f.rowid
                 WHERE messages_fts MATCH ?1 AND m.deleted_at IS NULL
                   AND (?2 IS NULL OR m.peer_id = ?2)
                 ORDER BY m.ts DESC, m.rowid DESC LIMIT ?3"
            ),
            terms.join(" "),
        )
    };
    let mut stmt = c.prepare(&sql)?;
    let rows = stmt.query_map(params![needle, peer_id, limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Incoming messages not yet read (and not deleted), for one peer or all.
pub fn unread_count(c: &Connection, peer_id: Option<&str>) -> Result<u32, StoreError> {
    Ok(c.query_row(
        "SELECT count(*) FROM messages
         WHERE direction = ?1 AND status != ?2 AND deleted_at IS NULL AND (?3 IS NULL OR peer_id = ?3)",
        params![crate::model::Direction::Incoming, MessageStatus::Read, peer_id],
        |r| r.get(0),
    )?)
}

/// Unread counts for every peer that has any.
pub fn unread_by_peer(c: &Connection) -> Result<Vec<(String, u32)>, StoreError> {
    let mut stmt = c.prepare(
        "SELECT peer_id, count(*) FROM messages
         WHERE direction = ?1 AND status != ?2 AND deleted_at IS NULL GROUP BY peer_id",
    )?;
    let rows = stmt.query_map(
        params![crate::model::Direction::Incoming, MessageStatus::Read],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
