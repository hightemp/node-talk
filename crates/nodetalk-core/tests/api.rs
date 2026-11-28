//! T-512: the public facade wires every service from a data directory.
mod support;

use nodetalk_core::api::{ApiErrorKind, NodeTalk, NodeTalkConfig};
use nodetalk_core::model::{Direction, DiscoveryStatus, MessageStatus, TransferState, Trust};
use nodetalk_core::store::settings;
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use tokio::sync::broadcast;

fn config(root: &Path) -> NodeTalkConfig {
    NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(root.join("data"), root.join("downloads")))
    }
}

async fn wait<T>(
    rx: &mut broadcast::Receiver<CoreEvent>,
    mut f: impl FnMut(&CoreEvent) -> Option<T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match rx.recv().await {
                Ok(e) => {
                    if let Some(v) = f(&e) {
                        return v;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(e) => panic!("{e}"),
            }
        }
    })
    .await
    .expect("event within 5 s")
}

#[tokio::test]
async fn two_instances_trust_each_other_chat_and_share_a_file() {
    let (ra, rb) = (
        support::TempDir::new("nt-api-a"),
        support::TempDir::new("nt-api-b"),
    );
    let a = NodeTalk::start(config(ra.path())).await.unwrap();
    let b = NodeTalk::start(config(rb.path())).await.unwrap();
    let (mut ea, mut eb) = (a.subscribe(), b.subscribe());

    let view = a
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, b.tcp_port())))
        .await
        .unwrap();
    let b_id = b.identity().peer_id.clone();
    let a_id = a.identity().peer_id.clone();
    assert_eq!(view.peer.id, b_id);
    wait(&mut eb, |e| {
        matches!(e, CoreEvent::TrustRequested { peer, .. } if peer.peer.id == a_id).then_some(())
    })
    .await;
    a.set_trust(&b_id, Trust::Trusted).await.unwrap();
    b.set_trust(&a_id, Trust::Trusted).await.unwrap();
    // Both speak v2 (T-902): a sees exactly the code b shows as its own.
    assert_eq!(
        a.peer_safety_code(&b_id).await.unwrap(),
        Some(b.identity().safety_code.clone())
    );
    assert!(a.peer_safety_code("nobody").await.is_err());

    let sent = a.send_text(&b_id, "hello via the facade").await.unwrap();
    wait(&mut ea, |e| match e {
        CoreEvent::MessageUpserted { message }
            if message.id == sent.id && message.status == MessageStatus::Delivered =>
        {
            Some(())
        }
        _ => None,
    })
    .await;
    let page = b.messages(&a_id, None, 10).await.unwrap();
    assert_eq!(
        page.last().map(|m| (m.direction, m.body.as_str())),
        Some((Direction::Incoming, "hello via the facade"))
    );
    assert_eq!(b.search(None, "facade", 10).await.unwrap().len(), 1);

    let src = ra.path().join("note.txt");
    std::fs::write(&src, b"file body").unwrap();
    a.send_file(&b_id, &src).await.unwrap();
    let offer = wait(&mut eb, |e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.state == TransferState::Pending
                && transfer.direction == Direction::Incoming =>
        {
            Some(transfer.clone())
        }
        _ => None,
    })
    .await;
    b.accept_file(&offer.id, None).await.unwrap();
    let done = wait(&mut eb, |e| match e {
        CoreEvent::TransferUpdated { transfer }
            if transfer.id == offer.id && transfer.state == TransferState::Done =>
        {
            Some(transfer.clone())
        }
        _ => None,
    })
    .await;
    assert!(
        done.local_path
            .starts_with(rb.path().join("downloads").to_str().unwrap())
    );
    assert_eq!(std::fs::read(&done.local_path).unwrap(), b"file body");
    // T-909: a text file has no thumbnail and is not opened as a picture.
    assert_eq!(b.transfer_thumb(&offer.id).await.unwrap(), None);
    assert_eq!(
        b.image_file(&offer.id).await.unwrap_err().kind,
        ApiErrorKind::InvalidInput
    );
    assert!(!b.events(10).await.unwrap().is_empty());

    // T-805: finished transfers stay listable per peer and can be saved as.
    let listed = b.peer_transfers(&a_id).await.unwrap();
    assert_eq!(
        listed.iter().map(|t| (&t.id, t.state)).collect::<Vec<_>>(),
        vec![(&offer.id, TransferState::Done)]
    );
    assert_eq!(listed[0].message_id, done.message_id);
    let copy = rb.path().join("copy.txt");
    b.save_transfer_as(&offer.id, &copy).await.unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), b"file body");
    assert!(b.save_transfer_as("missing", &copy).await.is_err());
    assert_eq!(
        b.finished_file(&offer.id).await.unwrap(),
        Path::new(&done.local_path)
    );
    // T-807: the transfers screen and "clear".
    assert_eq!(b.recent_transfers(50).await.unwrap().len(), 1);
    assert_eq!(b.clear_transfers(None).await.unwrap(), 1);
    assert!(b.recent_transfers(50).await.unwrap().is_empty());
    assert_eq!(b.peer_transfers(&a_id).await.unwrap().len(), 1);

    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn identity_and_settings_survive_a_restart() {
    let root = support::TempDir::new("nt-api-restart");
    let first = NodeTalk::start(config(root.path())).await.unwrap();
    let id = first.identity();
    assert_eq!(id.safety_code.split(' ').count(), 12);
    first.set_display_name("Desk 42").await.unwrap();
    assert_eq!(first.identity().nick, "Desk 42", "a rename shows at once");
    first
        .set_setting(settings::PEER_TIMEOUT_SECS.name, "45")
        .await
        .unwrap();
    first.shutdown().await;

    let second = NodeTalk::start(config(root.path())).await.unwrap();
    assert_eq!(second.identity().peer_id, id.peer_id);
    assert_eq!(second.identity().safety_code, id.safety_code);
    assert_eq!(second.identity().nick, "Desk 42");
    assert_eq!(
        second
            .setting(settings::PEER_TIMEOUT_SECS.name)
            .await
            .unwrap()
            .as_deref(),
        Some("45")
    );
    second.shutdown().await;
}

#[tokio::test]
async fn network_status_reports_discovery_port_and_downloads() {
    let root = support::TempDir::new("nt-api-netstatus");
    let node = NodeTalk::start(config(root.path())).await.unwrap();
    let st = node.network_status().await.unwrap();
    assert_eq!(st.discovery, DiscoveryStatus::Disabled);
    assert_ne!(st.tcp_port, 0);
    assert!(st.addresses.iter().all(|a| a.parse::<Ipv4Addr>().is_ok()));
    assert_eq!(Path::new(&st.downloads_dir), root.path().join("downloads"));
    assert!(st.downloads_writable);

    // A file where the folder should be: not writable.
    let blocker = root.path().join("not-a-dir");
    std::fs::write(&blocker, b"x").unwrap();
    node.set_setting(settings::DOWNLOADS_DIR.name, blocker.to_str().unwrap())
        .await
        .unwrap();
    let st = node.network_status().await.unwrap();
    assert_eq!(Path::new(&st.downloads_dir), blocker);
    assert!(!st.downloads_writable);
    node.shutdown().await;
}

#[tokio::test]
async fn invalid_setting_values_are_rejected() {
    let root = support::TempDir::new("nt-api-invalid-setting");
    let node = NodeTalk::start(config(root.path())).await.unwrap();
    let err = node
        .set_setting(settings::MULTICAST_GROUP.name, "10.0.0.1")
        .await
        .unwrap_err();
    assert_eq!(err.kind, ApiErrorKind::InvalidInput);
    assert_eq!(
        node.setting(settings::MULTICAST_GROUP.name).await.unwrap(),
        None
    );
    node.set_setting(settings::TCP_PORT.name, "0")
        .await
        .unwrap();
    node.shutdown().await;
}

#[tokio::test]
async fn display_name_changes_reach_new_sessions() {
    let (ra, rb) = (
        support::TempDir::new("nt-api-nick-a"),
        support::TempDir::new("nt-api-nick-b"),
    );
    let a = NodeTalk::start(config(ra.path())).await.unwrap();
    let b = NodeTalk::start(config(rb.path())).await.unwrap();
    a.set_display_name("Alice").await.unwrap();
    b.connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, a.tcp_port())))
        .await
        .unwrap();
    let peers = b.peers().await.unwrap();
    assert_eq!(peers[0].peer.nickname, "Alice");
    assert!(
        a.set_display_name("   ").await.is_err(),
        "blank names are rejected"
    );
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn errors_serialize_for_the_ui() {
    let root = support::TempDir::new("nt-api-err");
    let n = NodeTalk::start(config(root.path())).await.unwrap();
    let err = n.send_text("nobody", "hi").await.unwrap_err();
    let json = serde_json::to_value(&err).unwrap();
    assert_eq!(json["kind"], "not_trusted");
    assert!(json["message"].as_str().unwrap().contains("nobody"));
    n.shutdown().await;
}

#[tokio::test]
async fn peers_can_be_pinned_muted_and_removed() {
    let (ra, rb) = (
        support::TempDir::new("nt-api-pa"),
        support::TempDir::new("nt-api-pb"),
    );
    let a = NodeTalk::start(config(ra.path())).await.unwrap();
    let b = NodeTalk::start(config(rb.path())).await.unwrap();
    let mut ea = a.subscribe();
    let view = a
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, b.tcp_port())))
        .await
        .unwrap();
    let id = view.peer.id;
    a.set_peer_flags(&id, true, false).await.unwrap();
    assert!(a.peers().await.unwrap()[0].peer.pinned);
    a.remove_peer(&id).await.unwrap();
    wait(&mut ea, |e| {
        matches!(e, CoreEvent::PeerRemoved { peer_id } if *peer_id == id).then_some(())
    })
    .await;
    assert!(a.peers().await.unwrap().is_empty());
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn drafts_are_saved_and_cleared() {
    let root = support::TempDir::new("nt-api-draft");
    let a = NodeTalk::start(config(root.path())).await.unwrap();
    let b = support::TempDir::new("nt-api-draft-b");
    let other = NodeTalk::start(config(b.path())).await.unwrap();
    let view = a
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, other.tcp_port())))
        .await
        .unwrap();
    let id = view.peer.id;
    assert_eq!(a.draft(&id).await.unwrap(), None);
    a.save_draft(&id, "half a thought", None).await.unwrap();
    let d = a.draft(&id).await.unwrap().unwrap();
    assert_eq!(d.body, "half a thought");
    a.save_draft(&id, "  ", None).await.unwrap();
    assert_eq!(a.draft(&id).await.unwrap(), None);
    a.shutdown().await;
    other.shutdown().await;
}

#[tokio::test]
async fn pasted_files_are_staged_and_local_files_described() {
    let root = support::TempDir::new("nt-api-stage");
    let n = NodeTalk::start(config(root.path())).await.unwrap();

    // T-806: pasted clipboard data becomes a real file the core can send.
    let a = n.stage_file("../shot.png", b"png bytes").await.unwrap();
    let b = n.stage_file("shot.png", b"other").await.unwrap();
    assert_ne!(a, b, "same name, separate files");
    assert!(a.starts_with(root.path().join("data").join("outbox")));
    assert_eq!(a.file_name().unwrap(), "shot.png");
    assert_eq!(std::fs::read(&a).unwrap(), b"png bytes");
    let too_big = vec![0u8; nodetalk_core::api::MAX_STAGED_BYTES + 1];
    assert_eq!(
        n.stage_file("big.bin", &too_big).await.unwrap_err().kind,
        nodetalk_core::api::ApiErrorKind::InvalidInput
    );

    // Dropped paths are described for the pre-send preview; folders and
    // missing paths are left out.
    let listed = n
        .local_files(&[
            a.clone(),
            root.path().join("missing.txt"),
            root.path().to_path_buf(),
        ])
        .await;
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].name.as_str(), listed[0].size), ("shot.png", 9));
    assert_eq!(Path::new(&listed[0].path), a);
    n.shutdown().await;
}

#[tokio::test]
async fn events_are_filtered_and_exported() {
    use nodetalk_core::model::{EventFilter, EventLevel, ExportFormat};
    let root = support::TempDir::new("nt-api-export");
    let n = NodeTalk::start(config(root.path())).await.unwrap();
    use nodetalk_core::events::EventKind;
    n.log_event(
        EventLevel::Info,
        EventKind::PeerLost,
        Some("p1"),
        Some("bye"),
    )
    .await;
    n.log_event(
        EventLevel::Error,
        EventKind::FileFailed,
        None,
        Some("disk, full"),
    )
    .await;

    let errors = EventFilter {
        level: Some(EventLevel::Error),
        ..EventFilter::default()
    };
    assert_eq!(n.filtered_events(&errors, 10).await.unwrap().len(), 1);

    let csv = root.path().join("log.csv");
    assert_eq!(
        n.export_events(&csv, ExportFormat::Csv, EventFilter::default())
            .await
            .unwrap(),
        2
    );
    let text = std::fs::read_to_string(&csv).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "time,level,kind,peer_id,peer,text");
    assert!(lines[1].contains(",info,peer_lost,p1,,bye"), "oldest first");
    assert!(lines[2].ends_with(",error,file_failed,,,\"disk, full\""));

    let json = root.path().join("log.json");
    assert_eq!(
        n.export_events(&json, ExportFormat::Json, errors)
            .await
            .unwrap(),
        1
    );
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    assert_eq!(v[0]["kind"], "file_failed");
    n.shutdown().await;
}
