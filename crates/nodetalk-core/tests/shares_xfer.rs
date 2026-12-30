//! T-1503: downloads and uploads through shares on the file chunk loop
//! (PRD FR-SH5, FR-SH7, FR-SH9): no chat items, conflicts, folders.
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

async fn v2_pair() -> (TestNode, TestNode) {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    (a, b)
}

struct Shared {
    dir: support::TempDir,
    root: PathBuf,
}

/// `a` shares root/ (docs/a.txt, docs/sub/b.txt) with `b`.
async fn share(a: &TestNode, rights: Rights) -> Shared {
    let dir = support::TempDir::new("nt-share-xfer");
    let root = dir.path().join("shared");
    std::fs::create_dir_all(root.join("docs/sub")).unwrap();
    std::fs::write(root.join("docs/a.txt"), "alpha").unwrap();
    std::fs::write(root.join("docs/sub/b.txt"), "beta").unwrap();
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
    Shared { dir, root }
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

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[tokio::test]
async fn a_file_is_downloaded_without_a_chat_item() {
    let (a, mut b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List, Right::Download])).await;
    let dest = s.dir.path().join("got/a.txt");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();

    let t = b
        .shares
        .download("a", "s", "docs/a.txt", &dest, Conflict::Fail)
        .await
        .unwrap();
    assert_eq!(t.direction, Direction::Incoming);
    assert_eq!(
        (t.share_id.as_deref(), t.share_path.as_deref(), t.share_mine),
        (Some("s"), Some("docs/a.txt"), false)
    );
    let done = finished(&mut b, &t.id).await;
    assert_eq!(done.state, TransferState::Done);
    assert_eq!(read(&dest), "alpha");
    assert_eq!(done.file_size, 5);
    assert!(b.chat_page("a").await.is_empty(), "no chat item");
    assert!(a.chat_page("b").await.is_empty(), "no chat item");

    // The owner's side is a transfer of its share.
    let mine = a.transfers.get(&t.id).await.unwrap().unwrap();
    assert_eq!(
        (mine.direction, mine.share_id.as_deref(), mine.share_mine),
        (Direction::Outgoing, Some("s"), true)
    );
    let log: Vec<_> = a
        .store
        .call(|c| repo::events::recent(c, &Default::default(), 50))
        .await
        .unwrap();
    assert!(log.iter().any(|e| e.kind == "share_download"), "{log:?}");

    // An existing local file is not overwritten unless asked.
    assert!(matches!(
        b.shares
            .download("a", "s", "docs/a.txt", &dest, Conflict::Fail)
            .await,
        Err(ShareError::Exists(_))
    ));
    let both = b
        .shares
        .download("a", "s", "docs/a.txt", &dest, Conflict::KeepBoth)
        .await
        .unwrap();
    assert!(
        both.local_path.ends_with("a (1).txt"),
        "{}",
        both.local_path
    );
    finished(&mut b, &both.id).await;
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn downloads_need_the_right_and_leave_nothing_behind() {
    let (a, b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List])).await;
    let dest = s.dir.path().join("a.txt");
    assert!(matches!(
        b.shares
            .download("a", "s", "docs/a.txt", &dest, Conflict::Fail)
            .await,
        Err(ShareError::Remote(ShareErrorCode::Denied))
    ));
    assert!(matches!(
        b.shares
            .download("a", "s", "docs", &dest, Conflict::Fail)
            .await,
        Err(ShareError::Remote(_))
    ));
    assert!(!dest.exists());
    assert!(
        b.transfers
            .active()
            .await
            .unwrap()
            .iter()
            .all(|t| t.state != TransferState::Pending),
        "the expected download was dropped"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn uploads_follow_the_conflict_policy_and_rights() {
    let (mut a, mut b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List, Right::Upload])).await;
    let src = s.dir.path().join("local.txt");
    std::fs::write(&src, "fresh").unwrap();

    let t = b
        .shares
        .upload("a", "s", "docs/new.txt", &src, Conflict::Fail)
        .await
        .unwrap();
    assert_eq!(t.direction, Direction::Outgoing);
    assert_eq!(t.share_path.as_deref(), Some("docs/new.txt"));
    assert_eq!(finished(&mut b, &t.id).await.state, TransferState::Done);
    finished(&mut a, &t.id).await;
    assert_eq!(read(&s.root.join("docs/new.txt")), "fresh");
    assert!(a.chat_page("b").await.is_empty());

    // Name taken: fail, keep both, or replace (needs the right).
    assert!(matches!(
        b.shares
            .upload("a", "s", "docs/a.txt", &src, Conflict::Fail)
            .await,
        Err(ShareError::Remote(ShareErrorCode::Exists))
    ));
    let both = b
        .shares
        .upload("a", "s", "docs/a.txt", &src, Conflict::KeepBoth)
        .await
        .unwrap();
    assert_eq!(both.share_path.as_deref(), Some("docs/a (1).txt"));
    finished(&mut a, &both.id).await;
    assert_eq!(read(&s.root.join("docs/a (1).txt")), "fresh");
    assert!(matches!(
        b.shares
            .upload("a", "s", "docs/a.txt", &src, Conflict::Replace)
            .await,
        Err(ShareError::Remote(ShareErrorCode::Denied))
    ));
    assert_eq!(read(&s.root.join("docs/a.txt")), "alpha");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn replace_overwrites_with_the_overwrite_right() {
    let (mut a, b) = v2_pair().await;
    let s = share(
        &a,
        Rights::from([Right::List, Right::Upload, Right::Overwrite]),
    )
    .await;
    let src = s.dir.path().join("local.txt");
    std::fs::write(&src, "replaced").unwrap();
    let t = b
        .shares
        .upload("a", "s", "docs/a.txt", &src, Conflict::Replace)
        .await
        .unwrap();
    assert_eq!(finished(&mut a, &t.id).await.state, TransferState::Done);
    assert_eq!(read(&s.root.join("docs/a.txt")), "replaced");
    assert!(!s.root.join("docs/a (1).txt").exists());
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn folders_are_copied_both_ways_recursively() {
    let (a, b) = v2_pair().await;
    let s = share(
        &a,
        Rights::from([Right::List, Right::Download, Right::Upload]),
    )
    .await;

    let local = s.dir.path().join("mine");
    let ts = b
        .shares
        .download_dir("a", "s", "docs", &local, Conflict::Fail)
        .await
        .unwrap();
    assert_eq!(ts.len(), 2);
    for t in &ts {
        assert_eq!(settled(&b, &t.id).await.state, TransferState::Done);
    }
    assert_eq!(read(&local.join("docs/a.txt")), "alpha");
    assert_eq!(read(&local.join("docs/sub/b.txt")), "beta");

    let up = s.dir.path().join("up");
    std::fs::create_dir_all(up.join("deep")).unwrap();
    std::fs::write(up.join("one.txt"), "1").unwrap();
    std::fs::write(up.join("deep/two.txt"), "2").unwrap();
    let ts = b
        .shares
        .upload_dir("a", "s", "docs", &up, Conflict::Fail)
        .await
        .unwrap();
    assert_eq!(ts.len(), 2);
    for t in &ts {
        assert_eq!(settled(&a, &t.id).await.state, TransferState::Done);
    }
    assert_eq!(read(&s.root.join("docs/up/one.txt")), "1");
    assert_eq!(read(&s.root.join("docs/up/deep/two.txt")), "2");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn taking_access_away_stops_running_share_transfers() {
    let (a, mut b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List, Right::Download])).await;
    let dest = s.dir.path().join("a.txt");
    let t = b
        .shares
        .download("a", "s", "docs/a.txt", &dest, Conflict::Fail)
        .await
        .unwrap();
    // Held before it finishes, then access is gone (FR-SH9).
    b.transfers.pause(&t.id).await.ok();
    a.transfers.cancel_shares(Vec::new()).await.unwrap();
    let end = finished(&mut b, &t.id).await;
    assert!(
        matches!(end.state, TransferState::Cancelled | TransferState::Done),
        "{end:?}"
    );
    let owner = a.transfers.get(&t.id).await.unwrap().unwrap();
    assert!(
        matches!(owner.state, TransferState::Cancelled | TransferState::Done),
        "{owner:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn an_upload_cannot_be_accepted_elsewhere_by_hand() {
    // An auto-accepting owner (the CLI's --accept-files) saw the expected
    // upload as a pending offer and sent it to Downloads (T-1507 check).
    let (mut a, b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List, Right::Upload])).await;
    let src = s.dir.path().join("local.txt");
    std::fs::write(&src, "fresh").unwrap();

    let t = b
        .shares
        .upload("a", "s", "docs/new.txt", &src, Conflict::Fail)
        .await
        .unwrap();
    let pending = a
        .wait_for(|e| match e {
            CoreEvent::TransferUpdated { transfer }
                if transfer.id == t.id && transfer.state == TransferState::Pending =>
            {
                Some(transfer.clone())
            }
            _ => None,
        })
        .await;
    assert!(a.transfers.accept(&pending.id, None).await.is_err());
    assert_eq!(settled(&a, &t.id).await.state, TransferState::Done);
    assert_eq!(read(&s.root.join("docs/new.txt")), "fresh");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn keep_both_uploads_never_share_a_name() {
    // T-1603: `a.txt` (taken) and `a (1).txt` with "keep both" were both
    // sent to `a (1).txt`, wrote at once and failed their checksums.
    let (a, b) = v2_pair().await;
    let s = share(&a, Rights::from([Right::List, Right::Upload])).await;
    let up = s.dir.path().join("up");
    std::fs::create_dir_all(&up).unwrap();
    std::fs::write(up.join("a.txt"), "first").unwrap();
    std::fs::write(up.join("a (1).txt"), "second").unwrap();
    let one = b
        .shares
        .upload(
            "a",
            "s",
            "docs/a.txt",
            &up.join("a.txt"),
            Conflict::KeepBoth,
        )
        .await
        .unwrap();
    let two = b
        .shares
        .upload(
            "a",
            "s",
            "docs/a (1).txt",
            &up.join("a (1).txt"),
            Conflict::KeepBoth,
        )
        .await
        .unwrap();
    assert_ne!(one.share_path, two.share_path);
    for t in [&one, &two] {
        assert_eq!(settled(&a, &t.id).await.state, TransferState::Done);
    }
    let docs = s.root.join("docs");
    assert_eq!(read(&docs.join("a.txt")), "alpha");
    assert_eq!(read(&docs.join("a (1).txt")), "first");
    assert_eq!(read(&docs.join("a (1) (1).txt")), "second");
    assert!(
        std::fs::read_dir(&docs).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part")),
        "no reservation is left behind"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn keep_both_for_a_folder_makes_a_numbered_folder() {
    // T-1604: a second copy of a folder with "keep both" merged into the
    // first and renamed every file in it.
    let (a, b) = v2_pair().await;
    let s = share(
        &a,
        Rights::from([Right::List, Right::Download, Right::Upload]),
    )
    .await;
    let local = s.dir.path().join("mine");
    for _ in 0..2 {
        let ts = b
            .shares
            .download_dir("a", "s", "docs", &local, Conflict::KeepBoth)
            .await
            .unwrap();
        for t in &ts {
            assert_eq!(settled(&b, &t.id).await.state, TransferState::Done);
        }
    }
    assert_eq!(read(&local.join("docs/a.txt")), "alpha");
    assert_eq!(read(&local.join("docs (1)/a.txt")), "alpha");
    assert_eq!(read(&local.join("docs (1)/sub/b.txt")), "beta");
    assert!(!local.join("docs/a (1).txt").exists());

    let up = s.dir.path().join("up");
    std::fs::create_dir_all(&up).unwrap();
    std::fs::write(up.join("one.txt"), "1").unwrap();
    for _ in 0..2 {
        let ts = b
            .shares
            .upload_dir("a", "s", "docs", &up, Conflict::KeepBoth)
            .await
            .unwrap();
        for t in &ts {
            assert_eq!(settled(&a, &t.id).await.state, TransferState::Done);
        }
    }
    assert_eq!(read(&s.root.join("docs/up/one.txt")), "1");
    assert_eq!(read(&s.root.join("docs/up (1)/one.txt")), "1");
    assert!(!s.root.join("docs/up/one (1).txt").exists());
    a.shutdown().await;
    b.shutdown().await;
}
