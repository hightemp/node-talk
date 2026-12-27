//! T-510: file transfer — receiver-driven chunk loop, accept/reject,
//! pause/resume, resume after disconnect and restart, integrity check,
//! offline offers, parallel limit and auto-accept.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, MessageKind, Transfer, TransferState, Trust};
use nodetalk_core::store::settings;
use nodetalk_core::transfers::TransferError;
use std::path::{Path, PathBuf};
use support::node::{self, TestNode, connected_pair};

fn write_file(dir: &Path, name: &str, len: usize) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    // Deterministic, non-repeating content so misplaced chunks are caught.
    let data: Vec<u8> = (0..len).map(|i| ((i * 7 + i / 251) % 256) as u8).collect();
    std::fs::write(&path, data).unwrap();
    path
}

async fn wait_transfer(n: &mut TestNode, pred: impl Fn(&Transfer) -> bool) -> Transfer {
    n.wait_for(|e| match e {
        CoreEvent::TransferUpdated { transfer } if pred(transfer) => Some(transfer.clone()),
        _ => None,
    })
    .await
}

async fn offer_at(b: &mut TestNode) -> Transfer {
    wait_transfer(b, |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Pending
    })
    .await
}

async fn small_chunks(n: &TestNode, bytes: u32) {
    n.store
        .call(move |c| settings::set(c, &settings::CHUNK_SIZE, &bytes))
        .await
        .unwrap();
}

#[tokio::test]
async fn file_is_offered_accepted_and_received_intact() {
    let (mut a, mut b) = connected_pair().await;
    let src = write_file(&a.downloads.join("out"), "report.pdf", 200_000);
    let sent = a.transfers.send_file("b", &src).await.unwrap();
    assert_eq!(
        (sent.direction, sent.file_size),
        (Direction::Outgoing, 200_000)
    );

    // The chat item is published just before the transfer itself.
    let item = b
        .wait_for(|e| match e {
            CoreEvent::MessageUpserted { message } if message.kind == MessageKind::File => {
                Some(message.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(
        item.body, "📎 report.pdf (200000 bytes)",
        "0.1.x chat item format"
    );
    let offer = offer_at(&mut b).await;
    assert_eq!(
        (offer.file_name.as_str(), offer.file_size),
        ("report.pdf", 200_000)
    );
    assert!(offer.sha256.as_deref().is_some_and(|h| h.len() == 64));

    b.transfers.accept(&offer.id, None).await.unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(done.bytes_done, 200_000);
    assert_eq!(
        PathBuf::from(&done.local_path),
        b.downloads.join("report.pdf")
    );
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&src).unwrap()
    );
    assert!(!b.downloads.join("report.pdf.part").exists());
    wait_transfer(&mut a, |t| {
        t.id == sent.id && t.state == TransferState::Done
    })
    .await;
}

#[tokio::test]
async fn existing_names_get_a_numbered_suffix_and_empty_files_work() {
    let (a, mut b) = connected_pair().await;
    write_file(&b.downloads, "notes.txt", 3);
    let src = write_file(&a.downloads.join("out"), "notes.txt", 10);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(
        PathBuf::from(&done.local_path),
        b.downloads.join("notes (1).txt")
    );

    let empty = write_file(&a.downloads.join("out"), "empty.bin", 0);
    a.transfers.send_file("b", &empty).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(std::fs::read(&done.local_path).unwrap().len(), 0);
}

#[tokio::test]
async fn accept_into_a_chosen_folder_and_reject() {
    let (mut a, mut b) = connected_pair().await;
    let src = write_file(&a.downloads.join("out"), "x.bin", 1000);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    let dest = b.downloads.join("chosen");
    b.transfers
        .accept(&offer.id, Some(dest.clone()))
        .await
        .unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(PathBuf::from(&done.local_path), dest.join("x.bin"));

    let sent = a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.reject(&offer.id).await.unwrap();
    wait_transfer(&mut a, |t| {
        t.id == sent.id && t.state == TransferState::Cancelled
    })
    .await;

    // T-805: the chat lists every transfer with a peer, live ones included;
    // only finished files can be opened or saved.
    let listed = b.transfers.for_peer("a").await.unwrap();
    assert_eq!(
        listed.iter().map(|t| t.state).collect::<Vec<_>>(),
        vec![TransferState::Done, TransferState::Cancelled]
    );
    assert_eq!(
        b.transfers.finished_file(&done.id).await.unwrap(),
        dest.join("x.bin")
    );
    assert!(matches!(
        b.transfers.finished_file(&offer.id).await,
        Err(TransferError::InvalidState(_))
    ));
    assert!(matches!(
        b.transfers.finished_file("nope").await,
        Err(TransferError::NotFound(_))
    ));
    let recent = b.transfers.recent(10).await.unwrap();
    assert_eq!(
        recent.iter().map(|t| t.state).collect::<Vec<_>>(),
        vec![TransferState::Cancelled, TransferState::Done],
        "newest first"
    );
    // Outgoing files are "finished" from the start: they are the source
    // (canonical: on macOS the temp dir /var is a link to /private/var).
    assert_eq!(
        a.transfers.finished_file(&sent.id).await.unwrap(),
        std::fs::canonicalize(&src).unwrap()
    );
}

#[tokio::test]
async fn receiver_can_pause_and_resume() {
    let (a, mut b) = connected_pair().await;
    small_chunks(&a, 1024).await;
    let src = write_file(&a.downloads.join("out"), "big.bin", 4 * 1024 * 1024);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    b.transfers.pause(&offer.id).await.unwrap();
    let paused = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Paused
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let still = b.transfers.get(&offer.id).await.unwrap().unwrap();
    assert!(still.bytes_done < offer.file_size, "paused before the end");
    assert!(
        still.bytes_done <= paused.bytes_done + 1024,
        "no more than one in-flight chunk after pause"
    );
    b.transfers.resume(&offer.id).await.unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&src).unwrap()
    );
}

#[tokio::test]
async fn transfer_resumes_after_the_connection_drops() {
    let (a, mut b) = connected_pair().await;
    small_chunks(&a, 1024).await;
    let src = write_file(&a.downloads.join("out"), "drop.bin", 2 * 1024 * 1024);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    wait_transfer(&mut b, |t| t.id == offer.id && t.bytes_done > 0).await;

    a.peers.set_trust("b", Trust::Blocked).await.unwrap(); // drops the session
    wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Paused
    })
    .await;
    a.peers.set_trust("b", Trust::Trusted).await.unwrap();
    a.discovery.send(b.announce()).await.unwrap(); // a < b: a reconnects

    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&src).unwrap()
    );
}

#[tokio::test]
async fn paused_download_resumes_after_receiver_restart() {
    // T-1404: flaky on macOS CI with "expected event within 3 s". Every
    // step polls state under its own name, so a failure says which one
    // hung and an event sent before a wait started cannot be missed.
    let a = node::start("a", &["b"]).await;
    let b_root = support::TempDir::new("nt-restart-b");
    let b = node::start_in(b_root.path(), "b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    until("b connects to a", || async { connected(&b, "a").await }).await;
    small_chunks(&a, 1024).await;
    let src = write_file(&a.downloads.join("out"), "restart.bin", 1024 * 1024);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = until("the offer reaches b", || async {
        b.transfers
            .for_peer("a")
            .await
            .unwrap()
            .into_iter()
            .find(|t| t.direction == Direction::Incoming && t.state == TransferState::Pending)
    })
    .await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    until("the first chunks arrive", || async {
        state_of(&b, &offer.id).await.filter(|t| t.bytes_done > 0)
    })
    .await;
    b.transfers.pause(&offer.id).await.unwrap();
    until("the download pauses", || async {
        state_of(&b, &offer.id)
            .await
            .filter(|t| t.state == TransferState::Paused)
    })
    .await;
    b.shutdown().await;
    drop(b);

    let b2 = node::start_in(b_root.path(), "b", &["a"]).await;
    a.discovery.send(b2.announce()).await.unwrap();
    until("b connects again", || async { connected(&b2, "a").await }).await;
    let restored = b2.transfers.get(&offer.id).await.unwrap().unwrap();
    assert_eq!(restored.state, TransferState::Paused);
    assert!(restored.bytes_done > 0);
    b2.transfers.resume(&offer.id).await.unwrap();
    let done = until("the resumed download completes", || async {
        state_of(&b2, &offer.id)
            .await
            .filter(|t| t.state == TransferState::Done)
    })
    .await;
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&src).unwrap()
    );
}

/// Polls `f` until it gives a value; panics naming `what` after 10 s.
async fn until<T, F, Fut>(what: &str, mut f: F) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let end = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(v) = f().await {
            return v;
        }
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn state_of(n: &TestNode, id: &str) -> Option<Transfer> {
    n.transfers.get(id).await.unwrap()
}

async fn connected(n: &TestNode, peer: &str) -> Option<()> {
    n.peers
        .list()
        .await
        .ok()?
        .into_iter()
        .any(|p| p.peer.id == peer && p.connected)
        .then_some(())
}

#[tokio::test]
async fn corrupted_content_fails_the_integrity_check() {
    let (mut a, mut b) = connected_pair().await;
    let src = write_file(&a.downloads.join("out"), "tamper.bin", 100_000);
    let sent = a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    write_file(&a.downloads.join("out"), "tamper.bin", 100_000 - 1); // changed after hashing
    let mut bytes = std::fs::read(&src).unwrap();
    bytes.push(0xee);
    std::fs::write(&src, bytes).unwrap();
    b.transfers.accept(&offer.id, None).await.unwrap();
    let failed = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Failed
    })
    .await;
    assert!(
        !Path::new(&failed.local_path).exists(),
        "no corrupt file left under the final name"
    );
    wait_transfer(&mut a, |t| {
        t.id == sent.id && t.state == TransferState::Failed
    })
    .await;
}

#[tokio::test]
async fn offers_to_offline_peers_wait_and_respect_the_parallel_limit() {
    let mut a = node::start("a", &["b"]).await;
    let mut b = node::start("b", &["a"]).await;
    a.store
        .call(|c| settings::set(c, &settings::MAX_PARALLEL_TRANSFERS, &1))
        .await
        .unwrap();
    b.store
        .call(|c| settings::set(c, &settings::FILES_AUTO_ACCEPT, &true))
        .await
        .unwrap();
    let one = write_file(&a.downloads.join("out"), "one.bin", 50_000);
    let two = write_file(&a.downloads.join("out"), "two.bin", 50_000);
    let t1 = a.transfers.send_file("b", &one).await.unwrap();
    let t2 = a.transfers.send_file("b", &two).await.unwrap();
    assert_eq!(t1.state, TransferState::Pending);

    a.discovery.send(b.announce()).await.unwrap();
    let mut order = Vec::new();
    while order.len() < 2 {
        let t = wait_transfer(&mut b, |t| {
            t.direction == Direction::Incoming && t.state == TransferState::Done
        })
        .await;
        order.push(t.file_name);
    }
    assert_eq!(
        order,
        ["one.bin", "two.bin"],
        "auto-accepted one at a time, in order"
    );
    wait_transfer(&mut a, |t| t.id == t2.id && t.state == TransferState::Done).await;
}

#[tokio::test]
async fn sender_can_cancel() {
    let (a, mut b) = connected_pair().await;
    small_chunks(&a, 1024).await;
    let src = write_file(&a.downloads.join("out"), "cancel.bin", 4 * 1024 * 1024);
    let sent = a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    b.transfers.accept(&offer.id, None).await.unwrap();
    wait_transfer(&mut b, |t| t.id == offer.id && t.bytes_done > 0).await;
    a.transfers.cancel(&sent.id).await.unwrap();
    let t = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Cancelled
    })
    .await;
    assert!(
        !Path::new(&format!("{}.part", t.local_path)).exists(),
        "partial file removed"
    );
}

#[tokio::test]
async fn sending_requires_a_trusted_peer_and_a_readable_file() {
    let a = node::start("a", &["b"]).await;
    assert!(
        a.transfers
            .send_file("stranger", Path::new("/etc/hostname"))
            .await
            .is_err()
    );
    assert!(
        a.transfers
            .send_file("b", Path::new("/definitely/missing.bin"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn downloads_folder_setting_applies_without_a_restart() {
    let (a, mut b) = connected_pair().await;
    let chosen = b.downloads.join("chosen");
    let value = chosen.to_string_lossy().into_owned();
    b.store
        .call(move |c| settings::set(c, &settings::DOWNLOADS_DIR, &value))
        .await
        .unwrap();
    let src = write_file(&a.downloads.join("out"), "moved.txt", 1_000);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = offer_at(&mut b).await;
    assert_eq!(Path::new(&offer.local_path), chosen.join("moved.txt"));
    b.transfers.accept(&offer.id, None).await.unwrap();
    let done = wait_transfer(&mut b, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert!(Path::new(&done.local_path).starts_with(&chosen));
    assert!(chosen.join("moved.txt").exists());
}
