use super::non_empty;
use crate::model::Draft;
use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, params};

pub fn save(c: &Connection, d: &Draft) -> Result<(), StoreError> {
    c.execute(
        "INSERT INTO drafts (peer_id, body, reply_to, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(peer_id) DO UPDATE SET body=excluded.body, reply_to=excluded.reply_to,
           updated_at=excluded.updated_at",
        params![d.peer_id, d.body, d.reply_to, d.updated_at],
    )?;
    Ok(())
}

pub fn get(c: &Connection, peer_id: &str) -> Result<Option<Draft>, StoreError> {
    Ok(c.query_row(
        "SELECT peer_id, body, reply_to, updated_at FROM drafts WHERE peer_id=?1",
        [peer_id],
        |r| {
            Ok(Draft {
                peer_id: r.get(0)?,
                body: r.get(1)?,
                reply_to: non_empty(r.get(2)?),
                updated_at: r.get(3)?,
            })
        },
    )
    .optional()?)
}

pub fn clear(c: &Connection, peer_id: &str) -> Result<bool, StoreError> {
    Ok(c.execute("DELETE FROM drafts WHERE peer_id=?1", [peer_id])? > 0)
}
