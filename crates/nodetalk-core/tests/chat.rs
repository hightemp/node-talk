//! T-509: chat service — send/receive, delivery states, read receipts,
//! typing indicator and the offline queue.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::chat::ChatError;
use nodetalk_core::model::{Direction, Message, MessageStatus};
use nodetalk_core::proto::v1::Message as Wire;
use nodetalk_core::store::{repo, settings};
use support::node::{self, TestNode, connected_pair};

async fn wait_message(n: &mut TestNode, pred: impl Fn(&Message) -> bool) -> Message {
    n.wait_for(|e| match e {
        CoreEvent::MessageUpserted { message } if pred(message) => Some(message.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn text_is_delivered_and_acknowledged() {
    let (mut a, mut b) = connected_pair().await;
    let sent = a.chat.send_text("b", "hello b").await.unwrap();
    assert_eq!(
        (sent.direction, sent.peer_id.as_str()),
        (Direction::Outgoing, "b")
    );

    let got = wait_message(&mut b, |m| m.id == sent.id).await;
    assert_eq!(
        (got.direction, got.body.as_str(), got.peer_id.as_str()),
        (Direction::Incoming, "hello b", "a")
    );
    assert_eq!(got.ts, sent.ts, "sender's timestamp is kept");

    wait_message(&mut a, |m| {
        m.id == sent.id && m.status == MessageStatus::Delivered
    })
    .await;
    let stored = b
        .store
        .call(move |c| repo::messages::get(c, &got.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.body, "hello b");
}

#[tokio::test]
async fn read_receipts_reach_the_sender() {
    let (mut a, mut b) = connected_pair().await;
    let sent = a.chat.send_text("b", "read me").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;
    b.chat
        .mark_read("b-ignored-peer-arg-is-checked", &sent.id)
        .await
        .unwrap_err();
    b.chat.mark_read("a", &sent.id).await.unwrap();
    wait_message(&mut a, |m| {
        m.id == sent.id && m.status == MessageStatus::Read
    })
    .await;
    let local = b
        .store
        .call(move |c| repo::messages::get(c, &sent.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(local.status, MessageStatus::Read);
}

#[tokio::test]
async fn read_receipts_can_be_disabled() {
    let (mut a, mut b) = connected_pair().await;
    b.store
        .call(|c| settings::set(c, &settings::CHAT_READ_RECEIPTS, &false))
        .await
        .unwrap();
    let sent = a.chat.send_text("b", "quiet").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;
    wait_message(&mut a, |m| {
        m.id == sent.id && m.status == MessageStatus::Delivered
    })
    .await;
    b.chat.mark_read("a", &sent.id).await.unwrap();
    let probe = a.chat.send_text("b", "probe").await.unwrap();
    wait_message(&mut a, |m| {
        m.id == probe.id && m.status == MessageStatus::Delivered
    })
    .await;
    let first = a
        .store
        .call(move |c| repo::messages::get(c, &sent.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        first.status,
        MessageStatus::Delivered,
        "no read receipt was sent"
    );
}

#[tokio::test]
async fn messages_to_offline_peers_are_queued_and_flushed_in_order() {
    let mut a = node::start("a", &["b"]).await;
    let mut b = node::start("b", &["a"]).await;
    let mut ids = Vec::new();
    for i in 0..3 {
        let m = a.chat.send_text("b", &format!("queued {i}")).await.unwrap();
        assert_eq!(m.status, MessageStatus::Queued);
        a.clock.advance(1);
        ids.push(m.id);
    }
    a.discovery.send(b.announce()).await.unwrap();
    let mut bodies = Vec::new();
    for _ in 0..3 {
        let m = wait_message(&mut b, |m| m.direction == Direction::Incoming).await;
        bodies.push(m.body);
    }
    assert_eq!(bodies, ["queued 0", "queued 1", "queued 2"]);
    let last = ids[2].clone();
    wait_message(&mut a, |m| {
        m.id == last && m.status == MessageStatus::Delivered
    })
    .await;
}

#[tokio::test]
async fn expired_queued_messages_fail_and_queued_ones_can_be_cancelled() {
    let mut a = node::start("a", &["b"]).await;
    let b = node::start("b", &["a"]).await;
    a.store
        .call(|c| settings::set(c, &settings::CHAT_QUEUE_TTL_SECS, &60))
        .await
        .unwrap();
    let old = a.chat.send_text("b", "too old").await.unwrap();
    let cancelled = a.chat.send_text("b", "never mind").await.unwrap();
    assert!(a.chat.cancel_queued(&cancelled.id).await.unwrap());
    assert!(!a.chat.cancel_queued(&cancelled.id).await.unwrap());
    a.clock.advance(61);
    let fresh = a.chat.send_text("b", "fresh").await.unwrap();

    a.discovery.send(b.announce()).await.unwrap();
    wait_message(&mut a, |m| {
        m.id == old.id && m.status == MessageStatus::Failed
    })
    .await;
    wait_message(&mut a, |m| {
        m.id == fresh.id && m.status == MessageStatus::Delivered
    })
    .await;
    let gone = a
        .store
        .call(move |c| repo::messages::get(c, &cancelled.id))
        .await
        .unwrap();
    assert!(gone.is_none());
}

#[tokio::test]
async fn sending_requires_a_trusted_peer_and_a_body() {
    let a = node::start("a", &[]).await;
    assert!(matches!(
        a.chat.send_text("stranger", "hi").await,
        Err(ChatError::NotTrusted(_))
    ));
    let a = node::start("a2", &["b"]).await;
    assert!(matches!(
        a.chat.send_text("b", "   ").await,
        Err(ChatError::Empty)
    ));
    let long = "я".repeat(nodetalk_core::chat::MAX_TEXT_CHARS + 1);
    assert!(matches!(
        a.chat.send_text("b", &long).await,
        Err(ChatError::TooLong(n)) if n == nodetalk_core::chat::MAX_TEXT_CHARS + 1
    ));
    let fits = "я".repeat(nodetalk_core::chat::MAX_TEXT_CHARS);
    assert!(a.chat.send_text("b", &fits).await.is_ok());
}

#[tokio::test]
async fn duplicate_texts_are_stored_once_and_acknowledged() {
    let (a, mut b) = connected_pair().await;
    let wire = Wire::Text {
        msg_id: "dup-1".into(),
        ts: node::START_TS,
        body: "once".into(),
        reply_to: None,
        format: None,
        queued: None,
    };
    let to_b = a.peers.sender("b").await.unwrap().unwrap();
    to_b.send(wire.clone()).await.unwrap();
    to_b.send(wire).await.unwrap();
    wait_message(&mut b, |m| m.id == "dup-1").await;
    let probe = a.chat.send_text("b", "probe").await.unwrap();
    wait_message(&mut b, |m| m.id == probe.id).await;
    let page = b
        .store
        .call(|c| repo::messages::page(c, "a", None, 10))
        .await
        .unwrap();
    assert_eq!(page.iter().filter(|m| m.id == "dup-1").count(), 1);
}

#[tokio::test]
async fn typing_indicator_is_relayed_and_debounced() {
    let (a, mut b) = connected_pair().await;
    a.chat.set_typing("b", true).await.unwrap();
    a.chat.set_typing("b", true).await.unwrap(); // debounced
    a.chat.set_typing("b", false).await.unwrap();
    let mut seen = Vec::new();
    while seen.len() < 2 {
        seen.push(
            b.wait_for(|e| match e {
                CoreEvent::Typing { peer_id, active } if peer_id == "a" => Some(*active),
                _ => None,
            })
            .await,
        );
    }
    assert_eq!(seen, [true, false]);
}
