//! T-514: interoperability with the real NodeTalk 0.1.9 (Qt) networking
//! stack, driven through `legacy/qt/tools/qt_peer.cpp`.
//!
//!   cmake -S legacy/qt -B legacy/qt/build -DNODETALK_BUILD_TOOLS=ON
//!   cmake --build legacy/qt/build --target qt_peer
//!   NODETALK_QT_PEER=legacy/qt/build/qt_peer \
//!     cargo test -p nodetalk-core --test interop_qt -- --ignored
mod support;

use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::model::{Direction, MessageStatus, Transfer, TransferState, Trust};
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, mpsc};

const TIMEOUT: Duration = Duration::from_secs(20);

struct QtPeer {
    _child: Child,
    peer_id: String,
    port: u16,
    lines: mpsc::Receiver<serde_json::Value>,
    dir: support::TempDir,
}

async fn spawn_qt(connect: Option<u16>) -> QtPeer {
    let bin =
        std::env::var("NODETALK_QT_PEER").expect("set NODETALK_QT_PEER to the qt_peer binary");
    let dir = support::TempDir::new("nt-qt-peer");
    let mut cmd = Command::new(bin);
    cmd.arg(dir.path())
        .args(["--chunk", "4096"])
        .env("QT_QPA_PLATFORM", "offscreen");
    if let Some(port) = connect {
        cmd.args(["--connect", &format!("127.0.0.1:{port}")]);
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn qt_peer");
    let mut reader = BufReader::new(child.stdout.take().unwrap()).lines();
    let (tx, mut lines) = mpsc::channel(1024);
    tokio::spawn(async move {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                let _ = tx.send(v).await;
            }
        }
    });
    let ready = tokio::time::timeout(TIMEOUT, lines.recv())
        .await
        .expect("qt_peer ready")
        .unwrap();
    assert_eq!(ready["kind"], "ready", "{ready}");
    QtPeer {
        _child: child,
        peer_id: ready["peer_id"].as_str().unwrap().to_owned(),
        port: ready["tcp_port"].as_u64().unwrap() as u16,
        lines,
        dir,
    }
}

impl QtPeer {
    async fn wait(&mut self, pred: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                let v = self.lines.recv().await.expect("qt_peer alive");
                if pred(&v) {
                    return v;
                }
            }
        })
        .await
        .expect("qt_peer event in time")
    }
}

async fn start_node(root: &Path) -> NodeTalk {
    NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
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

/// Pings until the Qt robot echoes (its trust may land after ours), then
/// waits for the `text_ack` of that ping. 0.1.9 sends the ack *after* its
/// own handlers ran, so the echo may arrive first.
async fn echo_round_trip(me: &NodeTalk, events: &mut broadcast::Receiver<CoreEvent>, qt_id: &str) {
    let sent = tokio::time::timeout(TIMEOUT, async {
        loop {
            let sent = me.send_text(qt_id, "ping").await.unwrap();
            let deadline = tokio::time::sleep(Duration::from_millis(300));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    () = &mut deadline => break,
                    ev = events.recv() => {
                        if let Ok(CoreEvent::MessageUpserted { message }) = ev
                            && message.direction == Direction::Incoming
                            && message.body == "echo: ping"
                        {
                            return sent;
                        }
                    }
                }
            }
        }
    })
    .await
    .expect("echo from the Qt peer");
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let page = me.messages(qt_id, None, 100).await.unwrap();
            if page
                .iter()
                .any(|m| m.id == sent.id && m.status == MessageStatus::Delivered)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("text_ack delivered from the Qt peer");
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

#[tokio::test]
#[ignore = "needs NODETALK_QT_PEER (legacy/qt tools build)"]
async fn qt_initiates_chat_and_files_in_both_directions() {
    let root = support::TempDir::new("nt-interop-me");
    let me = start_node(root.path()).await;
    let mut events = me.subscribe();
    let mut qt = spawn_qt(Some(me.tcp_port())).await;

    let qt_id = qt.peer_id.clone();
    wait_event(&mut events, |e| {
        matches!(e, CoreEvent::TrustRequested { peer, .. } if peer.peer.id == qt_id).then_some(())
    })
    .await;
    me.set_trust(&qt_id, Trust::Trusted).await.unwrap();
    echo_round_trip(&me, &mut events, &qt_id).await;

    // NodeTalk 1.0 -> Qt
    let up = pattern_file(root.path(), "to-qt.bin", 300_000);
    let out = me.send_file(&qt_id, &up).await.unwrap();
    wait_transfer(&mut events, |t| {
        t.id == out.id && t.state == TransferState::Done
    })
    .await;
    let landed = qt
        .wait(|v| v["kind"] == "transfer" && v["incoming"] == true && v["state"] == "done")
        .await;
    assert_eq!(
        std::fs::read(landed["path"].as_str().unwrap()).unwrap(),
        std::fs::read(&up).unwrap()
    );

    // Qt -> NodeTalk 1.0, with pause/resume driven by our receiver.
    let down = pattern_file(qt.dir.path(), "from-qt.bin", 2 * 1024 * 1024);
    me.send_text(&qt_id, &format!("send-file {}", down.display()))
        .await
        .unwrap();
    let offer = wait_transfer(&mut events, |t| {
        t.direction == Direction::Incoming && t.state == TransferState::Pending
    })
    .await;
    assert_eq!(
        (offer.file_name.as_str(), offer.file_size),
        ("from-qt.bin", 2 * 1024 * 1024)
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
}

#[tokio::test]
#[ignore = "needs NODETALK_QT_PEER (legacy/qt tools build)"]
async fn nodetalk_initiates_towards_qt() {
    let root = support::TempDir::new("nt-interop-me2");
    let me = start_node(root.path()).await;
    let mut events = me.subscribe();
    let qt = spawn_qt(None).await;
    let view = me
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, qt.port)))
        .await
        .unwrap();
    assert_eq!(view.peer.id, qt.peer_id);
    assert_eq!(view.peer.nickname, "qt-robot");
    assert_eq!(view.peer.app_version.as_deref(), Some("0.1.9"));
    me.set_trust(&qt.peer_id, Trust::Trusted).await.unwrap();
    echo_round_trip(&me, &mut events, &qt.peer_id).await;
    me.shutdown().await;
}
