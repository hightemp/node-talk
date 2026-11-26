//! T-902: v2 sessions in the peer manager — keys are bound, a different
//! key re-asks for trust, v1 peers keep working, chat runs encrypted.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Peer, Trust};
use nodetalk_core::peers::TrustReason;
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::store::settings;
use std::sync::Arc;
use support::node::{self, START_TS};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

#[tokio::test]
async fn trusted_v1_peers_bind_their_key_on_the_first_v2_session() {
    let (ka, kb) = (keys(1), keys(2));
    let mut a = node::start_v2("a", &["b"], ka.clone()).await;
    let mut b = node::start_v2("b", &["a"], kb.clone()).await;
    a.discovery.send(b.announce()).await.unwrap();
    // The upgrade is logged just before the peer update is published.
    a.wait_for(|e| match e {
        CoreEvent::EventLogged { event } if event.kind == "proto_upgraded" => Some(()),
        _ => None,
    })
    .await;
    let seen_by_a = a.wait_peer("b", |p| p.connected).await;
    let seen_by_b = b.wait_peer("a", |p| p.connected).await;
    assert_eq!(seen_by_a.peer.pubkey, Some(hex::encode(kb.public)));
    assert_eq!(seen_by_a.peer.proto_max, 2);
    assert_eq!(seen_by_a.peer.trust, Trust::Trusted, "TOFU keeps trust");
    assert!(seen_by_a.encrypted && seen_by_b.encrypted);
    // T-904: both advertise the same caps; usable ones need encryption.
    // Both run this build: everything it implements is usable.
    assert_eq!(seen_by_a.shared_caps, nodetalk_core::proto::v2::caps::LOCAL);
    assert!(a.peers.supports("b", "reply").await.unwrap());
    assert!(
        !a.peers.supports("b", "future_cap").await.unwrap(),
        "only caps both sides list"
    );
    assert!(!a.peers.supports("nobody", "noise").await.unwrap());
    assert_eq!(seen_by_b.peer.pubkey, Some(hex::encode(ka.public)));
    // Chat works over the encrypted session.
    let sent = a.chat.send_text("b", "over noise").await.unwrap();
    b.wait_for(|e| match e {
        CoreEvent::MessageUpserted { message } if message.id == sent.id => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn a_different_key_for_a_bound_peer_asks_for_trust_again() {
    let ka = keys(1);
    let a = node::start_v2("a", &["b"], ka.clone()).await;
    // b trusts a, but with another bound key.
    let stale = Peer {
        id: "a".into(),
        fingerprint: "fp-a".into(),
        nickname: "nick-a".into(),
        trust: Trust::Trusted,
        created_at: START_TS,
        pubkey: Some(hex::encode(keys(9).public)),
        proto_max: 2,
        ..Peer::default()
    };
    let mut b = node::start_v2_seeded("b", &[], keys(2), vec![stale]).await;
    a.discovery.send(b.announce()).await.unwrap();
    b.wait_for(|e| match e {
        CoreEvent::EventLogged { event } if event.kind == "key_changed" => Some(()),
        _ => None,
    })
    .await;
    let (peer, reason) = b
        .wait_for(|e| match e {
            CoreEvent::TrustRequested { peer, reason } if peer.peer.id == "a" => {
                Some((peer.clone(), *reason))
            }
            _ => None,
        })
        .await;
    assert_eq!(reason, TrustReason::KeyChanged);
    assert_eq!(peer.peer.trust, Trust::Unknown);
    assert_eq!(
        peer.peer.pubkey,
        Some(hex::encode(ka.public)),
        "new key awaits trust"
    );
}

#[tokio::test]
async fn v1_peers_still_connect_to_a_v2_node() {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start("b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    let seen = a.wait_peer("b", |p| p.connected).await;
    assert_eq!(seen.peer.pubkey, None);
    assert_eq!(seen.peer.proto_max, 1);
    assert!(!seen.encrypted);
    assert!(seen.shared_caps.is_empty(), "no v2 features with a v1 peer");
    let sent = a.chat.send_text("b", "plain").await.unwrap();
    b.wait_for(|e| match e {
        CoreEvent::MessageUpserted { message } if message.id == sent.id => Some(()),
        _ => None,
    })
    .await;
}

/// `a` as b knows it: trusted, with a bound key.
fn bound_a() -> Peer {
    Peer {
        id: "a".into(),
        fingerprint: "fp-a".into(),
        nickname: "nick-a".into(),
        trust: Trust::Trusted,
        created_at: START_TS,
        pubkey: Some(hex::encode(keys(1).public)),
        proto_max: 2,
        ..Peer::default()
    }
}

async fn downgrade_logged(n: &mut support::node::TestNode) {
    n.wait_for(|e| match e {
        CoreEvent::EventLogged { event } if event.kind == "downgrade_rejected" => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn a_bound_peer_coming_back_as_v1_is_refused_until_allowed() {
    // a went back to a v1-only build; b remembers its key.
    let mut a = node::start("a", &["b"]).await;
    let mut b = node::start_v2_seeded("b", &[], keys(2), vec![bound_a()]).await;
    a.discovery.send(b.announce()).await.unwrap();
    downgrade_logged(&mut b).await;
    let refused = b.wait_peer("a", |p| p.downgrade_rejected).await;
    assert!(!refused.connected);
    assert_eq!(refused.peer.trust, Trust::Trusted, "trust is untouched");

    b.peers.set_allow_downgrade("a", true).await.unwrap();
    let allowed = b.wait_peer("a", |p| !p.downgrade_rejected).await;
    assert!(allowed.peer.allow_downgrade);
    // a backs off after the refusal; let that pass, then it dials again.
    a.clock.advance(3600);
    a.discovery.send(b.announce()).await.unwrap();
    let up = b.wait_peer("a", |p| p.connected).await;
    assert!(!up.encrypted, "the allowed session is plain v1");
    assert!(
        up.shared_caps.is_empty(),
        "a downgraded session has no v2 features"
    );
    assert_eq!(
        up.peer.pubkey,
        Some(hex::encode(keys(1).public)),
        "binding kept"
    );
    let _ = a.wait_peer("b", |p| p.connected).await;
}

#[tokio::test]
async fn dialling_a_bound_peer_that_answers_v1_is_refused_too() {
    // The lower peer id dials, so here the v2 node is "a" and remembers
    // a key for "b", which answers as v1.
    let bound_b = Peer {
        id: "b".into(),
        fingerprint: "fp-b".into(),
        nickname: "nick-b".into(),
        trust: Trust::Trusted,
        created_at: START_TS,
        pubkey: Some(hex::encode(keys(2).public)),
        proto_max: 2,
        ..Peer::default()
    };
    let mut a = node::start_v2_seeded("a", &[], keys(1), vec![bound_b]).await;
    let b = node::start("b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    downgrade_logged(&mut a).await;
    let refused = a.wait_peer("b", |p| p.downgrade_rejected).await;
    assert!(!refused.connected);
}

#[tokio::test]
async fn the_ask_policy_asks_before_trusting_an_upgraded_peer() {
    let mut a = node::start_v2("a", &["b"], keys(1)).await;
    let mut b = node::start_v2("b", &["a"], keys(2)).await;
    b.store
        .call(|c| settings::set(c, &settings::TRUST_V1_UPGRADE, &"ask".to_owned()))
        .await
        .unwrap();
    a.discovery.send(b.announce()).await.unwrap();
    let (peer, reason) = b
        .wait_for(|e| match e {
            CoreEvent::TrustRequested { peer, reason } if peer.peer.id == "a" => {
                Some((peer.clone(), *reason))
            }
            _ => None,
        })
        .await;
    assert_eq!(reason, TrustReason::Upgraded);
    assert_eq!(peer.peer.trust, Trust::Unknown);
    assert_eq!(peer.peer.pubkey, Some(hex::encode(keys(1).public)));
    // a kept the default policy and trusts b's new key.
    let seen = a.wait_peer("b", |p| p.connected).await;
    assert_eq!(seen.peer.trust, Trust::Trusted);
}

#[tokio::test]
async fn announces_carry_and_update_caps_and_platform() {
    use nodetalk_core::discovery::DiscoveryEvent;
    use nodetalk_core::proto::v1::Announce;
    let mut a = node::start_v2("a", &[], keys(1)).await;
    let announce = |caps: &[&str]| DiscoveryEvent::Announced {
        announce: Announce {
            proto: 1,
            peer_id: "z".into(),
            fingerprint: "fp-z".into(),
            nick: "zed".into(),
            tcp_port: 1,
            proto_max: Some(2),
            platform: Some("android".into()),
            caps: Some(caps.iter().map(|c| (*c).to_owned()).collect()),
            ..Announce::default()
        },
        from: node::LOCALHOST,
    };
    a.discovery.send(announce(&["noise"])).await.unwrap();
    let first = a.wait_peer("z", |p| !p.peer.caps.is_empty()).await;
    assert_eq!(first.peer.platform.as_deref(), Some("android"));
    assert!(
        first.shared_caps.is_empty(),
        "no key bound yet: nothing usable"
    );
    a.discovery
        .send(announce(&["noise", "reply"]))
        .await
        .unwrap();
    let updated = a.wait_peer("z", |p| p.peer.caps.len() == 2).await;
    assert_eq!(updated.peer.caps, vec!["noise", "reply"]);
}
