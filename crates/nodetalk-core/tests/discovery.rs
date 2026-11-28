//! T-506: UDP discovery between two services on loopback. Destinations are
//! explicit unicast addresses so the test does not depend on the host's
//! broadcast/multicast routing (covered by the ignored LAN test).
use nodetalk_core::discovery::{Discovery, DiscoveryConfig, DiscoveryEvent, Targets};
use nodetalk_core::proto::v1::Announce;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn announce(peer: &str, nick: &str) -> Announce {
    Announce {
        proto: 1,
        peer_id: peer.into(),
        fingerprint: format!("fp-{peer}"),
        nick: nick.into(),
        tcp_port: 45_823,
        ts: 0,
        app_version: Some("1.0.0".into()),
        ..Announce::default()
    }
}

struct Node {
    discovery: Discovery,
    events: mpsc::Receiver<DiscoveryEvent>,
    announce: watch::Sender<Announce>,
    cancel: CancellationToken,
}

async fn node(peer: &str, interval: Duration) -> Node {
    let (announce, rx) = watch::channel(announce(peer, peer));
    let (tx, events) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let config = DiscoveryConfig {
        listen_port: 0,
        multicast: None,
        targets: Targets::Explicit(vec![]),
        interval,
    };
    let discovery = Discovery::start(config, rx, tx, cancel.clone())
        .await
        .unwrap();
    Node {
        discovery,
        events,
        announce,
        cancel,
    }
}

fn addr(n: &Node) -> SocketAddr {
    SocketAddr::new(LOCALHOST, n.discovery.local_port())
}

async fn next(rx: &mut mpsc::Receiver<DiscoveryEvent>) -> DiscoveryEvent {
    tokio::time::timeout(Duration::from_secs(3), rx.recv())
        .await
        .expect("event within 3 s")
        .expect("open")
}

#[tokio::test]
async fn nodes_hear_each_other_and_ignore_themselves() {
    let a = node("a", Duration::from_millis(100)).await;
    let mut b = node("b", Duration::from_millis(100)).await;
    a.discovery.set_targets(vec![addr(&b), addr(&a)]);
    b.discovery.set_targets(vec![addr(&a), addr(&b)]);

    match next(&mut b.events).await {
        DiscoveryEvent::Announced { announce, from } => {
            assert_eq!(announce.peer_id, "a");
            assert_eq!(announce.nick, "a");
            assert!(
                announce.ts > 1_700_000_000,
                "timestamp filled in at send time"
            );
            assert_eq!(from, LOCALHOST);
        }
        other => panic!("unexpected {other:?}"),
    }
    // Over several intervals b only ever hears a, never itself.
    for _ in 0..3 {
        match next(&mut b.events).await {
            DiscoveryEvent::Announced { announce, .. } => assert_eq!(announce.peer_id, "a"),
            other => panic!("unexpected {other:?}"),
        }
    }
    a.cancel.cancel();
    b.cancel.cancel();
}

#[tokio::test]
async fn stopping_sends_bye() {
    let a = node("a", Duration::from_secs(3600)).await;
    let mut b = node("b", Duration::from_secs(3600)).await;
    a.discovery.set_targets(vec![addr(&b)]);
    a.discovery.announce_now();
    assert!(matches!(
        next(&mut b.events).await,
        DiscoveryEvent::Announced { .. }
    ));
    a.cancel.cancel();
    a.discovery.stopped().await;
    // A repeated announce (startup + announce_now) may still be in flight.
    loop {
        match next(&mut b.events).await {
            DiscoveryEvent::Announced { .. } => continue,
            DiscoveryEvent::Bye { peer_id, from } => {
                assert_eq!((peer_id.as_str(), from), ("a", LOCALHOST));
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    b.cancel.cancel();
}

#[tokio::test]
async fn announce_now_sends_the_latest_profile() {
    let a = node("a", Duration::from_secs(3600)).await;
    let mut b = node("b", Duration::from_secs(3600)).await;
    a.discovery.set_targets(vec![addr(&b)]);
    a.announce.send_modify(|ann| ann.nick = "alice".into());
    a.discovery.announce_now();
    match next(&mut b.events).await {
        DiscoveryEvent::Announced { announce, .. } => assert_eq!(announce.nick, "alice"),
        other => panic!("unexpected {other:?}"),
    }
    a.cancel.cancel();
    b.cancel.cancel();
}

#[tokio::test]
async fn malformed_datagrams_are_ignored() {
    let a = node("a", Duration::from_secs(3600)).await;
    let mut b = node("b", Duration::from_secs(3600)).await;
    let raw = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    for junk in [
        &b"not json"[..],
        br#"{"type":"announce","peer_id":"x"}"#,
        &[0xff; 2000],
    ] {
        raw.send_to(junk, addr(&b)).await.unwrap();
    }
    a.discovery.set_targets(vec![addr(&b)]);
    a.discovery.announce_now();
    match next(&mut b.events).await {
        DiscoveryEvent::Announced { announce, .. } => assert_eq!(announce.peer_id, "a"),
        other => panic!("unexpected {other:?}"),
    }
    a.cancel.cancel();
    b.cancel.cancel();
}

/// Real broadcast + multicast on the host network. Run manually:
/// `cargo test -p nodetalk-core --test discovery -- --ignored`
#[tokio::test]
#[ignore = "needs a LAN interface with broadcast/multicast"]
async fn lan_broadcast_and_multicast() {
    let (_ann, rx_a) = watch::channel(announce("lan-a", "a"));
    let (_bnn, rx_b) = watch::channel(announce("lan-b", "b"));
    let (tx_a, _events_a) = mpsc::channel(64);
    let (tx_b, mut events_b) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let lan = |port| DiscoveryConfig {
        listen_port: port,
        multicast: Some((Ipv4Addr::new(239, 255, 42, 99), port + 1)),
        targets: Targets::Lan {
            broadcast_port: port,
            multicast: (Ipv4Addr::new(239, 255, 42, 99), port + 1),
        },
        interval: Duration::from_millis(200),
    };
    let _a = Discovery::start(lan(46_821), rx_a, tx_a, cancel.clone())
        .await
        .unwrap();
    let _b = Discovery::start(lan(46_821), rx_b, tx_b, cancel.clone())
        .await
        .unwrap();
    let ev = next(&mut events_b).await;
    assert!(
        matches!(ev, DiscoveryEvent::Announced { ref announce, .. } if announce.peer_id == "lan-a"),
        "{ev:?}"
    );
    cancel.cancel();
}

#[tokio::test]
async fn another_node_with_our_identity_is_reported() {
    // T-1005: same peer_id (a copied database), another TCP port.
    let a = node("a", Duration::from_millis(100)).await;
    let mut twin = node("a", Duration::from_millis(100)).await;
    twin.announce.send_modify(|x| x.tcp_port = 45_900);
    a.discovery.set_targets(vec![addr(&twin), addr(&a)]);
    twin.discovery.set_targets(vec![addr(&twin)]);
    match next(&mut twin.events).await {
        DiscoveryEvent::Conflict { from, tcp_port } => {
            assert_eq!((from, tcp_port), (LOCALHOST, 45_823));
        }
        other => panic!("expected a conflict, got {other:?}"),
    }
    // Its own datagrams (same port, same key, local address) stay silent.
    tokio::time::sleep(Duration::from_millis(300)).await;
    while let Ok(e) = twin.events.try_recv() {
        assert!(
            matches!(
                e,
                DiscoveryEvent::Conflict {
                    tcp_port: 45_823,
                    ..
                }
            ),
            "{e:?}"
        );
    }
    a.cancel.cancel();
    twin.cancel.cancel();
}
