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

/// T-1507 check: `--share-op` browses, downloads, uploads, makes folders
/// and deletes in a peer's share, printing one JSON line per op.
#[tokio::test]
async fn share_ops_work_on_a_peers_share() {
    use nodetalk_core::api::{ShareConfig, SharePeerConfig};
    let me_dir = temp("nt-cli-share-me");
    let root = me_dir.join("shared");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.txt"), b"alpha").unwrap();
    std::fs::write(root.join("old.txt"), b"bye").unwrap();
    let me = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(me_dir.join("d"), me_dir.join("dl")))
    })
    .await
    .unwrap();
    let mut events = me.subscribe();
    let cli_dir = temp("nt-cli-share");
    let robot = |ops: &[String]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nodetalk-cli"));
        cmd.args(["--data", cli_dir.to_str().unwrap(), "--nick", "robot"])
            .args(["--listen", "127.0.0.1:0", "--no-lan", "--auto-trust"])
            .args(["--connect", &format!("127.0.0.1:{}", me.tcp_port())]);
        for op in ops {
            cmd.args(["--share-op", op]);
        }
        cmd.stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    };

    // First run: both sides trust each other.
    let mut child = robot(&[]);
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready: serde_json::Value =
        serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    let robot_id = ready["identity"]["peer_id"].as_str().unwrap().to_owned();
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    let mut trusted = false;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(CoreEvent::PeerUpdated { peer }) = events.recv().await
                && peer.peer.id == robot_id
                && peer.connected
                && !trusted
            {
                me.set_trust(&robot_id, Trust::Trusted).await.unwrap();
                trusted = true;
            }
            if let Ok(list) = me.peers().await
                && list
                    .iter()
                    .any(|p| p.peer.id == robot_id && p.peer.trust == Trust::Trusted)
                && trusted
            {
                break;
            }
        }
    })
    .await
    .expect("trusted within 10 s");
    // Let the robot store our trust before it stops.
    tokio::time::sleep(Duration::from_millis(500)).await;
    child.kill().await.unwrap();

    me.set_setting("share.enabled", "1").await.unwrap();
    me.save_share(ShareConfig {
        id: String::new(),
        name: "Team".into(),
        whole_computer: false,
        root: root.to_string_lossy().into_owned(),
        trash: false,
        created_at: 0,
        peers: vec![SharePeerConfig {
            peer_id: robot_id.clone(),
            rights: ["list", "download", "upload", "delete"]
                .map(String::from)
                .to_vec(),
        }],
    })
    .await
    .unwrap();

    // Second run: the ops.
    let local = cli_dir.join("up.txt");
    std::fs::write(&local, b"from robot").unwrap();
    let ops = [
        "ls Team".to_owned(),
        "get Team/a.txt".to_owned(),
        format!("put Team/sub {}", local.display()),
        "mkdir Team/made".to_owned(),
        "rm Team/old.txt".to_owned(),
        "ls Team/nowhere".to_owned(),
    ];
    let mut child = robot(&ops);
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut got = Vec::new();
    tokio::time::timeout(Duration::from_secs(15), async {
        while got.len() < ops.len() {
            let line = lines.next_line().await.unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            if v["kind"] == "share_op" {
                got.push(v);
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("six share ops within 15 s, got {got:?}"));
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });

    assert_eq!(got[0]["op"], "ls Team");
    let names: Vec<_> = got[0]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{}", got[0]))
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["a.txt", "old.txt", "sub"]);
    for op in &got[..5] {
        assert_eq!(op["ok"], true, "{op}");
    }
    assert_eq!(got[5]["ok"], false);
    assert!(
        got[5]["error"].as_str().unwrap().starts_with("not_found"),
        "{}",
        got[5]
    );

    // Transfers finish after their op line.
    let wait_file = |p: std::path::PathBuf, want: &'static [u8]| async move {
        tokio::time::timeout(Duration::from_secs(10), async {
            while std::fs::read(&p).ok().as_deref() != Some(want) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{} arrives", p.display()));
    };
    wait_file(cli_dir.join("downloads/a.txt"), b"alpha").await;
    wait_file(root.join("sub/up.txt"), b"from robot").await;
    assert!(root.join("made").is_dir());
    assert!(!root.join("old.txt").exists());

    me.shutdown().await;
    child.kill().await.unwrap();
    let _ = std::fs::remove_dir_all(&cli_dir);
    let _ = std::fs::remove_dir_all(&me_dir);
}

/// T-1508: `--share NAME=DIR` opens a folder to every trusted peer, with
/// every right, so the app's Files section can be checked against it.
#[tokio::test]
async fn share_flag_opens_a_folder_to_trusted_peers() {
    let cli_dir = temp("nt-cli-owner");
    let shared = cli_dir.join("team");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(shared.join("hello.txt"), b"from the cli").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_nodetalk-cli"))
        .args([
            "--data",
            cli_dir.join("d").to_str().unwrap(),
            "--nick",
            "owner",
        ])
        .args(["--listen", "127.0.0.1:0", "--no-lan", "--auto-trust"])
        .args(["--share", &format!("Team={}", shared.display())])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready: serde_json::Value =
        serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    let port = ready["tcp_port"].as_u64().unwrap() as u16;
    let owner_id = ready["identity"]["peer_id"].as_str().unwrap().to_owned();
    // Requests from a peer the owner does not trust yet go unanswered, so
    // wait for its trust before asking.
    let (trusted_tx, trusted_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let mut tx = Some(trusted_tx);
        while let Ok(Some(l)) = lines.next_line().await {
            if l.contains("\"trust_accepted\"")
                && let Some(tx) = tx.take()
            {
                let _ = tx.send(());
            }
        }
    });

    let me_dir = temp("nt-cli-owner-me");
    let me = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(me_dir.join("d"), me_dir.join("dl")))
    })
    .await
    .unwrap();
    me.connect_manual(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .unwrap();
    me.set_trust(&owner_id, Trust::Trusted).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), trusted_rx)
        .await
        .expect("the owner trusts us within 10 s")
        .unwrap();

    let share = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(list) = me.remote_shares(&owner_id).await
                && let Some(s) = list.into_iter().find(|s| s.name == "Team")
            {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the share shows up within 10 s");
    assert!(share.rights.iter().any(|r| r == "upload"), "{share:?}");
    let page = me.remote_ls(&owner_id, &share.id, "", 0).await.unwrap();
    assert_eq!(page.entries[0].name, "hello.txt");

    me.shutdown().await;
    child.kill().await.unwrap();
    let _ = std::fs::remove_dir_all(&cli_dir);
    let _ = std::fs::remove_dir_all(&me_dir);
}
