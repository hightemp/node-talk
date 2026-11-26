//! T-906: editing and deleting messages — v2 peers see the change, only
//! the author may change a message, older edits lose, v1 peers cannot
//! receive changes (unsent messages still change locally).
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::chat::ChatError;
use nodetalk_core::model::Message;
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

async fn stored(n: &TestNode, id: &str) -> Option<Message> {
    let id = id.to_owned();
    n.store
        .call(move |c| repo::messages::get(c, &id))
        .await
        .unwrap()
}

#[tokio::test]
async fn edits_and_deletes_reach_a_v2_peer() {
    let (a, mut b) = v2_pair().await;
    let sent = a.chat.send_text("b", "Lunch at 1").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;

    let edited = a.chat.edit(&sent.id, "Lunch at 2").await.unwrap();
    assert!(edited.edited_at.is_some());
    let seen = wait_message(&mut b, |m| m.id == sent.id && m.edited_at.is_some()).await;
    assert_eq!(seen.body, "Lunch at 2");

    a.chat.delete(&sent.id, true).await.unwrap();
    let gone = wait_message(&mut b, |m| m.id == sent.id && m.deleted_at.is_some()).await;
    assert_eq!(gone.body, "", "the text is wiped, a tombstone stays");
    assert!(stored(&a, &sent.id).await.unwrap().deleted_at.is_some());
}

#[tokio::test]
async fn only_the_author_changes_a_message_and_newer_edits_win() {
    let (mut a, mut b) = v2_pair().await;
    let sent = a.chat.send_text("b", "mine").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;
    // b cannot edit a's message through its own API…
    assert!(matches!(
        b.chat.edit(&sent.id, "hacked").await,
        Err(ChatError::NotChangeable(_))
    ));
    // …nor by sending a raw edit about a message a wrote.
    let to_a = b.peers.sender("a").await.unwrap().unwrap();
    to_a.send(Wire::MsgEdit {
        msg_id: sent.id.clone(),
        body: "hacked".into(),
        edited_ts: 99,
    })
    .await
    .unwrap();

    // Edits from the author: an older one after a newer one is ignored.
    let theirs = b.chat.send_text("a", "v1").await.unwrap();
    wait_message(&mut a, |m| m.id == theirs.id).await;
    for (body, ts) in [("v3", 300), ("v2", 200)] {
        to_a.send(Wire::MsgEdit {
            msg_id: theirs.id.clone(),
            body: body.into(),
            edited_ts: ts,
        })
        .await
        .unwrap();
    }
    wait_message(&mut a, |m| m.id == theirs.id && m.body == "v3").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(stored(&a, &theirs.id).await.unwrap().body, "v3");
    assert_eq!(stored(&a, &sent.id).await.unwrap().body, "mine");
}

#[tokio::test]
async fn v1_peers_cannot_receive_changes_but_unsent_messages_change_locally() {
    let (a, mut b) = connected_pair().await;
    let sent = a.chat.send_text("b", "hello").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;
    assert!(matches!(
        a.chat.edit(&sent.id, "hi").await,
        Err(ChatError::Unsupported { .. })
    ));
    assert!(matches!(
        a.chat.delete(&sent.id, true).await,
        Err(ChatError::Unsupported { .. })
    ));
    // A v1 peer's raw edit is ignored (plain sessions cannot rewrite).
    let to_b = a.peers.sender("b").await.unwrap().unwrap();
    to_b.send(Wire::MsgEdit {
        msg_id: sent.id.clone(),
        body: "x".into(),
        edited_ts: 5,
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(stored(&b, &sent.id).await.unwrap().body, "hello");

    // Offline: queued messages edit and delete locally.
    let mut c = node::start("c", &["d"]).await;
    let queued = c.chat.send_text("d", "draft").await.unwrap();
    let edited = c.chat.edit(&queued.id, "better").await.unwrap();
    assert_eq!((edited.body.as_str(), edited.edited_at), ("better", None));
    c.chat.delete(&queued.id, true).await.unwrap();
    c.wait_for(|e| match e {
        CoreEvent::MessageRemoved { msg_id, .. } if *msg_id == queued.id => Some(()),
        _ => None,
    })
    .await;
    assert!(stored(&c, &queued.id).await.is_none());
}

#[tokio::test]
async fn delete_for_me_removes_only_the_local_copy() {
    let (a, mut b) = connected_pair().await;
    let sent = a.chat.send_text("b", "keep?").await.unwrap();
    wait_message(&mut b, |m| m.id == sent.id).await;
    b.chat.delete(&sent.id, false).await.unwrap();
    b.wait_for(|e| match e {
        CoreEvent::MessageRemoved { msg_id, peer_id } if *msg_id == sent.id && peer_id == "a" => {
            Some(())
        }
        _ => None,
    })
    .await;
    assert!(stored(&b, &sent.id).await.is_none());
    assert!(stored(&a, &sent.id).await.is_some(), "the sender keeps it");
    assert!(matches!(
        b.chat.delete("nope", false).await,
        Err(ChatError::NotFound(_))
    ));
}
