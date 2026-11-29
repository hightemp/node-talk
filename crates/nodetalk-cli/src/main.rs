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
        ..NodeTalkConfig::new(CorePaths::new(&data, downloads))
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
