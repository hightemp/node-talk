use super::{get_u64, non_empty, to_i64};
use crate::model::{Transfer, TransferState};
use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str = "id, msg_id, peer_id, direction, file_name, file_size, mime, sha256, local_path, \
    bytes_done, state, started_at, finished_at, caption, thumb, width, height, chunk_size, \
    share_id, share_path, share_mine, share_replace";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Transfer> {
    Ok(Transfer {
        id: r.get(0)?,
        message_id: non_empty(r.get(1)?),
        peer_id: r.get(2)?,
        direction: r.get(3)?,
        file_name: r.get(4)?,
        file_size: get_u64(r, 5)?,
        mime: non_empty(r.get(6)?),
        sha256: non_empty(r.get(7)?),
        local_path: r.get(8)?,
        bytes_done: get_u64(r, 9)?,
        state: r.get(10)?,
        started_at: r.get::<_, Option<i64>>(11)?.filter(|t| *t != 0),
        finished_at: r.get::<_, Option<i64>>(12)?.filter(|t| *t != 0),
        caption: non_empty(r.get(13)?),
        thumb: r.get(14)?,
        width: r.get(15)?,
        height: r.get(16)?,
        chunk_size: r.get(17)?,
        share_id: non_empty(r.get(18)?),
        share_path: r.get(19)?,
        share_mine: r.get(20)?,
        share_replace: r.get(21)?,
    })
}

pub fn upsert(c: &Connection, t: &Transfer) -> Result<(), StoreError> {
    c.execute(
        &format!(
            "INSERT INTO transfers ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)
             ON CONFLICT(id) DO UPDATE SET msg_id=excluded.msg_id, peer_id=excluded.peer_id,
               direction=excluded.direction, file_name=excluded.file_name, file_size=excluded.file_size,
               mime=excluded.mime, sha256=excluded.sha256, local_path=excluded.local_path,
               bytes_done=excluded.bytes_done, state=excluded.state, started_at=excluded.started_at,
               finished_at=excluded.finished_at, caption=excluded.caption, thumb=excluded.thumb,
               width=excluded.width, height=excluded.height, chunk_size=excluded.chunk_size,
               share_id=excluded.share_id, share_path=excluded.share_path,
               share_mine=excluded.share_mine, share_replace=excluded.share_replace"
        ),
        params![
            t.id, t.message_id, t.peer_id, t.direction, t.file_name, to_i64(t.file_size)?, t.mime, t.sha256,
            t.local_path, to_i64(t.bytes_done)?, t.state, t.started_at, t.finished_at, t.caption, t.thumb,
            t.width, t.height, t.chunk_size, t.share_id, t.share_path, t.share_mine,
            t.share_replace
        ],
    )?;
    Ok(())
}

/// Removes a transfer row (an expected share transfer that never
/// started).
pub fn delete(c: &Connection, id: &str) -> Result<bool, StoreError> {
    Ok(c.execute("DELETE FROM transfers WHERE id=?1", [id])? > 0)
}

pub fn get(c: &Connection, id: &str) -> Result<Option<Transfer>, StoreError> {
    Ok(c.query_row(
        &format!("SELECT {COLUMNS} FROM transfers WHERE id=?1"),
        [id],
        from_row,
    )
    .optional()?)
}

fn select(
    c: &Connection,
    where_order: &str,
    p: impl rusqlite::Params,
) -> Result<Vec<Transfer>, StoreError> {
    let mut stmt = c.prepare(&format!("SELECT {COLUMNS} FROM transfers {where_order}"))?;
    let rows = stmt.query_map(p, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn for_peer(c: &Connection, peer_id: &str) -> Result<Vec<Transfer>, StoreError> {
    select(c, "WHERE peer_id=?1 ORDER BY started_at, rowid", [peer_id])
}

/// Pending, active and paused transfers (resumable work).
pub fn active(c: &Connection) -> Result<Vec<Transfer>, StoreError> {
    select(
        c,
        "WHERE state IN (?1, ?2, ?3) ORDER BY started_at, rowid",
        params![
            TransferState::Pending,
            TransferState::Active,
            TransferState::Paused
        ],
    )
}

/// Newest first, without rows hidden by "clear" (transfers screen).
pub fn recent(c: &Connection, limit: u32) -> Result<Vec<Transfer>, StoreError> {
    select(
        c,
        "WHERE hidden=0 ORDER BY started_at DESC, rowid DESC LIMIT ?1",
        [limit],
    )
}

/// Hides finished (done, failed, cancelled) transfers from [`recent`]:
/// the given ones, or all of them. Returns how many were hidden.
pub fn hide(c: &Connection, ids: Option<&[String]>) -> Result<usize, StoreError> {
    const FINISHED: &str = "hidden=0 AND state IN (?1, ?2, ?3)";
    let states = [
        TransferState::Done,
        TransferState::Failed,
        TransferState::Cancelled,
    ];
    let tx = c.unchecked_transaction()?;
    let n = match ids {
        None => tx.execute(
            &format!("UPDATE transfers SET hidden=1 WHERE {FINISHED}"),
            params![states[0], states[1], states[2]],
        )?,
        Some(ids) => {
            let mut stmt = tx.prepare(&format!(
                "UPDATE transfers SET hidden=1 WHERE {FINISHED} AND id=?4"
            ))?;
            let mut n = 0;
            for id in ids {
                n += stmt.execute(params![states[0], states[1], states[2], id])?;
            }
            n
        }
    };
    tx.commit()?;
    Ok(n)
}

pub fn set_progress(
    c: &Connection,
    id: &str,
    bytes_done: u64,
    state: TransferState,
) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE transfers SET bytes_done=?2, state=?3 WHERE id=?1",
        params![id, to_i64(bytes_done)?, state],
    )? > 0)
}

pub fn finish(c: &Connection, id: &str, state: TransferState, at: i64) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE transfers SET state=?2, finished_at=?3 WHERE id=?1",
        params![id, state, at],
    )? > 0)
}
