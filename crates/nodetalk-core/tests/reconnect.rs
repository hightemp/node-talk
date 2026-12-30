//! T-B06: peers are dialled again from their last address, without LAN
//! announces (discovery off or blocked), after either side restarts.
mod support;

use nodetalk_core::model::{Peer, Trust};
use std::time::Duration;
use support::node::{self, LOCALHOST, START_TS, TestNode};

/// Polls `f` until it is true; panics naming `what` after 10 s.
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

async fn connected(n: &TestNode, peer: &str) -> bool {
    n.peers
        .list()
        .await
        .unwrap()
        .into_iter()
        .any(|p| p.peer.id == peer && p.connected)
}

fn free_port() -> u16 {
    std::net::TcpListener::bind((LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A trusted peer known at `port` (as after an earlier session).
fn known(id: &str, port: u16) -> Peer {
    Peer {
        id: id.into(),
        fingerprint: format!("fp-{id}"),
        nickname: format!("nick-{id}"),
        trust: Trust::Trusted,
        last_ip: Some(LOCALHOST.to_string()),
        last_port: Some(port),
        created_at: START_TS,
        ..Peer::default()
    }
}

#[tokio::test]
async fn a_restarted_node_dials_the_peers_it_added_by_ip() {
    // `z` dials although its id is the higher one: nobody announces, so
    // the tie-break that leaves dialling to the lower id does not apply.
    let a = node::start("a", &["z"]).await;
    let z_root = support::TempDir::new("nt-redial-z");
    let z = node::start_in(z_root.path(), "z", &["a"]).await;
    z.peers
        .connect_manual(std::net::SocketAddr::new(LOCALHOST, a.port))
        .await
        .unwrap();
    until("z connects to a", || connected(&z, "a")).await;
    z.shutdown().await;
    drop(z);

    let z2 = node::start_in(z_root.path(), "z", &["a"]).await;
    until("z connects again after its restart", || connected(&z2, "a")).await;
    until("a sees z again", || connected(&a, "z")).await;
}

#[tokio::test]
async fn a_peer_that_comes_back_is_dialled_again() {
    let a_root = support::TempDir::new("nt-redial-a");
    let port = free_port();
    let a = node::start_on(a_root.path(), "a", &["z"], Vec::new(), port).await;
    let z = node::start("z", &["a"]).await;
    z.peers
        .connect_manual(std::net::SocketAddr::new(LOCALHOST, port))
        .await
        .unwrap();
    until("z connects to a", || connected(&z, "a")).await;
    a.shutdown().await;
    drop(a);
    until("z notices a is gone", || async {
        !connected(&z, "a").await
    })
    .await;

    let a2 = node::start_on(a_root.path(), "a", &["z"], Vec::new(), port).await;
    // Past any backoff after the failed attempts while a was away.
    z.clock.advance(120);
    until("z dials a again", || connected(&z, "a")).await;
    until("a sees z again", || connected(&a2, "z")).await;
}

#[tokio::test]
async fn two_peers_dialling_each_other_keep_one_session() {
    let (pa, pz) = (free_port(), free_port());
    let (ra, rz) = (
        support::TempDir::new("nt-redial-both-a"),
        support::TempDir::new("nt-redial-both-z"),
    );
    let (a, mut z) = tokio::join!(
        node::start_on(ra.path(), "a", &[], vec![known("z", pz)], pa),
        node::start_on(rz.path(), "z", &[], vec![known("a", pa)], pz),
    );
    until("a and z connect", || async {
        connected(&a, "z").await && connected(&z, "a").await
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(connected(&a, "z").await && connected(&z, "a").await);
    // The session both kept carries messages.
    a.chat.send_text("z", "hello").await.unwrap();
    z.wait_for(|e| match e {
        nodetalk_core::CoreEvent::MessageUpserted { message } if message.body == "hello" => {
            Some(())
        }
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn last_seen_is_when_the_session_ended() {
    // T-1607: it stayed at the start of the session ("5 minutes ago" for
    // a peer gone a moment ago).
    let mut a = node::start("a", &["b"]).await;
    let mut b = node::start("b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected).await;
    b.wait_peer("a", |p| p.connected).await;
    a.clock.advance(300);
    b.shutdown().await;
    let gone = a.wait_peer("b", |p| !p.connected).await;
    assert_eq!(gone.peer.last_seen, Some(START_TS + 300));
    let stored = a.peers.get("b").await.unwrap().unwrap();
    assert_eq!(stored.peer.last_seen, Some(START_TS + 300));
    a.shutdown().await;
}
