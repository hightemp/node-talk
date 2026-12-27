//! `nodetalk-cli` — headless NodeTalk peer (T-513).
//!
//! Prints one JSON object per line on stdout: first
//! `{"kind":"ready","identity":…,"tcp_port":…}`, then every core event.
//! Flags make it react on its own, which is what interop and Android
//! smoke tests need.

use clap::Parser;
use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::model::{Direction, MessageKind, TransferState, Trust};
use nodetalk_core::{CoreEvent, CorePaths};
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "nodetalk-cli", version, about = "Headless NodeTalk peer")]
struct Args {
    /// Data directory (database, identity key, logs).
    #[arg(long, required_unless_present = "check_manifest")]
    data: Option<PathBuf>,
    /// Downloads directory (default: <data>/downloads).
    #[arg(long)]
    downloads: Option<PathBuf>,
    /// Display name.
    #[arg(long)]
    nick: Option<String>,
    /// TCP listen address (default: 0.0.0.0:<net.tcp_port setting>).
    #[arg(long)]
    listen: Option<SocketAddr>,
    /// Disable UDP broadcast/multicast discovery.
    #[arg(long)]
    no_lan: bool,
    /// Highest protocol version: 2 (default) or 1 to stand in for
    /// NodeTalk 0.1.x (no encryption, key or capabilities).
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=2))]
    proto: u8,
    /// Peers to connect to manually (repeatable).
    #[arg(long = "connect")]
    connect: Vec<SocketAddr>,
    /// Trust every peer that asks.
    #[arg(long)]
    auto_trust: bool,
    /// Answer every incoming text with "echo: <text>".
    #[arg(long)]
    echo: bool,
    /// Accept every incoming file offer into the downloads directory.
    #[arg(long)]
    accept_files: bool,
    /// Send these files to every trusted peer once it connects (repeatable).
    #[arg(long = "send")]
    send: Vec<PathBuf>,
    /// Send these texts to every trusted peer once it connects (repeatable).
    #[arg(long = "say")]
    say: Vec<String>,
    /// Run on every trusted peer that shares folders, once, in order
    /// (repeatable): `ls SHARE[/PATH]`, `get SHARE/PATH` (into the
    /// downloads directory), `put SHARE[/DIR] LOCAL_FILE`, `mkdir
    /// SHARE/PATH`, `rm SHARE/PATH`. SHARE is the share's name. Prints
    /// `{"kind":"share_op","op":…,"ok":…}` per op.
    #[arg(long = "share-op", value_parser = parse_share_op)]
    share_op: Vec<ShareOpArg>,
    /// Open DIR as share NAME to every trusted peer, with every right
    /// (repeatable; turns sharing on).
    #[arg(long = "share", value_parser = parse_share)]
    share: Vec<(String, PathBuf)>,
    /// Parse update manifests with the client's parser and exit (release CI).
    #[arg(long = "check-manifest", num_args = 1..)]
    check_manifest: Vec<PathBuf>,
}

/// Reads each manifest with the update client's parser (T-1211).
fn check_manifests(paths: &[PathBuf]) -> Result<Vec<String>, String> {
    paths
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let m = nodetalk_core::update::Manifest::parse(&text)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            if m.platforms.is_empty() && m.android.is_none() {
                return Err(format!("{}: nothing to install", p.display()));
            }
            Ok(format!(
                "{}: {} ({} platforms, android: {})",
                p.display(),
                m.version,
                m.platforms.len(),
                m.android.is_some()
            ))
        })
        .collect()
}

/// One `--share-op` (T-1507 checks against phones).
#[derive(Debug, Clone, PartialEq, Eq)]
enum ShareOp {
    Ls {
        share: String,
        path: String,
    },
    Get {
        share: String,
        path: String,
    },
    Put {
        share: String,
        dir: String,
        local: PathBuf,
    },
    Mkdir {
        share: String,
        path: String,
    },
    Rm {
        share: String,
        path: String,
    },
}

impl ShareOp {
    fn share(&self) -> &str {
        match self {
            Self::Ls { share, .. }
            | Self::Get { share, .. }
            | Self::Put { share, .. }
            | Self::Mkdir { share, .. }
            | Self::Rm { share, .. } => share,
        }
    }
}

/// `NAME=DIR` of `--share`.
fn parse_share(raw: &str) -> Result<(String, PathBuf), String> {
    let (name, dir) = raw.split_once('=').ok_or("expected NAME=DIR")?;
    let (name, dir) = (name.trim(), dir.trim());
    if name.is_empty() || dir.is_empty() {
        return Err("expected NAME=DIR".into());
    }
    Ok((name.to_owned(), PathBuf::from(dir)))
}

/// Adds `peer_id` to every `--share` (creating them the first time).
async fn grant_shares(
    node: &NodeTalk,
    shares: &[(String, PathBuf)],
    ids: &mut std::collections::HashMap<String, String>,
    peers: &[String],
) -> Result<(), nodetalk_core::api::ApiError> {
    use nodetalk_core::api::{ShareConfig, SharePeerConfig};
    const ALL: [&str; 6] = [
        "list",
        "download",
        "upload",
        "overwrite",
        "rename",
        "delete",
    ];
    for (name, dir) in shares {
        let saved = node
            .save_share(ShareConfig {
                id: ids.get(name).cloned().unwrap_or_default(),
                name: name.clone(),
                whole_computer: false,
                root: dir.to_string_lossy().into_owned(),
                trash: false,
                created_at: 0,
                peers: peers
                    .iter()
                    .map(|p| SharePeerConfig {
                        peer_id: p.clone(),
                        rights: ALL.map(String::from).to_vec(),
                    })
                    .collect(),
            })
            .await?;
        ids.insert(name.clone(), saved.id);
    }
    Ok(())
}

/// A parsed `--share-op` and how it was written (echoed in the output).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShareOpArg {
    raw: String,
    op: ShareOp,
}

fn parse_share_op(raw: &str) -> Result<ShareOpArg, String> {
    Ok(ShareOpArg {
        raw: raw.trim().to_owned(),
        op: parse_op(raw)?,
    })
}

/// `ls Team/sub` → share "Team", path "sub"; `put Team /tmp/a` → into the
/// share's top folder.
fn parse_op(raw: &str) -> Result<ShareOp, String> {
    let raw = raw.trim();
    let (op, rest) = raw
        .split_once(' ')
        .ok_or("expected `<op> <share>[/<path>]`")?;
    let rest = rest.trim();
    let (target, local) = match op {
        "put" => {
            let (t, l) = rest.split_once(' ').ok_or("put needs a local file")?;
            (t, Some(PathBuf::from(l.trim())))
        }
        _ => (rest, None),
    };
    let (share, path) = target.split_once('/').unwrap_or((target, ""));
    let (share, path) = (share.to_owned(), path.trim_matches('/').to_owned());
    if share.is_empty() {
        return Err("no share name".into());
    }
    let needs_path = |path: String| {
        if path.is_empty() {
            Err(format!("{op} needs a path inside the share"))
        } else {
            Ok(path)
        }
    };
    Ok(match op {
        "ls" => ShareOp::Ls { share, path },
        "get" => ShareOp::Get {
            share,
            path: needs_path(path)?,
        },
        "put" => ShareOp::Put {
            share,
            dir: path,
            local: local.expect("put has a file"),
        },
        "mkdir" => ShareOp::Mkdir {
            share,
            path: needs_path(path)?,
        },
        "rm" => ShareOp::Rm {
            share,
            path: needs_path(path)?,
        },
        other => return Err(format!("unknown share op `{other}`")),
    })
}

/// Runs one op against a peer and returns what to print.
async fn run_share_op(
    node: &NodeTalk,
    peer_id: &str,
    arg: &ShareOpArg,
    downloads: &std::path::Path,
) -> serde_json::Value {
    let (raw, op) = (arg.raw.as_str(), &arg.op);
    let fail = |e: nodetalk_core::api::ApiError| {
        let kind = serde_json::to_value(&e)
            .ok()
            .and_then(|v| v["kind"].as_str().map(str::to_owned))
            .unwrap_or_default();
        serde_json::json!({ "kind": "share_op", "op": raw, "peer_id": peer_id, "ok": false, "error": format!("{kind}: {e}") })
    };
    let shares = match node.remote_shares(peer_id).await {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let Some(share) = shares.iter().find(|s| s.name == op.share()) else {
        return serde_json::json!({ "kind": "share_op", "op": raw, "peer_id": peer_id, "ok": false, "error": "not_found: no such share" });
    };
    let id = share.id.as_str();
    let done = |extra: serde_json::Value| {
        let mut v =
            serde_json::json!({ "kind": "share_op", "op": raw, "peer_id": peer_id, "ok": true });
        if let (Some(v), serde_json::Value::Object(extra)) = (v.as_object_mut(), extra) {
            v.extend(extra);
        }
        v
    };
    let result = match op {
        ShareOp::Ls { path, .. } => {
            let mut entries = Vec::new();
            loop {
                match node
                    .remote_ls(peer_id, id, path, entries.len() as u64)
                    .await
                {
                    Ok(page) => {
                        let more = page.more && !page.entries.is_empty();
                        entries.extend(page.entries);
                        if !more {
                            break Ok(done(serde_json::json!({ "entries": entries })));
                        }
                    }
                    Err(e) => break Err(e),
                }
            }
        }
        ShareOp::Get { path, .. } => {
            let name = path.rsplit('/').next().unwrap_or(path);
            node.remote_download(peer_id, id, path, &downloads.join(name), "keep_both")
                .await
                .map(|t| done(serde_json::json!({ "transfer": t })))
        }
        ShareOp::Put { dir, local, .. } => {
            let name = local
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            node.remote_upload(peer_id, id, &path, local, "keep_both")
                .await
                .map(|t| done(serde_json::json!({ "transfer": t })))
        }
        ShareOp::Mkdir { path, .. } => node
            .remote_mkdir(peer_id, id, path)
            .await
            .map(|()| done(serde_json::json!({}))),
        ShareOp::Rm { path, .. } => node
            .remote_delete(peer_id, id, path)
            .await
            .map(|()| done(serde_json::json!({}))),
    };
    result.unwrap_or_else(fail)
}

/// A peer whose shares `--share-op` can open: connected, trusted,
/// encrypted, with the `share` capability, not served yet.
fn ready_for_shares(
    event: &CoreEvent,
    served: &std::collections::HashSet<String>,
) -> Option<String> {
    match event {
        CoreEvent::PeerUpdated { peer }
            if peer.connected
                && peer.encrypted
                && peer.peer.trust == Trust::Trusted
                && peer.shared_caps.iter().any(|c| c == "share")
                && !served.contains(&peer.peer.id) =>
        {
            Some(peer.peer.id.clone())
        }
        _ => None,
    }
}

/// The peer to send `--send` files and `--say` texts to, if this event makes one ready:
/// connected, trusted and not served yet.
fn ready_for_files(
    event: &CoreEvent,
    served: &std::collections::HashSet<String>,
) -> Option<String> {
    match event {
        CoreEvent::PeerUpdated { peer }
            if peer.connected
                && peer.peer.trust == Trust::Trusted
                && !served.contains(&peer.peer.id) =>
        {
            Some(peer.peer.id.clone())
        }
        _ => None,
    }
}

/// Behaviour switches derived from the flags.
#[derive(Debug, Clone, Copy, Default)]
struct Reactions {
    auto_trust: bool,
    echo: bool,
    accept_files: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Trust(String),
    Reply { peer_id: String, body: String },
    Accept(String),
}

/// Pure decision logic: what to do in response to an event.
fn react(r: Reactions, event: &CoreEvent) -> Option<Action> {
    match event {
        CoreEvent::TrustRequested { peer, .. } if r.auto_trust => {
            Some(Action::Trust(peer.peer.id.clone()))
        }
        CoreEvent::MessageUpserted { message }
            if r.echo
                && message.direction == Direction::Incoming
                && message.kind == MessageKind::Text
                && !message.body.starts_with("echo: ") =>
        {
            Some(Action::Reply {
                peer_id: message.peer_id.clone(),
                body: format!("echo: {}", message.body),
            })
        }
        CoreEvent::TransferUpdated { transfer }
            if r.accept_files
                && transfer.direction == Direction::Incoming
                && transfer.state == TransferState::Pending =>
        {
            Some(Action::Accept(transfer.id.clone()))
        }
        _ => None,
    }
}

fn print_json(value: &serde_json::Value) {
    println!("{value}");
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args = Args::parse();
    if !args.check_manifest.is_empty() {
        return match check_manifests(&args.check_manifest) {
            Ok(lines) => {
                lines.iter().for_each(|l| println!("{l}"));
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("nodetalk-cli: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    let data = args.data.clone().expect("required by clap");
    let downloads = args
        .downloads
        .clone()
        .unwrap_or_else(|| data.join("downloads"));
    let config = NodeTalkConfig {
        listen: args.listen,
        lan_discovery: !args.no_lan,
        proto_v1_only: args.proto == 1,
        ..NodeTalkConfig::new(CorePaths::new(&data, downloads.clone()))
    };
    let _log = nodetalk_core::logging::init(&config.paths.logs_dir(), "info").ok();
    let node = match NodeTalk::start(config).await {
        Ok(n) => n,
        Err(e) => {
            eprintln!("nodetalk-cli: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if let Some(nick) = &args.nick
        && let Err(e) = node.set_display_name(nick).await
    {
        eprintln!("nodetalk-cli: {e}");
    }
    let mut events = node.subscribe();
    let mut identity = serde_json::to_value(node.identity()).expect("identity serializes");
    if let Some(nick) = &args.nick {
        identity["nick"] = serde_json::Value::String(nick.clone());
    }
    print_json(
        &serde_json::json!({ "kind": "ready", "identity": identity, "tcp_port": node.tcp_port() }),
    );

    for addr in &args.connect {
        if let Err(e) = node.connect_manual(*addr).await {
            eprintln!("nodetalk-cli: connect {addr}: {e}");
        }
    }
    let reactions = Reactions {
        auto_trust: args.auto_trust,
        echo: args.echo,
        accept_files: args.accept_files,
    };
    let mut served = std::collections::HashSet::new();
    let mut share_served = std::collections::HashSet::new();
    // --share: the shares made so far and the peers they are open to.
    let mut share_ids = std::collections::HashMap::new();
    let mut share_peers: Vec<String> = Vec::new();
    if !args.share.is_empty()
        && let Err(e) = node.set_setting("share.enabled", "1").await
    {
        eprintln!("nodetalk-cli: share: {e}");
    }
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            ev = events.recv() => match ev {
                Ok(event) => {
                    print_json(&serde_json::to_value(&event).expect("events serialize"));
                    let result = match react(reactions, &event) {
                        Some(Action::Trust(id)) => node.set_trust(&id, Trust::Trusted).await,
                        Some(Action::Reply { peer_id, body }) => node.send_text(&peer_id, &body).await.map(|_| ()),
                        Some(Action::Accept(id)) => node.accept_file(&id, None).await.map(|_| ()),
                        None => Ok(()),
                    };
                    if let Err(e) = result {
                        eprintln!("nodetalk-cli: {e}");
                    }
                    if !(args.send.is_empty() && args.say.is_empty())
                        && let Some(peer_id) = ready_for_files(&event, &served)
                    {
                        served.insert(peer_id.clone());
                        for text in &args.say {
                            if let Err(e) = node.send_text(&peer_id, text).await {
                                eprintln!("nodetalk-cli: say: {e}");
                            }
                        }
                        for file in &args.send {
                            if let Err(e) = node.send_file(&peer_id, file).await {
                                eprintln!("nodetalk-cli: send {}: {e}", file.display());
                            }
                        }
                    }
                    if !args.share.is_empty()
                        && let CoreEvent::PeerUpdated { peer } = &event
                        && peer.peer.trust == Trust::Trusted
                        && !share_peers.contains(&peer.peer.id)
                    {
                        share_peers.push(peer.peer.id.clone());
                        if let Err(e) = grant_shares(&node, &args.share, &mut share_ids, &share_peers).await {
                            eprintln!("nodetalk-cli: share: {e}");
                        }
                    }
                    if !args.share_op.is_empty()
                        && let Some(peer_id) = ready_for_shares(&event, &share_served)
                    {
                        share_served.insert(peer_id.clone());
                        for op in &args.share_op {
                            print_json(&run_share_op(&node, &peer_id, op, &downloads).await);
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => eprintln!("nodetalk-cli: dropped {n} events"),
                Err(_) => break,
            },
        }
    }
    node.shutdown().await;
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodetalk_core::model::{Message, Peer, Transfer};
    use nodetalk_core::peers::{PeerView, TrustReason};

    fn incoming(body: &str) -> CoreEvent {
        CoreEvent::MessageUpserted {
            message: Message {
                peer_id: "p".into(),
                direction: Direction::Incoming,
                body: body.into(),
                ..Message::default()
            },
        }
    }

    #[test]
    fn reacts_only_when_enabled() {
        let all = Reactions {
            auto_trust: true,
            echo: true,
            accept_files: true,
        };
        let trust = CoreEvent::TrustRequested {
            peer: PeerView {
                peer: Peer {
                    id: "p".into(),
                    ..Peer::default()
                },
                online: true,
                connected: true,
                encrypted: false,
                downgrade_rejected: false,
                outdated: false,
                shared_caps: Vec::new(),
            },
            reason: TrustReason::New,
        };
        assert_eq!(react(all, &trust), Some(Action::Trust("p".into())));
        assert_eq!(react(Reactions::default(), &trust), None);
        assert_eq!(
            react(all, &incoming("hi")),
            Some(Action::Reply {
                peer_id: "p".into(),
                body: "echo: hi".into()
            })
        );
        assert_eq!(
            react(all, &incoming("echo: hi")),
            None,
            "never echo an echo"
        );
        let offer = CoreEvent::TransferUpdated {
            transfer: Transfer {
                id: "t".into(),
                direction: Direction::Incoming,
                state: TransferState::Pending,
                ..Transfer::default()
            },
        };
        assert_eq!(react(all, &offer), Some(Action::Accept("t".into())));
        let mine = CoreEvent::TransferUpdated {
            transfer: Transfer {
                direction: Direction::Outgoing,
                ..Transfer::default()
            },
        };
        assert_eq!(react(all, &mine), None);
    }

    #[test]
    fn manifests_are_checked_with_the_client_parser() {
        let dir = std::env::temp_dir().join(format!("nt-cli-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("stable.json");
        std::fs::write(
            &good,
            r#"{"version":"1.2.0","platforms":{"linux-x86_64":{"signature":"s","url":"https://x"}}}"#,
        )
        .unwrap();
        let empty = dir.join("empty.json");
        std::fs::write(&empty, r#"{"version":"1.2.0","platforms":{}}"#).unwrap();
        let broken = dir.join("broken.json");
        std::fs::write(&broken, r#"{"version":"x"}"#).unwrap();
        assert!(
            check_manifests(std::slice::from_ref(&good)).unwrap()[0].contains("1.2.0 (1 platforms")
        );
        assert!(check_manifests(&[empty]).is_err());
        assert!(check_manifests(&[good, broken]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn share_ops_are_parsed() {
        let op = |s: &str| parse_op(s);
        assert_eq!(
            op("ls Team"),
            Ok(ShareOp::Ls {
                share: "Team".into(),
                path: String::new()
            })
        );
        assert_eq!(
            op(" get Team/a/b.txt "),
            Ok(ShareOp::Get {
                share: "Team".into(),
                path: "a/b.txt".into()
            })
        );
        assert_eq!(
            op("put Team/sub /tmp/x y.txt"),
            Ok(ShareOp::Put {
                share: "Team".into(),
                dir: "sub".into(),
                local: "/tmp/x y.txt".into()
            })
        );
        assert_eq!(
            op("rm Team/old/"),
            Ok(ShareOp::Rm {
                share: "Team".into(),
                path: "old".into()
            })
        );
        for bad in [
            "ls",
            "get Team",
            "rm Team",
            "put Team",
            "mv Team/a",
            "ls /x",
        ] {
            assert!(op(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_share_op(" ls Team ").unwrap().raw, "ls Team");
        assert_eq!(
            parse_share("Team=/srv/team"),
            Ok(("Team".to_owned(), PathBuf::from("/srv/team")))
        );
        for bad in ["Team", "=/x", "Team="] {
            assert!(parse_share(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn files_go_once_to_each_trusted_connected_peer() {
        let view = |trust, connected| CoreEvent::PeerUpdated {
            peer: PeerView {
                peer: Peer {
                    id: "p".into(),
                    trust,
                    ..Peer::default()
                },
                online: true,
                connected,
                encrypted: false,
                downgrade_rejected: false,
                outdated: false,
                shared_caps: vec![],
            },
        };
        let mut served = std::collections::HashSet::new();
        assert_eq!(ready_for_files(&view(Trust::Unknown, true), &served), None);
        assert_eq!(ready_for_files(&view(Trust::Trusted, false), &served), None);
        assert_eq!(
            ready_for_files(&view(Trust::Trusted, true), &served),
            Some("p".into())
        );
        served.insert("p".into());
        assert_eq!(ready_for_files(&view(Trust::Trusted, true), &served), None);
    }
}
