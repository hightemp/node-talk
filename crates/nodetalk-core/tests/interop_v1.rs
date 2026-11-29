//! T-514 / T-1306: interoperability with NodeTalk 0.1.x without the Qt
//! sources. Two layers:
//!
//! - frozen bytes: frames produced by the real 0.1.9 codec
//!   (`tests/fixtures/v1`, see `proto_v1_golden.rs`) replayed against a
//!   full node over TCP;
//! - behavior: a full node against a node in protocol v1 mode
//!   (`NodeTalkConfig::proto_v1_only`, also `nodetalk-cli --proto 1`),
//!   which speaks exactly what 0.1.9 puts on the wire (golden-tested):
//!   chat, delivery acks, files both ways with pause and resume.
mod support;

use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::model::{Direction, MessageStatus, Transfer, TransferState, Trust};
use nodetalk_core::proto::v1::{Message, TextAckStatus};
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;

const TIMEOUT: Duration = Duration::from_secs(20);

async fn start_node(root: &Path, v1_only: bool) -> NodeTalk {
    NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        proto_v1_only: v1_only,
        ..NodeTalkConfig::new(CorePaths::new(root.join("d"), root.join("dl")))
    })
    .await
    .unwrap()
}

async fn wait_event<T>(
    rx: &mut broadcast::Receiver<CoreEvent>,
    mut f: impl FnMut(&CoreEvent) -> Option<T>,
) -> T {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            match rx.recv().await {
                Ok(e) => {
                    if let Some(v) = f(&e) {
                        return v;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(e) => panic!("{e}"),
            }
        }
    })
    .await
    .expect("core event in time")
}

async fn wait_transfer(
    rx: &mut broadcast::Receiver<CoreEvent>,
    pred: impl Fn(&Transfer) -> bool,
) -> Transfer {
    wait_event(rx, |e| match e {
        CoreEvent::TransferUpdated { transfer } if pred(transfer) => Some(transfer.clone()),
        _ => None,
    })
    .await
}

async fn wait_trust_request(rx: &mut broadcast::Receiver<CoreEvent>, id: &str) {
    wait_event(rx, |e| {
        matches!(e, CoreEvent::TrustRequested { peer, .. } if peer.peer.id == id).then_some(())
    })
    .await;
}

async fn wait_delivered(node: &NodeTalk, peer: &str, msg: &str) {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let page = node.messages(peer, None, 100).await.unwrap();
            if page
                .iter()
                .any(|m| m.id == msg && m.status == MessageStatus::Delivered)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("text_ack delivered");
}

fn pattern_file(dir: &Path, name: &str, len: usize) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(
        &p,
        (0..len)
            .map(|i| ((i * 31 + i / 97) % 256) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    p
}

async fn find_peer(node: &NodeTalk, id: &str) -> nodetalk_core::peers::PeerView {
    node.peers()
        .await
        .unwrap()
        .into_iter()
        .find(|v| v.peer.id == id)
        .expect("known peer")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(support::fixtures_dir().join("v1").join(name)).unwrap()
}

async fn read_frame(raw: &mut tokio::net::TcpStream) -> Vec<u8> {
    // u32 payload length, u8 kind (1 = JSON), payload.
    let mut head = [0u8; 5];
    raw.read_exact(&mut head).await.unwrap();
    assert_eq!(head[4], 1, "JSON frame");
    let mut body = vec![0u8; u32::from_be_bytes(head[..4].try_into().unwrap()) as usize];
    raw.read_exact(&mut body).await.unwrap();
    body
}

#[tokio::test]
async fn a_full_node_answers_frozen_0_1_9_frames() {
    let root = support::TempDir::new("nt-v1-bytes");
    let me = start_node(root.path(), false).await;
    let mut events = me.subscribe();
    let mut raw = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, me.tcp_port()))
        .await
        .unwrap();
    raw.write_all(&fixture("hello.frame")).await.unwrap();
    let Message::HelloAck(ack) = Message::from_json(&read_frame(&mut raw).await).unwrap() else {
        panic!("hello_ack expected");
    };
    // 0.1.9 offered no upgrade: the answer stays plain v1.
    assert_eq!((ack.proto, ack.upgrade), (1, None));

    let alice = "550e8400-e29b-41d4-a716-446655440000";
    wait_trust_request(&mut events, alice).await;
    let view = find_peer(&me, alice).await;
    assert_eq!(view.peer.nickname, "alice@laptop");
    assert_eq!(view.peer.app_version.as_deref(), Some("0.1.9"));
    assert!(!view.encrypted && view.shared_caps.is_empty());
    me.set_trust(alice, Trust::Trusted).await.unwrap();

    raw.write_all(&fixture("text.frame")).await.unwrap();
    let received = wait_event(&mut events, |e| match e {
        CoreEvent::MessageUpserted { message } if message.direction == Direction::Incoming => {
            Some(message.clone())
        }
        _ => None,
    })
    .await;
    assert_eq!(received.body, "hi");
    let ack = Message::from_json(&read_frame(&mut raw).await).unwrap();
    assert_eq!(
        ack,
        Message::TextAck {
            msg_id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f".into(),
            status: TextAckStatus::Delivered,
        }
    );
    me.shutdown().await;
}

#[tokio::test]
async fn a_v1_peer_chats_and_sends_files_both_ways() {
    let root = support::TempDir::new("nt-v1-me");
    let old_root = support::TempDir::new("nt-v1-old");
    let me = start_node(root.path(), false).await;
    let old = start_node(old_root.path(), true).await;
    let mut events = me.subscribe();
    let mut old_events = old.subscribe();

    // The 0.1.x side dials, like the Qt app found by discovery would.
    let view = old
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, me.tcp_port())))
        .await
        .unwrap();
    let me_id = view.peer.id.clone();
    assert!(!view.encrypted, "a v1 peer never upgrades");
    let old_id = old.identity().peer_id;
    wait_trust_request(&mut events, &old_id).await;
    let seen = find_peer(&me, &old_id).await;
    assert_eq!(seen.peer.app_version.as_deref(), Some("0.1.9"));
    assert_eq!(
        (seen.peer.proto_max, seen.peer.pubkey.as_deref()),
        (1, None)
    );
    assert!(seen.peer.caps.is_empty() && !seen.encrypted);
    me.set_trust(&old_id, Trust::Trusted).await.unwrap();
    old.set_trust(&me_id, Trust::Trusted).await.unwrap();

    // Text both ways, each acknowledged as delivered.
    let ping = me.send_text(&old_id, "ping").await.unwrap();
    wait_event(&mut old_events, |e| {
        matches!(e, CoreEvent::MessageUpserted { message } if message.body == "ping").then_some(())
    })
    .await;
    wait_delivered(&me, &old_id, &ping.id).await;
    let pong = old.send_text(&me_id, "pong").await.unwrap();
    wait_delivered(&old, &me_id, &pong.id).await;

    // 1.0 -> 0.1.x
    let up = pattern_file(root.path(), "to-old.bin", 300_000);
    let out = me.send_file(&old_id, &up).await.unwrap();
    let offer = wait_transfer(&mut old_events, |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Pending
    })
    .await;
    old.accept_file(&offer.id, None).await.unwrap();
    wait_transfer(&mut events, |t| {
        t.id == out.id && t.state == TransferState::Done
    })
    .await;
    let landed = wait_transfer(&mut old_events, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(
        std::fs::read(&landed.local_path).unwrap(),
        std::fs::read(&up).unwrap()
    );

    // 0.1.x -> 1.0, with pause and resume driven by our receiver.
    let down = pattern_file(old_root.path(), "from-old.bin", 2 * 1024 * 1024);
    old.send_file(&me_id, &down).await.unwrap();
    let offer = wait_transfer(&mut events, |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Pending
    })
    .await;
    assert_eq!(
        (offer.file_name.as_str(), offer.file_size),
        ("from-old.bin", 2 * 1024 * 1024)
    );
    me.accept_file(&offer.id, None).await.unwrap();
    wait_transfer(&mut events, |t| t.id == offer.id && t.bytes_done > 0).await;
    me.pause_transfer(&offer.id).await.unwrap();
    wait_transfer(&mut events, |t| {
        t.id == offer.id && t.state == TransferState::Paused
    })
    .await;
    me.resume_transfer(&offer.id).await.unwrap();
    let done = wait_transfer(&mut events, |t| {
        t.id == offer.id && t.state == TransferState::Done
    })
    .await;
    assert_eq!(
        std::fs::read(&done.local_path).unwrap(),
        std::fs::read(&down).unwrap()
    );
    me.shutdown().await;
    old.shutdown().await;
}

#[tokio::test]
async fn a_full_node_dials_a_v1_peer() {
    let root = support::TempDir::new("nt-v1-dial");
    let old_root = support::TempDir::new("nt-v1-dial-old");
    let me = start_node(root.path(), false).await;
    let old = start_node(old_root.path(), true).await;
    let view = me
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, old.tcp_port())))
        .await
        .unwrap();
    assert_eq!(view.peer.id, old.identity().peer_id);
    assert_eq!(view.peer.app_version.as_deref(), Some("0.1.9"));
    assert!(!view.encrypted && view.shared_caps.is_empty());
    me.shutdown().await;
    old.shutdown().await;
}

fn json_keys(payload: &[u8]) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(payload).unwrap();
    let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn a_v1_peer_answers_with_the_fields_0_1_9_sends() {
    let root = support::TempDir::new("nt-v1-fields");
    let old = start_node(root.path(), true).await;
    let mut raw = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, old.tcp_port()))
        .await
        .unwrap();
    raw.write_all(&fixture("hello.frame")).await.unwrap();
    let ack = read_frame(&mut raw).await;
    let frozen = fixture("hello_ack.frame");
    assert_eq!(json_keys(&ack), json_keys(&frozen[5..]));
    old.shutdown().await;
}
