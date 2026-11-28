//! Import of NodeTalk 0.1.x data (T-1001, PRD FR-X4/FR-X5).
//!
//! 0.1.x keeps one SQLite file in Qt's `AppLocalDataLocation`. On the
//! first start of 1.0 (no database yet) the file is copied into the new
//! data dir and then migrated like any older schema, so identity, peers,
//! trust, history, transfers, events and settings all carry over. Later
//! imports (from Settings) merge into the live database and skip rows
//! that are already there, so running them again changes nothing.
//!
//! The original is only ever read: a read-only connection takes a
//! consistent snapshot with `VACUUM INTO`, which also picks up rows still
//! sitting in its WAL file.

use crate::store::settings;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Database file name used by 0.1.x (and by 1.0).
const DB_NAME: &str = "nodetalk.sqlite";
/// Qt organization and application names of 0.1.x.
const QT_DIRS: [&str; 2] = ["NodeTalk", "NodeTalk"];

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("{0} is not a NodeTalk 0.1.x database")]
    NotLegacy(String),
    #[error("{0} already exists")]
    Exists(String),
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Base directories the 0.1.x locations hang off. Taken from the
/// environment in the app; spelled out in tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyRoots {
    /// `$XDG_DATA_HOME` (Linux).
    pub data_home: Option<PathBuf>,
    /// The home directory.
    pub home: Option<PathBuf>,
    /// `%LOCALAPPDATA%` (Windows).
    pub local_app_data: Option<PathBuf>,
    /// `%APPDATA%` (Windows).
    pub app_data: Option<PathBuf>,
}

impl LegacyRoots {
    pub fn from_env() -> Self {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        Self {
            data_home: var("XDG_DATA_HOME"),
            home: var("HOME").or_else(|| var("USERPROFILE")),
            local_app_data: var("LOCALAPPDATA"),
            app_data: var("APPDATA"),
        }
    }
}

/// Where 0.1.x may have left its database on `os`
/// (`std::env::consts::OS`), most likely first: Qt's nested
/// `<org>/<app>` folder, then the flat one.
pub fn candidates(os: &str, roots: &LegacyRoots) -> Vec<PathBuf> {
    let nested = |base: &Path| base.join(QT_DIRS[0]).join(QT_DIRS[1]).join(DB_NAME);
    let flat = |base: &Path| base.join(QT_DIRS[0]).join(DB_NAME);
    match os {
        "linux" | "freebsd" | "openbsd" | "netbsd" => {
            // Qt follows XDG_DATA_HOME; an isolated one isolates the probe.
            let base = roots
                .data_home
                .clone()
                .or_else(|| roots.home.as_ref().map(|h| h.join(".local/share")));
            base.map(|b| vec![nested(&b), flat(&b)]).unwrap_or_default()
        }
        "windows" => roots
            .local_app_data
            .iter()
            .map(|b| nested(b))
            .chain(roots.app_data.iter().map(|b| flat(b)))
            .collect(),
        "macos" => roots
            .home
            .iter()
            .flat_map(|h| {
                let base = h.join("Library/Application Support");
                [nested(&base), flat(&base)]
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A 0.1.x database found on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LegacyDb {
    pub path: String,
    pub peer_id: String,
    pub nick: String,
    pub peers: u32,
    pub messages: u32,
    pub transfers: u32,
    pub events: u32,
}

/// How the imported identity relates to this device's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum IdentityOutcome {
    /// Same `peer_id` (always the case for a first-run copy).
    Same,
    /// The 0.1.x identity replaces this one on the next start.
    Adopted,
    /// This device keeps its own, different identity.
    Differs,
}

/// What an import brought in. Counts are rows actually added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImportReport {
    pub source: String,
    /// Unix seconds.
    pub at: i64,
    /// First-run copy (`true`) or merge into an existing database.
    pub fresh: bool,
    pub peers: u32,
    pub messages: u32,
    pub transfers: u32,
    pub events: u32,
    pub settings: u32,
    pub identity: IdentityOutcome,
}

/// `file:` URI for `path` (absolute, `/` separators, `%`, `?`, `#`
/// escaped), with `query` appended.
fn sqlite_uri(path: &Path, query: &str) -> std::io::Result<String> {
    let abs = std::path::absolute(path)?;
    let mut text = abs.to_string_lossy().replace('\\', "/");
    if !text.starts_with('/') {
        // Windows drive path: file:///C:/...
        text.insert(0, '/');
    }
    let mut uri = String::from("file://");
    for ch in text.chars() {
        match ch {
            '%' => uri.push_str("%25"),
            '?' => uri.push_str("%3f"),
            '#' => uri.push_str("%23"),
            c => uri.push(c),
        }
    }
    uri.push('?');
    uri.push_str(query);
    Ok(uri)
}

/// Opens a database without writing anything next to it. With no WAL
/// file (0.1.x is not running) the main file is the whole database and
/// is opened `immutable`, so SQLite creates no `-shm`/`-wal`; otherwise
/// a plain read-only connection is needed to see the WAL's rows.
fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let wal = PathBuf::from(format!("{}-wal", path.display()));
    if wal.exists() {
        return Connection::open_with_flags(path, flags);
    }
    let uri = sqlite_uri(path, "mode=ro&immutable=1")
        .map_err(|e| rusqlite::Error::InvalidPath(PathBuf::from(e.to_string())))?;
    Connection::open_with_flags(uri, flags | OpenFlags::SQLITE_OPEN_URI)
}

fn count(conn: &Connection, table: &str) -> rusqlite::Result<u32> {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
}

fn summarize(conn: &Connection, path: &Path) -> rusqlite::Result<Option<LegacyDb>> {
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let tables: u32 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table'
         AND name IN ('settings','peers','messages','transfers','events')",
        [],
        |r| r.get(0),
    )?;
    if version != 1 || tables != 5 {
        return Ok(None);
    }
    let setting = |key: &str| -> rusqlite::Result<String> {
        Ok(conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_default())
    };
    Ok(Some(LegacyDb {
        path: path.display().to_string(),
        peer_id: setting(settings::PEER_ID.name)?,
        nick: setting(settings::DISPLAY_NAME.name)?,
        peers: count(conn, "peers")?,
        messages: count(conn, "messages")?,
        transfers: count(conn, "transfers")?,
        events: count(conn, "events")?,
    }))
}

/// Summary of the 0.1.x database at `path`, or `None` when there is no
/// file or it is not one (another schema version, not SQLite at all).
pub fn probe(path: &Path) -> Option<LegacyDb> {
    if !path.is_file() {
        return None;
    }
    let conn = open_read_only(path).ok()?;
    summarize(&conn, path).ok().flatten()
}

/// The first candidate holding a 0.1.x database.
pub fn find(candidates: &[PathBuf]) -> Option<LegacyDb> {
    candidates.iter().find_map(|p| probe(p))
}

/// Writes a consistent copy of the 0.1.x database `src` to `dst` (which
/// must not exist) without writing to `src`.
pub fn snapshot(src: &Path, dst: &Path) -> Result<LegacyDb, ImportError> {
    let not_legacy = || ImportError::NotLegacy(src.display().to_string());
    if !src.is_file() {
        return Err(not_legacy());
    }
    if dst.exists() {
        return Err(ImportError::Exists(dst.display().to_string()));
    }
    let conn = open_read_only(src).map_err(|_| not_legacy())?;
    let found = summarize(&conn, src)
        .map_err(|_| not_legacy())?
        .ok_or_else(not_legacy)?;
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if let Err(e) = conn.execute("VACUUM INTO ?1", [dst.to_string_lossy()]) {
        let _ = std::fs::remove_file(dst);
        return Err(e.into());
    }
    Ok(found)
}

/// First run: copies `src` to `db` (the new database, not created yet).
/// Opening `db` afterwards migrates it to the current schema.
pub fn import_fresh(src: &Path, db: &Path, now: i64) -> Result<ImportReport, ImportError> {
    let found = snapshot(src, db)?;
    let copied = Connection::open(db)?;
    let settings: u32 = copied.query_row(
        "SELECT count(*) FROM settings WHERE key NOT IN (?1, ?2)",
        [settings::PEER_ID.name, settings::FINGERPRINT.name],
        |r| r.get(0),
    )?;
    Ok(ImportReport {
        source: found.path,
        at: now,
        fresh: true,
        peers: count(&copied, "peers")?,
        messages: count(&copied, "messages")?,
        transfers: count(&copied, "transfers")?,
        events: count(&copied, "events")?,
        settings,
        identity: IdentityOutcome::Same,
    })
}

const V1_PEER_COLUMNS: &str =
    "id, fingerprint, nickname, display_name, trust, last_ip, last_port, last_seen, created_at";
const V1_MESSAGE_COLUMNS: &str = "id, peer_id, direction, body, ts, status, kind";
const V1_TRANSFER_COLUMNS: &str = "id, msg_id, peer_id, direction, file_name, file_size, mime, \
     sha256, local_path, bytes_done, state, started_at, finished_at";

fn changes(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Merges the snapshot `snap` (from [`snapshot`]) into the open current
/// database `conn`. Rows whose `id` exists are skipped (events, which
/// have no stable id, by their content); settings already set here are
/// kept. The 0.1.x identity is written only with `adopt_identity` and is
/// used from the next start on.
pub fn merge(
    conn: &Connection,
    snap: &Path,
    source: &str,
    adopt_identity: bool,
    now: i64,
) -> Result<ImportReport, ImportError> {
    conn.execute("ATTACH DATABASE ?1 AS legacy", [snap.to_string_lossy()])?;
    let result = merge_attached(conn, source, adopt_identity, now);
    let detached = conn.execute_batch("DETACH DATABASE legacy");
    let report = result?;
    detached?;
    Ok(report)
}

fn merge_attached(
    conn: &Connection,
    source: &str,
    adopt_identity: bool,
    now: i64,
) -> Result<ImportReport, ImportError> {
    let version: u32 = conn.query_row("PRAGMA legacy.user_version", [], |r| r.get(0))?;
    if version != 1 {
        return Err(ImportError::NotLegacy(source.to_owned()));
    }
    let tx = conn.unchecked_transaction()?;
    let peers = tx.execute(
        &format!(
            "INSERT OR IGNORE INTO main.peers ({V1_PEER_COLUMNS})
             SELECT {V1_PEER_COLUMNS} FROM legacy.peers"
        ),
        [],
    )?;
    // Only rows whose references resolve: foreign keys are enforced here.
    let messages = tx.execute(
        &format!(
            "INSERT OR IGNORE INTO main.messages ({V1_MESSAGE_COLUMNS})
             SELECT {V1_MESSAGE_COLUMNS} FROM legacy.messages
             WHERE peer_id IN (SELECT id FROM main.peers)"
        ),
        [],
    )?;
    let transfer_select = V1_TRANSFER_COLUMNS.replacen(
        "msg_id",
        "CASE WHEN msg_id IN (SELECT id FROM main.messages) THEN msg_id END",
        1,
    );
    let transfers = tx.execute(
        &format!(
            "INSERT OR IGNORE INTO main.transfers ({V1_TRANSFER_COLUMNS})
             SELECT {transfer_select} FROM legacy.transfers
             WHERE peer_id IN (SELECT id FROM main.peers)"
        ),
        [],
    )?;
    let events = tx.execute(
        "INSERT INTO main.events (ts, level, kind, peer_id, text)
         SELECT l.ts, l.level, l.kind, l.peer_id, l.text FROM legacy.events l
         WHERE NOT EXISTS (SELECT 1 FROM main.events e WHERE e.ts = l.ts
           AND e.kind = l.kind AND e.peer_id IS l.peer_id AND e.text IS l.text)
         ORDER BY l.id",
        [],
    )?;

    let identity_keys = [settings::PEER_ID.name, settings::FINGERPRINT.name];
    let rows: Vec<(String, String)> = {
        let mut stmt = tx.prepare("SELECT key, value FROM legacy.settings ORDER BY key")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut imported = 0;
    for (key, value) in &rows {
        if identity_keys.contains(&key.as_str()) || settings::validate(key, value).is_err() {
            continue;
        }
        imported += tx.execute(
            "INSERT OR IGNORE INTO main.settings (key, value) VALUES (?1, ?2)",
            [key, value],
        )?;
    }
    let legacy_id = |key: &str| {
        rows.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let (old_id, old_fp) = (
        legacy_id(settings::PEER_ID.name),
        legacy_id(settings::FINGERPRINT.name),
    );
    let current = settings::get(&tx, &settings::PEER_ID).map_err(store_error)?;
    let identity = if old_id.is_empty() || old_id == current {
        IdentityOutcome::Same
    } else if adopt_identity {
        settings::set(&tx, &settings::PEER_ID, &old_id).map_err(store_error)?;
        settings::set(&tx, &settings::FINGERPRINT, &old_fp).map_err(store_error)?;
        IdentityOutcome::Adopted
    } else {
        IdentityOutcome::Differs
    };
    tx.commit()?;
    Ok(ImportReport {
        source: source.to_owned(),
        at: now,
        fresh: false,
        peers: changes(peers),
        messages: changes(messages),
        transfers: changes(transfers),
        events: changes(events),
        settings: changes(imported),
        identity,
    })
}

fn store_error(e: crate::store::StoreError) -> ImportError {
    match e {
        crate::store::StoreError::Sqlite(e) => ImportError::Sqlite(e),
        other => ImportError::Io(std::io::Error::other(other.to_string())),
    }
}

/// The last import, as remembered in the settings.
pub fn last_report(conn: &Connection) -> Result<Option<ImportReport>, crate::store::StoreError> {
    let raw = settings::get(conn, &settings::IMPORT_LAST)?;
    Ok(serde_json::from_str(&raw).ok())
}

pub fn remember(conn: &Connection, report: &ImportReport) -> Result<(), crate::store::StoreError> {
    let raw = serde_json::to_string(report).unwrap_or_default();
    settings::set(conn, &settings::IMPORT_LAST, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_escape_what_sqlite_would_parse() {
        #[cfg(not(windows))]
        assert_eq!(
            sqlite_uri(Path::new("/a b/50%?#.sqlite"), "mode=ro").unwrap(),
            "file:///a b/50%25%3f%23.sqlite?mode=ro"
        );
        // Drive paths get a leading slash and forward slashes.
        #[cfg(windows)]
        assert_eq!(
            sqlite_uri(Path::new(r"C:\a b\50%?#.sqlite"), "mode=ro").unwrap(),
            "file:///C:/a b/50%25%3f%23.sqlite?mode=ro"
        );
    }
}
