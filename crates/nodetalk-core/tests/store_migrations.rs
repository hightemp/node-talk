//! T-502: schema creation and migrations, verified against a database
//! written by the real NodeTalk 0.1.9 (`legacy/qt/tools/dump_v1_db.cpp`,
//! git tag v1.0.0).
mod support;

use nodetalk_core::store::{self, CURRENT_SCHEMA, Store, StoreError};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

const QT_FIXTURE: &str = "nodetalk-0.1.9.sqlite";
const V1_TABLES: [&str; 5] = ["peers", "messages", "transfers", "settings", "events"];

fn copy_fixture(dir: &support::TempDir) -> PathBuf {
    let dst = dir.path().join("nodetalk.sqlite");
    std::fs::copy(support::fixtures_dir().join("v1").join(QT_FIXTURE), &dst).unwrap();
    dst
}

fn user_version(path: &Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

type Column = (String, String, bool, Option<String>, i64);

fn columns(conn: &Connection, table: &str) -> Vec<Column> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .unwrap();
    stmt.query_map([], |r| {
        Ok((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn indexes(conn: &Connection, table: &str) -> Vec<(String, Vec<String>)> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='index' AND tbl_name=?1 AND sql IS NOT NULL ORDER BY name")
        .unwrap();
    let names: Vec<String> = stmt
        .query_map([table], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    names
        .into_iter()
        .map(|n| {
            let mut s = conn.prepare(&format!("PRAGMA index_info({n})")).unwrap();
            let cols = s
                .query_map([], |r| r.get(2))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            (n, cols)
        })
        .collect()
}

#[test]
fn fresh_database_gets_the_current_schema_without_backup() {
    let dir = support::TempDir::new("nt-store");
    let path = dir.path().join("nodetalk.sqlite");
    let report = store::open_and_migrate(&path).unwrap().1;
    assert_eq!((report.from, report.to), (0, CURRENT_SCHEMA));
    assert!(report.backup.is_none());
    assert_eq!(user_version(&path), i64::from(CURRENT_SCHEMA));
    let conn = Connection::open(&path).unwrap();
    for t in V1_TABLES.iter().chain(&[
        "reactions",
        "drafts",
        "messages_fts",
        "shares",
        "share_peers",
    ]) {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name=?1",
                [t],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {t}");
    }
}

#[test]
fn schema_v1_matches_nodetalk_0_1_9_exactly() {
    let dir = support::TempDir::new("nt-store");
    let ours = Connection::open(dir.path().join("v1.sqlite")).unwrap();
    store::migrate_to(&ours, 1).unwrap();
    let qt = Connection::open(support::fixtures_dir().join("v1").join(QT_FIXTURE)).unwrap();
    for t in V1_TABLES {
        assert_eq!(columns(&ours, t), columns(&qt, t), "columns of {t}");
        assert_eq!(indexes(&ours, t), indexes(&qt, t), "indexes of {t}");
    }
}

#[test]
fn qt_database_migrates_to_current_with_backup_and_data_intact() {
    let dir = support::TempDir::new("nt-store");
    let path = copy_fixture(&dir);
    let (conn, report) = store::open_and_migrate(&path).unwrap();
    assert_eq!((report.from, report.to), (1, CURRENT_SCHEMA));

    let backup = report.backup.expect("backup before migrating");
    assert_eq!(backup, dir.path().join("nodetalk.sqlite.bak-1"));
    assert_eq!(user_version(&backup), 1);

    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT count(*) FROM peers"), 3);
    assert_eq!(count("SELECT count(*) FROM messages"), 5);
    assert_eq!(count("SELECT count(*) FROM transfers"), 2);
    assert_eq!(count("SELECT count(*) FROM events"), 4);
    assert_eq!(count("SELECT count(*) FROM settings"), 10);
    let body: String = conn
        .query_row(
            "SELECT body FROM messages WHERE id='m0000001-0000-4000-8000-000000000002'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(body, "Привет! 👋 line1\nline2");
    let size: i64 = conn
        .query_row(
            "SELECT file_size FROM transfers WHERE file_name='disk.img'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(size, 6_442_450_944);
    // New columns take their defaults.
    assert_eq!(
        count(
            "SELECT count(*) FROM peers WHERE proto_max=1 AND pinned=0 AND muted=0 AND pubkey IS NULL"
        ),
        3
    );
    assert_eq!(
        count(
            "SELECT count(*) FROM messages WHERE format=0 AND reply_to IS NULL AND deleted_at IS NULL"
        ),
        5
    );
    assert_eq!(
        count("SELECT count(*) FROM transfers WHERE hidden=0"),
        2,
        "v3: transfers start visible on the transfers screen"
    );
    // Existing history is searchable through FTS.
    assert_eq!(
        count("SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'привет'"),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'hello'"),
        1
    );
}

#[test]
fn reopening_is_idempotent() {
    let dir = support::TempDir::new("nt-store");
    let path = copy_fixture(&dir);
    drop(store::open_and_migrate(&path).unwrap());
    let report = store::open_and_migrate(&path).unwrap().1;
    assert_eq!((report.from, report.to), (CURRENT_SCHEMA, CURRENT_SCHEMA));
    assert!(report.backup.is_none());
}

#[test]
fn databases_from_newer_versions_are_refused() {
    let dir = support::TempDir::new("nt-store");
    let path = dir.path().join("nodetalk.sqlite");
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    let err = store::open_and_migrate(&path).unwrap_err();
    assert!(
        matches!(err, StoreError::SchemaTooNew { found: 99, .. }),
        "{err}"
    );
    assert_eq!(user_version(&path), 99, "must not touch the file");
}

#[test]
fn fts_index_follows_inserts_updates_and_deletes() {
    let dir = support::TempDir::new("nt-store");
    let (conn, _) = store::open_and_migrate(&dir.path().join("db.sqlite")).unwrap();
    conn.execute_batch(
        "INSERT INTO peers(id, fingerprint, nickname, created_at) VALUES ('p', 'f', 'n', 0);
         INSERT INTO messages(id, peer_id, direction, body, ts, status) VALUES ('m', 'p', 0, 'quick brown fox', 1, 1);",
    )
    .unwrap();
    let hits = |q: &str| -> i64 {
        conn.query_row(
            "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH ?1",
            [q],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(hits("brown"), 1);
    conn.execute("UPDATE messages SET body='lazy dog' WHERE id='m'", [])
        .unwrap();
    assert_eq!((hits("brown"), hits("lazy")), (0, 1));
    conn.execute("DELETE FROM messages WHERE id='m'", [])
        .unwrap();
    assert_eq!(hits("lazy"), 0);
}

#[test]
fn connection_enforces_foreign_keys_and_uses_wal() {
    let dir = support::TempDir::new("nt-store");
    let path = copy_fixture(&dir);
    let (conn, _) = store::open_and_migrate(&path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    conn.execute(
        "DELETE FROM peers WHERE id='aaaaaaaa-0000-4000-8000-000000000002'",
        [],
    )
    .unwrap();
    let left: i64 = conn
        .query_row(
            "SELECT count(*) FROM messages WHERE peer_id='aaaaaaaa-0000-4000-8000-000000000002'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0, "messages cascade with their peer");
}

#[tokio::test]
async fn store_actor_runs_closures_on_its_connection() {
    let dir = support::TempDir::new("nt-store");
    let store = Store::open(&dir.path().join("db.sqlite")).await.unwrap();
    let v: i64 = store
        .call(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert_eq!(v, i64::from(CURRENT_SCHEMA));
    let handles: Vec<_> = (0..20)
        .map(|i| {
            let s = store.clone();
            tokio::spawn(async move {
                s.call(move |c| {
                    c.execute(
                        "INSERT INTO settings(key, value) VALUES (?1, 'v')",
                        [format!("k{i}")],
                    )?;
                    Ok(())
                })
                .await
            })
        })
        .collect();
    for h in handles {
        h.await.unwrap().unwrap();
    }
    let n: i64 = store
        .call(|c| Ok(c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert_eq!(n, 20);
    let err = store
        .call(|c| Ok(c.execute("SELECT * FROM missing_table", [])?))
        .await
        .unwrap_err();
    assert!(matches!(err, StoreError::Sqlite(_)), "{err}");
}
