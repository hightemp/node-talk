//! T-907: reactions — v2 peers see them, several per author, no
//! duplicates, removal, encrypted sessions only, limits.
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

fn emojis(m: &Message, author: &str) -> Vec<String> {
    m.reactions
        .iter()
        .filter(|r| r.author == author)
        .map(|r| r.emoji.clone())
        .collect()
}

#[tokio::test]
async fn reactions_travel_both_ways_and_can_be_removed() {
    let (mut a, mut b) = v2_pair().await;
    let msg = b.chat.send_text("a", "Lunch?").await.unwrap();
    wait_message(&mut a, |m| m.id == msg.id).await;

    let mine = a.chat.react(&msg.id, "👍", true).await.unwrap();
    assert_eq!(emojis(&mine, "self"), vec!["👍"]);
    a.chat.react(&msg.id, "🎉", true).await.unwrap();
    // Repeating is a no-op.
    a.chat.react(&msg.id, "👍", true).await.unwrap();
    let seen = wait_message(&mut b, |m| m.id == msg.id && m.reactions.len() == 2).await;
    assert_eq!(emojis(&seen, "a"), vec!["👍", "🎉"]);

    // b reacts on its own message too.
    b.chat.react(&msg.id, "👍", true).await.unwrap();
    let both = wait_message(&mut a, |m| m.id == msg.id && m.reactions.len() == 3).await;
    assert_eq!(emojis(&both, "b"), vec!["👍"]);

    a.chat.react(&msg.id, "👍", false).await.unwrap();
    let after = wait_message(&mut b, |m| m.id == msg.id && emojis(m, "a") == vec!["🎉"]).await;
    assert_eq!(emojis(&after, "self"), vec!["👍"]);
    // Pages carry reactions too.
    let page = b.chat_page("a").await;
    assert_eq!(page.last().unwrap().reactions.len(), 2);
}

#[tokio::test]
async fn reactions_are_validated_and_need_v2() {
    let (a, mut b) = connected_pair().await;
    let msg = a.chat.send_text("b", "hi").await.unwrap();
    wait_message(&mut b, |m| m.id == msg.id).await;
    assert!(matches!(
        b.chat.react(&msg.id, "👍", true).await,
        Err(ChatError::Unsupported { .. })
    ));
    assert!(matches!(
        b.chat.react(&msg.id, " ", true).await,
        Err(ChatError::BadEmoji)
    ));
    assert!(matches!(
        b.chat.react(&msg.id, &"x".repeat(65), true).await,
        Err(ChatError::BadEmoji)
    ));
    // The longest RGI emoji (35 bytes, T-1403) passes validation; only
    // the plain session refuses it.
    let kiss =
        "\u{1F469}\u{1F3FB}\u{200D}\u{2764}\u{FE0F}\u{200D}\u{1F48B}\u{200D}\u{1F468}\u{1F3FB}";
    assert_eq!(kiss.len(), 35);
    assert!(matches!(
        b.chat.react(&msg.id, kiss, true).await,
        Err(ChatError::Unsupported { .. })
    ));
    // A reaction over a plain v1 session is ignored.
    let to_b = a.peers.sender("b").await.unwrap().unwrap();
    to_b.send(Wire::Reaction {
        msg_id: msg.id.clone(),
        emoji: "👍".into(),
        op: "add".into(),
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let id = msg.id.clone();
    let stored = b
        .store
        .call(move |c| repo::messages::get(c, &id))
        .await
        .unwrap()
        .unwrap();
    assert!(stored.reactions.is_empty());
}

#[tokio::test]
async fn one_author_has_at_most_twenty_reactions_per_message() {
    let (mut a, b) = v2_pair().await;
    let msg = b.chat.send_text("a", "many").await.unwrap();
    wait_message(&mut a, |m| m.id == msg.id).await;
    let mut last = None;
    for i in 0..25 {
        last = Some(a.chat.react(&msg.id, &format!("e{i}"), true).await.unwrap());
    }
    assert_eq!(last.unwrap().reactions.len(), 20);
}
