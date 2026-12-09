//! Shared folders and their peer lists (T-1501, schema v4).

use crate::proto::v2::share::Rights;
use crate::shares::{Share, ShareKind, SharePeer};
use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, params};

/// Inserts or replaces a share together with its whole peer list.
pub fn save(c: &Connection, s: &Share) -> Result<(), StoreError> {
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO shares (id, name, kind, root, trash, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind,
           root=excluded.root, trash=excluded.trash",
        params![s.id, s.name, s.kind.code(), s.root, s.trash, s.created_at],
    )?;
    tx.execute("DELETE FROM share_peers WHERE share_id=?1", [&s.id])?;
    for p in &s.peers {
        tx.execute(
            "INSERT INTO share_peers (share_id, peer_id, rights) VALUES (?1, ?2, ?3)",
            params![s.id, p.peer_id, p.rights.bits()],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Every share this build understands, oldest first.
pub fn list(c: &Connection) -> Result<Vec<Share>, StoreError> {
    let mut stmt = c.prepare(
        "SELECT id, name, kind, root, trash, created_at FROM shares ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
    rows.into_iter()
        .flatten()
        .map(|s| with_peers(c, s))
        .collect()
}

pub fn get(c: &Connection, id: &str) -> Result<Option<Share>, StoreError> {
    let found = c
        .query_row(
            "SELECT id, name, kind, root, trash, created_at FROM shares WHERE id=?1",
            [id],
            row,
        )
        .optional()?
        .flatten();
    found.map(|s| with_peers(c, s)).transpose()
}

pub fn delete(c: &Connection, id: &str) -> Result<bool, StoreError> {
    Ok(c.execute("DELETE FROM shares WHERE id=?1", [id])? > 0)
}

/// A share row; `None` for a kind from a newer build.
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Option<Share>> {
    let kind: i64 = r.get(2)?;
    Ok(ShareKind::from_code(kind).map(|kind| Share {
        id: r.get(0).unwrap_or_default(),
        name: r.get(1).unwrap_or_default(),
        kind,
        root: r.get(3).unwrap_or_default(),
        trash: r.get(4).unwrap_or(true),
        created_at: r.get(5).unwrap_or_default(),
        peers: Vec::new(),
    }))
}

fn with_peers(c: &Connection, mut s: Share) -> Result<Share, StoreError> {
    let mut stmt =
        c.prepare("SELECT peer_id, rights FROM share_peers WHERE share_id=?1 ORDER BY peer_id")?;
    s.peers = stmt
        .query_map([&s.id], |r| {
            Ok(SharePeer {
                peer_id: r.get(0)?,
                rights: Rights::from_bits(r.get(1)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(s)
}
