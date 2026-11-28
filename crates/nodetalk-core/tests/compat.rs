//! T-1003: the v1 compatibility switch (`compat.v1_enabled`, PRD FR-X3).
//! Off: a v1 hello gets `bye{reason:"proto_unsupported"}`, nobody dials a
//! v1 peer, v1 peers are "outdated" and cannot be messaged, and their
//! queue waits. On (the default): v1 peers work as before.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::MessageStatus;
use nodetalk_core::net::{HandshakeError, Session, SessionConfig};
use nodetalk_core::proto::v1::Hello;
use nodetalk_core::proto::v2::StaticKeys;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use support::node::{self, LOCALHOST};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

fn v1_hello(id: &str) -> Hello {
    Hello {
        proto: 1,
        peer_id: id.into(),
        fingerprint: format!("fp-{id}"),
        nick: format!("nick-{id}"),
        app_version: Some("0.1.9".into()),
        ..Hello::default()
    }
}

#[tokio::test]
async fn with_compat_off_a_v1_hello_is_refused_as_unsupported() {
    let b = node::start_v2("b", &["a"], keys(2)).await;
    b.set_v1_enabled(false).await;
    let addr = SocketAddr::new(LOCALHOST, b.port);
    let refused = Session::connect(addr, v1_hello("a"), SessionConfig::default()).await;
    match refused {
        Err(HandshakeError::Rejected(reason)) => {
            assert_eq!(reason.as_deref(), Some("proto_unsupported"));
        }
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
    let view = b.peers.get("a").await.unwrap().unwrap();
    assert!(view.outdated, "a v1 peer is shown as outdated");
    assert!(!view.connected);

    // With compatibility back on, the same hello is welcome.
    b.set_v1_enabled(true).await;
    let session = Session::connect(addr, v1_hello("a"), SessionConfig::default())
        .await
        .expect("v1 accepted again");
    assert!(!session.is_encrypted());
    assert!(!b.peers.get("a").await.unwrap().unwrap().outdated);
}

#[tokio::test]
async fn with_compat_off_v1_peers_are_not_dialled_but_v2_peers_are() {
    // "a" has the lower id and dials.
    let mut a = node::start_v2("a", &["b", "c"], keys(1)).await;
    a.set_v1_enabled(false).await;
    let b = node::start("b", &["a"]).await;
    let mut c = node::start_v2("c", &["a"], keys(3)).await;
    c.set_v1_enabled(false).await;

    a.discovery.send(b.announce()).await.unwrap();
    let old = a.wait_peer("b", |p| p.online).await;
    assert!(old.outdated);
    a.discovery.send(c.announce()).await.unwrap();
    let up = a.wait_peer("c", |p| p.connected).await;
    assert!(up.encrypted && !up.outdated, "v2 works without compat");
    c.wait_peer("a", |p| p.connected).await;

    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !a.peers.get("b").await.unwrap().unwrap().connected,
        "no outgoing v1 session"
    );
}

#[tokio::test]
async fn turning_compat_off_ends_live_v1_sessions_and_pauses_their_queue() {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start("b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    let live = a.wait_peer("b", |p| p.connected).await;
    assert!(!live.outdated, "compat is on by default");

    a.set_v1_enabled(false).await;
    let gone = a.wait_peer("b", |p| !p.connected).await;
    assert!(gone.outdated);
    b.wait_peer("a", |p| !p.connected).await;

    // Outdated peers cannot be messaged or sent files.
    assert!(a.chat.send_text("b", "hello?").await.is_err());
    let file = a.downloads.join("note.txt");
    std::fs::create_dir_all(&a.downloads).unwrap();
    std::fs::write(&file, b"x").unwrap();
    assert!(a.transfers.send_file("b", &file).await.is_err());

    // A message queued before the switch stays queued.
    a.set_v1_enabled(true).await;
    let queued = a.chat.send_text("b", "later").await;
    let queued = match queued {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    a.set_v1_enabled(false).await;
    let page = a.chat_page("b").await;
    let kept = page.iter().find(|m| m.id == queued.id).unwrap();
    assert_eq!(kept.status, MessageStatus::Queued);

    // Back on: the v1 peer reconnects and the queue is delivered.
    a.set_v1_enabled(true).await;
    a.clock.advance(3600);
    a.discovery.send(b.announce()).await.unwrap();
    b.wait_for(|e| match e {
        CoreEvent::MessageUpserted { message } if message.id == queued.id => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn the_setting_applies_at_once_through_the_api() {
    use nodetalk_core::CorePaths;
    use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
    let dir = support::TempDir::new("nt-compat-api");
    let node = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::new(LOCALHOST, 0)),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(dir.path().join("d"), dir.path().join("dl")))
    })
    .await
    .unwrap();
    let addr = SocketAddr::new(LOCALHOST, node.tcp_port());
    let session = Session::connect(addr, v1_hello("old"), SessionConfig::default())
        .await
        .expect("v1 welcome by default");
    let mut events = node.subscribe();
    node.set_setting("compat.v1_enabled", "0").await.unwrap();
    let outdated = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(CoreEvent::PeerUpdated { peer }) = events.recv().await
                && peer.peer.id == "old"
                && peer.outdated
                && !peer.connected
            {
                break;
            }
        }
    })
    .await;
    assert!(
        outdated.is_ok(),
        "the v1 session ends and the peer is outdated"
    );
    drop(session);
    node.shutdown().await;
}
