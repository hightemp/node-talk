//! T-513: the headless peer auto-trusts, echoes texts and accepts files.
use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::model::{Direction, TransferState, Trust};
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::{Ipv4Addr, SocketAddr};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

fn temp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn headless_peer_trusts_echoes_and_accepts_files() {
    let cli_dir = temp("nt-cli");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nodetalk-cli"))
        .args([
            "--data",
            cli_dir.to_str().unwrap(),
            "--nick",
            "robot",
            "--listen",
            "127.0.0.1:0",
            "--no-lan",
        ])
        .args(["--auto-trust", "--echo", "--accept-files"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready: serde_json::Value =
        serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(ready["kind"], "ready");
    assert_eq!(ready["identity"]["nick"], "robot");
    let port = ready["tcp_port"].as_u64().unwrap() as u16;
    let robot_id = ready["identity"]["peer_id"].as_str().unwrap().to_owned();
    // Drain the remaining JSON lines so the child never blocks on stdout.
    let printed = tokio::spawn(async move {
        let mut kinds = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            let v: serde_json::Value = serde_json::from_str(&line).expect("every line is JSON");
            kinds.push(v["kind"].as_str().unwrap_or_default().to_owned());
        }
        kinds
    });

    let me_dir = temp("nt-cli-me");
    let me = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(me_dir.join("d"), me_dir.join("dl")))
    })
    .await
    .unwrap();
    let mut events = me.subscribe();
    me.connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .unwrap();
    me.set_trust(&robot_id, Trust::Trusted).await.unwrap();

    // The robot trusts us on its own; until its trust lands texts are
    // dropped (FR-I3), so ping until the echo arrives.
    let src = me_dir.join("hello.txt");
    std::fs::write(&src, b"robot food").unwrap();
    let echo = async {
        loop {
            me.send_text(&robot_id, "ping").await.unwrap();
            let wait = tokio::time::sleep(Duration::from_millis(200));
            tokio::pin!(wait);
            loop {
                tokio::select! {
                    () = &mut wait => break,
                    ev = events.recv() => {
                        if let Ok(CoreEvent::MessageUpserted { message }) = ev
                            && message.direction == Direction::Incoming
                            && message.body == "echo: ping"
                        {
                            return;
                        }
                    }
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), echo)
        .await
        .expect("echo within 10 s");

    me.send_file(&robot_id, &src).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(CoreEvent::TransferUpdated { transfer }) = events.recv().await
                && transfer.direction == Direction::Outgoing
                && transfer.state == TransferState::Done
            {
                return;
            }
        }
    })
    .await
    .expect("file delivered within 10 s");
    let received = std::fs::read_dir(cli_dir.join("downloads"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read(received).unwrap(), b"robot food");

    me.shutdown().await;
    child.kill().await.unwrap();
    let kinds = printed.await.unwrap();
    assert!(kinds.iter().any(|k| k == "trust_requested"), "{kinds:?}");
    let _ = std::fs::remove_dir_all(cli_dir);
    let _ = std::fs::remove_dir_all(me_dir);
}

/// T-1306: `--proto 1` stands in for NodeTalk 0.1.x in interop runs.
#[tokio::test]
async fn proto_1_speaks_like_0_1_9() {
    let cli_dir = temp("nt-cli-v1");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nodetalk-cli"))
        .args(["--data", cli_dir.to_str().unwrap(), "--nick", "old-robot"])
        .args(["--listen", "127.0.0.1:0", "--no-lan", "--proto", "1"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready: serde_json::Value =
        serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    let port = ready["tcp_port"].as_u64().unwrap() as u16;
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });

    let me_dir = temp("nt-cli-v1-me");
    let me = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(me_dir.join("d"), me_dir.join("dl")))
    })
    .await
    .unwrap();
    let view = me
        .connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .unwrap();
    assert_eq!(view.peer.nickname, "old-robot");
    assert_eq!(view.peer.app_version.as_deref(), Some("0.1.9"));
    assert!(!view.encrypted && view.peer.pubkey.is_none());
    me.shutdown().await;
    let _ = std::fs::remove_dir_all(&cli_dir);
    let _ = std::fs::remove_dir_all(&me_dir);
}

#[test]
fn proto_accepts_only_known_versions() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nodetalk-cli"))
        .args(["--data", "/nonexistent", "--proto", "3"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
