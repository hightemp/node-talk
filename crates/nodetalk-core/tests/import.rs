//! T-1001: finding a NodeTalk 0.1.x database, copying it on first run,
//! and the idempotent re-import into an existing database (FR-X4, FR-X5).
//! The source is the fixture written by the real 0.1.9 (dump_v1_db.cpp).
mod support;

use nodetalk_core::CorePaths;
use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::import::{self, IdentityOutcome, LegacyRoots};
use nodetalk_core::store::{self, CURRENT_SCHEMA};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use support::TempDir;

const LEGACY_PEER_ID: &str = "11111111-2222-4333-8444-555555555555";

/// The fixture copied to `<dir>/<rel>`, like 0.1.x left it.
fn legacy_at(dir: &Path, rel: &str) -> PathBuf {
    let dst = dir.join(rel);
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    std::fs::copy(
        support::fixtures_dir().join("v1/nodetalk-0.1.9.sqlite"),
        &dst,
    )
    .unwrap();
    dst
}

fn digest(path: &Path) -> Vec<u8> {
    Sha256::digest(std::fs::read(path).unwrap()).to_vec()
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn config(root: &Path, legacy: Vec<PathBuf>) -> NodeTalkConfig {
    NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        legacy_db: legacy,
        ..NodeTalkConfig::new(CorePaths::new(root.join("data"), root.join("dl")))
    }
}

#[test]
fn candidate_paths_follow_the_qt_locations_of_each_os() {
    let roots = LegacyRoots {
        data_home: Some("/x/share".into()),
        home: Some("/home/me".into()),
        local_app_data: Some("C:/Users/me/AppData/Local".into()),
        app_data: Some("C:/Users/me/AppData/Roaming".into()),
    };
    let p = |s: &str| PathBuf::from(s);
    assert_eq!(
        import::candidates("linux", &roots),
        vec![
            p("/x/share/NodeTalk/NodeTalk/nodetalk.sqlite"),
            p("/x/share/NodeTalk/nodetalk.sqlite"),
        ]
    );
    assert_eq!(
        import::candidates("windows", &roots),
        vec![
            p("C:/Users/me/AppData/Local/NodeTalk/NodeTalk/nodetalk.sqlite"),
            p("C:/Users/me/AppData/Roaming/NodeTalk/nodetalk.sqlite"),
        ]
    );
    assert_eq!(
        import::candidates("macos", &roots),
        vec![
            p("/home/me/Library/Application Support/NodeTalk/NodeTalk/nodetalk.sqlite"),
            p("/home/me/Library/Application Support/NodeTalk/nodetalk.sqlite"),
        ]
    );
    // Without XDG_DATA_HOME, Linux falls back to ~/.local/share.
    let home_only = LegacyRoots {
        home: Some("/home/me".into()),
        ..LegacyRoots::default()
    };
    assert_eq!(
        import::candidates("linux", &home_only)[0],
        p("/home/me/.local/share/NodeTalk/NodeTalk/nodetalk.sqlite")
    );
    assert!(import::candidates("windows", &LegacyRoots::default()).is_empty());
    assert!(import::candidates("android", &roots).is_empty());
}

#[test]
fn probing_reads_a_summary_and_rejects_anything_else() {
    let dir = TempDir::new("nt-import-probe");
    let legacy = legacy_at(dir.path(), "old/nodetalk.sqlite");
    let before = digest(&legacy);
    let found = import::probe(&legacy).expect("a 0.1.x database");
    assert_eq!(found.path, legacy.display().to_string());
    assert_eq!(found.peer_id, LEGACY_PEER_ID);
    assert_eq!(found.nick, "me@desk");
    assert_eq!(
        (found.peers, found.messages, found.transfers, found.events),
        (3, 5, 2, 4)
    );
    assert_eq!(digest(&legacy), before, "probing never writes");
    let left: Vec<_> = std::fs::read_dir(legacy.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, vec!["nodetalk.sqlite"], "nor leaves files behind");

    // Missing, not a database, or already a 1.0 database: not legacy.
    assert!(import::probe(&dir.path().join("missing.sqlite")).is_none());
    let junk = dir.path().join("junk.sqlite");
    std::fs::write(&junk, b"not sqlite at all").unwrap();
    assert!(import::probe(&junk).is_none());
    let current = dir.path().join("new.sqlite");
    store::open_and_migrate(&current).unwrap();
    assert!(import::probe(&current).is_none());

    // The first usable candidate wins.
    let candidates = vec![junk, dir.path().join("missing.sqlite"), legacy.clone()];
    assert_eq!(
        import::find(&candidates).map(|f| f.path),
        Some(legacy.display().to_string())
    );
    assert!(import::find(&[]).is_none());
}

#[test]
fn a_fresh_import_copies_and_leaves_the_original_untouched() {
    let dir = TempDir::new("nt-import-fresh");
    let legacy = legacy_at(dir.path(), "old/nodetalk.sqlite");
    // 0.1.x runs in WAL mode: rows still in the -wal file must come along.
    let writer = Connection::open(&legacy).unwrap();
    writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    writer
        .execute(
            "INSERT INTO messages (id, peer_id, direction, body, ts, status, kind)
             SELECT 'wal-msg', id, 0, 'only in the wal', 1, 0, 0 FROM peers LIMIT 1",
            [],
        )
        .unwrap();
    let wal = PathBuf::from(format!("{}-wal", legacy.display()));
    assert!(wal.exists());
    let (main_before, wal_before) = (digest(&legacy), digest(&wal));

    let db = dir.path().join("new/nodetalk.sqlite");
    let report = import::import_fresh(&legacy, &db, 1_700_000_000).unwrap();
    assert!(report.fresh);
    assert_eq!(report.source, legacy.display().to_string());
    assert_eq!(
        (
            report.peers,
            report.messages,
            report.transfers,
            report.events
        ),
        (3, 6, 2, 4)
    );
    assert_eq!(report.identity, IdentityOutcome::Same);
    assert_eq!(digest(&legacy), main_before, "original untouched");
    assert_eq!(digest(&wal), wal_before, "its WAL untouched");
    drop(writer);

    // The copy migrates like any older schema, with a backup first.
    let (conn, migration) = store::open_and_migrate(&db).unwrap();
    assert_eq!((migration.from, migration.to), (1, CURRENT_SCHEMA));
    assert!(migration.backup.is_some());
    assert_eq!(count(&conn, "messages"), 6);
}

#[test]
fn a_fresh_import_refuses_to_overwrite_or_to_copy_a_non_legacy_file() {
    let dir = TempDir::new("nt-import-guard");
    let legacy = legacy_at(dir.path(), "old/nodetalk.sqlite");
    let db = dir.path().join("new/nodetalk.sqlite");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    std::fs::write(&db, b"existing").unwrap();
    assert!(import::import_fresh(&legacy, &db, 1_700_000_000).is_err());
    assert_eq!(std::fs::read(&db).unwrap(), b"existing");
    let other = dir.path().join("other.sqlite");
    store::open_and_migrate(&other).unwrap();
    assert!(import::import_fresh(&other, &dir.path().join("x.sqlite"), 0).is_err());
    assert!(!dir.path().join("x.sqlite").exists());
}

#[tokio::test]
async fn the_first_start_imports_identity_history_and_settings() {
    let dir = TempDir::new("nt-import-start");
    let legacy = legacy_at(dir.path(), "share/NodeTalk/NodeTalk/nodetalk.sqlite");
    let candidates = vec![dir.path().join("nowhere.sqlite"), legacy.clone()];
    let node = NodeTalk::start(config(dir.path(), candidates.clone()))
        .await
        .unwrap();
    assert_eq!(node.identity().peer_id, LEGACY_PEER_ID, "peers know us");
    assert_eq!(node.identity().nick, "me@desk");
    assert_eq!(node.peers().await.unwrap().len(), 3);
    assert_eq!(
        node.setting("i18n.language").await.unwrap().as_deref(),
        Some("ru")
    );
    assert_eq!(
        node.setting("net.peer_timeout").await.unwrap().as_deref(),
        Some("30")
    );
    let status = node.legacy_status().await.unwrap();
    let last = status.last.expect("the import is remembered");
    assert!(last.fresh);
    assert_eq!((last.peers, last.messages), (3, 5));
    assert!(status.found.is_some(), "the source is still there");
    let events = node.events(50).await.unwrap();
    assert!(events.iter().any(|e| e.kind == "import_done"));
    node.shutdown().await;

    // Later starts never import again, even if the old app kept writing.
    let conn = Connection::open(&legacy).unwrap();
    conn.execute(
        "INSERT INTO peers (id, fingerprint, nickname, created_at) VALUES ('late', 'f', 'late', 1)",
        [],
    )
    .unwrap();
    drop(conn);
    let node = NodeTalk::start(config(dir.path(), candidates))
        .await
        .unwrap();
    assert_eq!(node.peers().await.unwrap().len(), 3);
    node.shutdown().await;
}

#[tokio::test]
async fn re_import_into_a_running_node_is_idempotent() {
    let dir = TempDir::new("nt-import-merge");
    let legacy = legacy_at(dir.path(), "old/nodetalk.sqlite");
    // Started without a candidate: a new identity, nothing imported.
    let node = NodeTalk::start(config(dir.path(), vec![])).await.unwrap();
    let mine = node.identity().peer_id.clone();
    assert_ne!(mine, LEGACY_PEER_ID);
    node.set_setting("i18n.language", "en").await.unwrap();
    let mut events = node.subscribe();

    let first = node
        .import_legacy(Some(legacy.display().to_string()), false)
        .await
        .unwrap();
    assert!(!first.fresh);
    assert_eq!(
        (first.peers, first.messages, first.transfers, first.events),
        (3, 5, 2, 4)
    );
    // Identity stays; settings already set here stay too.
    assert_eq!(first.identity, IdentityOutcome::Differs);
    assert_eq!(first.settings, 7, "all but identity and the language");
    assert_eq!(
        node.setting("i18n.language").await.unwrap().as_deref(),
        Some("en")
    );
    assert_eq!(
        node.setting("net.tcp_port").await.unwrap().as_deref(),
        Some("45900")
    );
    // Imported peers appear without a restart.
    assert_eq!(node.peers().await.unwrap().len(), 3);
    let mut saw_peer = false;
    while let Ok(e) = events.try_recv() {
        saw_peer |= matches!(e, nodetalk_core::CoreEvent::PeerUpdated { .. });
    }
    assert!(saw_peer);
    // Imported history is indexed for search.
    let hits = node.search(None, "alice", 10).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].body, "hello alice");

    let again = node.import_legacy(None, false).await.unwrap();
    assert_eq!(
        (
            again.peers,
            again.messages,
            again.transfers,
            again.events,
            again.settings
        ),
        (0, 0, 0, 0, 0),
        "duplicates are skipped"
    );
    assert_eq!(node.identity().peer_id, mine);

    let adopted = node.import_legacy(None, true).await.unwrap();
    assert_eq!(adopted.identity, IdentityOutcome::Adopted);
    assert_eq!(
        node.setting("peer_id").await.unwrap().as_deref(),
        Some(LEGACY_PEER_ID),
        "takes effect on the next start"
    );
    assert_eq!(node.legacy_status().await.unwrap().last, Some(adopted));
    node.shutdown().await;
    assert!(
        std::fs::read_dir(dir.path().join("data"))
            .unwrap()
            .all(|e| !e.unwrap().file_name().to_string_lossy().contains("import")),
        "the temporary snapshot is removed"
    );
}

#[tokio::test]
async fn importing_a_non_legacy_file_is_an_error() {
    let dir = TempDir::new("nt-import-bad");
    let node = NodeTalk::start(config(dir.path(), vec![])).await.unwrap();
    assert!(node.legacy_status().await.unwrap().found.is_none());
    assert!(
        node.import_legacy(None, false).await.is_err(),
        "nothing found"
    );
    let junk = dir.path().join("junk.sqlite");
    std::fs::write(&junk, b"junk").unwrap();
    assert!(
        node.import_legacy(Some(junk.display().to_string()), false)
            .await
            .is_err()
    );
    node.shutdown().await;
}
