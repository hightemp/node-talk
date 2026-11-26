//! T-508: PeerManager merges discovery, sessions and storage; enforces
//! trust before any non-handshake traffic (rules mirror 0.1.9).
mod support;

use nodetalk_core::clock::{Clock, ManualClock};
use nodetalk_core::discovery::DiscoveryEvent;
use nodetalk_core::model::Trust;
use nodetalk_core::net::{HandshakeError, SessionConfig};
use nodetalk_core::peers::{
    Inbound, InboundEvent, PeerManager, PeerManagerConfig, PeerView, TrustReason,
};
use nodetalk_core::proto::v1::{Announce, Hello, Message};
use nodetalk_core::store::{Store, repo};
use nodetalk_core::{Core, CoreConfig, CoreEvent, CorePaths};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};
use tokio_util::sync::CancellationToken;

const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

struct Node {
    id: String,
    pm: PeerManager,
    port: u16,
    store: Store,
    discovery: mpsc::Sender<DiscoveryEvent>,
    inbound: mpsc::Receiver<Inbound>,
    events: broadcast::Receiver<CoreEvent>,
    clock: Arc<ManualClock>,
    cancel: CancellationToken,
    _dir: support::TempDir,
}

async fn node(id: &str, fingerprint: &str) -> Node {
    let dir = support::TempDir::new(&format!("nt-pm-{id}"));
    let core = Core::start(
        CoreConfig::default(),
        CorePaths::new(dir.path().join("d"), dir.path().join("dl")),
    )
    .await
    .unwrap();
    let store = Store::open(&dir.path().join("db.sqlite")).await.unwrap();
    let (local, local_rx) = watch::channel(Hello {
        proto: 1,
        peer_id: id.into(),
        fingerprint: fingerprint.into(),
        nick: format!("nick-{id}"),
        app_version: Some("1.0.0".into()),
        ..Hello::default()
    });
    std::mem::forget(local); // keep the watch alive for the test's lifetime
    let (discovery, discovery_rx) = mpsc::channel(64);
    let (inbound_tx, inbound) = mpsc::channel(64);
    let clock = Arc::new(ManualClock::new(1_000));
    let cancel = CancellationToken::new();
    let config = PeerManagerConfig {
        listen: SocketAddr::new(LOCALHOST, 0),
        session: SessionConfig {
            handshake_timeout: Duration::from_secs(2),
            ..SessionConfig::default()
        },
        peer_timeout_secs: 20,
        sweep_interval: Duration::from_millis(50),
    };
    let events = core.subscribe();
    let (pm, port) = PeerManager::start(
        config,
        core.clone(),
        store.clone(),
        local_rx,
        clock.clone(),
        discovery_rx,
        inbound_tx,
        cancel.clone(),
    )
    .await
    .unwrap();
    Node {
        id: id.into(),
        pm,
        port,
        store,
        discovery,
        inbound,
        events,
        clock,
        cancel,
        _dir: dir,
    }
}

fn announce_of(n: &Node, fingerprint: &str) -> DiscoveryEvent {
    DiscoveryEvent::Announced {
        announce: Announce {
            proto: 1,
            peer_id: n.id.clone(),
            fingerprint: fingerprint.into(),
            nick: format!("nick-{}", n.id),
            tcp_port: n.port,
            ts: 1_000,
            app_version: None,
            ..Announce::default()
        },
        from: LOCALHOST,
    }
}

async fn wait_for<T>(
    rx: &mut broadcast::Receiver<CoreEvent>,
    mut f: impl FnMut(&CoreEvent) -> Option<T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(v) = f(&rx.recv().await.expect("bus open")) {
                return v;
            }
        }
    })
    .await
    .expect("expected event within 3 s")
}

async fn wait_peer(
    rx: &mut broadcast::Receiver<CoreEvent>,
    id: &str,
    pred: impl Fn(&PeerView) -> bool,
) -> PeerView {
    wait_for(rx, |e| match e {
        CoreEvent::PeerUpdated { peer } if peer.peer.id == id && pred(peer) => Some(peer.clone()),
        _ => None,
    })
    .await
}

async fn next_inbound(rx: &mut mpsc::Receiver<Inbound>) -> Inbound {
    tokio::time::timeout(Duration::from_secs(3), rx.recv())
        .await
        .expect("inbound within 3 s")
        .unwrap()
}

/// a (smaller id) learns about b and connects; both trust each other.
async fn trusted_pair() -> (Node, Node) {
    let (mut a, mut b) = (node("a", "fa").await, node("b", "fb").await);
    a.discovery.send(announce_of(&b, "fb")).await.unwrap();
    wait_peer(&mut a.events, "b", |p| p.connected).await;
    wait_peer(&mut b.events, "a", |p| p.connected).await;
    a.pm.set_trust("b", Trust::Trusted).await.unwrap();
    b.pm.set_trust("a", Trust::Trusted).await.unwrap();
    (a, b)
}

#[tokio::test]
async fn smaller_peer_id_connects_and_both_sides_ask_for_trust() {
    let (mut a, mut b) = (node("a", "fa").await, node("b", "fb").await);
    a.discovery.send(announce_of(&b, "fb")).await.unwrap();

    let view = wait_peer(&mut a.events, "b", |p| p.connected).await;
    assert!(view.online);
    assert_eq!(view.peer.trust, Trust::Unknown);
    let reason = wait_for(&mut b.events, |e| match e {
        CoreEvent::TrustRequested { peer, reason } if peer.peer.id == "a" => Some(*reason),
        _ => None,
    })
    .await;
    assert_eq!(reason, TrustReason::New);
    let stored = b
        .store
        .call(|c| repo::peers::get(c, "a"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.fingerprint.as_str(), stored.nickname.as_str()),
        ("fa", "nick-a")
    );
    assert_eq!(stored.last_ip.as_deref(), Some("127.0.0.1"));
}

#[tokio::test]
async fn larger_peer_id_waits_for_the_other_side() {
    let (a, mut b) = (node("a", "fa").await, node("b", "fb").await);
    b.discovery.send(announce_of(&a, "fa")).await.unwrap();
    let view = wait_peer(&mut b.events, "a", |p| p.online).await;
    assert!(!view.connected);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !b.pm.get("a").await.unwrap().unwrap().connected,
        "b must not initiate"
    );
    drop(a);
}

#[tokio::test]
async fn traffic_flows_only_after_trust() {
    let (mut a, mut b) = (node("a", "fa").await, node("b", "fb").await);
    a.discovery.send(announce_of(&b, "fb")).await.unwrap();
    wait_peer(&mut a.events, "b", |p| p.connected).await;
    wait_peer(&mut b.events, "a", |p| p.connected).await;

    let to_b = a.pm.sender("b").await.unwrap().expect("session");
    to_b.send(Message::Typing { active: true }).await.unwrap(); // b does not trust a yet: dropped
    // Let it arrive (and be dropped) before trust is granted.
    tokio::time::sleep(Duration::from_millis(200)).await;
    b.pm.set_trust("a", Trust::Trusted).await.unwrap();
    assert!(
        matches!(
            next_inbound(&mut b.inbound).await.event,
            InboundEvent::SessionUp
        ),
        "up event on trust"
    );
    to_b.send(Message::Typing { active: false }).await.unwrap();
    let got = next_inbound(&mut b.inbound).await;
    assert_eq!(got.peer_id, "a");
    assert_eq!(
        got.event,
        InboundEvent::Message(Message::Typing { active: false })
    );
}

#[tokio::test]
async fn blocking_closes_the_session_and_rejects_reconnects() {
    let (mut a, b) = trusted_pair().await;
    b.pm.set_trust("a", Trust::Blocked).await.unwrap();
    wait_peer(&mut a.events, "b", |p| !p.connected).await;
    let err =
        a.pm.connect_manual(SocketAddr::new(LOCALHOST, b.port))
            .await
            .unwrap_err();
    assert!(
        matches!(err, nodetalk_core::peers::PeerError::Handshake(HandshakeError::Rejected(Some(ref r))) if r == "blocked"),
        "{err:?}"
    );
    assert!(!b.pm.get("a").await.unwrap().unwrap().connected);
}

#[tokio::test]
async fn changed_fingerprint_demotes_a_trusted_peer() {
    let (mut a, b) = trusted_pair().await;
    b.cancel.cancel();
    wait_peer(&mut a.events, "b", |p| !p.connected).await;

    let mut b2 = node("b", "fb-NEW").await;
    a.pm.connect_manual(SocketAddr::new(LOCALHOST, b2.port))
        .await
        .unwrap();
    let reason = wait_for(&mut a.events, |e| match e {
        CoreEvent::TrustRequested { peer, reason } if peer.peer.id == "b" => Some(*reason),
        _ => None,
    })
    .await;
    assert_eq!(reason, TrustReason::KeyChanged);
    let stored = a
        .store
        .call(|c| repo::peers::get(c, "b"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.trust, stored.fingerprint.as_str()),
        (Trust::Unknown, "fb-NEW")
    );
    let logged = a
        .store
        .call(|c| {
            repo::events::recent(
                c,
                &repo::events::Filter {
                    kind: Some("key_changed".into()),
                    ..Default::default()
                },
                5,
            )
        })
        .await
        .unwrap();
    assert_eq!(logged.len(), 1);
    b2.cancel.cancel();
    let _ = b2.events.try_recv();
}

#[tokio::test]
async fn presence_expires_and_bye_takes_peers_offline() {
    let (a, mut b) = (node("a", "fa").await, node("b", "fb").await);
    // b never initiates towards a, so presence is announce-only.
    b.discovery.send(announce_of(&a, "fa")).await.unwrap();
    wait_peer(&mut b.events, "a", |p| p.online).await;
    b.clock.advance(21);
    wait_peer(&mut b.events, "a", |p| !p.online).await;
    let lost = b
        .store
        .call(|c| {
            repo::events::recent(
                c,
                &repo::events::Filter {
                    kind: Some("peer_lost".into()),
                    ..Default::default()
                },
                5,
            )
        })
        .await
        .unwrap();
    assert_eq!(lost.len(), 1);

    b.discovery.send(announce_of(&a, "fa")).await.unwrap();
    wait_peer(&mut b.events, "a", |p| p.online).await;
    b.discovery
        .send(DiscoveryEvent::Bye {
            peer_id: "a".into(),
            from: LOCALHOST,
        })
        .await
        .unwrap();
    wait_peer(&mut b.events, "a", |p| !p.online).await;
    assert!(b.clock.now_secs() > 0);
    drop(a);
}

#[tokio::test]
async fn manual_connect_rename_and_listing() {
    let (a, b) = (node("a", "fa").await, node("b", "fb").await);
    let view =
        a.pm.connect_manual(SocketAddr::new(LOCALHOST, b.port))
            .await
            .unwrap();
    assert_eq!(view.peer.id, "b");
    assert!(view.connected);
    a.pm.rename("b", Some("Bob".into())).await.unwrap();
    let listed = a.pm.list().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].peer.shown_name(), "Bob");
    assert!(a.pm.set_trust("nobody", Trust::Trusted).await.is_err());
    drop(b);
}

#[tokio::test]
async fn session_loss_emits_session_down_to_services() {
    let (a, mut b) = trusted_pair().await;
    assert!(matches!(
        next_inbound(&mut b.inbound).await.event,
        InboundEvent::SessionUp
    ));
    a.cancel.cancel();
    loop {
        let ev = next_inbound(&mut b.inbound).await;
        if ev.event == InboundEvent::SessionDown {
            assert_eq!(ev.peer_id, "a");
            break;
        }
    }
}

#[tokio::test]
async fn pin_mute_and_remove_a_peer() {
    let (mut a, mut b) = trusted_pair().await;
    a.pm.set_flags("b", true, true).await.unwrap();
    wait_peer(&mut a.events, "b", |p| p.peer.pinned && p.peer.muted).await;
    let stored = a
        .store
        .call(|c| repo::peers::get(c, "b"))
        .await
        .unwrap()
        .unwrap();
    assert!(stored.pinned && stored.muted);
    assert!(a.pm.set_flags("nobody", true, false).await.is_err());

    a.pm.remove("b").await.unwrap();
    wait_for(&mut a.events, |e| {
        matches!(e, CoreEvent::PeerRemoved { peer_id } if peer_id == "b").then_some(())
    })
    .await;
    assert!(a.pm.list().await.unwrap().is_empty());
    assert!(a.pm.sender("b").await.unwrap().is_none());
    assert!(
        a.store
            .call(|c| repo::peers::get(c, "b"))
            .await
            .unwrap()
            .is_none()
    );
    // The other side sees the session end.
    wait_peer(&mut b.events, "a", |p| !p.connected).await;
    assert!(a.pm.remove("b").await.is_err());
}
