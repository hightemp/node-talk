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

fn picture(path: &std::path::Path, w: u32, h: u32) {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    img.save_with_format(path, image::ImageFormat::Png).unwrap();
}

/// T-1509: thumbnails of pictures in a share, made by the owner.
#[tokio::test]
async fn pictures_have_thumbnails_with_the_download_right() {
    let (a, b) = v2_pair().await;
    let (_dir, root) = share(&a, Rights::from([Right::List, Right::Download])).await;
    picture(&root.join("docs/cat.png"), 800, 600);

    let t = b.shares.thumb("a", "s", "docs/cat.png").await.unwrap();
    assert_eq!((t.width, t.height), (800, 600));
    assert!(t.jpeg.len() <= nodetalk_core::thumbs::MAX_BYTES);
    let small = image::load_from_memory_with_format(&t.jpeg, image::ImageFormat::Jpeg).unwrap();
    assert!(small.width().max(small.height()) <= nodetalk_core::thumbs::MAX_SIDE);

    // A changed picture is made again (the cache keys on mtime and size).
    std::thread::sleep(std::time::Duration::from_millis(20));
    picture(&root.join("docs/cat.png"), 400, 300);
    let t = b.shares.thumb("a", "s", "docs/cat.png").await.unwrap();
    assert_eq!((t.width, t.height), (400, 300));

    assert!(matches!(
        b.shares.thumb("a", "s", "docs/a.txt").await,
        Err(ShareError::Remote(ShareErrorCode::Invalid))
    ));
    // A file named like a picture that is none.
    std::fs::write(root.join("docs/fake.jpg"), "text").unwrap();
    assert!(matches!(
        b.shares.thumb("a", "s", "docs/fake.jpg").await,
        Err(ShareError::Remote(ShareErrorCode::Invalid))
    ));
    let log = events(&a).await;
    assert!(
        !log.iter()
            .any(|(_, t)| t.as_deref().is_some_and(|t| t.contains("cat.png"))),
        "thumbnails are not logged: {log:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn thumbnails_need_the_right_and_the_cap() {
    let (a, b) = v2_pair().await;
    let (_dir, root) = share(&a, Rights::from([Right::List])).await;
    picture(&root.join("docs/cat.png"), 64, 64);
    assert!(matches!(
        b.shares.thumb("a", "s", "docs/cat.png").await,
        Err(ShareError::Remote(ShareErrorCode::Denied))
    ));

    // A 1.2 peer without `share_thumb`: nothing is sent.
    b.store
        .call(|c| {
            let mut p = repo::peers::get(c, "a")?.unwrap();
            p.caps.retain(|c| c != "share_thumb");
            repo::peers::upsert(c, &p)
        })
        .await
        .unwrap();
    assert!(matches!(
        b.shares.thumb("a", "s", "docs/cat.png").await,
        Err(ShareError::Unsupported(_))
    ));
    a.shutdown().await;
    b.shutdown().await;
}

/// T-1511: `a` shares with `b` but has not trusted it yet. `b` gets an
/// answer at once that reveals nothing, instead of waiting for the
/// request timeout.
#[tokio::test]
async fn an_untrusted_asker_is_answered_at_once_with_nothing() {
    let mut a = node::start_v2("a", &[], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    let (_dir, _root) = share(&a, Rights::all()).await;

    let started = std::time::Instant::now();
    assert!(b.shares.list("a").await.unwrap().is_empty());
    for result in [
        b.shares.ls("a", "s", "docs", 0).await.map(|_| ()),
        b.shares.stat("a", "s", "docs/a.txt").await.map(|_| ()),
        b.shares.mkdir("a", "s", "docs/new").await,
    ] {
        assert!(
            matches!(result, Err(ShareError::Remote(ShareErrorCode::NotFound))),
            "{result:?}"
        );
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert!(!_root.join("docs/new").exists());
    // Nothing reached the share service: no log rows for b.
    assert!(
        !events(&a)
            .await
            .iter()
            .any(|(k, _)| k.starts_with("share_")),
        "{:?}",
        events(&a).await
    );

    // Once a trusts b, the share is there.
    a.peers
        .set_trust("b", nodetalk_core::model::Trust::Trusted)
        .await
        .unwrap();
    let from = b
        .wait_for(|e| match e {
            CoreEvent::RemoteSharesChanged { peer_id } => Some(peer_id.clone()),
            _ => None,
        })
        .await;
    assert_eq!(from, "a");
    assert_eq!(b.shares.list("a").await.unwrap().len(), 1);
    a.shutdown().await;
    b.shutdown().await;
}

/// T-1511: edits to our shares reach the peers' open views.
#[tokio::test]
async fn peers_hear_that_our_shares_changed() {
    let (a, mut b) = v2_pair().await;
    let changed = |e: &CoreEvent| match e {
        CoreEvent::RemoteSharesChanged { peer_id } => Some(peer_id.clone()),
        _ => None,
    };
    // Said once when the session comes up …
    assert_eq!(b.wait_for(changed).await, "a");
    // … and after each edit.
    a.shares.changed().await;
    let from = b
        .wait_for(|e| match e {
            CoreEvent::RemoteSharesChanged { peer_id } => Some(peer_id.clone()),
            _ => None,
        })
        .await;
    assert_eq!(from, "a");
    a.shutdown().await;
    b.shutdown().await;
}
