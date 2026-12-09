//! Forward-only schema migrations tracked by `PRAGMA user_version`
//! (PRD §8). Version 1 is the NodeTalk 0.1.9 schema, verbatim from
//! `legacy/qt/src/db/Database.cpp` (git tag v1.0.0); never edit a
//! released step.

use rusqlite::Connection;

/// Schema version this build writes.
pub const CURRENT_SCHEMA: u32 = 4;

/// NodeTalk 0.1.9 schema (do not modify).
const V1: &str = "
CREATE TABLE IF NOT EXISTS settings (  key TEXT PRIMARY KEY,  value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS peers (  id TEXT PRIMARY KEY,  fingerprint TEXT NOT NULL,  nickname TEXT NOT NULL,  display_name TEXT,  trust INTEGER NOT NULL DEFAULT 0,  last_ip TEXT,  last_port INTEGER,  last_seen INTEGER,  created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages (  id TEXT PRIMARY KEY,  peer_id TEXT NOT NULL REFERENCES peers(id) ON DELETE CASCADE,  direction INTEGER NOT NULL,  body TEXT NOT NULL,  ts INTEGER NOT NULL,  status INTEGER NOT NULL,  kind INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS idx_messages_peer_ts ON messages(peer_id, ts);
CREATE INDEX IF NOT EXISTS idx_messages_body    ON messages(body);
CREATE TABLE IF NOT EXISTS transfers (  id TEXT PRIMARY KEY,  msg_id TEXT REFERENCES messages(id) ON DELETE SET NULL,  peer_id TEXT NOT NULL REFERENCES peers(id),  direction INTEGER NOT NULL,  file_name TEXT NOT NULL,  file_size INTEGER NOT NULL,  mime TEXT,  sha256 TEXT,  local_path TEXT NOT NULL,  bytes_done INTEGER NOT NULL DEFAULT 0,  state INTEGER NOT NULL,  started_at INTEGER,  finished_at INTEGER);
CREATE INDEX IF NOT EXISTS idx_transfers_peer ON transfers(peer_id);
CREATE TABLE IF NOT EXISTS events (  id INTEGER PRIMARY KEY AUTOINCREMENT,  ts INTEGER NOT NULL,  level INTEGER NOT NULL,  kind TEXT NOT NULL,  peer_id TEXT,  text TEXT);
CREATE INDEX IF NOT EXISTS idx_events_ts ON events(ts);
";

/// NodeTalk 1.0: protocol v2 peer data, chat features, FTS5 search.
const V2: &str = "
ALTER TABLE peers ADD COLUMN pubkey TEXT;
ALTER TABLE peers ADD COLUMN proto_max INTEGER NOT NULL DEFAULT 1;
ALTER TABLE peers ADD COLUMN caps TEXT;
ALTER TABLE peers ADD COLUMN platform TEXT;
ALTER TABLE peers ADD COLUMN app_version TEXT;
ALTER TABLE peers ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE peers ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE peers ADD COLUMN allow_downgrade INTEGER NOT NULL DEFAULT 0;

ALTER TABLE messages ADD COLUMN format INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN reply_to TEXT;
ALTER TABLE messages ADD COLUMN edited_at INTEGER;
ALTER TABLE messages ADD COLUMN deleted_at INTEGER;

ALTER TABLE transfers ADD COLUMN caption TEXT;
ALTER TABLE transfers ADD COLUMN thumb BLOB;
ALTER TABLE transfers ADD COLUMN width INTEGER;
ALTER TABLE transfers ADD COLUMN height INTEGER;
ALTER TABLE transfers ADD COLUMN chunk_size INTEGER;

CREATE TABLE reactions (
  msg_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  author TEXT NOT NULL,
  emoji  TEXT NOT NULL,
  ts     INTEGER NOT NULL,
  PRIMARY KEY (msg_id, author, emoji)
);

CREATE TABLE drafts (
  peer_id    TEXT PRIMARY KEY REFERENCES peers(id) ON DELETE CASCADE,
  body       TEXT NOT NULL,
  reply_to   TEXT,
  updated_at INTEGER NOT NULL
);

-- Substring LIKE never used this index; FTS5 replaces it.
DROP INDEX IF EXISTS idx_messages_body;

CREATE VIRTUAL TABLE messages_fts USING fts5(body, content='messages', content_rowid='rowid');
CREATE TRIGGER messages_fts_ai AFTER INSERT ON messages BEGIN
  INSERT INTO messages_fts(rowid, body) VALUES (new.rowid, new.body);
END;
CREATE TRIGGER messages_fts_ad AFTER DELETE ON messages BEGIN
  INSERT INTO messages_fts(messages_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
END;
CREATE TRIGGER messages_fts_au AFTER UPDATE OF body ON messages BEGIN
  INSERT INTO messages_fts(messages_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
  INSERT INTO messages_fts(rowid, body) VALUES (new.rowid, new.body);
END;
INSERT INTO messages_fts(messages_fts) VALUES ('rebuild');
";

/// T-807: "clear" on the transfers screen hides finished rows; the rows
/// stay because chat file cards still point at them.
const V3: &str = "
ALTER TABLE transfers ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
CREATE INDEX idx_transfers_started ON transfers(started_at);
";

/// T-1501: shared folders (PRD §5.4.1). `kind` 0 = folder, 1 = whole
/// computer; `rights` is a bit set (`proto::v2::share::Rights`).
/// T-1503: transfers to and from shares remember their share.
const V4: &str = "
CREATE TABLE shares (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  kind       INTEGER NOT NULL DEFAULT 0,
  root       TEXT NOT NULL,
  trash      INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL
);
CREATE TABLE share_peers (
  share_id TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
  peer_id  TEXT NOT NULL REFERENCES peers(id) ON DELETE CASCADE,
  rights   INTEGER NOT NULL,
  PRIMARY KEY (share_id, peer_id)
);
CREATE INDEX idx_share_peers_peer ON share_peers(peer_id);
ALTER TABLE transfers ADD COLUMN share_id TEXT;
ALTER TABLE transfers ADD COLUMN share_path TEXT;
ALTER TABLE transfers ADD COLUMN share_mine INTEGER NOT NULL DEFAULT 0;
ALTER TABLE transfers ADD COLUMN share_replace INTEGER NOT NULL DEFAULT 0;
";

const STEPS: [&str; CURRENT_SCHEMA as usize] = [V1, V2, V3, V4];

pub fn user_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Applies every step after the current version up to `target`, each in
/// its own transaction together with the `user_version` bump.
///
/// # Panics
/// If `target` exceeds [`CURRENT_SCHEMA`].
pub fn migrate_to(conn: &Connection, target: u32) -> rusqlite::Result<u32> {
    assert!(target <= CURRENT_SCHEMA, "unknown schema version {target}");
    let from = user_version(conn)?;
    for version in from + 1..=target {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(STEPS[(version - 1) as usize])?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "schema migrated");
    }
    Ok(from)
}
