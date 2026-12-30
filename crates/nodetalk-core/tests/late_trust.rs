//! T-1606: what we send to a peer that has not trusted us yet is not lost.
//! The peer drops it, and says `trusted` once it accepts us; then texts
//! still without an ack and file offers it never answered go again.
mod support;

use nodetalk_core::model::{Direction, MessageStatus, TransferState, Trust};
use nodetalk_core::proto::v2::StaticKeys;
use std::sync::Arc;
use std::time::Duration;
use support::node::{self, TestNode};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

async fn until<F, Fut>(what: &str, mut f: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    while !f().await {
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `a` trusts `b`; `b` does not know `a` yet.
async fn half_trusted() -> (TestNode, TestNode) {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &[], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    (a, b)
}

#[tokio::test]
async fn texts_sent_before_the_peer_trusts_us_arrive_once_it_does() {
    let (a, b) = half_trusted().await;
    let m = a.chat.send_text("b", "hello early").await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(b.chat_page("a").await.is_empty(), "dropped while untrusted");

    b.peers.set_trust("a", Trust::Trusted).await.unwrap();
    until("b gets the text", || async {
        b.chat_page("a")
            .await
            .iter()
            .any(|x| x.body == "hello early" && x.direction == Direction::Incoming)
    })
    .await;
    until("a sees it delivered", || async {
        a.chat_page("b")
            .await
            .iter()
            .any(|x| x.id == m.id && x.status == MessageStatus::Delivered)
    })
    .await;
    assert_eq!(b.chat_page("a").await.len(), 1, "no duplicate");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_file_offered_before_the_peer_trusts_us_is_offered_again() {
    let (a, b) = half_trusted().await;
    let file = a.downloads.join("early.txt");
    std::fs::create_dir_all(&a.downloads).unwrap();
    std::fs::write(&file, "early").unwrap();
    let t = a.transfers.send_file("b", &file).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(b.transfers.get(&t.id).await.unwrap().is_none());

    b.peers.set_trust("a", Trust::Trusted).await.unwrap();
    until("b gets the offer", || async {
        b.transfers
            .get(&t.id)
            .await
            .unwrap()
            .is_some_and(|x| x.state == TransferState::Pending)
    })
    .await;
    a.shutdown().await;
    b.shutdown().await;
}

#[test]
fn the_signal_matches_the_fixture() {
    use nodetalk_core::proto::v1::Message;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v2/trusted.json");
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(Message::from_json(&bytes).unwrap(), Message::Trusted {});
    assert_eq!(Message::Trusted {}.to_json(), bytes);
}
