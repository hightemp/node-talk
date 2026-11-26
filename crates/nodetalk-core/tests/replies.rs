//! T-905: replies — a reference for peers with the `reply` cap, a quote
//! line for v1 peers, decided at send time (also for the offline queue).
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::chat::ChatError;
use nodetalk_core::model::{Direction, Message};
use nodetalk_core::proto::v2::StaticKeys;
use std::sync::Arc;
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

#[tokio::test]
async fn v2_peers_exchange_a_reply_reference() {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| {
        p.connected && p.shared_caps.iter().any(|c| c == "reply")
    })
    .await;
    b.wait_peer("a", |p| p.connected).await;

    let question = a.chat.send_text("b", "Lunch at 1?").await.unwrap();
    wait_message(&mut b, |m| m.id == question.id).await;
    let answer = b
        .chat
        .send_reply("a", "Sure", Some(&question.id))
        .await
        .unwrap();
    assert_eq!(answer.reply_to.as_deref(), Some(question.id.as_str()));
    let got = wait_message(&mut a, |m| m.id == answer.id).await;
    assert_eq!(got.direction, Direction::Incoming);
    assert_eq!(got.body, "Sure", "no quote line for v2");
    assert_eq!(got.reply_to.as_deref(), Some(question.id.as_str()));
}

#[tokio::test]
async fn v1_peers_get_a_quote_line_and_the_sender_keeps_the_reference() {
    let (mut a, mut b) = connected_pair().await;
    let question = a.chat.send_text("b", "Lunch at 1?").await.unwrap();
    wait_message(&mut b, |m| m.id == question.id).await;
    let answer = b
        .chat
        .send_reply("a", "Sure", Some(&question.id))
        .await
        .unwrap();
    // Locally: the plain answer plus the reference (the UI draws the quote).
    assert_eq!(
        (answer.body.as_str(), answer.reply_to.as_deref()),
        ("Sure", Some(question.id.as_str()))
    );
    let got = wait_message(&mut a, |m| m.id == answer.id).await;
    assert_eq!(got.body, "> nick-a: Lunch at 1?\nSure");
    assert_eq!(got.reply_to, None);
}

#[tokio::test]
async fn replies_must_point_into_the_same_chat() {
    let (a, _b) = connected_pair().await;
    let err = a.chat.send_reply("b", "?", Some("nope")).await.unwrap_err();
    assert!(matches!(err, ChatError::BadReply(_)), "{err:?}");
}
