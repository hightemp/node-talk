use super::non_empty;
use crate::model::{Event, EventLevel};
use crate::store::StoreError;
use rusqlite::{Connection, Row, params};

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub kind: Option<String>,
    pub peer_id: Option<String>,
    pub level: Option<EventLevel>,
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        id: r.get(0)?,
        ts: r.get(1)?,
        level: r.get(2)?,
        kind: r.get(3)?,
        peer_id: non_empty(r.get(4)?),
        text: non_empty(r.get(5)?),
    })
}

/// Appends an event and returns its id.
pub fn insert(c: &Connection, e: &Event) -> Result<i64, StoreError> {
    c.execute(
        "INSERT INTO events (ts, level, kind, peer_id, text) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![e.ts, e.level, e.kind, e.peer_id, e.text],
    )?;
    Ok(c.last_insert_rowid())
}

/// Newest events first, optionally filtered.
pub fn recent(c: &Connection, f: &Filter, limit: u32) -> Result<Vec<Event>, StoreError> {
    let mut stmt = c.prepare(
        "SELECT id, ts, level, kind, peer_id, text FROM events
         WHERE (?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR peer_id = ?2) AND (?3 IS NULL OR level = ?3)
         ORDER BY ts DESC, id DESC LIMIT ?4",
    )?;
    let rows = stmt.query_map(params![f.kind, f.peer_id, f.level, limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
