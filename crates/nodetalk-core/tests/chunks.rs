//! T-911: chunk sizes per session (up to 1 MiB for v2, ≤ 64 KiB for v1)
//! and a throughput benchmark for NFR-4 (run it in release, see below).
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, Transfer, TransferState};
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::store::settings;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::node::{self, TestNode, connected_pair};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

fn write_file(dir: &Path, name: &str, len: usize) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    let data: Vec<u8> = (0..len).map(|i| ((i * 31 + i / 997) % 251) as u8).collect();
    std::fs::write(&path, data).unwrap();
    path
}

async fn wait_transfer(
    n: &mut TestNode,
    timeout: Duration,
    pred: impl Fn(&Transfer) -> bool,
) -> Transfer {
    tokio::time::timeout(timeout, async {
        loop {
            if let Ok(CoreEvent::TransferUpdated { transfer }) = n.events.recv().await
                && pred(&transfer)
            {
                return transfer;
            }
        }
    })
    .await
    .expect("transfer event in time")
}

async fn v2_pair(chunk: u32) -> (TestNode, TestNode) {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.store
        .call(move |c| settings::set(c, &settings::CHUNK_SIZE, &chunk))
        .await
        .unwrap();
    b.store
        .call(|c| settings::set(c, &settings::FILES_AUTO_ACCEPT, &true))
        .await
        .unwrap();
    b.store
        .call(|c| settings::set(c, &settings::FILES_AUTO_ACCEPT_MAX_MB, &4096))
        .await
        .unwrap();
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    (a, b)
}

/// Sends `len` bytes a → b; returns the received transfer and the time.
async fn transfer(a: &TestNode, b: &mut TestNode, len: usize) -> (Transfer, Duration) {
    let src = write_file(&a.downloads.join("out"), "blob.bin", len);
    let started = Instant::now();
    a.transfers.send_file("b", &src).await.unwrap();
    let done = wait_transfer(b, Duration::from_secs(600), |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Done
    })
    .await;
    let took = started.elapsed();
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&src).unwrap()
    );
    (done, took)
}

#[tokio::test]
async fn v2_peers_use_chunks_up_to_one_mib() {
    let (a, mut b) = v2_pair(1024 * 1024).await;
    let (done, _) = transfer(&a, &mut b, 3 * 1024 * 1024 + 7).await;
    assert_eq!(done.chunk_size, Some(1024 * 1024));
}

#[tokio::test]
async fn v1_peers_get_at_most_64_kib() {
    let (a, mut b) = connected_pair().await;
    // The default (256 KiB) is for v2; 0.1.x peers keep 0.1.9's size.
    let src = write_file(&a.downloads.join("out"), "v1.bin", 300_000);
    a.transfers.send_file("b", &src).await.unwrap();
    let offer = wait_transfer(&mut b, Duration::from_secs(5), |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Pending
    })
    .await;
    assert_eq!(offer.chunk_size, Some(65_536));
}

/// NFR-4: v2 throughput ≥ 80 % of 1 Gbit/s (100 MB/s). Loopback is the
/// best case (no wire limit), so this checks that encryption and the
/// chunk loop do not hold the transfer back. Run:
///
///   cargo test --release -p nodetalk-core --test chunks -- --ignored --nocapture
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark; run in release with --ignored"]
async fn throughput_v2_benchmark() {
    const LEN: usize = 256 * 1024 * 1024;
    for chunk in [64 * 1024, 256 * 1024, 1024 * 1024] {
        let (a, mut b) = v2_pair(chunk).await;
        let (_, took) = transfer(&a, &mut b, LEN).await;
        #[allow(clippy::cast_precision_loss)]
        let mbps = LEN as f64 / 1e6 / took.as_secs_f64();
        println!(
            "chunk {:>4} KiB: {mbps:.0} MB/s ({:.2} s)",
            chunk / 1024,
            took.as_secs_f64()
        );
        if chunk == 1024 * 1024 {
            assert!(mbps >= 100.0, "NFR-4: {mbps:.0} MB/s < 100 MB/s");
        }
    }
}
