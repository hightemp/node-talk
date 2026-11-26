//! T-910: batched `read_upto` receipts and live `profile` name changes.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Message, MessageStatus};
use nodetalk_core::proto::v1::Message as Wire;
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::store::repo;
use std::sync::Arc;
use std::time::Duration;
use support::node::{self, TestNode, connected_pair};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

async fn wait_message(n: &mut TestNode, pred: impl Fn(&Message) -> bool) -> Message {
    n.wait_for(|e| match e {
        CoreEvent::MessageUpserted { message } if pred(message) => Some(message.clone()),
        _ => None,
    })
    .await
}

async fn v2_pair() -> (TestNode, TestNode) {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected && p.encrypted).await;
    b.wait_peer("a", |p| p.connected && p.encrypted).await;
    (a, b)
}

async fn status(n: &TestNode, id: &str) -> MessageStatus {
    let id = id.to_owned();
    n.store
        .call(move |c| repo::messages::get(c, &id))
        .await
        .unwrap()
        .unwrap()
        .status
}

#[tokio::test]
async fn reads_of_a_v2_peer_arrive_as_one_batch() {
    let (mut a, mut b) = v2_pair().await;
    let mut sent = Vec::new();
    for text in ["one", "two", "three"] {
        b.clock.advance(1);
        let m = b.chat.send_text("a", text).await.unwrap();
        wait_message(&mut a, |x| x.id == m.id).await;
        sent.push(m);
    }
    // Reading only the newest one marks everything up to it (read_upto).
    a.chat.mark_read("b", &sent[2].id).await.unwrap();
    for m in &sent {
        wait_message(&mut b, |x| x.id == m.id && x.status == MessageStatus::Read).await;
    }
}

#[tokio::test]
async fn read_upto_over_a_plain_session_is_ignored() {
    let (mut a, b) = connected_pair().await;
    let m = a.chat.send_text("b", "hi").await.unwrap();
    wait_message(&mut a, |x| {
        x.id == m.id && x.status == MessageStatus::Delivered
    })
    .await;
    let to_a = b.peers.sender("a").await.unwrap().unwrap();
    to_a.send(Wire::ReadUpto { ts: i64::MAX }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(status(&a, &m.id).await, MessageStatus::Delivered);
}

#[tokio::test]
async fn a_new_name_reaches_v2_peers_without_reconnecting() {
    let (a, mut b) = v2_pair().await;
    a.peers.broadcast_profile("Anna (laptop)").await;
    let seen = b
        .wait_peer("a", |p| p.peer.nickname == "Anna (laptop)")
        .await;
    assert!(seen.connected, "same session");
    // A blank or control-character name is dropped.
    let to_b = a.peers.sender("b").await.unwrap().unwrap();
    to_b.send(Wire::Profile {
        nick: "bad\u{7}".into(),
        avatar_hint: None,
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    let view = b.peers.get("a").await.unwrap().unwrap();
    assert_eq!(view.peer.nickname, "Anna (laptop)");
}
