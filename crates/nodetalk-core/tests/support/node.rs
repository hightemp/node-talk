//! Full in-process node (store + peer manager + chat) for integration tests.
#![allow(dead_code)]

use super::TempDir;
use nodetalk_core::chat::ChatService;
use nodetalk_core::clock::ManualClock;
use nodetalk_core::discovery::DiscoveryEvent;
use nodetalk_core::model::{Peer, Trust};
use nodetalk_core::net::SessionConfig;
use nodetalk_core::peers::{PeerManager, PeerManagerConfig, PeerView, route_inbound};
use nodetalk_core::proto::v1::{Announce, Hello};
use nodetalk_core::proto::v2::StaticKeys;
use nodetalk_core::shares::service::{Serving, ShareService};
use nodetalk_core::store::settings;
use nodetalk_core::store::{Store, repo};
use nodetalk_core::transfers::TransferService;
use nodetalk_core::{Core, CoreConfig, CoreEvent, CorePaths};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

pub const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
pub const START_TS: i64 = 1_736_900_000;

pub struct TestNode {
    pub id: String,
    pub fingerprint: String,
    pub core: Core,
    pub store: Store,
    pub peers: PeerManager,
    pub chat: ChatService,
    pub transfers: TransferService,
    pub shares: ShareService,
    pub downloads: PathBuf,
    pub port: u16,
    pub discovery: mpsc::Sender<DiscoveryEvent>,
    pub events: broadcast::Receiver<CoreEvent>,
    pub clock: Arc<ManualClock>,
    /// Speaks protocol v2 (announces `proto_max: 2`).
    pub v2: bool,
    _local: watch::Sender<Hello>,
    _dir: Option<TempDir>,
}

/// Starts a node; `trusted` peers are pre-seeded as trusted in its DB.
pub async fn start(id: &str, trusted: &[&str]) -> TestNode {
    let dir = TempDir::new(&format!("nt-node-{id}"));
    let mut node = start_in(dir.path(), id, trusted).await;
    node._dir = Some(dir);
    node
}

/// Starts a node that speaks v2 with the given static keys (T-902).
pub async fn start_v2(id: &str, trusted: &[&str], keys: Arc<StaticKeys>) -> TestNode {
    start_v2_seeded(id, trusted, keys, Vec::new()).await
}

/// Like [`start_v2`], with extra peer rows in the database.
pub async fn start_v2_seeded(
    id: &str,
    trusted: &[&str],
    keys: Arc<StaticKeys>,
    seed: Vec<Peer>,
) -> TestNode {
    let dir = TempDir::new(&format!("nt-node2-{id}"));
    let mut node = start_with(dir.path(), id, trusted, Some(keys), seed, 0).await;
    node._dir = Some(dir);
    node
}

/// Starts (or restarts) a node whose data lives in `root`.
pub async fn start_in(root: &Path, id: &str, trusted: &[&str]) -> TestNode {
    start_with(root, id, trusted, None, Vec::new(), 0).await
}

/// Like [`start_in`], listening on `port` (0: any) and with extra peer
/// rows (T-B06).
pub async fn start_on(
    root: &Path,
    id: &str,
    trusted: &[&str],
    seed: Vec<Peer>,
    port: u16,
) -> TestNode {
    start_with(root, id, trusted, None, seed, port).await
}

async fn start_with(
    root: &Path,
    id: &str,
    trusted: &[&str],
    keys: Option<Arc<StaticKeys>>,
    seed: Vec<Peer>,
    port: u16,
) -> TestNode {
    let downloads = root.join("dl");
    let core = Core::start(
        CoreConfig::default(),
        CorePaths::new(root.join("d"), &downloads),
    )
    .await
    .unwrap();
    let store = Store::open(&root.join("db.sqlite")).await.unwrap();
    for peer in trusted {
        let p = Peer {
            id: (*peer).into(),
            fingerprint: format!("fp-{peer}"),
            nickname: format!("nick-{peer}"),
            trust: Trust::Trusted,
            created_at: START_TS,
            ..Peer::default()
        };
        store
            .call(move |c| repo::peers::insert_if_absent(c, &p))
            .await
            .unwrap();
    }
    for p in seed {
        store
            .call(move |c| repo::peers::insert_if_absent(c, &p))
            .await
            .unwrap();
    }
    let fingerprint = format!("fp-{id}");
    let (local, local_rx) = watch::channel(Hello {
        proto: 1,
        peer_id: id.into(),
        fingerprint: fingerprint.clone(),
        nick: format!("nick-{id}"),
        app_version: Some("1.0.0".into()),
        caps: keys.as_ref().map(|_| {
            nodetalk_core::proto::v2::caps::LOCAL
                .iter()
                .map(|c| (*c).to_owned())
                .collect()
        }),
        ..Hello::default()
    });
    let v2 = keys.is_some();
    let (discovery, discovery_rx) = mpsc::channel(64);
    let (inbound_tx, inbound_rx) = mpsc::channel(256);
    let clock = Arc::new(ManualClock::new(START_TS));
    let events = core.subscribe();
    let config = PeerManagerConfig {
        listen: SocketAddr::new(LOCALHOST, port),
        session: SessionConfig {
            handshake_timeout: Duration::from_secs(2),
            keys,
            ..SessionConfig::default()
        },
        peer_timeout_secs: 20,
        sweep_interval: Duration::from_millis(50),
    };
    let (peers, port) = PeerManager::start(
        config,
        core.clone(),
        store.clone(),
        local_rx,
        clock.clone(),
        discovery_rx,
        inbound_tx,
        core.cancellation(),
    )
    .await
    .unwrap();
    let routed = route_inbound(inbound_rx);
    let chat = ChatService::start(
        core.clone(),
        store.clone(),
        peers.clone(),
        clock.clone(),
        routed.chat,
    )
    .await
    .unwrap();
    let transfers = TransferService::start(
        core.clone(),
        store.clone(),
        peers.clone(),
        clock.clone(),
        downloads.clone(),
        routed.transfers,
    )
    .await
    .unwrap();
    let shares = ShareService::start(
        core.clone(),
        store.clone(),
        peers.registry(),
        clock.clone(),
        Serving {
            protected: vec![root.join("d")],
            // Tests never touch the user's real trash.
            trash: Arc::new(|p: &Path| {
                std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p))
            }),
        },
        transfers.clone(),
        routed.shares,
    );
    TestNode {
        id: id.into(),
        fingerprint,
        core,
        store,
        peers,
        chat,
        transfers,
        shares,
        downloads,
        port,
        discovery,
        events,
        clock,
        v2,
        _local: local,
        _dir: None,
    }
}

impl TestNode {
    /// The latest page of a chat, as the UI would load it.
    pub async fn chat_page(&self, peer: &str) -> Vec<nodetalk_core::model::Message> {
        let peer = peer.to_owned();
        self.store
            .call(move |c| repo::messages::page(c, &peer, None, 50))
            .await
            .unwrap()
    }

    pub fn announce(&self) -> DiscoveryEvent {
        DiscoveryEvent::Announced {
            announce: Announce {
                proto: 1,
                peer_id: self.id.clone(),
                fingerprint: self.fingerprint.clone(),
                nick: format!("nick-{}", self.id),
                tcp_port: self.port,
                ts: START_TS,
                app_version: None,
                proto_max: self.v2.then_some(2),
                ..Announce::default()
            },
            from: LOCALHOST,
        }
    }

    pub async fn wait_for<T>(&mut self, mut f: impl FnMut(&CoreEvent) -> Option<T>) -> T {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match self.events.recv().await {
                    Ok(e) => {
                        if let Some(v) = f(&e) {
                            return v;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(e) => panic!("bus: {e}"),
                }
            }
        })
        .await
        .expect("expected event within 3 s")
    }

    pub async fn wait_peer(&mut self, id: &str, pred: impl Fn(&PeerView) -> bool) -> PeerView {
        self.wait_for(|e| match e {
            CoreEvent::PeerUpdated { peer } if peer.peer.id == id && pred(peer) => {
                Some(peer.clone())
            }
            _ => None,
        })
        .await
    }

    pub async fn shutdown(&self) {
        self.core.shutdown().await;
    }

    /// Turns v1 compatibility on or off, as Settings does (T-1003).
    pub async fn set_v1_enabled(&self, on: bool) {
        self.store
            .call(move |c| settings::set(c, &settings::COMPAT_V1_ENABLED, &on))
            .await
            .unwrap();
        self.peers.set_v1_enabled(on).await.unwrap();
    }
}

/// Two nodes that trust each other, connected (a initiates).
pub async fn connected_pair() -> (TestNode, TestNode) {
    let mut a = start("a", &["b"]).await;
    let mut b = start("b", &["a"]).await;
    a.discovery.send(b.announce()).await.unwrap();
    a.wait_peer("b", |p| p.connected).await;
    b.wait_peer("a", |p| p.connected).await;
    (a, b)
}
