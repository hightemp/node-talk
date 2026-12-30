//! Public facade of the core (T-512): starts every service from a data
//! directory and exposes async commands plus the event stream. The Tauri
//! shell and `nodetalk-cli` use only this module.

mod files;
mod shares;
pub use crate::localcopy::{LocalJob, LocalJobState};
pub use files::{LocalRoot, Thumbnail};
pub use shares::{RemoteEntry, RemoteListing, RemoteShare, ShareConfig, SharePeerConfig};

use crate::chat::{ChatError, ChatService};
use crate::clock::{SharedClock, SystemClock};
use crate::discovery::{Discovery, DiscoveryConfig};
use crate::events::EventKind;
use crate::identity::{Identity, IdentityError};
use crate::import::{self, ImportError, ImportReport, LegacyDb};
use crate::model::{
    DiscoveryStatus, Draft, Event, EventFilter, EventLevel, ExportFormat, LocalFile, Message,
    NetworkStatus, Transfer, Trust,
};
use crate::net::SessionConfig;
use crate::peers::{PeerError, PeerManager, PeerManagerConfig, PeerView, route_inbound};
use crate::proto::v1::{Announce, Hello, PROTO_VERSION};
use crate::proto::v2::StaticKeys;
use crate::shares::service::{Serving, ShareService, TrashFn, system_trash};
use crate::store::{Store, StoreError, repo, settings};
use crate::transfers::{TransferError, TransferService};
use crate::{Core, CoreConfig, CoreError, CoreEvent, CorePaths, VERSION};
use serde::Serialize;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

/// How to start a [`NodeTalk`] instance.
#[derive(Debug, Clone)]
pub struct NodeTalkConfig {
    pub paths: CorePaths,
    /// TCP listen address; `None` = `0.0.0.0:<net.tcp_port setting>`.
    pub listen: Option<SocketAddr>,
    /// Broadcast/multicast discovery on the LAN (off in tests).
    pub lan_discovery: bool,
    pub clock: Option<SharedClock>,
    /// Where a NodeTalk 0.1.x database may be (T-1001): the first one
    /// found is copied in on the first start; empty = no import.
    pub legacy_db: Vec<PathBuf>,
    /// The update service (T-1203); `None` = no checks (tests, CLI).
    pub updates: Option<UpdateConfig>,
    /// Speak exactly like NodeTalk 0.1.9 on the wire: protocol v1 only,
    /// no key, capabilities or platform in hello and announce (T-1306).
    /// For interop tests and `nodetalk-cli --proto 1`, never the app.
    pub proto_v1_only: bool,
    /// Moves deleted files to the trash (shared folders, Files section);
    /// `None` = the system trash. Tests inject their own.
    pub trash: Option<TrashHook>,
    /// Tests only: a pause after each chunk of a local copy (T-1510), so
    /// it can be cancelled midway.
    pub copy_pause: Option<std::time::Duration>,
}

/// A trash function for [`NodeTalkConfig::trash`].
#[derive(Clone)]
pub struct TrashHook(pub TrashFn);

impl std::fmt::Debug for TrashHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TrashHook")
    }
}

/// What the update service needs from the app build.
#[derive(Debug, Clone)]
pub struct UpdateConfig {
    /// Where `stable.json` / `beta.json` live.
    pub base_url: String,
    /// This build's version.
    pub app_version: String,
    /// Update signing keys compiled into the app (FR-UP3).
    pub pubkeys: Vec<String>,
    /// Plain HTTP for local test servers.
    pub allow_http: bool,
    /// Run scheduled checks (FR-UP5); off in tests.
    pub schedule: bool,
}

/// The update state for Settings → Updates (T-1210).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UpdateStatus {
    /// Updates are possible in this build (a key is compiled in).
    pub available: bool,
    pub mode: crate::update::Mode,
    pub channel: crate::update::Channel,
    pub current: String,
    /// Unix time; 0 = never.
    pub last_check: u64,
    pub skipped: Option<String>,
    pub offer: Option<crate::update::UpdateOffer>,
}

/// The update service of a running node.
struct Updater {
    config: UpdateConfig,
    client: crate::update::UpdateClient,
    /// The last offer and the manifest behind it (to install from).
    last: std::sync::Mutex<Option<(crate::update::UpdateOffer, crate::update::Manifest)>>,
}

impl NodeTalkConfig {
    pub fn new(paths: CorePaths) -> Self {
        Self {
            paths,
            listen: None,
            lan_discovery: true,
            clock: None,
            legacy_db: Vec::new(),
            updates: None,
            proto_v1_only: false,
            trash: None,
            copy_pause: None,
        }
    }
}

/// A 0.1.x database on this device and the last import (T-1001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LegacyStatus {
    pub found: Option<LegacyDb>,
    pub last: Option<ImportReport>,
}

/// This device as shown in Settings → Profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct IdentityInfo {
    pub peer_id: String,
    pub fingerprint: String,
    pub public_key: String,
    pub safety_code: String,
    pub nick: String,
}

/// Unread messages of one peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UnreadCount {
    pub peer_id: String,
    pub count: u32,
}

/// Error returned to the UI as `{ "kind": …, "message": … }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[error("{message}")]
pub struct ApiError {
    pub kind: ApiErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ApiErrorKind {
    NotTrusted,
    NotFound,
    /// A peer's share refused for a missing right.
    Denied,
    /// The target already exists (a peer's share).
    Exists,
    InvalidInput,
    InvalidState,
    Io,
    Storage,
    Network,
    Stopped,
}

impl ApiError {
    pub fn new(kind: ApiErrorKind, message: impl ToString) -> Self {
        Self {
            kind,
            message: message.to_string(),
        }
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        let kind = match e {
            StoreError::NotFound(_) => ApiErrorKind::NotFound,
            StoreError::Closed => ApiErrorKind::Stopped,
            _ => ApiErrorKind::Storage,
        };
        Self::new(kind, e)
    }
}

impl From<ChatError> for ApiError {
    fn from(e: ChatError) -> Self {
        let kind = match &e {
            ChatError::NotTrusted(_) => ApiErrorKind::NotTrusted,
            ChatError::Outdated(_) => ApiErrorKind::InvalidState,
            ChatError::Empty
            | ChatError::TooLong(_)
            | ChatError::BadReply(_)
            | ChatError::BadEmoji => ApiErrorKind::InvalidInput,
            ChatError::NotFound(_) => ApiErrorKind::NotFound,
            ChatError::NotChangeable(_) | ChatError::Unsupported { .. } => {
                ApiErrorKind::InvalidState
            }
            ChatError::Store(_) => ApiErrorKind::Storage,
            ChatError::Stopped => ApiErrorKind::Stopped,
        };
        Self::new(kind, e)
    }
}

impl From<TransferError> for ApiError {
    fn from(e: TransferError) -> Self {
        let kind = match &e {
            TransferError::NotTrusted(_) => ApiErrorKind::NotTrusted,
            TransferError::Outdated(_) => ApiErrorKind::InvalidState,
            TransferError::Source { .. } | TransferError::Destination { .. } => ApiErrorKind::Io,
            TransferError::NotFound(_) => ApiErrorKind::NotFound,
            TransferError::InvalidState(_) => ApiErrorKind::InvalidState,
            TransferError::Store(_) => ApiErrorKind::Storage,
            TransferError::Stopped => ApiErrorKind::Stopped,
        };
        Self::new(kind, e)
    }
}

impl From<PeerError> for ApiError {
    fn from(e: PeerError) -> Self {
        let kind = match &e {
            PeerError::Handshake(_) => ApiErrorKind::Network,
            PeerError::Store(_) => ApiErrorKind::Storage,
            PeerError::NotFound(_) => ApiErrorKind::NotFound,
            PeerError::Stopped => ApiErrorKind::Stopped,
        };
        Self::new(kind, e)
    }
}

impl From<IdentityError> for ApiError {
    fn from(e: IdentityError) -> Self {
        Self::new(ApiErrorKind::Storage, e)
    }
}

impl From<ImportError> for ApiError {
    fn from(e: ImportError) -> Self {
        let kind = match e {
            ImportError::NotLegacy(_) | ImportError::Exists(_) => ApiErrorKind::InvalidInput,
            ImportError::Sqlite(_) => ApiErrorKind::Storage,
            ImportError::Io(_) => ApiErrorKind::Io,
        };
        Self::new(kind, e)
    }
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        Self::new(ApiErrorKind::Io, e)
    }
}

/// `app_version` a peer in protocol v1 mode reports: the last 0.1.x.
const LEGACY_VERSION: &str = "0.1.9";

fn local_caps() -> Vec<String> {
    crate::proto::v2::caps::LOCAL
        .iter()
        .map(|c| (*c).to_owned())
        .collect()
}

/// `platform` value of the hello (docs/PROTOCOL.md §9).
fn platform_name() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        "android" => "android",
        "ios" => "ios",
        _ => "linux",
    }
}

/// Settings that must not be changed through the generic setter.
/// Largest clipboard paste accepted by [`NodeTalk::stage_file`] (32 MiB).
pub const MAX_STAGED_BYTES: usize = 32 * 1024 * 1024;

const PROTECTED_SETTINGS: [&str; 6] = [
    settings::PEER_ID.name,
    settings::FINGERPRINT.name,
    settings::IMPORT_LAST.name,
    // Trust in signing keys comes from signatures only.
    settings::UPDATE_KEYS.name,
    settings::UPDATE_LAST_CHECK.name,
    settings::APP_VERSION.name,
];

/// A running NodeTalk node.
pub struct NodeTalk {
    core: Core,
    store: Store,
    peers: PeerManager,
    chat: ChatService,
    transfers: TransferService,
    shares: ShareService,
    trash: TrashFn,
    local_jobs: crate::localcopy::LocalJobs,
    discovery: Option<Discovery>,
    discovery_status: DiscoveryStatus,
    default_downloads: PathBuf,
    hello: watch::Sender<Hello>,
    announce: watch::Sender<Announce>,
    identity: IdentityInfo,
    tcp_port: u16,
    clock: SharedClock,
    legacy_db: Vec<PathBuf>,
    updater: Option<std::sync::Arc<Updater>>,
}

/// First start (no database yet): copies the first 0.1.x database found.
/// A failed import is logged and the node starts empty.
async fn first_run_import(candidates: &[PathBuf], db: &Path, now: i64) -> Option<ImportReport> {
    if candidates.is_empty() || db.exists() {
        return None;
    }
    let (candidates, db) = (candidates.to_vec(), db.to_path_buf());
    tokio::task::spawn_blocking(move || {
        let found = import::find(&candidates)?;
        match import::import_fresh(Path::new(&found.path), &db, now) {
            Ok(report) => {
                tracing::info!(source = %report.source, "imported the NodeTalk 0.1.x database");
                Some(report)
            }
            Err(e) => {
                tracing::warn!(error = %e, source = %found.path, "0.1.x import failed; starting fresh");
                let _ = std::fs::remove_file(&db);
                None
            }
        }
    })
    .await
    .ok()
    .flatten()
}

fn import_summary(r: &ImportReport) -> String {
    format!(
        "{}: {} peers, {} messages, {} transfers, {} events, {} settings",
        r.source, r.peers, r.messages, r.transfers, r.events, r.settings
    )
}

impl NodeTalk {
    pub async fn start(config: NodeTalkConfig) -> Result<Self, ApiError> {
        let paths = config.paths.clone();
        let core = Core::start(CoreConfig::default(), paths.clone()).await?;
        let clock: SharedClock = config.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let imported =
            first_run_import(&config.legacy_db, &paths.db_file(), clock.now_secs()).await;
        let store = Store::open(&paths.db_file()).await?;
        if let Some(report) = imported.clone() {
            store.call(move |c| import::remember(c, &report)).await?;
        }
        let key_file = paths.identity_key_file();
        let identity = store
            .call(move |c| {
                Identity::load_or_create(c, &key_file)
                    .map(|(id, _)| id)
                    .map_err(|e| StoreError::NotFound(e.to_string()))
            })
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Storage, e))?;
        let (nick, tcp_port, discovery_port, group, mcast_port, timeout, downloads) = store
            .call(|c| {
                Ok((
                    settings::get(c, &settings::DISPLAY_NAME)?,
                    settings::get(c, &settings::TCP_PORT)?,
                    settings::get(c, &settings::DISCOVERY_PORT)?,
                    settings::get(c, &settings::MULTICAST_GROUP)?,
                    settings::get(c, &settings::MULTICAST_PORT)?,
                    settings::get(c, &settings::PEER_TIMEOUT_SECS)?,
                    settings::get(c, &settings::DOWNLOADS_DIR)?,
                ))
            })
            .await?;
        let downloads = if downloads.is_empty() {
            paths.downloads_dir().to_path_buf()
        } else {
            PathBuf::from(downloads)
        };

        let v1_only = config.proto_v1_only;
        let (hello, hello_rx) = watch::channel(if v1_only {
            Hello {
                proto: PROTO_VERSION,
                peer_id: identity.peer_id().to_owned(),
                fingerprint: identity.fingerprint().to_owned(),
                nick: nick.clone(),
                app_version: Some(LEGACY_VERSION.to_owned()),
                ..Hello::default()
            }
        } else {
            Hello {
                proto: PROTO_VERSION,
                peer_id: identity.peer_id().to_owned(),
                fingerprint: identity.fingerprint().to_owned(),
                nick: nick.clone(),
                app_version: Some(VERSION.to_owned()),
                // Only features this build implements (docs/PROTOCOL.md §11).
                caps: Some(local_caps()),
                platform: Some(platform_name().to_owned()),
                ..Hello::default()
            }
        });
        let keys = Arc::new(StaticKeys {
            secret: identity.secret_bytes(),
            public: *identity.public_key(),
        });
        let (discovery_tx, discovery_rx) = mpsc::channel(256);
        let (inbound_tx, inbound_rx) = mpsc::channel(512);
        let listen = config
            .listen
            .unwrap_or_else(|| SocketAddr::from((Ipv4Addr::UNSPECIFIED, tcp_port)));
        let (peers, tcp_port) = PeerManager::start(
            PeerManagerConfig {
                listen,
                session: SessionConfig {
                    // Without a key a session speaks v1 only.
                    keys: (!v1_only).then(|| keys.clone()),
                    ..SessionConfig::default()
                },
                peer_timeout_secs: timeout,
                sweep_interval: Duration::from_secs(1),
            },
            core.clone(),
            store.clone(),
            hello_rx,
            clock.clone(),
            discovery_rx,
            inbound_tx,
            core.cancellation(),
        )
        .await?;

        let (announce, announce_rx) = watch::channel(if v1_only {
            Announce {
                proto: PROTO_VERSION,
                peer_id: identity.peer_id().to_owned(),
                fingerprint: identity.fingerprint().to_owned(),
                nick: nick.clone(),
                tcp_port,
                ts: 0,
                app_version: Some(LEGACY_VERSION.to_owned()),
                proto_max: None,
                pk: None,
                platform: None,
                caps: None,
            }
        } else {
            Announce {
                proto: PROTO_VERSION,
                peer_id: identity.peer_id().to_owned(),
                fingerprint: identity.fingerprint().to_owned(),
                nick: nick.clone(),
                tcp_port,
                ts: 0,
                app_version: Some(VERSION.to_owned()),
                proto_max: Some(crate::proto::v2::PROTO_MAX),
                pk: Some(identity.public_key_b64()),
                platform: Some(platform_name().to_owned()),
                caps: Some(local_caps()),
            }
        });
        let (discovery, discovery_status) = if config.lan_discovery {
            let group = group.parse().unwrap_or(Ipv4Addr::new(239, 255, 42, 99));
            let cfg = DiscoveryConfig::lan(discovery_port, group, mcast_port);
            match Discovery::start(cfg, announce_rx, discovery_tx, core.cancellation()).await {
                Ok(d) => (Some(d), DiscoveryStatus::Active),
                Err(e) => {
                    tracing::warn!(error = %e, "LAN discovery unavailable; manual add still works");
                    (
                        None,
                        DiscoveryStatus::Failed {
                            error: e.to_string(),
                        },
                    )
                }
            }
        } else {
            (None, DiscoveryStatus::Disabled)
        };

        let trash = config.trash.clone().map_or_else(system_trash, |h| h.0);
        let routed = route_inbound(inbound_rx);
        let chat = ChatService::start(
            core.clone(),
            store.clone(),
            peers.clone(),
            clock.clone(),
            routed.chat,
        )
        .await?;
        let transfers = TransferService::start(
            core.clone(),
            store.clone(),
            peers.clone(),
            clock.clone(),
            downloads,
            routed.transfers,
        )
        .await?;
        let shares = ShareService::start(
            core.clone(),
            store.clone(),
            peers.registry(),
            clock.clone(),
            Serving {
                protected: vec![paths.data_dir().to_path_buf()],
                trash: trash.clone(),
            },
            transfers.clone(),
            routed.shares,
        );
        let identity = IdentityInfo {
            peer_id: identity.peer_id().to_owned(),
            fingerprint: identity.fingerprint().to_owned(),
            public_key: identity.public_key_b64(),
            safety_code: identity.safety_code(),
            nick,
        };
        tracing::info!(peer_id = %identity.peer_id, tcp_port, "NodeTalk started");
        let local_jobs =
            crate::localcopy::LocalJobs::new(core.clone(), trash.clone(), config.copy_pause);
        let node = Self {
            core,
            store,
            peers,
            chat,
            transfers,
            shares,
            trash,
            local_jobs,
            discovery,
            discovery_status,
            default_downloads: paths.downloads_dir().to_path_buf(),
            hello,
            announce,
            identity,
            tcp_port,
            clock,
            legacy_db: config.legacy_db,
            updater: None,
        };
        let node = node.with_updater(config.updates)?;
        if let Some(report) = imported {
            let text = import_summary(&report);
            node.log_event(EventLevel::Info, EventKind::ImportDone, None, Some(&text))
                .await;
        }
        Ok(node)
    }

    /// Who we are; the nickname follows renames (`set_display_name`).
    pub fn identity(&self) -> IdentityInfo {
        IdentityInfo {
            nick: self.hello.borrow().nick.clone(),
            ..self.identity.clone()
        }
    }

    pub fn tcp_port(&self) -> u16 {
        self.tcp_port
    }

    pub fn paths(&self) -> &CorePaths {
        self.core.paths()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.core.subscribe()
    }

    /// Stops all services (sends `bye`, closes sessions).
    pub async fn shutdown(&self) {
        self.core.shutdown().await;
        if let Some(d) = &self.discovery {
            let _ = tokio::time::timeout(Duration::from_secs(1), d.stopped()).await;
        }
    }

    // ------------------------------------------------------------ profile

    pub async fn set_display_name(&self, name: &str) -> Result<(), ApiError> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(ApiError::new(
                ApiErrorKind::InvalidInput,
                "display name is empty",
            ));
        }
        let value = name.clone();
        self.store
            .call(move |c| settings::set(c, &settings::DISPLAY_NAME, &value))
            .await?;
        self.hello.send_modify(|h| h.nick.clone_from(&name));
        self.announce.send_modify(|a| a.nick.clone_from(&name));
        if let Some(d) = &self.discovery {
            d.announce_now();
        }
        self.peers.broadcast_profile(&name).await;
        Ok(())
    }

    /// Discovery, listening port, own addresses and the downloads folder
    /// (empty/error states and diagnostics, T-814).
    pub async fn network_status(&self) -> Result<NetworkStatus, ApiError> {
        let configured = self
            .store
            .call(|c| settings::get(c, &settings::DOWNLOADS_DIR))
            .await?;
        let downloads = if configured.is_empty() {
            self.default_downloads.clone()
        } else {
            PathBuf::from(configured)
        };
        let ((addresses, other_addresses), writable) = {
            let dir = downloads.clone();
            tokio::task::spawn_blocking(move || {
                let (virt, real): (Vec<_>, Vec<_>) = crate::discovery::named_addresses()
                    .into_iter()
                    .partition(|(name, _)| crate::discovery::is_virtual_interface(name));
                let ips = |v: Vec<(String, std::net::Ipv4Addr)>| {
                    unique_addresses(v.into_iter().map(|(_, ip)| ip.to_string()))
                };
                ((ips(real), ips(virt)), dir_writable(&dir))
            })
            .await
            .unwrap_or_default()
        };
        Ok(NetworkStatus {
            discovery: self.discovery_status.clone(),
            tcp_port: self.tcp_port,
            addresses,
            other_addresses,
            downloads_dir: downloads.to_string_lossy().into_owned(),
            downloads_writable: writable,
            identity_conflicts: self.peers.identity_conflicts().await?,
            local_network: None,
        })
    }

    pub async fn setting(&self, key: &str) -> Result<Option<String>, ApiError> {
        let key = key.to_owned();
        Ok(self.store.call(move |c| settings::get_raw(c, &key)).await?)
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), ApiError> {
        if PROTECTED_SETTINGS.contains(&key) {
            return Err(ApiError::new(
                ApiErrorKind::InvalidInput,
                format!("{key} cannot be changed"),
            ));
        }
        settings::validate(key, value)
            .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, format!("{key}: {e}")))?;
        let (k, v) = (key.to_owned(), value.to_owned());
        self.store
            .call(move |c| settings::set_raw(c, &k, &v))
            .await?;
        if key == settings::SHARING_ENABLED.name {
            // Off stops what peers are fetching or sending now (FR-SH9).
            self.enforce_share_access().await?;
        }
        if key == settings::COMPAT_V1_ENABLED.name {
            // Applies at once: live v1 sessions end, dialling changes.
            self.peers.set_v1_enabled(value == "1").await?;
        }
        Ok(())
    }

    // ------------------------------------------------------------- import

    /// The 0.1.x database on this device, if any, and the last import.
    pub async fn legacy_status(&self) -> Result<LegacyStatus, ApiError> {
        let own = self.core.paths().db_file();
        let candidates: Vec<PathBuf> = self
            .legacy_db
            .iter()
            .filter(|p| **p != own)
            .cloned()
            .collect();
        let found = tokio::task::spawn_blocking(move || import::find(&candidates))
            .await
            .unwrap_or_default();
        let last = self.store.call(|c| import::last_report(c)).await?;
        Ok(LegacyStatus { found, last })
    }

    /// Merges a 0.1.x database (`path`, else the one found, else the last
    /// imported one) into this one
    /// (FR-X5). Running it again adds nothing. With `adopt_identity` the
    /// old `peer_id` is used from the next start on.
    pub async fn import_legacy(
        &self,
        path: Option<String>,
        adopt_identity: bool,
    ) -> Result<ImportReport, ApiError> {
        let source = match path {
            Some(p) => p,
            None => {
                // The one found, else the source of the last import.
                let status = self.legacy_status().await?;
                status
                    .found
                    .map(|f| f.path)
                    .or(status.last.map(|l| l.source))
                    .ok_or_else(|| {
                        ApiError::new(ApiErrorKind::NotFound, "no NodeTalk 0.1.x database found")
                    })?
            }
        };
        if Path::new(&source) == self.core.paths().db_file() {
            return Err(ImportError::NotLegacy(source).into());
        }
        let snap = self.core.paths().data_dir().join("import-snapshot.sqlite");
        let _ = std::fs::remove_file(&snap);
        {
            let (src, dst) = (PathBuf::from(&source), snap.clone());
            tokio::task::spawn_blocking(move || import::snapshot(&src, &dst))
                .await
                .map_err(|e| ApiError::new(ApiErrorKind::Io, e))??;
        }
        let now = self.clock.now_secs();
        let merged = {
            let (snap, source) = (snap.clone(), source.clone());
            self.store
                .call(move |c| {
                    let report = import::merge(c, &snap, &source, adopt_identity, now)
                        .map_err(|e| StoreError::NotFound(e.to_string()))?;
                    import::remember(c, &report)?;
                    Ok(report)
                })
                .await
        };
        let _ = std::fs::remove_file(&snap);
        let report = merged.map_err(|e| match e {
            StoreError::NotFound(m) => ApiError::new(ApiErrorKind::InvalidInput, m),
            other => other.into(),
        })?;
        self.peers.reload().await?;
        let text = import_summary(&report);
        self.log_event(EventLevel::Info, EventKind::ImportDone, None, Some(&text))
            .await;
        Ok(report)
    }

    // -------------------------------------------------------------- peers

    pub async fn peers(&self) -> Result<Vec<PeerView>, ApiError> {
        Ok(self.peers.list().await?)
    }

    pub async fn set_trust(&self, peer_id: &str, trust: Trust) -> Result<(), ApiError> {
        Ok(self.peers.set_trust(peer_id, trust).await?)
    }

    pub async fn rename_peer(&self, peer_id: &str, name: Option<String>) -> Result<(), ApiError> {
        Ok(self.peers.rename(peer_id, name).await?)
    }

    /// Allows (or forbids again) unencrypted sessions with a peer that is
    /// known with a key (FR-I7).
    pub async fn set_allow_downgrade(&self, peer_id: &str, allow: bool) -> Result<(), ApiError> {
        Ok(self.peers.set_allow_downgrade(peer_id, allow).await?)
    }

    /// Whether a feature can be used with the peer right now
    /// (docs/PROTOCOL.md §11): both list it and the session is, or will
    /// be, encrypted.
    pub async fn peer_supports(&self, peer_id: &str, cap: &str) -> Result<bool, ApiError> {
        Ok(self.peers.supports(peer_id, cap).await?)
    }

    pub async fn set_peer_flags(
        &self,
        peer_id: &str,
        pinned: bool,
        muted: bool,
    ) -> Result<(), ApiError> {
        Ok(self.peers.set_flags(peer_id, pinned, muted).await?)
    }

    /// Forgets a peer with its messages and transfers (files stay on disk).
    pub async fn remove_peer(&self, peer_id: &str) -> Result<(), ApiError> {
        Ok(self.peers.remove(peer_id).await?)
    }

    /// Safety code of a peer's key; `None` until it is known (v1 peers).
    pub async fn peer_safety_code(&self, peer_id: &str) -> Result<Option<String>, ApiError> {
        let peer = self
            .peers
            .get(peer_id)
            .await?
            .ok_or_else(|| ApiError::new(ApiErrorKind::NotFound, peer_id))?;
        Ok(peer
            .peer
            .pubkey
            .as_deref()
            .and_then(crate::identity::safety_code_hex))
    }

    pub async fn connect_manual(&self, addr: SocketAddr) -> Result<PeerView, ApiError> {
        Ok(self.peers.connect_manual(addr).await?)
    }

    // --------------------------------------------------------------- chat

    pub async fn messages(
        &self,
        peer_id: &str,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Message>, ApiError> {
        let (peer_id, before) = (peer_id.to_owned(), before.map(str::to_owned));
        Ok(self
            .store
            .call(move |c| repo::messages::page(c, &peer_id, before.as_deref(), limit))
            .await?)
    }

    pub async fn search(
        &self,
        peer_id: Option<&str>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<Message>, ApiError> {
        let (peer_id, query) = (peer_id.map(str::to_owned), query.to_owned());
        Ok(self
            .store
            .call(move |c| repo::messages::search(c, peer_id.as_deref(), &query, limit))
            .await?)
    }

    /// Unread counts per peer (peer list badges).
    pub async fn unread_by_peer(&self) -> Result<Vec<UnreadCount>, ApiError> {
        let rows = self
            .store
            .call(|c| repo::messages::unread_by_peer(c))
            .await?;
        Ok(rows
            .into_iter()
            .map(|(peer_id, count)| UnreadCount { peer_id, count })
            .collect())
    }

    /// Unread incoming messages (tray badge, peer list).
    pub async fn unread_count(&self, peer_id: Option<&str>) -> Result<u32, ApiError> {
        let peer_id = peer_id.map(str::to_owned);
        Ok(self
            .store
            .call(move |c| repo::messages::unread_count(c, peer_id.as_deref()))
            .await?)
    }

    pub async fn send_text(&self, peer_id: &str, body: &str) -> Result<Message, ApiError> {
        Ok(self.chat.send_text(peer_id, body).await?)
    }

    /// Edits your own text message (T-906).
    pub async fn edit_message(&self, msg_id: &str, body: &str) -> Result<Message, ApiError> {
        Ok(self.chat.edit(msg_id, body).await?)
    }

    /// Adds or removes your reaction on a message (T-907).
    pub async fn react(&self, msg_id: &str, emoji: &str, add: bool) -> Result<Message, ApiError> {
        Ok(self.chat.react(msg_id, emoji, add).await?)
    }

    /// Deletes a message for this device or, for your own, for everyone.
    pub async fn delete_message(&self, msg_id: &str, everyone: bool) -> Result<(), ApiError> {
        Ok(self.chat.delete(msg_id, everyone).await?)
    }

    /// Sends an answer to `reply_to` (T-905).
    pub async fn send_reply(
        &self,
        peer_id: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, ApiError> {
        Ok(self.chat.send_reply(peer_id, body, reply_to).await?)
    }

    /// Unsent text of a chat (FR-C11).
    pub async fn draft(&self, peer_id: &str) -> Result<Option<Draft>, ApiError> {
        let id = peer_id.to_owned();
        Ok(self.store.call(move |c| repo::drafts::get(c, &id)).await?)
    }

    /// Saves the unsent text; an empty draft is removed.
    pub async fn save_draft(
        &self,
        peer_id: &str,
        body: &str,
        reply_to: Option<String>,
    ) -> Result<(), ApiError> {
        let draft = Draft {
            peer_id: peer_id.to_owned(),
            body: body.to_owned(),
            reply_to,
            updated_at: self.clock.now_secs(),
        };
        Ok(self
            .store
            .call(move |c| {
                if draft.body.trim().is_empty() && draft.reply_to.is_none() {
                    repo::drafts::clear(c, &draft.peer_id).map(|_| ())
                } else {
                    repo::drafts::save(c, &draft)
                }
            })
            .await?)
    }

    pub async fn mark_read(&self, peer_id: &str, msg_id: &str) -> Result<(), ApiError> {
        Ok(self.chat.mark_read(peer_id, msg_id).await?)
    }

    pub async fn set_typing(&self, peer_id: &str, active: bool) -> Result<(), ApiError> {
        Ok(self.chat.set_typing(peer_id, active).await?)
    }

    pub async fn cancel_queued(&self, msg_id: &str) -> Result<bool, ApiError> {
        Ok(self.chat.cancel_queued(msg_id).await?)
    }

    // ---------------------------------------------------------- transfers

    pub async fn send_file(&self, peer_id: &str, path: &Path) -> Result<Transfer, ApiError> {
        Ok(self.transfers.send_file(peer_id, path).await?)
    }

    pub async fn accept_file(&self, id: &str, dir: Option<PathBuf>) -> Result<Transfer, ApiError> {
        Ok(self.transfers.accept(id, dir).await?)
    }

    pub async fn reject_file(&self, id: &str) -> Result<(), ApiError> {
        Ok(self.transfers.reject(id).await?)
    }

    pub async fn pause_transfer(&self, id: &str) -> Result<(), ApiError> {
        Ok(self.transfers.pause(id).await?)
    }

    pub async fn resume_transfer(&self, id: &str) -> Result<(), ApiError> {
        Ok(self.transfers.resume(id).await?)
    }

    pub async fn cancel_transfer(&self, id: &str) -> Result<(), ApiError> {
        Ok(self.transfers.cancel(id).await?)
    }

    pub async fn transfer(&self, id: &str) -> Result<Option<Transfer>, ApiError> {
        Ok(self.transfers.get(id).await?)
    }

    pub async fn active_transfers(&self) -> Result<Vec<Transfer>, ApiError> {
        Ok(self.transfers.active().await?)
    }

    /// Recent transfers for the transfers screen (T-807), newest first.
    pub async fn recent_transfers(&self, limit: u32) -> Result<Vec<Transfer>, ApiError> {
        Ok(self.transfers.recent(limit).await?)
    }

    /// Hides finished transfers from [`Self::recent_transfers`]: the given
    /// ones, or all. Files on disk and chat file cards are not touched.
    pub async fn clear_transfers(&self, ids: Option<Vec<String>>) -> Result<u32, ApiError> {
        let n = self
            .store
            .call(move |c| repo::transfers::hide(c, ids.as_deref()))
            .await?;
        Ok(u32::try_from(n).unwrap_or(u32::MAX))
    }

    /// Every transfer with a peer (chat file cards, T-805).
    pub async fn peer_transfers(&self, peer_id: &str) -> Result<Vec<Transfer>, ApiError> {
        Ok(self.transfers.for_peer(peer_id).await?)
    }

    /// The file behind a transfer, if it can be opened (see
    /// [`TransferService::finished_file`]).
    pub async fn finished_file(&self, id: &str) -> Result<PathBuf, ApiError> {
        Ok(self.transfers.finished_file(id).await?)
    }

    /// Thumbnail of a transfer (JPEG, base64), if it has one (T-909).
    pub async fn transfer_thumb(&self, id: &str) -> Result<Option<String>, ApiError> {
        use base64::Engine;
        let id = id.to_owned();
        let t = self
            .store
            .call(move |c| repo::transfers::get(c, &id))
            .await?;
        Ok(t.and_then(|t| t.thumb)
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b)))
    }

    /// A finished transfer that is a picture, for the image viewer.
    pub async fn image_file(&self, id: &str) -> Result<PathBuf, ApiError> {
        let path = self.finished_file(id).await?;
        if !crate::thumbs::is_image_name(&path.to_string_lossy()) {
            return Err(ApiError::new(
                ApiErrorKind::InvalidInput,
                format!("transfer {id} is not a picture"),
            ));
        }
        Ok(path)
    }

    /// Writes pasted clipboard data to a new file in the outbox so it can
    /// be offered like any other file. Names are sanitized; each paste gets
    /// its own folder, so equal names never collide.
    pub async fn stage_file(&self, name: &str, data: &[u8]) -> Result<PathBuf, ApiError> {
        if data.len() > MAX_STAGED_BYTES {
            return Err(ApiError::new(
                ApiErrorKind::InvalidInput,
                format!("pasted data is larger than {MAX_STAGED_BYTES} bytes"),
            ));
        }
        let dir = self
            .paths()
            .outbox_dir()
            .join(uuid::Uuid::new_v4().simple().to_string());
        let path = dir.join(crate::transfers::sanitize_file_name(name));
        let data = data.to_vec();
        let out = path.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(&out, data)
        })
        .await
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        Ok(path)
    }

    /// Names and sizes of regular files among `paths` (drop preview).
    pub async fn local_files(&self, paths: &[PathBuf]) -> Vec<LocalFile> {
        let paths = paths.to_vec();
        tokio::task::spawn_blocking(move || {
            paths
                .into_iter()
                .filter_map(|p| {
                    let meta = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
                    Some(LocalFile {
                        name: p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        path: p.to_string_lossy().into_owned(),
                        size: meta.len(),
                    })
                })
                .collect()
        })
        .await
        .unwrap_or_default()
    }

    /// Copies a finished file to `dest` ("Save as…").
    pub async fn save_transfer_as(&self, id: &str, dest: &Path) -> Result<(), ApiError> {
        let src = self.finished_file(id).await?;
        let dest = dest.to_path_buf();
        tokio::task::spawn_blocking(move || std::fs::copy(&src, &dest).map(|_| ()))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))
    }

    // ------------------------------------------------------------- events

    /// Records an event from outside the services (UI-driven actions such
    /// as an import) in the same log.
    pub async fn log_event(
        &self,
        level: EventLevel,
        kind: EventKind,
        peer_id: Option<&str>,
        text: Option<&str>,
    ) {
        crate::events::EventLog::new(self.core.clone(), self.store.clone(), self.clock.clone())
            .log(level, kind, peer_id, text.map(str::to_owned))
            .await;
    }

    /// Newest events first, filtered by kind, peer and level (T-808).
    pub async fn filtered_events(
        &self,
        filter: &EventFilter,
        limit: u32,
    ) -> Result<Vec<Event>, ApiError> {
        let f = repo::events::Filter {
            kind: filter.kind.clone(),
            peer_id: filter.peer_id.clone(),
            level: filter.level,
        };
        Ok(self
            .store
            .call(move |c| repo::events::recent(c, &f, limit))
            .await?)
    }

    /// Writes every matching event, oldest first, to `dest` as CSV or JSON
    /// with ISO times and peer names. Returns how many were written.
    pub async fn export_events(
        &self,
        dest: &Path,
        format: ExportFormat,
        filter: EventFilter,
    ) -> Result<u32, ApiError> {
        let mut events = self.filtered_events(&filter, u32::MAX).await?;
        events.reverse();
        let names: HashMap<String, String> = self
            .store
            .call(|c| repo::peers::list(c))
            .await?
            .into_iter()
            .map(|p| {
                let name = p.display_name.clone().unwrap_or_else(|| p.nickname.clone());
                (p.id, name)
            })
            .collect();
        let body = match format {
            ExportFormat::Csv => crate::events::export_csv(&events, &names),
            ExportFormat::Json => crate::events::export_json(&events, &names),
        };
        let dest = dest.to_path_buf();
        tokio::task::spawn_blocking(move || std::fs::write(dest, body))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        Ok(u32::try_from(events.len()).unwrap_or(u32::MAX))
    }

    pub async fn events(&self, limit: u32) -> Result<Vec<Event>, ApiError> {
        Ok(self
            .store
            .call(move |c| repo::events::recent(c, &repo::events::Filter::default(), limit))
            .await?)
    }
}

/// Whether new files can be created in `dir` (created if missing).
fn dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".nodetalk-probe-{}", uuid::Uuid::new_v4().simple()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

impl NodeTalk {
    fn with_updater(mut self, config: Option<UpdateConfig>) -> Result<Self, ApiError> {
        let Some(config) = config else {
            return Ok(self);
        };
        let client = if config.allow_http {
            crate::update::UpdateClient::insecure_for_tests(&config.base_url, &config.app_version)
        } else {
            crate::update::UpdateClient::new(&config.base_url, &config.app_version)
        }
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        let schedule = config.schedule && !config.pubkeys.is_empty();
        let updater = std::sync::Arc::new(Updater {
            config,
            client,
            last: std::sync::Mutex::new(None),
        });
        self.updater = Some(updater);
        if schedule {
            self.spawn_update_checks();
        }
        Ok(self)
    }

    fn update_ctx(&self) -> Result<UpdateCtx, ApiError> {
        let updater = self.updater.as_ref().ok_or_else(|| {
            ApiError::new(
                ApiErrorKind::InvalidState,
                "updates are not available in this build",
            )
        })?;
        Ok(UpdateCtx {
            store: self.store.clone(),
            core: self.core.clone(),
            updater: updater.clone(),
        })
    }

    /// FR-UP5: a check after a random start-up delay, then every 12 hours,
    /// while the mode is not "off".
    fn spawn_update_checks(&self) {
        let Ok(ctx) = self.update_ctx() else { return };
        let cancel = self.core.cancellation();
        let jitter = crate::update::random_jitter();
        self.core.spawn(async move {
            let started = now_unix();
            let mut last = None;
            loop {
                let due = crate::update::next_check(started, jitter, last);
                let wait = due.saturating_sub(now_unix());
                tokio::select! {
                    () = cancel.cancelled() => break,
                    () = tokio::time::sleep(Duration::from_secs(wait)) => {}
                }
                last = Some(now_unix());
                if ctx.mode().await == crate::update::Mode::Off {
                    continue;
                }
                if let Err(e) = ctx.check().await {
                    tracing::info!(error = %e, "update check failed");
                }
            }
        });
    }

    /// Checks now (FR-UP5 "Check now"); emits `UpdateAvailable` when there
    /// is something to offer. Accepts a successor key the manifest brings.
    pub async fn check_updates(&self) -> Result<Option<crate::update::UpdateOffer>, ApiError> {
        self.update_ctx()?.check().await
    }

    pub async fn update_status(&self) -> Result<UpdateStatus, ApiError> {
        let version = self
            .updater
            .as_ref()
            .map(|u| u.config.app_version.clone())
            .unwrap_or_default();
        let (mode, channel, last_check, skipped) = self
            .store
            .call(move |c| {
                Ok::<_, crate::store::StoreError>((
                    settings::get(c, &settings::UPDATE_MODE)?,
                    update_channel(c, &version)?,
                    settings::get(c, &settings::UPDATE_LAST_CHECK)?,
                    settings::get(c, &settings::UPDATE_SKIPPED)?,
                ))
            })
            .await?;
        let (available, current, offer) = match &self.updater {
            Some(u) => (
                !u.config.pubkeys.is_empty(),
                u.config.app_version.clone(),
                u.last
                    .lock()
                    .expect("update state")
                    .as_ref()
                    .map(|(o, _)| o.clone()),
            ),
            None => (false, String::new(), None),
        };
        Ok(UpdateStatus {
            available,
            mode: crate::update::Mode::parse(&mode),
            channel,
            current,
            last_check,
            skipped: Some(skipped).filter(|s| !s.is_empty()),
            offer,
        })
    }

    /// Never offer this version again (a newer one still is).
    pub async fn skip_update(&self, version: &str) -> Result<(), ApiError> {
        crate::update::parse_version(version)
            .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))?;
        let v = version.trim().trim_start_matches('v').to_owned();
        self.store
            .call(move |c| settings::set(c, &settings::UPDATE_SKIPPED, &v))
            .await?;
        if let Some(u) = &self.updater {
            let mut last = u.last.lock().expect("update state");
            if last
                .as_ref()
                .is_some_and(|(o, _)| o.version == version.trim().trim_start_matches('v'))
            {
                *last = None;
            }
        }
        Ok(())
    }

    /// Records the running app version. When it changed since the last
    /// start, backs the database up first (FR-UP8: `backups/` next to it,
    /// newest three kept) and returns the previous version ("What's new").
    pub async fn note_app_version(&self, version: &str) -> Result<Option<String>, ApiError> {
        let version = version.to_owned();
        let backups = self.core.paths().data_dir().join("backups");
        self.store
            .call(move |c| {
                let previous = settings::get(c, &settings::APP_VERSION)?;
                if previous == version {
                    return Ok(None);
                }
                if !previous.is_empty() {
                    backup_database(c, &backups, &previous)?;
                }
                settings::set(c, &settings::APP_VERSION, &version)?;
                Ok::<_, crate::store::StoreError>(Some(previous).filter(|p| !p.is_empty()))
            })
            .await
            .map_err(ApiError::from)
    }

    /// FR-UP7: downloads the offered universal APK, checks its SHA-256 and
    /// signature, and saves it under `updates/`; returns the file.
    pub async fn download_android_update(&self) -> Result<PathBuf, ApiError> {
        const APK_MAX_BYTES: usize = 200 * 1024 * 1024;
        let manifest = self
            .update_manifest()
            .ok_or_else(|| ApiError::new(ApiErrorKind::InvalidState, "no update offered"))?;
        let apk = manifest.android.ok_or_else(|| {
            ApiError::new(ApiErrorKind::NotFound, "this update has no Android package")
        })?;
        let ctx = self.update_ctx()?;
        let data = ctx
            .updater
            .client
            .download(&apk.url, APK_MAX_BYTES)
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        crate::update::verify_android(&ctx.keys().await?, &apk, &data)
            .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))?;
        let dir = self.core.paths().data_dir().join("updates");
        let file = dir.join(format!("NodeTalk-{}.apk", manifest.version));
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir)?;
            // Only the newest package is kept.
            for old in std::fs::read_dir(&dir)?.filter_map(Result::ok) {
                let _ = std::fs::remove_file(old.path());
            }
            std::fs::write(&file, &data)?;
            Ok::<_, std::io::Error>(file)
        })
        .await
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))
    }

    /// FR-UP9: opens an offline `.ntupdate` package for this device
    /// (`target`: Tauri target and installer, `None` = Android) and checks
    /// it like a download; the artifact lands under `updates/`.
    pub async fn open_update_package(
        &self,
        path: PathBuf,
        target: Option<(String, Option<String>)>,
    ) -> Result<crate::update::LocalUpdate, ApiError> {
        let ctx = self.update_ctx()?;
        let ring = ctx.keys().await?;
        let installed = ctx.updater.config.app_version.clone();
        let out = self.core.paths().data_dir().join("updates");
        tokio::task::spawn_blocking(move || {
            let target = target.as_ref().map(|(t, i)| (t.as_str(), i.as_deref()));
            crate::update::open_package(&path, &installed, target, &ring, &out)
        })
        .await
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))
    }

    /// Trusted update signing keys, the compiled-in one first and the newest
    /// accepted successor last (installers verify with the newest).
    pub async fn update_signing_keys(&self) -> Result<Vec<String>, ApiError> {
        Ok(self.update_ctx()?.keys().await?.keys().to_vec())
    }

    /// The manifest behind the current offer (for installers, T-1207/8).
    pub fn update_manifest(&self) -> Option<crate::update::Manifest> {
        self.updater
            .as_ref()?
            .last
            .lock()
            .expect("update state")
            .as_ref()
            .map(|(_, m)| m.clone())
    }

    /// Downloads an artifact and checks its signature with the trusted keys.
    pub async fn download_verified(
        &self,
        url: &str,
        signature: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, ApiError> {
        let ctx = self.update_ctx()?;
        let data = ctx
            .updater
            .client
            .download(url, max_bytes)
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        ctx.keys()
            .await?
            .verify(&data, signature)
            .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))?;
        Ok(data)
    }
}

/// What a scheduled or manual update check needs.
struct UpdateCtx {
    store: Store,
    core: Core,
    updater: std::sync::Arc<Updater>,
}

impl UpdateCtx {
    async fn mode(&self) -> crate::update::Mode {
        let mode = self
            .store
            .call(|c| settings::get(c, &settings::UPDATE_MODE))
            .await
            .unwrap_or_default();
        crate::update::Mode::parse(&mode)
    }

    /// The trusted signing keys: compiled in plus accepted successors.
    async fn keys(&self) -> Result<crate::update::KeyRing, ApiError> {
        let stored = self
            .store
            .call(|c| settings::get(c, &settings::UPDATE_KEYS))
            .await?;
        let rotated: Vec<String> = serde_json::from_str(&stored).unwrap_or_default();
        Ok(crate::update::KeyRing::new(
            self.updater.config.pubkeys.iter().cloned().chain(rotated),
        ))
    }

    async fn check(&self) -> Result<Option<crate::update::UpdateOffer>, ApiError> {
        let updater = &self.updater;
        let version = updater.config.app_version.clone();
        let (channel, skipped) = self
            .store
            .call(move |c| {
                Ok::<_, crate::store::StoreError>((
                    update_channel(c, &version)?,
                    settings::get(c, &settings::UPDATE_SKIPPED)?,
                ))
            })
            .await?;
        let skipped = Some(skipped).filter(|s| !s.is_empty());
        let found = updater
            .client
            .check(&updater.config.app_version, channel, skipped.as_deref())
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        let now = now_unix();
        self.store
            .call(move |c| settings::set(c, &settings::UPDATE_LAST_CHECK, &now))
            .await?;
        if let Some((_, manifest)) = &found
            && let Some(next) = &manifest.next_key
        {
            let mut ring = self.keys().await?;
            match ring.rotate(next) {
                Ok(true) => {
                    let extra: Vec<String> = ring
                        .keys()
                        .iter()
                        .filter(|k| !updater.config.pubkeys.contains(k))
                        .cloned()
                        .collect();
                    let json = serde_json::to_string(&extra).unwrap_or_default();
                    self.store
                        .call(move |c| settings::set(c, &settings::UPDATE_KEYS, &json))
                        .await?;
                    tracing::info!("accepted a successor update signing key");
                }
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "ignored an unsigned successor key"),
            }
        }
        let offer = found.as_ref().map(|(o, _)| o.clone());
        *updater.last.lock().expect("update state") = found;
        if let Some(o) = &offer {
            self.core
                .emit(CoreEvent::UpdateAvailable { offer: o.clone() });
        }
        Ok(offer)
    }
}

/// Keeps this many database backups.
const BACKUPS_KEPT: usize = 3;

/// `VACUUM INTO backups/nodetalk-<version>.sqlite`, then prunes old ones.
fn backup_database(
    conn: &rusqlite::Connection,
    dir: &Path,
    version: &str,
) -> Result<(), crate::store::StoreError> {
    let io = |e: std::io::Error| crate::store::StoreError::Io(e.to_string());
    std::fs::create_dir_all(dir).map_err(io)?;
    let safe: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let target = dir.join(format!("nodetalk-{safe}.sqlite"));
    let _ = std::fs::remove_file(&target);
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy()])?;
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .map_err(io)?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("nodetalk-"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (_, old) in all.into_iter().skip(BACKUPS_KEPT) {
        let _ = std::fs::remove_file(old);
    }
    tracing::info!(path = %target.display(), "database backed up before a new version");
    Ok(())
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Own addresses once each, in interface order: one IP can sit on two
/// interfaces (seen on Android with a VPN and a work profile).
fn unique_addresses(addrs: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in addrs {
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// The update channel in effect: the user's choice, or the build's default
/// ([`crate::update::Channel::default_for`]).
fn update_channel(
    c: &rusqlite::Connection,
    app_version: &str,
) -> Result<crate::update::Channel, crate::store::StoreError> {
    Ok(
        match settings::get_raw(c, settings::UPDATE_CHANNEL.name)?.filter(|v| !v.is_empty()) {
            Some(chosen) => crate::update::Channel::parse(&chosen),
            None => crate::update::Channel::default_for(app_version),
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn virtual_bridges_are_told_apart_by_name() {
        use crate::discovery::is_virtual_interface as v;
        for name in [
            "docker0",
            "br-3f2a1b",
            "virbr0",
            "vboxnet0",
            "vmnet8",
            "vEthernet (WSL)",
            "VirtualBox Host-Only Network",
            "VMware Network Adapter VMnet1",
        ] {
            assert!(v(name), "{name}");
        }
        for name in [
            "eth0", "enp3s0", "wlan0", "wlp2s0", "en0", "Wi-Fi", "Ethernet",
        ] {
            assert!(!v(name), "{name}");
        }
    }

    #[test]
    fn own_addresses_are_listed_once() {
        let got =
            super::unique_addresses(["192.168.1.5", "10.0.0.2", "192.168.1.5"].map(String::from));
        assert_eq!(got, vec!["192.168.1.5".to_owned(), "10.0.0.2".to_owned()]);
    }

    use super::*;

    #[test]
    fn error_kinds_map_from_service_errors() {
        assert_eq!(
            ApiError::from(ChatError::Empty).kind,
            ApiErrorKind::InvalidInput
        );
        assert_eq!(
            ApiError::from(TransferError::InvalidState("x".into())).kind,
            ApiErrorKind::InvalidState
        );
        assert_eq!(
            ApiError::from(PeerError::Stopped).kind,
            ApiErrorKind::Stopped
        );
        assert_eq!(
            ApiError::from(StoreError::NotFound("m".into())).kind,
            ApiErrorKind::NotFound
        );
        let e = ApiError::from(TransferError::Source {
            path: "/x".into(),
            reason: "gone".into(),
        });
        assert_eq!(e.kind, ApiErrorKind::Io);
        assert!(e.to_string().contains("gone"));
    }
}
