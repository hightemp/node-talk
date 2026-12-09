//! T-1502: browsing and changing a peer's share over an encrypted
//! session (PRD FR-SH3, FR-SH8, FR-SH9).
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::proto::v2::share::{EntryKind, Right, Rights, ShareErrorCode};
use nodetalk_core::shares::ops::ShareOp;
use nodetalk_core::shares::service::ShareError;
use nodetalk_core::shares::{Share, ShareKind, SharePeer};
use nodetalk_core::store::{repo, settings};
use std::path::PathBuf;
use std::sync::Arc;
use support::node::{self, TestNode};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

async fn v2_pair() -> (TestNode, TestNode) {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    (a, b)
}

/// `a` shares a folder (docs/a.txt) with `b`, sharing switched on.
async fn share(a: &TestNode, rights: Rights) -> (support::TempDir, PathBuf) {
    let dir = support::TempDir::new("nt-share-net");
    let root = dir.path().join("shared");
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/a.txt"), "hello").unwrap();
    let s = Share {
        id: "s".into(),
        name: "Shared".into(),
        kind: ShareKind::Folder,
        root: root.to_string_lossy().into_owned(),
        trash: false,
        created_at: 1,
        peers: vec![SharePeer {
            peer_id: "b".into(),
            rights,
        }],
    };
    a.store
        .call(move |c| {
            repo::shares::save(c, &s)?;
            settings::set(c, &settings::SHARING_ENABLED, &true)
        })
        .await
        .unwrap();
    (dir, root)
}

async fn events(n: &TestNode) -> Vec<(String, Option<String>)> {
    n.store
        .call(|c| repo::events::recent(c, &Default::default(), 100))
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.kind, e.text))
        .collect()
}

#[tokio::test]
async fn a_peer_browses_a_share_and_the_owner_logs_it() {
    let (a, b) = v2_pair().await;
    let (_dir, _root) = share(&a, Rights::from([Right::List])).await;

    let shares = b.shares.list("a").await.unwrap();
    assert_eq!(shares.len(), 1);
    assert_eq!(
        (shares[0].name.as_str(), shares[0].rights),
        ("Shared", Rights::from([Right::List]))
    );
    let (entries, more) = b.shares.ls("a", "s", "docs", 0).await.unwrap();
    assert!(!more);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].name.as_str(), entries[0].kind, entries[0].size),
        ("a.txt", EntryKind::File, 5)
    );
    let entry = b.shares.stat("a", "s", "docs/a.txt").await.unwrap();
    assert_eq!(entry.size, 5);

    let log = events(&a).await;
    assert!(
        log.iter()
            .any(|(k, t)| k == "share_browse" && t.as_deref() == Some("Shared: docs")),
        "{log:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn writes_notify_the_owner_and_denials_are_logged() {
    let (mut a, b) = v2_pair().await;
    let (_dir, root) = share(&a, Rights::from([Right::List, Right::Upload])).await;

    b.shares.mkdir("a", "s", "docs/new").await.unwrap();
    assert!(root.join("docs/new").is_dir());
    let (peer, op, share, path) = a
        .wait_for(|e| match e {
            CoreEvent::ShareActivity {
                peer_id,
                op,
                share,
                path,
                ..
            } => Some((peer_id.clone(), *op, share.clone(), path.clone())),
            _ => None,
        })
        .await;
    assert_eq!(
        (peer.as_str(), op, share.as_str(), path.as_str()),
        ("b", ShareOp::Mkdir, "Shared", "docs/new")
    );

    let denied = b.shares.delete("a", "s", "docs/a.txt").await;
    assert!(matches!(
        denied,
        Err(ShareError::Remote(ShareErrorCode::Denied))
    ));
    assert!(root.join("docs/a.txt").exists());
    let log = events(&a).await;
    assert!(
        log.iter().any(|(k, _)| k == "share_mkdir") && log.iter().any(|(k, _)| k == "share_denied"),
        "{log:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn nothing_is_served_while_sharing_is_off_or_after_removal() {
    let (a, b) = v2_pair().await;
    let (_dir, _root) = share(&a, Rights::all()).await;
    assert!(b.shares.ls("a", "s", "", 0).await.is_ok());

    // Removed from the list: the share is gone at once (FR-SH9).
    a.store
        .call(|c| {
            let mut s = repo::shares::get(c, "s")?.unwrap();
            s.peers.clear();
            repo::shares::save(c, &s)
        })
        .await
        .unwrap();
    assert!(matches!(
        b.shares.ls("a", "s", "", 0).await,
        Err(ShareError::Remote(ShareErrorCode::NotFound))
    ));

    let (_dir2, _root2) = share(&a, Rights::all()).await;
    a.store
        .call(|c| settings::set(c, &settings::SHARING_ENABLED, &false))
        .await
        .unwrap();
    assert!(b.shares.list("a").await.unwrap().is_empty());
    assert!(matches!(
        b.shares.ls("a", "s", "", 0).await,
        Err(ShareError::Remote(ShareErrorCode::NotFound))
    ));
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn plain_v1_sessions_cannot_use_shares() {
    let (a, b) = node::connected_pair().await;
    let (_dir, _root) = share(&a, Rights::all()).await;
    assert!(matches!(
        b.shares.list("a").await,
        Err(ShareError::Unsupported(_))
    ));
    a.shutdown().await;
    b.shutdown().await;
}
