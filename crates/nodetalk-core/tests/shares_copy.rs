//! T-1504: copying from one peer's share to another's streams through
//! this device (PRD FR-SH6): chunk by chunk, nothing kept here, one
//! transfer shown, the two owners never talk to each other.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, Transfer, TransferState};
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::proto::v2::share::{Conflict, Right, Rights, ShareErrorCode};
use nodetalk_core::shares::service::ShareError;
use nodetalk_core::shares::{Share, ShareKind, SharePeer};
use nodetalk_core::store::{repo, settings};
use std::path::{Path, PathBuf};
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

/// `b` in the middle: trusted by `a` (source) and `c` (target), which do
/// not know each other.
async fn trio() -> (TestNode, TestNode, TestNode) {
    let a = node::start_v2("a", &["b"], keys(1)).await;
    let b = node::start_v2("b", &["a", "c"], keys(2)).await;
    let c = node::start_v2("c", &["b"], keys(3)).await;
    a.discovery.send(b.announce()).await.unwrap();
    b.discovery.send(c.announce()).await.unwrap();
    // Polled: waiting for one peer's event could drop the other's.
    for (n, peer) in [(&b, "a"), (&b, "c"), (&a, "b"), (&c, "b")] {
        encrypted(n, peer).await;
    }
    (a, b, c)
}

async fn encrypted(n: &TestNode, peer: &str) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !n.peers.get(peer).await.unwrap().is_some_and(|p| {
            p.connected && p.encrypted && p.shared_caps.iter().any(|c| c == "share")
        }) {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{} never had an encrypted session with {peer}", n.id));
}

async fn share(owner: &TestNode, root: &Path, rights: Rights) {
    let s = Share {
        id: format!("share-{}", owner.id),
        name: format!("Share of {}", owner.id),
        kind: ShareKind::Folder,
        root: root.to_string_lossy().into_owned(),
        trash: false,
        created_at: 1,
        peers: vec![SharePeer {
            peer_id: "b".into(),
            rights,
        }],
    };
    owner
        .store
        .call(move |c| {
            repo::shares::save(c, &s)?;
            settings::set(c, &settings::SHARING_ENABLED, &true)
        })
        .await
        .unwrap();
}

struct Setup {
    dir: support::TempDir,
    src: PathBuf,
    dst: PathBuf,
}

async fn setup(a: &TestNode, c: &TestNode, target: Rights) -> Setup {
    let dir = support::TempDir::new("nt-share-copy");
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    std::fs::create_dir_all(src.join("pics/sub")).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    // Many chunks, so the relay really streams.
    let big: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(src.join("pics/big.bin"), &big).unwrap();
    std::fs::write(src.join("pics/sub/s.txt"), "small").unwrap();
    share(a, &src, Rights::from([Right::List, Right::Download])).await;
    share(c, &dst, target).await;
    Setup { dir, src, dst }
}

/// Polls until the transfer is done, failed or cancelled (events of
/// several transfers may pass while waiting for one).
async fn settled(n: &TestNode, id: &str) -> Transfer {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Some(t) = n.transfers.get(id).await.unwrap()
                && matches!(
                    t.state,
                    TransferState::Done | TransferState::Failed | TransferState::Cancelled
                )
            {
                return t;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("transfer settled within 5 s")
}

async fn finished(n: &mut TestNode, id: &str) -> Transfer {
    n.wait_for(|e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.id == id
                && matches!(
                    transfer.state,
                    TransferState::Done | TransferState::Failed | TransferState::Cancelled
                ) =>
        {
            Some(transfer.clone())
        }
        _ => None,
    })
    .await
}

/// Small chunks on the source: the 700 kB file takes many round trips.
async fn small_chunks(n: &TestNode) {
    n.store
        .call(|c| settings::set(c, &settings::CHUNK_SIZE, &16_384u32))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_file_streams_from_one_share_to_another() {
    let (a, mut b, mut c) = trio().await;
    small_chunks(&a).await;
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;

    let t = b
        .shares
        .copy(
            ("a", "share-a", "pics/big.bin"),
            ("c", "share-c", "big.bin"),
            Conflict::Fail,
        )
        .await
        .unwrap();
    assert_eq!(
        (t.direction, t.peer_id.as_str(), t.share_path.as_deref()),
        (Direction::Outgoing, "c", Some("big.bin"))
    );
    assert_eq!(finished(&mut b, &t.id).await.state, TransferState::Done);
    finished(&mut c, &t.id).await;
    assert_eq!(
        std::fs::read(s.dst.join("big.bin")).unwrap(),
        std::fs::read(s.src.join("pics/big.bin")).unwrap()
    );

    // Nothing landed on the relay, and it shows one transfer.
    assert!(std::fs::read_dir(&b.downloads).map_or(true, |mut d| d.next().is_none()));
    let shown: Vec<_> = b
        .transfers
        .recent(50)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(shown, vec![t.id.clone()]);
    for n in [&a, &b, &c] {
        for peer in ["a", "b", "c"] {
            assert!(n.chat_page(peer).await.is_empty(), "no chat items");
        }
    }
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn the_target_s_conflict_policy_applies() {
    let (a, mut b, mut c) = trio().await;
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    std::fs::write(s.dst.join("s.txt"), "old").unwrap();

    assert!(matches!(
        b.shares
            .copy(
                ("a", "share-a", "pics/sub/s.txt"),
                ("c", "share-c", "s.txt"),
                Conflict::Fail,
            )
            .await,
        Err(ShareError::Remote(ShareErrorCode::Exists))
    ));
    let t = b
        .shares
        .copy(
            ("a", "share-a", "pics/sub/s.txt"),
            ("c", "share-c", "s.txt"),
            Conflict::KeepBoth,
        )
        .await
        .unwrap();
    assert_eq!(t.share_path.as_deref(), Some("s (1).txt"));
    assert_eq!(finished(&mut b, &t.id).await.state, TransferState::Done);
    finished(&mut c, &t.id).await;
    assert_eq!(
        std::fs::read_to_string(s.dst.join("s (1).txt")).unwrap(),
        "small"
    );
    assert_eq!(std::fs::read_to_string(s.dst.join("s.txt")).unwrap(), "old");
    drop(s.dir);
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn a_refused_source_leaves_nothing_waiting_on_the_target() {
    let (a, b, mut c) = trio().await;
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    assert!(matches!(
        b.shares
            .copy(
                ("a", "share-a", "pics/missing.bin"),
                ("c", "share-c", "x.bin"),
                Conflict::Fail,
            )
            .await,
        Err(ShareError::Remote(ShareErrorCode::NotFound))
    ));
    assert!(!s.dst.join("x.bin").exists());
    // Nothing is created on the target when the source does not exist.
    assert!(c.transfers.active().await.unwrap().is_empty());
    let _ = &mut c;
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn folders_are_copied_recursively() {
    let (a, b, c) = trio().await;
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    let ts = b
        .shares
        .copy_dir(
            ("a", "share-a", "pics"),
            ("c", "share-c", ""),
            Conflict::Fail,
        )
        .await
        .unwrap();
    assert_eq!(ts.len(), 2);
    for t in &ts {
        assert_eq!(settled(&b, &t.id).await.state, TransferState::Done);
        assert_eq!(settled(&c, &t.id).await.state, TransferState::Done);
    }
    assert_eq!(
        std::fs::read_to_string(s.dst.join("pics/sub/s.txt")).unwrap(),
        "small"
    );
    assert_eq!(
        std::fs::read(s.dst.join("pics/big.bin")).unwrap().len(),
        700_000
    );
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn keep_both_for_a_folder_makes_a_numbered_folder() {
    // T-1604, between two peers' shares.
    let (a, b, c) = trio().await;
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    for _ in 0..2 {
        let ts = b
            .shares
            .copy_dir(
                ("a", "share-a", "pics"),
                ("c", "share-c", ""),
                Conflict::KeepBoth,
            )
            .await
            .unwrap();
        for t in &ts {
            assert_eq!(settled(&c, &t.id).await.state, TransferState::Done);
        }
    }
    assert!(s.dst.join("pics/sub/s.txt").is_file());
    assert!(s.dst.join("pics (1)/sub/s.txt").is_file());
    assert!(!s.dst.join("pics/sub/s (1).txt").exists());
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn cancelling_the_copy_stops_both_sides() {
    let (a, mut b, mut c) = trio().await;
    small_chunks(&a).await;
    let _s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    let t = b
        .shares
        .copy(
            ("a", "share-a", "pics/big.bin"),
            ("c", "share-c", "big.bin"),
            Conflict::Fail,
        )
        .await
        .unwrap();
    b.transfers.cancel(&t.id).await.unwrap();
    let end = finished(&mut b, &t.id).await;
    assert_eq!(end.state, TransferState::Cancelled);
    let on_c = finished(&mut c, &t.id).await;
    assert!(
        matches!(on_c.state, TransferState::Cancelled | TransferState::Failed),
        "{on_c:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn a_copy_resumes_when_the_source_comes_back() {
    use nodetalk_core::model::Trust;
    let (a, mut b, c) = trio().await;
    a.store
        .call(|c| settings::set(c, &settings::CHUNK_SIZE, &1024u32))
        .await
        .unwrap();
    let s = setup(&a, &c, Rights::from([Right::List, Right::Upload])).await;
    let t = b
        .shares
        .copy(
            ("a", "share-a", "pics/big.bin"),
            ("c", "share-c", "big.bin"),
            Conflict::Fail,
        )
        .await
        .unwrap();
    b.wait_for(|e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.id == t.id && transfer.bytes_done > 0 =>
        {
            Some(())
        }
        _ => None,
    })
    .await;

    a.peers.set_trust("b", Trust::Blocked).await.unwrap(); // drops the session
    b.wait_for(|e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.id == t.id && transfer.state == TransferState::Paused =>
        {
            Some(())
        }
        _ => None,
    })
    .await;
    a.peers.set_trust("b", Trust::Trusted).await.unwrap();
    a.discovery.send(b.announce()).await.unwrap(); // a < b: a dials

    assert_eq!(settled(&b, &t.id).await.state, TransferState::Done);
    assert_eq!(settled(&c, &t.id).await.state, TransferState::Done);
    assert_eq!(
        std::fs::read(s.dst.join("big.bin")).unwrap(),
        std::fs::read(s.src.join("pics/big.bin")).unwrap()
    );
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}
