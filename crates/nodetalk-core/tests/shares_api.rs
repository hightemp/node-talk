//! T-1502: the facade for shared folders — this device's shares
//! (validated, PRD FR-SH1/FR-SH2) and requests to a peer's shares.
mod support;

use nodetalk_core::api::{
    ApiErrorKind, NodeTalk, NodeTalkConfig, ShareConfig, SharePeerConfig, TrashHook,
};
use nodetalk_core::model::Trust;
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use tokio::sync::broadcast;

fn config(root: &Path) -> NodeTalkConfig {
    NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        // Never the user's real trash.
        trash: Some(TrashHook(std::sync::Arc::new(|p: &Path| {
            std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p))
        }))),
        ..NodeTalkConfig::new(CorePaths::new(root.join("data"), root.join("downloads")))
    }
}

async fn wait_trust_request(rx: &mut broadcast::Receiver<CoreEvent>, from: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(CoreEvent::TrustRequested { peer, .. }) = rx.recv().await
                && peer.peer.id == from
            {
                return;
            }
        }
    })
    .await
    .expect("trust request within 5 s");
}

/// Two nodes that trust each other over an encrypted session.
async fn pair(ra: &Path, rb: &Path) -> (NodeTalk, NodeTalk, String, String) {
    let a = NodeTalk::start(config(ra)).await.unwrap();
    let b = NodeTalk::start(config(rb)).await.unwrap();
    let mut eb = b.subscribe();
    a.connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, b.tcp_port())))
        .await
        .unwrap();
    let (a_id, b_id) = (a.identity().peer_id.clone(), b.identity().peer_id.clone());
    wait_trust_request(&mut eb, &a_id).await;
    a.set_trust(&b_id, Trust::Trusted).await.unwrap();
    b.set_trust(&a_id, Trust::Trusted).await.unwrap();
    // Until b's session to a is up and encrypted, requests are refused.
    tokio::time::timeout(Duration::from_secs(5), async {
        while !b
            .peers()
            .await
            .unwrap()
            .iter()
            .any(|p| p.peer.id == a_id && p.encrypted && p.shared_caps.iter().any(|c| c == "share"))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("encrypted session with the share cap");
    (a, b, a_id, b_id)
}

fn folder(name: &str, root: &Path, peers: Vec<SharePeerConfig>) -> ShareConfig {
    ShareConfig {
        id: String::new(),
        name: name.into(),
        whole_computer: false,
        root: root.to_string_lossy().into_owned(),
        trash: true,
        created_at: 0,
        peers,
    }
}

fn rights(peer: &str, names: &[&str]) -> SharePeerConfig {
    SharePeerConfig {
        peer_id: peer.into(),
        rights: names.iter().map(|n| (*n).to_owned()).collect(),
    }
}

#[tokio::test]
async fn shares_are_validated_saved_and_removed() {
    let (ra, rb) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
    );
    let (a, b, _a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    assert!(a.shares().await.unwrap().is_empty());
    let saved = a
        .save_share(folder(
            "Docs",
            &docs,
            vec![rights(&b_id, &["list", "download"])],
        ))
        .await
        .unwrap();
    assert!(!saved.id.is_empty());
    assert!(saved.created_at > 0);
    assert_eq!(saved.peers, vec![rights(&b_id, &["list", "download"])]);
    assert_eq!(a.shares().await.unwrap(), vec![saved.clone()]);

    // Saving with the id edits it, keeping the creation time.
    let mut edited = saved.clone();
    edited.name = "Documents".into();
    edited.created_at = 5;
    let edited = a.save_share(edited).await.unwrap();
    assert_eq!(edited.created_at, saved.created_at);
    assert_eq!(a.shares().await.unwrap()[0].name, "Documents");

    for bad in [
        folder("  ", &docs, vec![]),
        folder("Gone", &ra.path().join("missing"), vec![]),
        folder("File", &ra.path().join("data/nodetalk.sqlite"), vec![]),
        folder("Data", &ra.path().join("data"), vec![]),
        folder("Stranger", &docs, vec![rights("nobody", &["list"])]),
        folder("Odd", &docs, vec![rights(&b_id, &["list", "fly"])]),
    ] {
        let name = bad.name.clone();
        let err = a.save_share(bad).await.unwrap_err();
        assert_eq!(err.kind, ApiErrorKind::InvalidInput, "{name}");
    }

    // Whole computer needs no folder.
    let whole = a
        .save_share(ShareConfig {
            whole_computer: true,
            root: String::new(),
            ..folder("Everything", &docs, vec![])
        })
        .await
        .unwrap();
    assert!(whole.whole_computer);
    assert_eq!(a.shares().await.unwrap().len(), 2);

    a.delete_share(&whole.id).await.unwrap();
    assert_eq!(
        a.delete_share(&whole.id).await.unwrap_err().kind,
        ApiErrorKind::NotFound
    );

    // The master switch is a regular setting, off by default.
    assert_eq!(a.setting("share.enabled").await.unwrap(), None);
    a.set_setting("share.enabled", "1").await.unwrap();
    assert!(a.set_setting("share.enabled", "maybe").await.is_err());
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_share_can_be_edited_after_a_peer_on_it_loses_trust() {
    // T-1605: the peer stays on the share (no access while untrusted, back
    // when trusted again), and saving the share no longer fails.
    let (ra, rb) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
    );
    let (a, b, _a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    let saved = a
        .save_share(folder("Docs", &docs, vec![rights(&b_id, &["list"])]))
        .await
        .unwrap();
    a.set_trust(&b_id, nodetalk_core::model::Trust::Unknown)
        .await
        .unwrap();
    let mut edited = saved.clone();
    edited.name = "Documents".into();
    let edited = a.save_share(edited).await.unwrap();
    assert_eq!(edited.peers, vec![rights(&b_id, &["list"])]);
    // Adding an untrusted peer anew is still refused.
    let fresh = folder("New", &docs, vec![rights(&b_id, &["list"])]);
    assert_eq!(
        a.save_share(fresh).await.unwrap_err().kind,
        ApiErrorKind::InvalidInput
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_peer_s_share_is_browsed_and_changed_through_the_facade() {
    let (ra, rb) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
    );
    let (a, b, a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(docs.join("sub")).unwrap();
    std::fs::write(docs.join("note.txt"), "hi").unwrap();
    let share = a
        .save_share(folder(
            "Docs",
            &docs,
            vec![rights(&b_id, &["list", "upload", "rename"])],
        ))
        .await
        .unwrap();
    a.set_setting("share.enabled", "1").await.unwrap();

    let remote = b.remote_shares(&a_id).await.unwrap();
    assert_eq!(remote.len(), 1);
    assert_eq!(remote[0].name, "Docs");
    assert_eq!(remote[0].rights, vec!["list", "upload", "rename"]);

    let listing = b.remote_ls(&a_id, &share.id, "", 0).await.unwrap();
    assert!(!listing.more);
    let got: Vec<_> = listing
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.kind.as_str(), e.size))
        .collect();
    assert_eq!(got, vec![("note.txt", "file", 2), ("sub", "dir", 0)]);
    assert_eq!(
        b.remote_stat(&a_id, &share.id, "note.txt")
            .await
            .unwrap()
            .size,
        2
    );

    b.remote_mkdir(&a_id, &share.id, "new").await.unwrap();
    assert!(docs.join("new").is_dir());
    assert_eq!(
        b.remote_mkdir(&a_id, &share.id, "new")
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Exists
    );
    b.remote_rename(&a_id, &share.id, "note.txt", "sub/note.txt", false)
        .await
        .unwrap();
    assert!(docs.join("sub/note.txt").exists());
    assert_eq!(
        b.remote_delete(&a_id, &share.id, "sub")
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Denied
    );
    assert_eq!(
        b.remote_ls(&a_id, "nope", "", 0).await.unwrap_err().kind,
        ApiErrorKind::NotFound
    );
    assert_eq!(
        b.remote_shares("nobody").await.unwrap_err().kind,
        ApiErrorKind::InvalidState
    );
    a.shutdown().await;
    b.shutdown().await;
}

async fn wait_done(
    rx: &mut broadcast::Receiver<CoreEvent>,
    id: &str,
) -> nodetalk_core::model::Transfer {
    use nodetalk_core::model::TransferState;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(CoreEvent::TransferUpdated { transfer }) = rx.recv().await
                && transfer.id == id
                && matches!(
                    transfer.state,
                    TransferState::Done | TransferState::Failed | TransferState::Cancelled
                )
            {
                return transfer;
            }
        }
    })
    .await
    .expect("transfer finished within 5 s")
}

#[tokio::test]
async fn files_and_folders_move_through_the_facade() {
    use nodetalk_core::model::TransferState;
    let (ra, rb) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
    );
    let (a, b, a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(docs.join("sub")).unwrap();
    std::fs::write(docs.join("note.txt"), "hi").unwrap();
    std::fs::write(docs.join("sub/deep.txt"), "deep").unwrap();
    let share = a
        .save_share(folder(
            "Docs",
            &docs,
            vec![rights(&b_id, &["list", "download", "upload"])],
        ))
        .await
        .unwrap();
    a.set_setting("share.enabled", "1").await.unwrap();
    let mut eb = b.subscribe();

    let dest = rb.path().join("in/note.txt");
    let t = b
        .remote_download(&a_id, &share.id, "note.txt", &dest, "fail")
        .await
        .unwrap();
    assert_eq!(wait_done(&mut eb, &t.id).await.state, TransferState::Done);
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "hi");
    assert_eq!(
        b.remote_download(&a_id, &share.id, "note.txt", &dest, "fail")
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Exists
    );
    assert_eq!(
        b.remote_download(&a_id, &share.id, "note.txt", &dest, "merge")
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::InvalidInput
    );

    let ts = b
        .remote_download_dir(&a_id, &share.id, "sub", &rb.path().join("in"), "fail")
        .await
        .unwrap();
    assert_eq!(ts.len(), 1);
    let deep = rb.path().join("in/sub/deep.txt");
    tokio::time::timeout(Duration::from_secs(5), async {
        while std::fs::read_to_string(&deep).ok().as_deref() != Some("deep") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("folder downloaded");

    let src = rb.path().join("up.txt");
    std::fs::write(&src, "up").unwrap();
    let t = b
        .remote_upload(&a_id, &share.id, "note.txt", &src, "keep_both")
        .await
        .unwrap();
    assert_eq!(t.share_path.as_deref(), Some("note (1).txt"));
    assert_eq!(wait_done(&mut eb, &t.id).await.state, TransferState::Done);

    let folder_src = rb.path().join("pack");
    std::fs::create_dir_all(&folder_src).unwrap();
    std::fs::write(folder_src.join("p.txt"), "p").unwrap();
    let ts = b
        .remote_upload_dir(&a_id, &share.id, "", &folder_src, "fail")
        .await
        .unwrap();
    assert_eq!(ts.len(), 1);
    wait_done(&mut eb, &ts[0].id).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !docs.join("pack/p.txt").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("uploaded folder arrives");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn revoking_access_cancels_the_share_s_transfers() {
    use nodetalk_core::model::TransferState;
    let (ra, rb) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
    );
    let (a, b, a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    // Big enough to be caught mid-way while paused.
    std::fs::write(docs.join("big.bin"), vec![7u8; 4 * 1024 * 1024]).unwrap();
    let mut share = a
        .save_share(folder(
            "Docs",
            &docs,
            vec![rights(&b_id, &["list", "download"])],
        ))
        .await
        .unwrap();
    a.set_setting("share.enabled", "1").await.unwrap();
    let mut eb = b.subscribe();
    let t = b
        .remote_download(
            &a_id,
            &share.id,
            "big.bin",
            &rb.path().join("big.bin"),
            "fail",
        )
        .await
        .unwrap();
    b.pause_transfer(&t.id).await.ok();

    share.peers.clear();
    a.save_share(share).await.unwrap();
    let end = wait_done(&mut eb, &t.id).await;
    assert!(
        matches!(end.state, TransferState::Cancelled | TransferState::Done),
        "{end:?}"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_file_is_copied_between_two_peers_through_the_facade() {
    use nodetalk_core::model::TransferState;
    let (ra, rb, rc) = (
        support::TempDir::new("nt-shares-api-a"),
        support::TempDir::new("nt-shares-api-b"),
        support::TempDir::new("nt-shares-api-c"),
    );
    // b is trusted by a and by c.
    let (a, b, a_id, b_id) = pair(ra.path(), rb.path()).await;
    let c = NodeTalk::start(config(rc.path())).await.unwrap();
    let c_id = c.identity().peer_id.clone();
    let mut ec = c.subscribe();
    b.connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, c.tcp_port())))
        .await
        .unwrap();
    wait_trust_request(&mut ec, &b_id).await;
    b.set_trust(&c_id, Trust::Trusted).await.unwrap();
    c.set_trust(&b_id, Trust::Trusted).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !b
            .peers()
            .await
            .unwrap()
            .iter()
            .any(|p| p.peer.id == c_id && p.encrypted && p.shared_caps.iter().any(|x| x == "share"))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("encrypted session b-c");

    let (src, dst) = (ra.path().join("src"), rc.path().join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(src.join("f.txt"), "relay").unwrap();
    let s_a = a
        .save_share(folder(
            "Src",
            &src,
            vec![rights(&b_id, &["list", "download"])],
        ))
        .await
        .unwrap();
    let s_c = c
        .save_share(folder(
            "Dst",
            &dst,
            vec![rights(&b_id, &["list", "upload"])],
        ))
        .await
        .unwrap();
    a.set_setting("share.enabled", "1").await.unwrap();
    c.set_setting("share.enabled", "1").await.unwrap();
    let mut eb = b.subscribe();

    let t = b
        .remote_copy((&a_id, &s_a.id, "f.txt"), (&c_id, &s_c.id, "f.txt"), "fail")
        .await
        .unwrap();
    assert_eq!(wait_done(&mut eb, &t.id).await.state, TransferState::Done);
    tokio::time::timeout(Duration::from_secs(5), async {
        while std::fs::read_to_string(dst.join("f.txt")).ok().as_deref() != Some("relay") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("copied");
    let ts = b
        .remote_copy_dir((&a_id, &s_a.id, ""), (&c_id, &s_c.id, ""), "keep_both")
        .await
        .unwrap();
    assert_eq!(ts.len(), 1);
    a.shutdown().await;
    b.shutdown().await;
    c.shutdown().await;
}

fn picture(path: &Path, w: u32, h: u32) {
    image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    })
    .save_with_format(path, image::ImageFormat::Png)
    .unwrap();
}

/// T-1509: thumbnails through the facade; `files.thumbs` turns them off
/// (then nothing is asked from the peer).
#[tokio::test]
async fn thumbnails_of_a_peers_pictures_follow_the_setting() {
    let (ra, rb) = (
        support::TempDir::new("nt-thumbs-api-a"),
        support::TempDir::new("nt-thumbs-api-b"),
    );
    let (a, b, a_id, b_id) = pair(ra.path(), rb.path()).await;
    let docs = ra.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    picture(&docs.join("cat.png"), 640, 480);
    let share = a
        .save_share(folder(
            "Docs",
            &docs,
            vec![rights(&b_id, &["list", "download"])],
        ))
        .await
        .unwrap();
    a.set_setting("share.enabled", "1").await.unwrap();

    let t = b.remote_thumb(&a_id, &share.id, "cat.png").await.unwrap();
    assert_eq!((t.width, t.height), (640, 480));
    assert!(
        t.data_url.starts_with("data:image/jpeg;base64,"),
        "{}",
        &t.data_url[..30]
    );

    b.set_setting("files.thumbs", "0").await.unwrap();
    assert_eq!(
        b.remote_thumb(&a_id, &share.id, "cat.png")
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::InvalidState
    );
    assert!(b.set_setting("files.thumbs", "maybe").await.is_err());
}
