//! PeerManager (T-508): reconciles discovery, TCP sessions and storage
//! into one peer list and enforces trust before any traffic reaches the
//! chat / transfer services. Connection rules mirror 0.1.9: the side with
//! the smaller `peer_id` initiates; a new session replaces an old one; a
//! changed fingerprint demotes a trusted peer; blocked peers are rejected.

use crate::clock::SharedClock;
use crate::discovery::{DiscoveryEvent, Presence};
use crate::events::{EventKind, EventLog};
use crate::model::{EventLevel, Peer, Trust};
use crate::net::{
    Backoff, CloseReason, HandshakeError, Listener, PendingSession, Session, SessionConfig,
    SessionEvent, SessionSender,
};
use crate::proto::v1::{Announce, Hello, Message};
use crate::proto::v2::caps;
use crate::store::{Store, StoreError, repo, settings};
use crate::{Core, CoreEvent};
use bytes::Bytes;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct PeerManagerConfig {
    pub listen: SocketAddr,
    pub session: SessionConfig,
    pub peer_timeout_secs: u32,
    pub sweep_interval: Duration,
}

/// `bye` reason for a v1 peer while v1 compatibility is off (FR-X3).
pub const PROTO_UNSUPPORTED: &str = "proto_unsupported";

/// Longest nickname taken from a `profile` message.
const MAX_NICK_CHARS: usize = 64;

/// A peer as shown to the UI: stored data plus live state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PeerView {
    #[serde(flatten)]
    pub peer: Peer,
    /// Announcing recently or connected (FR-D3).
    pub online: bool,
    /// Has a live TCP session.
    pub connected: bool,
    /// The live session is encrypted (v2). False while disconnected.
    pub encrypted: bool,
    /// The last connection was refused because the peer, known with a
    /// key, came back without encryption (FR-I7); cleared by a good
    /// session or by allowing downgrades.
    pub downgrade_rejected: bool,
    /// v1 compatibility is off and this peer speaks only v1 (FR-X3): it
    /// cannot connect or be messaged until it updates.
    pub outdated: bool,
    /// Capabilities usable with this peer now (docs/PROTOCOL.md §11): the
    /// ones both list, when the session is (or will be) encrypted.
    pub shared_caps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TrustReason {
    New,
    KeyChanged,
    /// A trusted v1 peer now uses a key, and the policy is "ask".
    Upgraded,
}

/// Traffic from trusted peers for the chat / transfer services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbound {
    pub peer_id: String,
    pub event: InboundEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboundEvent {
    /// A trusted session is ready (flush queues, resume transfers).
    SessionUp,
    SessionDown,
    Message(Message),
    Binary(Bytes),
}

#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("unknown peer {0}")]
    NotFound(String),
    #[error("peer manager stopped")]
    Stopped,
}

type Reply<T> = oneshot::Sender<T>;

enum Cmd {
    List(Reply<Vec<PeerView>>),
    Get(String, Reply<Option<PeerView>>),
    SetTrust(String, Trust, Reply<Result<(), PeerError>>),
    Rename(String, Option<String>, Reply<Result<(), PeerError>>),
    SetFlags(String, bool, bool, Reply<Result<(), PeerError>>),
    AllowDowngrade(String, bool, Reply<Result<(), PeerError>>),
    Profile(String),
    Remove(String, Reply<Result<(), PeerError>>),
    Reload(Reply<Result<(), PeerError>>),
    SetV1Enabled(bool, Reply<()>),
    Conflicts(Reply<Vec<String>>),
    Sender(String, Reply<Option<SessionSender>>),
    ConnectManual(SocketAddr, Reply<Result<PeerView, PeerError>>),
}

enum Internal {
    Pending(PendingSession),
    Connected {
        session: Session,
        addr: SocketAddr,
        reply: Option<Reply<Result<PeerView, PeerError>>>,
    },
    ConnectFailed {
        peer_id: Option<String>,
        addr: SocketAddr,
        error: String,
    },
    Session {
        peer_id: String,
        sid: u64,
        event: SessionEvent,
    },
}

/// Senders of trusted, ready sessions, readable without a round trip to
/// the actor (services must never wait on the actor while it may be
/// waiting on them).
#[derive(Debug, Clone, Default)]
pub struct SessionRegistry(Arc<RwLock<HashMap<String, SessionSender>>>);

impl SessionRegistry {
    pub fn get(&self, peer_id: &str) -> Option<SessionSender> {
        self.0.read().expect("registry lock").get(peer_id).cloned()
    }

    /// The peers with a ready session now.
    pub fn ids(&self) -> Vec<String> {
        self.0
            .read()
            .expect("registry lock")
            .keys()
            .cloned()
            .collect()
    }

    fn insert(&self, peer_id: &str, sender: SessionSender) {
        self.0
            .write()
            .expect("registry lock")
            .insert(peer_id.to_owned(), sender);
    }

    fn remove(&self, peer_id: &str) {
        self.0.write().expect("registry lock").remove(peer_id);
    }
}

/// Handle to the peer manager actor.
#[derive(Debug, Clone)]
pub struct PeerManager {
    cmd: mpsc::Sender<Cmd>,
    registry: SessionRegistry,
}

impl PeerManager {
    /// Binds the TCP listener and starts the actor. Returns the handle
    /// and the bound TCP port (to announce).
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        config: PeerManagerConfig,
        core: Core,
        store: Store,
        local: watch::Receiver<Hello>,
        clock: SharedClock,
        discovery: mpsc::Receiver<DiscoveryEvent>,
        inbound: mpsc::Sender<Inbound>,
        cancel: CancellationToken,
    ) -> Result<(Self, u16), PeerError> {
        let listener = Listener::bind(config.listen, config.session.clone())
            .await
            .map_err(HandshakeError::Io)?;
        let port = listener.local_port();
        let v1_enabled = store
            .call(|c| settings::get(c, &settings::COMPAT_V1_ENABLED))
            .await?;
        let peers = store
            .call(|c| repo::peers::list(c))
            .await?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let (cmd, cmd_rx) = mpsc::channel(64);
        let (internal, internal_rx) = mpsc::channel(256);
        let registry = SessionRegistry::default();
        tokio::spawn(accept_loop(
            listener,
            config.session.clone(),
            internal.clone(),
            cancel.clone(),
        ));
        let events = EventLog::new(core.clone(), store.clone(), clock.clone());
        let actor = Actor {
            events,
            presence: Presence::new(config.peer_timeout_secs),
            config,
            core,
            store,
            local,
            clock,
            inbound,
            internal,
            peers,
            sessions: HashMap::new(),
            connecting: HashSet::new(),
            dialing: HashMap::new(),
            downgraded: HashSet::new(),
            v1_enabled,
            conflicts: HashMap::new(),
            backoff: HashMap::new(),
            next_sid: 0,
            registry: registry.clone(),
        };
        tokio::spawn(actor.run(cmd_rx, internal_rx, discovery, cancel));
        Ok((Self { cmd, registry }, port))
    }

    /// Trusted, ready sessions (for the chat / transfer services).
    pub fn registry(&self) -> SessionRegistry {
        self.registry.clone()
    }

    async fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, PeerError> {
        let (tx, rx) = oneshot::channel();
        self.cmd
            .send(make(tx))
            .await
            .map_err(|_| PeerError::Stopped)?;
        rx.await.map_err(|_| PeerError::Stopped)
    }

    pub async fn list(&self) -> Result<Vec<PeerView>, PeerError> {
        self.ask(Cmd::List).await
    }

    pub async fn get(&self, id: &str) -> Result<Option<PeerView>, PeerError> {
        self.ask(|r| Cmd::Get(id.to_owned(), r)).await
    }

    pub async fn set_trust(&self, id: &str, trust: Trust) -> Result<(), PeerError> {
        self.ask(|r| Cmd::SetTrust(id.to_owned(), trust, r)).await?
    }

    pub async fn rename(&self, id: &str, name: Option<String>) -> Result<(), PeerError> {
        self.ask(|r| Cmd::Rename(id.to_owned(), name, r)).await?
    }

    /// Pins a peer to the top of the list and/or mutes its notifications.
    /// Tells connected v2 peers with the `profile` cap about a new display
    /// name (T-910); others see it on their next session or announce.
    pub async fn broadcast_profile(&self, nick: &str) {
        let _ = self.cmd.send(Cmd::Profile(nick.to_owned())).await;
    }

    /// Applies `compat.v1_enabled` (T-1003): off ends live v1 sessions,
    /// refuses new ones and stops dialling v1 peers.
    pub async fn set_v1_enabled(&self, on: bool) -> Result<(), PeerError> {
        self.ask(|r| Cmd::SetV1Enabled(on, r)).await
    }

    /// `ip:port` of other NodeTalk copies announcing our identity
    /// recently (T-1005).
    pub async fn identity_conflicts(&self) -> Result<Vec<String>, PeerError> {
        self.ask(Cmd::Conflicts).await
    }

    /// Picks up peers added to the database behind the manager's back
    /// (a 0.1.x import, T-1001). Known peers keep their live state.
    pub async fn reload(&self) -> Result<(), PeerError> {
        self.ask(Cmd::Reload).await?
    }

    /// See [`PeerView::shared_caps`]; `false` for unknown peers.
    pub async fn supports(&self, id: &str, cap: &str) -> Result<bool, PeerError> {
        Ok(self
            .get(id)
            .await?
            .is_some_and(|v| v.shared_caps.iter().any(|c| c == cap)))
    }

    /// Lets a peer with a bound key connect without encryption (FR-I7).
    pub async fn set_allow_downgrade(&self, id: &str, allow: bool) -> Result<(), PeerError> {
        self.ask(|r| Cmd::AllowDowngrade(id.to_owned(), allow, r))
            .await?
    }

    pub async fn set_flags(&self, id: &str, pinned: bool, muted: bool) -> Result<(), PeerError> {
        self.ask(|r| Cmd::SetFlags(id.to_owned(), pinned, muted, r))
            .await?
    }

    /// Closes the session and forgets the peer with its history. It comes
    /// back as a new, untrusted peer if it is still on the network.
    pub async fn remove(&self, id: &str) -> Result<(), PeerError> {
        self.ask(|r| Cmd::Remove(id.to_owned(), r)).await?
    }

    /// Sender of the live session with a peer, if any.
    pub async fn sender(&self, id: &str) -> Result<Option<SessionSender>, PeerError> {
        self.ask(|r| Cmd::Sender(id.to_owned(), r)).await
    }

    /// Connects to `addr` (manual add, FR-D6). Trust is still required.
    pub async fn connect_manual(&self, addr: SocketAddr) -> Result<PeerView, PeerError> {
        self.ask(|r| Cmd::ConnectManual(addr, r)).await?
    }
}

async fn accept_loop(
    listener: Listener,
    config: SessionConfig,
    internal: mpsc::Sender<Internal>,
    cancel: CancellationToken,
) {
    loop {
        let accepted = tokio::select! {
            () = cancel.cancelled() => return,
            r = listener.accept_raw() => r,
        };
        let Ok((stream, addr)) = accepted else {
            continue;
        };
        let (config, internal) = (config.clone(), internal.clone());
        tokio::spawn(async move {
            match PendingSession::from_stream(stream, addr, config).await {
                Ok(pending) => {
                    let _ = internal.send(Internal::Pending(pending)).await;
                }
                Err(e) => tracing::debug!(%addr, error = %e, "incoming handshake failed"),
            }
        });
    }
}

struct Live {
    sid: u64,
    sender: SessionSender,
    encrypted: bool,
    /// SessionUp was delivered to the services.
    up: bool,
    /// We dialled (or the peer did).
    outgoing: bool,
    since: std::time::Instant,
}

/// A second session with a peer within this time of the first is a
/// crossed dial (both sides called at once), not a reconnect (T-B06).
const CROSSED_DIAL: Duration = Duration::from_secs(5);

struct Actor {
    config: PeerManagerConfig,
    core: Core,
    store: Store,
    local: watch::Receiver<Hello>,
    clock: SharedClock,
    inbound: mpsc::Sender<Inbound>,
    internal: mpsc::Sender<Internal>,
    peers: HashMap<String, Peer>,
    presence: Presence,
    sessions: HashMap<String, Live>,
    connecting: HashSet<String>,
    /// Addresses being dialled, with the callers that asked again while
    /// the dial was under way: one dial per address, so a manual connect
    /// and a redial never open two sessions to one peer (T-B06).
    dialing: HashMap<SocketAddr, Vec<Reply<Result<PeerView, PeerError>>>>,
    /// Peers whose last connection was refused as a downgrade.
    downgraded: HashSet<String>,
    /// `compat.v1_enabled` (FR-X3).
    v1_enabled: bool,
    /// Copies of our identity elsewhere: `ip:port` → last announce (T-1005).
    conflicts: HashMap<String, i64>,
    backoff: HashMap<String, (Backoff, i64)>,
    next_sid: u64,
    registry: SessionRegistry,
    events: EventLog,
}

impl Actor {
    async fn run(
        mut self,
        mut cmd_rx: mpsc::Receiver<Cmd>,
        mut internal_rx: mpsc::Receiver<Internal>,
        mut discovery: mpsc::Receiver<DiscoveryEvent>,
        cancel: CancellationToken,
    ) {
        let mut sweep = tokio::time::interval(self.config.sweep_interval);
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                Some(cmd) = cmd_rx.recv() => self.command(cmd).await,
                Some(msg) = internal_rx.recv() => self.internal(msg).await,
                Some(ev) = discovery.recv() => self.discovery(ev).await,
                _ = sweep.tick() => self.sweep().await,
            }
        }
        let senders: Vec<SessionSender> = self.sessions.drain().map(|(_, l)| l.sender).collect();
        for s in senders {
            let _ = tokio::time::timeout(Duration::from_secs(1), s.close(Some("shutdown".into())))
                .await;
        }
    }

    fn own_id(&self) -> String {
        self.local.borrow().peer_id.clone()
    }

    fn view(&self, id: &str) -> Option<PeerView> {
        self.peers.get(id).map(|p| {
            let live = self.sessions.get(id);
            let connected = live.is_some();
            let encrypted = live.is_some_and(|l| l.encrypted);
            // v2 features travel only inside encrypted sessions.
            let v2 = if connected {
                encrypted
            } else {
                p.pubkey.is_some()
            };
            PeerView {
                peer: p.clone(),
                online: connected || self.presence.is_online(id),
                connected,
                encrypted,
                downgrade_rejected: self.downgraded.contains(id),
                outdated: !self.v1_enabled && !encrypted && p.proto_max < 2,
                shared_caps: if v2 {
                    caps::shared(&p.caps)
                } else {
                    Vec::new()
                },
            }
        })
    }

    fn publish(&self, id: &str) {
        if let Some(peer) = self.view(id) {
            self.core.emit(CoreEvent::PeerUpdated { peer });
        }
    }

    async fn persist(&self, id: &str) {
        if let Some(p) = self.peers.get(id).cloned()
            && let Err(e) = self.store.call(move |c| repo::peers::upsert(c, &p)).await
        {
            tracing::warn!(error = %e, "failed to persist peer");
        }
    }

    async fn log(&self, level: EventLevel, kind: EventKind, peer_id: &str, text: Option<String>) {
        self.events.log(level, kind, Some(peer_id), text).await;
    }

    /// Tells a peer we trust it now (T-1606): it sends again what we
    /// dropped before. Only on encrypted sessions with the `trusted` cap.
    fn say_trusted(&self, id: &str) {
        let Some(live) = self.sessions.get(id).filter(|l| l.encrypted) else {
            return;
        };
        if !self
            .view(id)
            .is_some_and(|v| v.shared_caps.iter().any(|c| c == caps::TRUSTED))
        {
            return;
        }
        let sender = live.sender.clone();
        tokio::spawn(async move { sender.send(Message::Trusted {}).await });
    }

    async fn deliver(&self, peer_id: &str, event: InboundEvent) {
        let _ = self
            .inbound
            .send(Inbound {
                peer_id: peer_id.to_owned(),
                event,
            })
            .await;
    }

    // ---------------------------------------------------------- commands

    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::List(r) => {
                let mut ids: Vec<&String> = self.peers.keys().collect();
                ids.sort();
                let _ = r.send(ids.into_iter().filter_map(|id| self.view(id)).collect());
            }
            Cmd::Get(id, r) => {
                let _ = r.send(self.view(&id));
            }
            Cmd::SetTrust(id, trust, r) => {
                let _ = r.send(self.set_trust(&id, trust).await);
            }
            Cmd::Rename(id, name, r) => {
                let result = match self.peers.get_mut(&id) {
                    Some(p) => {
                        p.display_name = name.filter(|n| !n.is_empty());
                        self.persist(&id).await;
                        self.publish(&id);
                        Ok(())
                    }
                    None => Err(PeerError::NotFound(id)),
                };
                let _ = r.send(result);
            }
            Cmd::SetFlags(id, pinned, muted, r) => {
                let result = match self.peers.get_mut(&id) {
                    Some(p) => {
                        p.pinned = pinned;
                        p.muted = muted;
                        self.persist(&id).await;
                        self.publish(&id);
                        Ok(())
                    }
                    None => Err(PeerError::NotFound(id)),
                };
                let _ = r.send(result);
            }
            Cmd::AllowDowngrade(id, allow, r) => {
                let result = match self.peers.get_mut(&id) {
                    Some(p) => {
                        p.allow_downgrade = allow;
                        self.persist(&id).await;
                        if allow {
                            // Try again now instead of waiting for the backoff.
                            self.downgraded.remove(&id);
                            self.backoff.remove(&id);
                        }
                        self.publish(&id);
                        Ok(())
                    }
                    None => Err(PeerError::NotFound(id)),
                };
                let _ = r.send(result);
            }
            Cmd::Profile(nick) => {
                for (id, live) in &self.sessions {
                    let has = self
                        .peers
                        .get(id)
                        .is_some_and(|p| p.caps.iter().any(|c| c == caps::PROFILE));
                    if live.encrypted && has {
                        let msg = Message::Profile {
                            nick: nick.clone(),
                            avatar_hint: None,
                        };
                        let _ = live.sender.send(msg).await;
                    }
                }
            }
            Cmd::Remove(id, r) => {
                let result = self.remove(&id).await;
                let _ = r.send(result);
            }
            Cmd::SetV1Enabled(on, r) => {
                self.v1_enabled = on;
                if !on {
                    for live in self.sessions.values().filter(|l| !l.encrypted) {
                        let sender = live.sender.clone();
                        tokio::spawn(async move {
                            sender.close(Some(PROTO_UNSUPPORTED.into())).await;
                        });
                    }
                }
                let ids: Vec<String> = self.peers.keys().cloned().collect();
                for id in ids {
                    self.publish(&id);
                }
                let _ = r.send(());
            }
            Cmd::Conflicts(r) => {
                let now = self.clock.now_secs();
                let timeout = i64::from(self.config.peer_timeout_secs);
                let mut live: Vec<String> = self
                    .conflicts
                    .iter()
                    .filter(|(_, seen)| now - **seen <= timeout)
                    .map(|(addr, _)| addr.clone())
                    .collect();
                live.sort();
                let _ = r.send(live);
            }
            Cmd::Reload(r) => {
                let result = match self.store.call(|c| repo::peers::list(c)).await {
                    Ok(stored) => {
                        for p in stored {
                            if !self.peers.contains_key(&p.id) {
                                let id = p.id.clone();
                                self.peers.insert(id.clone(), p);
                                self.publish(&id);
                            }
                        }
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                };
                let _ = r.send(result);
            }
            Cmd::Sender(id, r) => {
                let _ = r.send(self.sessions.get(&id).map(|l| l.sender.clone()));
            }
            Cmd::ConnectManual(addr, r) => {
                // Already connected there (a redial got there first).
                let ip = addr.ip().to_string();
                let live = self.peers.values().find(|p| {
                    p.last_ip.as_deref() == Some(ip.as_str())
                        && p.last_port == Some(addr.port())
                        && self.sessions.contains_key(&p.id)
                });
                match live.and_then(|p| self.view(&p.id)) {
                    Some(view) => {
                        let _ = r.send(Ok(view));
                    }
                    None => self.spawn_connect(addr, None, Some(r)),
                }
            }
        }
    }

    /// A plain v1 session from a peer known with a key is refused unless
    /// downgrades are allowed for it or globally (FR-I7, PROTOCOL.md §12).
    async fn refuses_downgrade(&self, id: &str) -> bool {
        let Some(p) = self.peers.get(id).filter(|p| p.pubkey.is_some()) else {
            return false;
        };
        if p.allow_downgrade {
            return false;
        }
        self.store
            .call(|c| settings::get(c, &settings::COMPAT_REJECT_DOWNGRADE))
            .await
            .unwrap_or(true)
    }

    /// A peer just showed up as v1-only while compatibility is off: it is
    /// outdated until it comes back with v2.
    fn note_v1_only(&mut self, id: &str) {
        if let Some(p) = self.peers.get_mut(id).filter(|p| p.pubkey.is_none()) {
            p.proto_max = 1;
        }
        self.publish(id);
    }

    /// Records a refused downgrade: event, UI flag, and a backoff so the
    /// peer is not redialled every announce.
    async fn note_downgrade(&mut self, id: &str) {
        self.connecting.remove(id);
        let first = self.downgraded.insert(id.to_owned());
        let now = self.clock.now_secs();
        let entry = self
            .backoff
            .entry(id.to_owned())
            .or_insert_with(|| (Backoff::default(), now));
        let delay = entry.0.next_delay().as_secs();
        entry.1 = now + i64::try_from(delay).unwrap_or(i64::MAX);
        if first {
            self.log(EventLevel::Warn, EventKind::DowngradeRejected, id, None)
                .await;
        }
        self.publish(id);
    }

    async fn set_trust(&mut self, id: &str, trust: Trust) -> Result<(), PeerError> {
        let peer = self
            .peers
            .get_mut(id)
            .ok_or_else(|| PeerError::NotFound(id.to_owned()))?;
        let previous = peer.trust;
        peer.trust = trust;
        self.persist(id).await;
        match trust {
            Trust::Trusted => {
                if previous != Trust::Trusted {
                    self.log(EventLevel::Info, EventKind::TrustAccepted, id, None)
                        .await;
                }
                if let Some(live) = self.sessions.get_mut(id).filter(|l| !l.up) {
                    live.up = true;
                    self.registry.insert(id, live.sender.clone());
                    self.deliver(id, InboundEvent::SessionUp).await;
                    self.say_trusted(id);
                }
            }
            Trust::Unknown => {
                if let Some(live) = self.sessions.get_mut(id).filter(|l| l.up) {
                    live.up = false;
                    self.registry.remove(id);
                    self.deliver(id, InboundEvent::SessionDown).await;
                }
            }
            Trust::Blocked => {
                self.registry.remove(id);
                if let Some(live) = self.sessions.get(id) {
                    let sender = live.sender.clone();
                    tokio::spawn(async move { sender.close(Some("blocked".into())).await });
                }
            }
        }
        self.publish(id);
        Ok(())
    }

    async fn remove(&mut self, id: &str) -> Result<(), PeerError> {
        if !self.peers.contains_key(id) {
            return Err(PeerError::NotFound(id.to_owned()));
        }
        self.registry.remove(id);
        if let Some(live) = self.sessions.remove(id) {
            if live.up {
                self.deliver(id, InboundEvent::SessionDown).await;
            }
            tokio::spawn(async move { live.sender.close(Some("removed".into())).await });
        }
        self.peers.remove(id);
        self.backoff.remove(id);
        self.presence.bye(id);
        let key = id.to_owned();
        self.store
            .call(move |c| repo::peers::delete(c, &key))
            .await?;
        self.core.emit(CoreEvent::PeerRemoved {
            peer_id: id.to_owned(),
        });
        Ok(())
    }

    fn spawn_connect(
        &mut self,
        addr: SocketAddr,
        expected: Option<String>,
        reply: Option<Reply<Result<PeerView, PeerError>>>,
    ) {
        if let Some(waiters) = self.dialing.get_mut(&addr) {
            waiters.extend(reply);
            return;
        }
        self.dialing.insert(addr, Vec::new());
        if let Some(id) = &expected {
            self.connecting.insert(id.clone());
        }
        let local = self.local.borrow().clone();
        let config = self.config.session.clone();
        let internal = self.internal.clone();
        tokio::spawn(async move {
            match Session::connect(addr, local, config).await {
                Ok(session) => {
                    let _ = internal
                        .send(Internal::Connected {
                            session,
                            addr,
                            reply,
                        })
                        .await;
                }
                Err(e) => {
                    tracing::debug!(%addr, error = %e, "connect failed");
                    let error = e.to_string();
                    if let Some(r) = reply {
                        let _ = r.send(Err(e.into()));
                    }
                    let _ = internal
                        .send(Internal::ConnectFailed {
                            peer_id: expected,
                            addr,
                            error,
                        })
                        .await;
                }
            }
        });
    }

    // ---------------------------------------------------------- sessions

    async fn internal(&mut self, msg: Internal) {
        match msg {
            Internal::Pending(pending) => {
                let remote = pending.remote().clone();
                if remote.peer_id.is_empty() || remote.peer_id == self.own_id() {
                    pending.reject("self").await;
                    return;
                }
                if self
                    .peers
                    .get(&remote.peer_id)
                    .is_some_and(|p| p.trust == Trust::Blocked)
                {
                    pending.reject("blocked").await;
                    return;
                }
                if !pending.will_encrypt() && !self.v1_enabled {
                    // FR-X3: v1 is switched off.
                    pending.reject(PROTO_UNSUPPORTED).await;
                    self.note_v1_only(&remote.peer_id);
                    return;
                }
                if !pending.will_encrypt() && self.refuses_downgrade(&remote.peer_id).await {
                    pending.reject("downgrade").await;
                    self.note_downgrade(&remote.peer_id).await;
                    return;
                }
                let local = self.local.borrow().clone();
                match pending.accept(local).await {
                    Ok(session) => {
                        let _ = self.on_session(session, false).await;
                    }
                    Err(e) => tracing::debug!(error = %e, "accept failed"),
                }
            }
            Internal::Connected {
                session,
                addr,
                reply,
            } => {
                let result = self.on_session(session, true).await;
                for w in self.dialing.remove(&addr).unwrap_or_default() {
                    let _ = w.send(match &result {
                        Ok(v) => Ok(v.clone()),
                        Err(e) => Err(HandshakeError::Rejected(Some(e.to_string())).into()),
                    });
                }
                if let Some(r) = reply {
                    let _ = r.send(result);
                }
            }
            Internal::ConnectFailed {
                peer_id,
                addr,
                error,
            } => {
                for w in self.dialing.remove(&addr).unwrap_or_default() {
                    let _ = w.send(Err(HandshakeError::Rejected(Some(error.clone())).into()));
                }
                let Some(peer_id) = peer_id else { return };
                self.connecting.remove(&peer_id);
                let now = self.clock.now_secs();
                let entry = self
                    .backoff
                    .entry(peer_id)
                    .or_insert_with(|| (Backoff::default(), now));
                let delay = entry.0.next_delay().as_secs();
                entry.1 = now + i64::try_from(delay).unwrap_or(i64::MAX);
            }
            Internal::Session {
                peer_id,
                sid,
                event,
            } => self.session_event(peer_id, sid, event).await,
        }
    }

    /// Registers an established session (either direction).
    async fn on_session(
        &mut self,
        session: Session,
        outgoing: bool,
    ) -> Result<PeerView, PeerError> {
        let remote = session.remote().clone();
        let addr = session.peer_addr();
        let rid = remote.peer_id.clone();
        // Verified Noise static key (v2), as stored: 64 hex chars.
        let key = session.remote_key().map(hex::encode);
        if rid.is_empty() || rid == self.own_id() {
            session.sender().close(Some("self".into())).await;
            return Err(PeerError::Handshake(HandshakeError::Protocol(
                "connected to self".into(),
            )));
        }
        if key.is_none() && !self.v1_enabled {
            session.sender().close(Some(PROTO_UNSUPPORTED.into())).await;
            self.connecting.remove(&rid);
            self.note_v1_only(&rid);
            return Err(PeerError::Handshake(HandshakeError::Rejected(Some(
                PROTO_UNSUPPORTED.into(),
            ))));
        }
        if key.is_none() && self.refuses_downgrade(&rid).await {
            session.sender().close(Some("downgrade".into())).await;
            self.note_downgrade(&rid).await;
            return Err(PeerError::Handshake(HandshakeError::Rejected(Some(
                "downgrade".into(),
            ))));
        }
        self.connecting.remove(&rid);
        self.downgraded.remove(&rid);
        if let Some(b) = self.backoff.get_mut(&rid) {
            b.0.reset();
        }
        let ask_upgrade = key.is_some()
            && self
                .store
                .call(|c| settings::get(c, &settings::TRUST_V1_UPGRADE))
                .await
                .is_ok_and(|v| v == "ask");
        let now = self.clock.now_secs();
        let mut trust_request = None;
        let mut upgraded = false;
        match self.peers.get_mut(&rid) {
            None => {
                self.peers.insert(
                    rid.clone(),
                    Peer {
                        id: rid.clone(),
                        fingerprint: remote.fingerprint.clone(),
                        nickname: remote.nick.clone(),
                        last_ip: Some(addr.ip().to_string()),
                        last_port: outgoing.then_some(addr.port()),
                        last_seen: Some(now),
                        created_at: now,
                        app_version: remote.app_version.clone(),
                        pubkey: key.clone(),
                        proto_max: if key.is_some() { 2 } else { 1 },
                        caps: remote.caps.clone().unwrap_or_default(),
                        platform: remote.platform.clone(),
                        ..Peer::default()
                    },
                );
                self.log(
                    EventLevel::Info,
                    EventKind::PeerDiscovered,
                    &rid,
                    Some(remote.nick.clone()),
                )
                .await;
                trust_request = Some(TrustReason::New);
            }
            Some(p) => {
                let key_changed = match (&p.pubkey, &key) {
                    // A bound key that differs (FR-I5): ask again. The new
                    // key replaces the binding; trusting it re-trusts.
                    (Some(bound), Some(new)) => bound != new,
                    // v1 sessions are judged by the fingerprint, as in 0.1.x.
                    (_, None) => p.fingerprint != remote.fingerprint,
                    (None, Some(_)) => false,
                };
                if key.is_some() && p.pubkey.is_none() && p.trust == Trust::Trusted {
                    // First v2 contact of a trusted v1 peer: bind (TOFU, FR-I6).
                    upgraded = true;
                }
                if key_changed && p.trust == Trust::Trusted {
                    p.trust = Trust::Unknown;
                    trust_request = Some(TrustReason::KeyChanged);
                } else if upgraded && ask_upgrade {
                    // Policy "ask": the new key needs a fresh decision.
                    p.trust = Trust::Unknown;
                    trust_request = Some(TrustReason::Upgraded);
                } else if p.trust == Trust::Unknown {
                    trust_request = Some(TrustReason::New);
                }
                if let Some(k) = &key {
                    p.pubkey = Some(k.clone());
                    p.proto_max = p.proto_max.max(2);
                }
                if let Some(caps) = &remote.caps {
                    p.caps.clone_from(caps);
                }
                if remote.platform.is_some() {
                    p.platform.clone_from(&remote.platform);
                }
                p.fingerprint.clone_from(&remote.fingerprint);
                if !remote.nick.is_empty() {
                    p.nickname.clone_from(&remote.nick);
                }
                p.last_ip = Some(addr.ip().to_string());
                if outgoing {
                    // Incoming connections come from ephemeral ports.
                    p.last_port = Some(addr.port());
                }
                p.last_seen = Some(now);
                if remote.app_version.is_some() {
                    p.app_version.clone_from(&remote.app_version);
                }
            }
        }
        if trust_request == Some(TrustReason::KeyChanged) {
            self.log(EventLevel::Warn, EventKind::KeyChanged, &rid, None)
                .await;
        }
        if upgraded {
            self.log(EventLevel::Info, EventKind::ProtoUpgraded, &rid, None)
                .await;
        }
        self.persist(&rid).await;

        let trust = self.peers[&rid].trust;
        if trust == Trust::Blocked {
            session.sender().close(Some("blocked".into())).await;
            self.publish(&rid);
            return Err(PeerError::Handshake(HandshakeError::Rejected(Some(
                "blocked".into(),
            ))));
        }

        // Crossed dials: both sides keep the session the lower id dialled,
        // whichever came first. A late one replaces a stale old session.
        let lower_dials = |outgoing: bool, own: &str| outgoing == (own < rid.as_str());
        let own = self.own_id();
        if let Some(old) = self.sessions.get(&rid)
            && old.since.elapsed() < CROSSED_DIAL
            && lower_dials(old.outgoing, &own)
            && !lower_dials(outgoing, &own)
        {
            session.sender().close(Some("duplicate".into())).await;
            return Ok(self.view(&rid).expect("peer known"));
        }
        if let Some(old) = self.sessions.remove(&rid) {
            if old.up {
                self.registry.remove(&rid);
                self.deliver(&rid, InboundEvent::SessionDown).await;
            }
            tokio::spawn(async move { old.sender.close(Some("replaced".into())).await });
        }
        self.next_sid += 1;
        let sid = self.next_sid;
        let encrypted = session.is_encrypted();
        let (_, _, sender, mut events) = session.into_parts();
        let internal = self.internal.clone();
        let peer_id = rid.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                let _ = internal
                    .send(Internal::Session {
                        peer_id: peer_id.clone(),
                        sid,
                        event,
                    })
                    .await;
            }
        });
        let up = trust == Trust::Trusted;
        if up {
            self.registry.insert(&rid, sender.clone());
        }
        self.sessions.insert(
            rid.clone(),
            Live {
                sid,
                sender,
                encrypted,
                up,
                outgoing,
                since: std::time::Instant::now(),
            },
        );
        if up {
            self.deliver(&rid, InboundEvent::SessionUp).await;
            self.say_trusted(&rid);
        }
        let view = self.view(&rid).expect("peer just inserted");
        self.core
            .emit(CoreEvent::PeerUpdated { peer: view.clone() });
        if let Some(reason) = trust_request {
            self.core.emit(CoreEvent::TrustRequested {
                peer: view.clone(),
                reason,
            });
        }
        Ok(view)
    }

    async fn session_event(&mut self, peer_id: String, sid: u64, event: SessionEvent) {
        let Some(live) = self.sessions.get(&peer_id).filter(|l| l.sid == sid) else {
            return;
        };
        match event {
            SessionEvent::Closed(reason) => {
                let up = live.up;
                self.sessions.remove(&peer_id);
                // "Last seen" is when the peer left, not when it came
                // (T-1607).
                let now = self.clock.now_secs();
                if let Some(p) = self.peers.get_mut(&peer_id) {
                    p.last_seen = Some(now);
                    self.persist(&peer_id).await;
                }
                if up {
                    self.registry.remove(&peer_id);
                    self.deliver(&peer_id, InboundEvent::SessionDown).await;
                }
                if !matches!(reason, CloseReason::Local) {
                    tracing::debug!(peer = %peer_id, ?reason, "session closed");
                }
                self.publish(&peer_id);
            }
            SessionEvent::Message(Message::Profile { nick, .. }) => {
                // v2 only; the local display name still wins (FR-I8).
                let nick = nick.trim().to_owned();
                let valid = !nick.is_empty()
                    && nick.chars().count() <= MAX_NICK_CHARS
                    && !nick.chars().any(char::is_control);
                if live.encrypted
                    && valid
                    && let Some(p) = self.peers.get_mut(&peer_id)
                    && p.nickname != nick
                {
                    p.nickname = nick;
                    self.persist(&peer_id).await;
                    self.publish(&peer_id);
                }
            }
            SessionEvent::Message(msg) if live.up => {
                self.deliver(&peer_id, InboundEvent::Message(msg)).await
            }
            SessionEvent::Binary(data) if live.up => {
                self.deliver(&peer_id, InboundEvent::Binary(data)).await
            }
            // Untrusted peers: nothing beyond the handshake (FR-I3), but
            // share requests get an empty answer so the asker stops
            // waiting (T-1511). v2 messages count only when encrypted.
            SessionEvent::Message(msg) => {
                if live.encrypted
                    && let Some(answer) = crate::shares::ops::stranger(&msg)
                    && !answer.req_id.is_empty()
                {
                    let sender = live.sender.clone();
                    tokio::spawn(async move {
                        let _ = sender.send(Message::ShareResult(answer)).await;
                    });
                }
            }
            SessionEvent::Binary(_) => {}
        }
    }

    // --------------------------------------------------------- discovery

    async fn discovery(&mut self, event: DiscoveryEvent) {
        match event {
            DiscoveryEvent::Announced { announce, from } => self.announced(announce, from).await,
            DiscoveryEvent::Conflict { from, tcp_port } => {
                let address = SocketAddr::new(from, tcp_port).to_string();
                let now = self.clock.now_secs();
                let timeout = i64::from(self.config.peer_timeout_secs);
                let fresh = self
                    .conflicts
                    .insert(address.clone(), now)
                    .is_none_or(|seen| now - seen > timeout);
                if fresh {
                    tracing::warn!(%address, "another NodeTalk announces our identity");
                    self.events
                        .log(
                            EventLevel::Warn,
                            EventKind::IdentityConflict,
                            None,
                            Some(address.clone()),
                        )
                        .await;
                    self.core.emit(CoreEvent::IdentityConflict { address });
                }
            }
            DiscoveryEvent::Bye { peer_id, .. } => {
                if self.presence.bye(&peer_id) {
                    self.publish(&peer_id);
                }
            }
        }
    }

    async fn announced(&mut self, a: Announce, from: IpAddr) {
        let now = self.clock.now_secs();
        let id = a.peer_id.clone();
        let mut changed = self.presence.seen(&id, now);
        match self.peers.get_mut(&id) {
            None => {
                self.peers.insert(
                    id.clone(),
                    Peer {
                        id: id.clone(),
                        fingerprint: a.fingerprint.clone(),
                        nickname: a.nick.clone(),
                        last_ip: Some(from.to_string()),
                        last_port: Some(a.tcp_port),
                        last_seen: Some(now),
                        created_at: now,
                        app_version: a.app_version.clone(),
                        caps: a.caps.clone().unwrap_or_default(),
                        platform: a.platform.clone(),
                        proto_max: a.proto_max.unwrap_or(1).max(1),
                        ..Peer::default()
                    },
                );
                self.log(
                    EventLevel::Info,
                    EventKind::PeerDiscovered,
                    &id,
                    Some(a.nick.clone()),
                )
                .await;
                self.persist(&id).await;
                changed = true;
            }
            Some(p) => {
                let ip = from.to_string();
                let moved = p.last_ip.as_deref() != Some(&ip) || p.last_port != Some(a.tcp_port);
                let renamed = !a.nick.is_empty() && p.nickname != a.nick;
                p.last_ip = Some(ip);
                p.last_port = Some(a.tcp_port);
                p.last_seen = Some(now);
                if renamed {
                    p.nickname.clone_from(&a.nick);
                }
                // Capabilities change with app updates; the announce says so
                // before the next session does.
                let mut caps_changed = false;
                if let Some(caps) = a.caps.as_ref().filter(|c| **c != p.caps) {
                    p.caps.clone_from(caps);
                    caps_changed = true;
                }
                if a.platform.is_some() && a.platform != p.platform {
                    p.platform.clone_from(&a.platform);
                    caps_changed = true;
                }
                // The announce tells which protocol the peer runs now; a
                // bound key keeps it at v2 (downgrades are handled apart).
                let proto_max =
                    a.proto_max
                        .unwrap_or(1)
                        .max(if p.pubkey.is_some() { 2 } else { 1 });
                if proto_max != p.proto_max {
                    p.proto_max = proto_max;
                    caps_changed = true;
                }
                if moved {
                    // A new address (restart, new port): the failures at
                    // the old one say nothing about it.
                    self.backoff.remove(&id);
                }
                if moved || renamed || caps_changed {
                    self.persist(&id).await;
                    changed = true;
                } else {
                    let ip = from.to_string();
                    let (id2, port) = (id.clone(), a.tcp_port);
                    let _ = self
                        .store
                        .call(move |c| repo::peers::touch(c, &id2, &ip, port, now))
                        .await;
                }
            }
        }
        if changed {
            self.publish(&id);
        }
        self.maybe_connect(&id, SocketAddr::new(from, a.tcp_port), now);
    }

    fn maybe_connect(&mut self, id: &str, addr: SocketAddr, now: i64) {
        let blocked = self
            .peers
            .get(id)
            .is_some_and(|p| p.trust == Trust::Blocked);
        let waiting = self.backoff.get(id).is_some_and(|(_, next)| now < *next);
        // FR-X3: with v1 off, only peers announcing v2 are dialled.
        let v1_only = !self.v1_enabled && self.peers.get(id).is_none_or(|p| p.proto_max < 2);
        if blocked
            || v1_only
            || waiting
            || self.sessions.contains_key(id)
            || self.connecting.contains(id)
            || self.own_id().as_str() >= id
        {
            return;
        }
        self.spawn_connect(addr, Some(id.to_owned()), None);
    }

    async fn sweep(&mut self) {
        for id in self.presence.expire(self.clock.now_secs()) {
            if !self.sessions.contains_key(&id) {
                self.log(EventLevel::Info, EventKind::PeerLost, &id, None)
                    .await;
            }
            self.publish(&id);
        }
        self.redial();
    }

    /// Dials trusted peers without a session at their last address, with
    /// backoff (PRD §12 "cache of last addresses", T-B06): peers added by
    /// IP have no announces to bring them back after a restart, and an
    /// announce that came while an old session was closing is not
    /// repeated. Announcing peers keep the tie-break (the lower id dials).
    fn redial(&mut self) {
        let now = self.clock.now_secs();
        let own = self.own_id();
        let due: Vec<(String, SocketAddr)> = self
            .peers
            .values()
            .filter(|p| p.trust == Trust::Trusted)
            .filter(|p| !self.presence.is_online(&p.id) || own.as_str() < p.id.as_str())
            .filter_map(|p| {
                let ip: IpAddr = p.last_ip.as_deref()?.parse().ok()?;
                Some((p.id.clone(), SocketAddr::new(ip, p.last_port?)))
            })
            .collect();
        for (id, addr) in due {
            let waiting = self.backoff.get(&id).is_some_and(|(_, next)| now < *next);
            let v1_only = !self.v1_enabled && self.peers.get(&id).is_none_or(|p| p.proto_max < 2);
            if waiting
                || v1_only
                || id == own
                || self.dialing.contains_key(&addr)
                || self.sessions.contains_key(&id)
                || self.connecting.contains(&id)
            {
                continue;
            }
            self.spawn_connect(addr, Some(id), None);
        }
    }
}

/// Splits peer traffic between the services: `file_*` messages and
/// binary frames go to transfers, `share_*` to shares, other messages to
/// chat; session up/down to all three.
pub fn route_inbound(mut rx: mpsc::Receiver<Inbound>) -> Routed {
    let (chat_tx, chat) = mpsc::channel(256);
    let (xfer_tx, transfers) = mpsc::channel(256);
    let (share_tx, shares) = mpsc::channel(256);
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let target = match &msg.event {
                InboundEvent::SessionUp | InboundEvent::SessionDown => {
                    let _ = chat_tx.send(msg.clone()).await;
                    let _ = share_tx.send(msg.clone()).await;
                    &xfer_tx
                }
                InboundEvent::Message(Message::Trusted {}) => {
                    let _ = chat_tx.send(msg.clone()).await;
                    &xfer_tx
                }
                InboundEvent::Binary(_) => &xfer_tx,
                InboundEvent::Message(m) if is_file_message(m) => &xfer_tx,
                InboundEvent::Message(m) if is_share_message(m) => &share_tx,
                InboundEvent::Message(_) => &chat_tx,
            };
            let _ = target.send(msg).await;
        }
    });
    Routed {
        chat,
        transfers,
        shares,
    }
}

/// Inbound traffic per service (see [`route_inbound`]).
#[derive(Debug)]
pub struct Routed {
    pub chat: mpsc::Receiver<Inbound>,
    pub transfers: mpsc::Receiver<Inbound>,
    pub shares: mpsc::Receiver<Inbound>,
}

fn is_share_message(m: &Message) -> bool {
    matches!(
        m,
        Message::ShareList { .. }
            | Message::ShareLs { .. }
            | Message::ShareStat { .. }
            | Message::ShareMkdir { .. }
            | Message::ShareRename { .. }
            | Message::ShareDelete { .. }
            | Message::ShareGet { .. }
            | Message::SharePut { .. }
            | Message::ShareThumb { .. }
            | Message::ShareChanged {}
            | Message::ShareResult(_)
    )
}

fn is_file_message(m: &Message) -> bool {
    matches!(
        m,
        Message::FileOffer(_)
            | Message::FileAccept { .. }
            | Message::FileReject { .. }
            | Message::FileChunkReq { .. }
            | Message::FileChunkMeta { .. }
            | Message::FilePause { .. }
            | Message::FileResume { .. }
            | Message::FileComplete { .. }
    )
}
