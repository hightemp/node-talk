use super::non_empty;
use crate::model::{Peer, Trust};
use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str = "id, fingerprint, nickname, display_name, trust, last_ip, last_port, last_seen, \
    created_at, pubkey, proto_max, caps, platform, app_version, pinned, muted, allow_downgrade";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Peer> {
    let caps: Option<String> = r.get(11)?;
    let port: Option<i64> = r.get(6)?;
    Ok(Peer {
        id: r.get(0)?,
        fingerprint: r.get(1)?,
        nickname: r.get(2)?,
        display_name: non_empty(r.get(3)?),
        trust: r.get(4)?,
        last_ip: non_empty(r.get(5)?),
        last_port: port.and_then(|p| u16::try_from(p).ok()).filter(|p| *p != 0),
        last_seen: r.get(7)?,
        created_at: r.get(8)?,
        pubkey: non_empty(r.get(9)?),
        proto_max: r.get(10)?,
        caps: caps
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_default(),
        platform: non_empty(r.get(12)?),
        app_version: non_empty(r.get(13)?),
        pinned: r.get(14)?,
        muted: r.get(15)?,
        allow_downgrade: r.get(16)?,
    })
}

/// Inserts or fully replaces a peer row.
pub fn upsert(c: &Connection, p: &Peer) -> Result<(), StoreError> {
    let caps =
        (!p.caps.is_empty()).then(|| serde_json::to_string(&p.caps).expect("caps serialize"));
    c.execute(
        &format!(
            "INSERT INTO peers ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(id) DO UPDATE SET fingerprint=excluded.fingerprint, nickname=excluded.nickname,
               display_name=excluded.display_name, trust=excluded.trust, last_ip=excluded.last_ip,
               last_port=excluded.last_port, last_seen=excluded.last_seen, created_at=excluded.created_at,
               pubkey=excluded.pubkey, proto_max=excluded.proto_max, caps=excluded.caps,
               platform=excluded.platform, app_version=excluded.app_version, pinned=excluded.pinned,
               muted=excluded.muted, allow_downgrade=excluded.allow_downgrade"
        ),
        params![
            p.id, p.fingerprint, p.nickname, p.display_name, p.trust, p.last_ip, p.last_port,
            p.last_seen, p.created_at, p.pubkey, p.proto_max, caps, p.platform, p.app_version,
            p.pinned, p.muted, p.allow_downgrade
        ],
    )?;
    Ok(())
}

pub fn get(c: &Connection, id: &str) -> Result<Option<Peer>, StoreError> {
    Ok(c.query_row(
        &format!("SELECT {COLUMNS} FROM peers WHERE id=?1"),
        [id],
        from_row,
    )
    .optional()?)
}

/// All peers ordered by id (UI sorting happens in the view layer).
pub fn list(c: &Connection) -> Result<Vec<Peer>, StoreError> {
    let mut stmt = c.prepare(&format!("SELECT {COLUMNS} FROM peers ORDER BY id"))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Returns `false` when no such peer exists.
pub fn set_trust(c: &Connection, id: &str, trust: Trust) -> Result<bool, StoreError> {
    Ok(c.execute("UPDATE peers SET trust=?2 WHERE id=?1", params![id, trust])? > 0)
}

pub fn set_display_name(c: &Connection, id: &str, name: Option<&str>) -> Result<bool, StoreError> {
    let name = name.filter(|n| !n.is_empty());
    Ok(c.execute(
        "UPDATE peers SET display_name=?2 WHERE id=?1",
        params![id, name],
    )? > 0)
}

/// Records the last known address and time a peer was seen.
pub fn touch(c: &Connection, id: &str, ip: &str, port: u16, ts: i64) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE peers SET last_ip=?2, last_port=?3, last_seen=?4 WHERE id=?1",
        params![id, ip, port, ts],
    )? > 0)
}

pub fn set_flags(c: &Connection, id: &str, pinned: bool, muted: bool) -> Result<bool, StoreError> {
    Ok(c.execute(
        "UPDATE peers SET pinned=?2, muted=?3 WHERE id=?1",
        params![id, pinned, muted],
    )? > 0)
}

/// Forgets a peer with its messages, transfers and draft (T-801).
/// Files already on disk stay. Returns whether the peer existed.
pub fn delete(c: &Connection, id: &str) -> Result<bool, StoreError> {
    let tx = c.unchecked_transaction()?;
    // `transfers.peer_id` has no ON DELETE CASCADE in the 0.1.x schema.
    tx.execute("DELETE FROM transfers WHERE peer_id=?1", [id])?;
    let removed = tx.execute("DELETE FROM peers WHERE id=?1", [id])? > 0;
    tx.commit()?;
    Ok(removed)
}

/// Inserts a peer unless it already exists. Returns whether it was added.
pub fn insert_if_absent(c: &Connection, p: &Peer) -> Result<bool, StoreError> {
    if get(c, &p.id)?.is_some() {
        return Ok(false);
    }
    upsert(c, p)?;
    Ok(true)
}
