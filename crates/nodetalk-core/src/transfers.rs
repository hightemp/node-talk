//! File transfer (T-510, PRD §5.4) over the v1 receiver-driven protocol:
//! the receiver requests chunk `i`, the sender answers with
//! `file_chunk_meta` + one binary frame. Compatible with 0.1.x peers.
//!
//! Downloads go to `<name>.part` and are renamed after the SHA-256 check.
//! A pause caused by a dropped connection lives only in memory (the row
//! stays `Active`), so it resumes automatically after reconnect or
//! restart; a user pause is persisted and waits for an explicit resume.

use crate::clock::SharedClock;
use crate::events::{EventKind, EventLog};
use crate::model::{
    Direction, EventLevel, Message, MessageKind, MessageStatus, Transfer, TransferState, Trust,
};
use crate::peers::{Inbound, InboundEvent, PeerManager, SessionRegistry};
use crate::proto::v1::{FileOffer, MAX_FRAME_PAYLOAD, Message as Wire};
use crate::proto::v2::caps;
use crate::store::{Store, StoreError, repo, settings};
use crate::thumbs;
use crate::{Core, CoreEvent};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(100);
const PROGRESS_PERSIST_INTERVAL: Duration = Duration::from_secs(1);
/// Largest chunk offered to v1 (0.1.x) peers.
const V1_CHUNK: u32 = 65_536;
const MIN_CHUNK: u32 = 512;

#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    #[error("peer {0} is not trusted")]
    NotTrusted(String),
    /// The peer runs only protocol v1 and v1 compatibility is off (FR-X3).
    #[error("peer {0} runs an outdated NodeTalk and v1 compatibility is off")]
    Outdated(String),
    #[error("cannot read {path}: {reason}")]
    Source { path: PathBuf, reason: String },
    #[error("cannot write {path}: {reason}")]
    Destination { path: PathBuf, reason: String },
    #[error("unknown transfer {0}")]
    NotFound(String),
    #[error("transfer {0} cannot do that in its current state")]
    InvalidState(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("transfer service stopped")]
    Stopped,
}

/// Makes a peer-supplied file name safe to create in a folder: no path
/// components, no reserved or control characters, never empty.
pub fn sanitize_file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "file".to_owned()
    } else {
        trimmed.chars().take(200).collect()
    }
}

/// First free `name`, `name (1).ext`, `name (2).ext`… in `dir`
/// (0.1.x naming); a pending `.part` also counts as taken.
pub fn unique_save_path(dir: &Path, name: &str) -> PathBuf {
    let taken = |p: &Path| p.exists() || part_path(p).exists();
    let first = dir.join(name);
    if !taken(&first) {
        return first;
    }
    (1..)
        .map(|n| dir.join(numbered(name, n)))
        .find(|p| !taken(p))
        .expect("infinite candidates")
}

/// `name (n).ext`, or `name (n)` without an extension (0.1.x naming).
pub fn numbered(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => format!("{} ({n}).{}", &name[..i], &name[i + 1..]),
        _ => format!("{name} ({n})"),
    }
}

/// The log text of a file the peer could not take (T-1615).
fn failure_text(name: &str, sha256_ok: bool) -> String {
    if sha256_ok {
        format!("{name}: the peer could not save it")
    } else {
        format!("{name}: checksum mismatch")
    }
}

pub(crate) fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Small extension-based MIME guess (informational only).
pub fn guess_mime(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "txt" | "md" | "log" => "text/plain",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "json" => "application/json",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn chunk_count(size: u64, chunk: u32) -> u64 {
    size.div_ceil(u64::from(chunk))
}

fn file_item_body(name: &str, size: u64) -> String {
    format!("📎 {name} ({size} bytes)")
}

type Reply<T> = oneshot::Sender<Result<T, TransferError>>;

/// Ties a transfer to a shared folder (M15) instead of a chat item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLink {
    pub share_id: String,
    /// The path inside the share.
    pub path: String,
    /// The share is ours.
    pub mine: bool,
    /// Replace an existing file at the end instead of keeping both.
    pub replace: bool,
}

impl ShareLink {
    fn apply(&self, t: &mut Transfer) {
        t.share_id = Some(self.share_id.clone());
        t.share_path = Some(self.path.clone());
        t.share_mine = self.mine;
        t.share_replace = self.replace;
    }
}

enum Cmd {
    SendFile(String, PathBuf, Reply<Transfer>),
    SendShare {
        peer_id: String,
        path: PathBuf,
        xfer_id: String,
        link: ShareLink,
        reply: Reply<Transfer>,
    },
    ExpectShare {
        peer_id: String,
        xfer_id: String,
        dest: PathBuf,
        size: Option<u64>,
        link: ShareLink,
        reply: Reply<Transfer>,
    },
    DropExpected(String, Reply<()>),
    ExpectRelay {
        from_peer: String,
        from_id: String,
        to_peer: String,
        to_id: String,
        size: u64,
        link: ShareLink,
        reply: Reply<Transfer>,
    },
    DropRelay(String, Reply<()>),
    CancelShares(Vec<(String, String)>, Reply<usize>),
    Accept(String, Option<PathBuf>, Reply<Transfer>),
    Reject(String, Reply<()>),
    Pause(String, Reply<()>),
    Resume(String, Reply<()>),
    Cancel(String, Reply<()>),
    Get(String, Reply<Option<Transfer>>),
    Active(Reply<Vec<Transfer>>),
    ForPeer(String, Reply<Vec<Transfer>>),
    Recent(u32, Reply<Vec<Transfer>>),
}

enum Internal {
    Hashed {
        id: String,
        sha256: Result<String, String>,
        thumb: Option<thumbs::Thumb>,
    },
    Verified {
        id: String,
        sha256: Result<String, String>,
    },
}

#[derive(Debug, Clone)]
pub struct TransferService {
    cmd: mpsc::Sender<Cmd>,
}

impl TransferService {
    /// Starts the service and restores unfinished transfers from storage.
    pub async fn start(
        core: Core,
        store: Store,
        peers: PeerManager,
        clock: SharedClock,
        default_dir: PathBuf,
        inbound: mpsc::Receiver<Inbound>,
    ) -> Result<Self, TransferError> {
        let (cmd, cmd_rx) = mpsc::channel(64);
        let (internal, internal_rx) = mpsc::channel(64);
        let mut actor = Actor {
            sessions: peers.registry(),
            cancel: core.cancellation(),
            events: EventLog::new(core.clone(), store.clone(), clock.clone()),
            core,
            store,
            clock,
            default_dir,
            internal,
            outgoing: HashMap::new(),
            incoming: HashMap::new(),
            relays: HashMap::new(),
            relay_src: HashMap::new(),
            expected: HashMap::new(),
            next_seq: 0,
        };
        actor.restore().await?;
        tokio::spawn(actor.run(cmd_rx, internal_rx, inbound));
        Ok(Self { cmd })
    }

    async fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, TransferError> {
        let (tx, rx) = oneshot::channel();
        self.cmd
            .send(make(tx))
            .await
            .map_err(|_| TransferError::Stopped)?;
        rx.await.map_err(|_| TransferError::Stopped)?
    }

    /// Queues a file for a trusted peer; it is hashed, then offered when
    /// the peer is connected and a parallel slot is free.
    pub async fn send_file(&self, peer_id: &str, path: &Path) -> Result<Transfer, TransferError> {
        self.ask(|r| Cmd::SendFile(peer_id.to_owned(), path.to_path_buf(), r))
            .await
    }

    /// Queues a file of a share transfer under a given id (the one named
    /// in `share_get` / `share_put`): no chat item.
    pub async fn send_share(
        &self,
        peer_id: &str,
        path: &Path,
        xfer_id: &str,
        link: ShareLink,
    ) -> Result<Transfer, TransferError> {
        self.ask(|reply| Cmd::SendShare {
            peer_id: peer_id.to_owned(),
            path: path.to_path_buf(),
            xfer_id: xfer_id.to_owned(),
            link,
            reply,
        })
        .await
    }

    /// Waits for the peer's `file_offer` with `xfer_id` and accepts it
    /// into exactly `dest` (its folder must exist). `size`, when known,
    /// must match the offer.
    pub async fn expect_share(
        &self,
        peer_id: &str,
        xfer_id: &str,
        dest: &Path,
        size: Option<u64>,
        link: ShareLink,
    ) -> Result<Transfer, TransferError> {
        self.ask(|reply| Cmd::ExpectShare {
            peer_id: peer_id.to_owned(),
            xfer_id: xfer_id.to_owned(),
            dest: dest.to_path_buf(),
            size,
            link,
            reply,
        })
        .await
    }

    /// Forgets an expected share transfer whose request failed.
    pub async fn drop_expected(&self, xfer_id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::DropExpected(xfer_id.to_owned(), r)).await
    }

    /// Relays a file from `from_peer` (its offer `from_id`) to `to_peer`
    /// (offered as `to_id`) chunk by chunk, keeping nothing here (FR-SH6).
    /// Only the outgoing side is shown, as one transfer.
    pub async fn expect_relay(
        &self,
        from: (&str, &str),
        to: (&str, &str),
        size: u64,
        link: ShareLink,
    ) -> Result<Transfer, TransferError> {
        self.ask(|reply| Cmd::ExpectRelay {
            from_peer: from.0.to_owned(),
            from_id: from.1.to_owned(),
            to_peer: to.0.to_owned(),
            to_id: to.1.to_owned(),
            size,
            link,
            reply,
        })
        .await
    }

    /// Forgets a relay whose source refused; the target's expected
    /// transfer is cancelled.
    pub async fn drop_relay(&self, to_id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::DropRelay(to_id.to_owned(), r)).await
    }

    /// Cancels unfinished transfers of our shares except those whose
    /// (share id, peer id) is in `keep` (access taken away, FR-SH9).
    pub async fn cancel_shares(&self, keep: Vec<(String, String)>) -> Result<usize, TransferError> {
        self.ask(|r| Cmd::CancelShares(keep, r)).await
    }

    /// Accepts an offer into `dir` (default downloads folder if `None`).
    pub async fn accept(&self, id: &str, dir: Option<PathBuf>) -> Result<Transfer, TransferError> {
        self.ask(|r| Cmd::Accept(id.to_owned(), dir, r)).await
    }

    pub async fn reject(&self, id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::Reject(id.to_owned(), r)).await
    }

    pub async fn pause(&self, id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::Pause(id.to_owned(), r)).await
    }

    pub async fn resume(&self, id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::Resume(id.to_owned(), r)).await
    }

    pub async fn cancel(&self, id: &str) -> Result<(), TransferError> {
        self.ask(|r| Cmd::Cancel(id.to_owned(), r)).await
    }

    /// Live state for running transfers, stored state otherwise.
    pub async fn get(&self, id: &str) -> Result<Option<Transfer>, TransferError> {
        self.ask(|r| Cmd::Get(id.to_owned(), r)).await
    }

    pub async fn active(&self) -> Result<Vec<Transfer>, TransferError> {
        self.ask(Cmd::Active).await
    }

    /// Every transfer with a peer, oldest first, live state preferred.
    pub async fn for_peer(&self, peer_id: &str) -> Result<Vec<Transfer>, TransferError> {
        self.ask(|r| Cmd::ForPeer(peer_id.to_owned(), r)).await
    }

    /// Newest first, live state preferred, without hidden ones (T-807).
    pub async fn recent(&self, limit: u32) -> Result<Vec<Transfer>, TransferError> {
        self.ask(|r| Cmd::Recent(limit, r)).await
    }

    /// The file on disk behind a transfer, for "open", "show in folder"
    /// and "save as": the source of an outgoing one, or a finished
    /// download. Anything else is `InvalidState`.
    pub async fn finished_file(&self, id: &str) -> Result<PathBuf, TransferError> {
        let t = self
            .get(id)
            .await?
            .ok_or_else(|| TransferError::NotFound(id.to_owned()))?;
        if t.direction == Direction::Incoming && t.state != TransferState::Done {
            return Err(TransferError::InvalidState(id.to_owned()));
        }
        let path = PathBuf::from(&t.local_path);
        if !path.is_file() {
            return Err(TransferError::Source {
                path,
                reason: "file not found".into(),
            });
        }
        Ok(path)
    }
}

struct Out {
    t: Transfer,
    seq: u64,
    chunk: u32,
    offered: bool,
    user_paused: bool,
    held_request: Option<u64>,
    file: Option<std::fs::File>,
    throttle: Throttle,
}

struct In {
    t: Transfer,
    chunk: u32,
    total: u64,
    next: u64,
    accepted: bool,
    user_paused: bool,
    verifying: bool,
    file: Option<std::fs::File>,
    throttle: Throttle,
}

/// A copy between two peers' shares passing through (T-1504): the
/// target (`t.peer_id`) asks for chunk `i` of `t.id`, we ask the source
/// for chunk `i` of `from_id` and forward it. At most one chunk is held.
struct Relay {
    t: Transfer,
    from_peer: String,
    from_id: String,
    /// The offer made to the target once the source's offer arrived.
    offer: Option<FileOffer>,
    /// The target accepted it.
    accepted: bool,
    user_paused: bool,
    /// Chunk asked from the source, not yet forwarded.
    pending: Option<u64>,
    /// Chunk the target asked for while paused.
    held: Option<u64>,
    throttle: Throttle,
}

#[derive(Default)]
struct Throttle {
    emitted: Option<Instant>,
    persisted: Option<Instant>,
}

impl Throttle {
    fn due(last: &mut Option<Instant>, every: Duration) -> bool {
        let now = Instant::now();
        if last.is_some_and(|t| now.duration_since(t) < every) {
            return false;
        }
        *last = Some(now);
        true
    }
}

fn is_terminal(s: TransferState) -> bool {
    matches!(
        s,
        TransferState::Done | TransferState::Failed | TransferState::Cancelled
    )
}

struct Actor {
    core: Core,
    store: Store,
    sessions: SessionRegistry,
    clock: SharedClock,
    default_dir: PathBuf,
    internal: mpsc::Sender<Internal>,
    outgoing: HashMap<String, Out>,
    incoming: HashMap<String, In>,
    /// Copies passing through, by the target's transfer id.
    relays: HashMap<String, Relay>,
    /// Source transfer id → target transfer id of a relay.
    relay_src: HashMap<String, String>,
    /// Binary frame expected next from a peer: (transfer, index, size).
    expected: HashMap<String, (String, u64, u32)>,
    next_seq: u64,
    cancel: tokio_util::sync::CancellationToken,
    events: EventLog,
}

impl Actor {
    async fn run(
        mut self,
        mut cmd_rx: mpsc::Receiver<Cmd>,
        mut internal_rx: mpsc::Receiver<Internal>,
        mut inbound: mpsc::Receiver<Inbound>,
    ) {
        loop {
            tokio::select! {
                () = self.cancel.cancelled() => break,
                Some(cmd) = cmd_rx.recv() => self.command(cmd).await,
                Some(msg) = internal_rx.recv() => self.internal_msg(msg).await,
                Some(msg) = inbound.recv() => self.inbound(msg).await,
                else => break,
            }
        }
        let ids: Vec<String> = self
            .incoming
            .keys()
            .chain(self.outgoing.keys())
            .cloned()
            .collect();
        for id in ids {
            self.persist(&id).await;
        }
    }

    async fn restore(&mut self) -> Result<(), TransferError> {
        for mut t in self.store.call(|c| repo::transfers::active(c)).await? {
            let chunk = t
                .chunk_size
                .unwrap_or(65_536)
                .clamp(MIN_CHUNK, MAX_FRAME_PAYLOAD as u32);
            match t.direction {
                Direction::Outgoing if t.local_path.is_empty() => {
                    // A relayed copy cannot continue after a restart.
                    t.state = TransferState::Failed;
                    t.finished_at = Some(self.clock.now_secs());
                    let row = t.clone();
                    self.store
                        .call(move |c| repo::transfers::upsert(c, &row))
                        .await?;
                }
                Direction::Outgoing => {
                    let offered = t.state != TransferState::Pending;
                    let user_paused = t.state == TransferState::Paused;
                    if t.state == TransferState::Active {
                        t.state = TransferState::Paused; // until the receiver resumes
                    }
                    let needs_hash = t.sha256.is_none();
                    let (id, path) = (t.id.clone(), PathBuf::from(&t.local_path));
                    let seq = self.seq();
                    self.outgoing.insert(
                        id.clone(),
                        Out {
                            t,
                            seq,
                            chunk,
                            offered,
                            user_paused,
                            held_request: None,
                            file: None,
                            throttle: Throttle::default(),
                        },
                    );
                    if needs_hash {
                        self.spawn_hash(id, path);
                    }
                }
                Direction::Incoming => {
                    let accepted = t.state != TransferState::Pending;
                    let user_paused = t.state == TransferState::Paused;
                    let total = chunk_count(t.file_size, chunk);
                    let part_len = std::fs::metadata(part_path(Path::new(&t.local_path)))
                        .map(|m| m.len())
                        .unwrap_or(0);
                    let next = (part_len.min(t.bytes_done) / u64::from(chunk)).min(total);
                    t.bytes_done = (next * u64::from(chunk)).min(t.file_size);
                    if accepted {
                        t.state = TransferState::Paused;
                    }
                    self.incoming.insert(
                        t.id.clone(),
                        In {
                            t,
                            chunk,
                            total,
                            next,
                            accepted,
                            user_paused,
                            verifying: false,
                            file: None,
                            throttle: Throttle::default(),
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn seq(&mut self) -> u64 {
        self.next_seq += 1;
        self.next_seq
    }

    fn spawn_hash(&self, id: String, path: PathBuf) {
        let internal = self.internal.clone();
        tokio::spawn(async move {
            // The thumbnail is made on the same pass (T-909).
            let (sha256, thumb) = tokio::task::spawn_blocking(move || {
                (
                    sha256_file(&path).map_err(|e| e.to_string()),
                    thumbs::make(&path),
                )
            })
            .await
            .unwrap_or_else(|e| (Err(e.to_string()), None));
            let _ = internal.send(Internal::Hashed { id, sha256, thumb }).await;
        });
    }

    fn transfer(&self, id: &str) -> Option<&Transfer> {
        self.outgoing
            .get(id)
            .map(|o| &o.t)
            .or_else(|| self.incoming.get(id).map(|i| &i.t))
            .or_else(|| self.relays.get(id).map(|r| &r.t))
    }

    /// Every transfer held in memory.
    fn live(&self) -> impl Iterator<Item = &Transfer> {
        self.outgoing
            .values()
            .map(|o| &o.t)
            .chain(self.incoming.values().map(|i| &i.t))
            .chain(self.relays.values().map(|r| &r.t))
    }

    fn emit(&self, id: &str) {
        if let Some(t) = self.transfer(id) {
            self.core.emit(CoreEvent::TransferUpdated {
                transfer: t.clone(),
            });
        }
    }

    async fn persist(&self, id: &str) {
        let Some(mut t) = self.transfer(id).cloned() else {
            return;
        };
        // A pause caused by a lost connection is not persisted.
        let auto_paused = t.state == TransferState::Paused
            && (self
                .outgoing
                .get(id)
                .is_some_and(|o| !o.user_paused && o.offered)
                || self
                    .incoming
                    .get(id)
                    .is_some_and(|i| !i.user_paused && i.accepted));
        if auto_paused {
            t.state = TransferState::Active;
        }
        if let Err(e) = self
            .store
            .call(move |c| repo::transfers::upsert(c, &t))
            .await
        {
            tracing::warn!(error = %e, "failed to persist transfer");
        }
    }

    /// State change: persist and publish immediately.
    async fn changed(&mut self, id: &str) {
        self.persist(id).await;
        self.emit(id);
        if self.transfer(id).is_some_and(|t| is_terminal(t.state)) {
            self.outgoing.remove(id);
            self.incoming.remove(id);
            if let Some(r) = self.relays.remove(id) {
                self.relay_src.remove(&r.from_id);
            }
        }
    }

    /// Progress: persist at most once per second, publish at most 10×/s.
    async fn progressed(&mut self, id: &str) {
        let (persist, emit) = match (self.outgoing.get_mut(id), self.incoming.get_mut(id)) {
            (Some(o), _) => (
                Throttle::due(&mut o.throttle.persisted, PROGRESS_PERSIST_INTERVAL),
                Throttle::due(&mut o.throttle.emitted, PROGRESS_EVENT_INTERVAL),
            ),
            (_, Some(i)) => (
                Throttle::due(&mut i.throttle.persisted, PROGRESS_PERSIST_INTERVAL),
                Throttle::due(&mut i.throttle.emitted, PROGRESS_EVENT_INTERVAL),
            ),
            _ => match self.relays.get_mut(id) {
                Some(r) => (
                    Throttle::due(&mut r.throttle.persisted, PROGRESS_PERSIST_INTERVAL),
                    Throttle::due(&mut r.throttle.emitted, PROGRESS_EVENT_INTERVAL),
                ),
                None => return,
            },
        };
        if persist {
            self.persist(id).await;
        }
        if emit {
            self.emit(id);
        }
    }

    async fn log(&self, level: EventLevel, kind: EventKind, peer_id: &str, text: String) {
        self.events
            .log(level, kind, Some(peer_id), Some(text))
            .await;
    }

    /// v2 offer fields only go to an encrypted session with the cap.
    async fn peer_has(&self, peer_id: &str, cap: &str) -> bool {
        if !caps::LOCAL.contains(&cap)
            || !self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted())
        {
            return false;
        }
        let pid = peer_id.to_owned();
        self.store
            .call(move |c| repo::peers::get(c, &pid))
            .await
            .ok()
            .flatten()
            .is_some_and(|p| p.caps.iter().any(|c| c == cap))
    }

    async fn send(&self, peer_id: &str, msg: Wire) -> bool {
        match self.sessions.get(peer_id) {
            Some(s) => s.send(msg).await.is_ok(),
            None => false,
        }
    }

    async fn set_item_status(&self, msg_id: Option<String>, status: MessageStatus) {
        let Some(id) = msg_id else { return };
        let updated = self
            .store
            .call(move |c| {
                repo::messages::set_status(c, &id, status)?;
                repo::messages::get(c, &id)
            })
            .await;
        if let Ok(Some(message)) = updated {
            self.core.emit(CoreEvent::MessageUpserted { message });
        }
    }

    // ------------------------------------------------------------ commands

    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::SendFile(peer, path, r) => {
                let _ = r.send(self.send_file(peer, path, None).await);
            }
            Cmd::SendShare {
                peer_id,
                path,
                xfer_id,
                link,
                reply,
            } => {
                let _ = reply.send(self.send_file(peer_id, path, Some((xfer_id, link))).await);
            }
            Cmd::ExpectShare {
                peer_id,
                xfer_id,
                dest,
                size,
                link,
                reply,
            } => {
                let _ = reply.send(self.expect_share(peer_id, xfer_id, dest, size, link).await);
            }
            Cmd::DropExpected(id, r) => {
                let gone = self
                    .incoming
                    .get(&id)
                    .is_some_and(|i| i.t.share_id.is_some() && !i.accepted);
                if gone {
                    self.incoming.remove(&id);
                    let row = id.clone();
                    let _ = self
                        .store
                        .call(move |c| repo::transfers::delete(c, &row))
                        .await;
                }
                let _ = r.send(Ok(()));
            }
            Cmd::ExpectRelay {
                from_peer,
                from_id,
                to_peer,
                to_id,
                size,
                link,
                reply,
            } => {
                let _ = reply.send(
                    self.expect_relay(from_peer, from_id, to_peer, to_id, size, link)
                        .await,
                );
            }
            Cmd::DropRelay(id, r) => {
                if let Some(rel) = self.relays.remove(&id) {
                    self.relay_src.remove(&rel.from_id);
                    let peer = rel.t.peer_id.clone();
                    self.send(
                        &peer,
                        Wire::FileReject {
                            xfer_id: id.clone(),
                            reason: "cancelled".into(),
                        },
                    )
                    .await;
                    let row = id.clone();
                    let _ = self
                        .store
                        .call(move |c| repo::transfers::delete(c, &row))
                        .await;
                }
                let _ = r.send(Ok(()));
            }
            Cmd::CancelShares(keep, r) => {
                let ids: Vec<String> = self
                    .outgoing
                    .values()
                    .map(|o| &o.t)
                    .chain(self.incoming.values().map(|i| &i.t))
                    .filter(|t| t.share_mine && !is_terminal(t.state))
                    .filter(|t| {
                        let key = (t.share_id.clone().unwrap_or_default(), t.peer_id.clone());
                        !keep.contains(&key)
                    })
                    .map(|t| t.id.clone())
                    .collect();
                for id in &ids {
                    let _ = self.cancel_transfer(id).await;
                }
                let _ = r.send(Ok(ids.len()));
            }
            Cmd::Accept(id, dir, r) => {
                let _ = r.send(self.accept(&id, dir).await);
            }
            Cmd::Reject(id, r) => {
                let _ = r.send(self.reject(&id).await);
            }
            Cmd::Pause(id, r) => {
                let _ = r.send(self.pause(&id).await);
            }
            Cmd::Resume(id, r) => {
                let _ = r.send(self.resume(&id).await);
            }
            Cmd::Cancel(id, r) => {
                let _ = r.send(self.cancel_transfer(&id).await);
            }
            Cmd::Get(id, r) => {
                let live = self.transfer(&id).cloned();
                let result = match live {
                    Some(t) => Ok(Some(t)),
                    None => self
                        .store
                        .call(move |c| repo::transfers::get(c, &id))
                        .await
                        .map_err(Into::into),
                };
                let _ = r.send(result);
            }
            Cmd::Active(r) => {
                let mut all: Vec<Transfer> = self.live().cloned().collect();
                all.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
                let _ = r.send(Ok(all));
            }
            Cmd::Recent(limit, r) => {
                let result = self
                    .store
                    .call(move |c| repo::transfers::recent(c, limit))
                    .await
                    .map_err(TransferError::from)
                    .map(|mut rows| {
                        for t in rows.iter_mut() {
                            if let Some(live) = self.transfer(&t.id) {
                                *t = live.clone();
                            }
                        }
                        // Unfinished work always shows, even past the limit.
                        let mut extra = self
                            .live()
                            .filter(|t| {
                                matches!(
                                    t.state,
                                    TransferState::Pending
                                        | TransferState::Active
                                        | TransferState::Paused
                                ) && !rows.iter().any(|x| x.id == t.id)
                            })
                            .cloned()
                            .collect::<Vec<_>>();
                        extra.extend(rows);
                        extra.sort_by_key(|t| std::cmp::Reverse(t.started_at));
                        extra
                    });
                let _ = r.send(result);
            }
            Cmd::ForPeer(peer_id, r) => {
                let pid = peer_id.clone();
                let result = self
                    .store
                    .call(move |c| repo::transfers::for_peer(c, &pid))
                    .await
                    .map_err(TransferError::from)
                    .map(|mut rows| {
                        for t in rows.iter_mut() {
                            if let Some(live) = self.transfer(&t.id) {
                                *t = live.clone();
                            }
                        }
                        let live = self
                            .live()
                            .filter(|t| t.peer_id == peer_id && !rows.iter().any(|x| x.id == t.id))
                            .cloned()
                            .collect::<Vec<_>>();
                        rows.extend(live);
                        rows
                    });
                let _ = r.send(result);
            }
        }
    }

    /// Queues a file: a chat file (with a chat item), or with `share` a
    /// share transfer under the given id.
    async fn send_file(
        &mut self,
        peer_id: String,
        path: PathBuf,
        share: Option<(String, ShareLink)>,
    ) -> Result<Transfer, TransferError> {
        let pid = peer_id.clone();
        let peer = self.store.call(move |c| repo::peers::get(c, &pid)).await?;
        if peer.as_ref().is_none_or(|p| p.trust != Trust::Trusted) {
            return Err(TransferError::NotTrusted(peer_id));
        }
        if peer
            .as_ref()
            .is_some_and(|p| p.proto_max < 2 && p.pubkey.is_none())
            && !self
                .store
                .call(|c| settings::get(c, &settings::COMPAT_V1_ENABLED))
                .await
                .unwrap_or(true)
        {
            return Err(TransferError::Outdated(peer_id));
        }
        let source_err = |reason: String| TransferError::Source {
            path: path.clone(),
            reason,
        };
        let meta = std::fs::metadata(&path).map_err(|e| source_err(e.to_string()))?;
        if !meta.is_file() {
            return Err(source_err("not a regular file".into()));
        }
        let abs = std::fs::canonicalize(&path).map_err(|e| source_err(e.to_string()))?;
        let name = abs
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let chunk = self
            .store
            .call(|c| settings::get(c, &settings::CHUNK_SIZE))
            .await?
            .clamp(MIN_CHUNK, MAX_FRAME_PAYLOAD as u32);
        let now = self.clock.now_secs();
        let message = share.is_none().then(|| Message {
            id: uuid::Uuid::new_v4().hyphenated().to_string(),
            peer_id: peer_id.clone(),
            direction: Direction::Outgoing,
            body: file_item_body(&name, meta.len()),
            ts: now,
            status: MessageStatus::Sending,
            kind: MessageKind::File,
            ..Message::default()
        });
        let id = match &share {
            Some((id, _)) => {
                if self.transfer(id).is_some() {
                    return Err(TransferError::InvalidState(id.clone()));
                }
                id.clone()
            }
            None => uuid::Uuid::new_v4().hyphenated().to_string(),
        };
        let mut t = Transfer {
            id,
            message_id: message.as_ref().map(|m| m.id.clone()),
            peer_id,
            direction: Direction::Outgoing,
            mime: Some(guess_mime(&name).to_owned()),
            file_name: name,
            file_size: meta.len(),
            local_path: abs.to_string_lossy().into_owned(),
            state: TransferState::Pending,
            started_at: Some(now),
            chunk_size: Some(chunk),
            ..Transfer::default()
        };
        if let Some((_, link)) = &share {
            link.apply(&mut t);
        }
        let (row_m, row_t) = (message.clone(), t.clone());
        self.store
            .call(move |c| {
                if let Some(m) = &row_m {
                    repo::messages::insert(c, m)?;
                }
                repo::transfers::upsert(c, &row_t)
            })
            .await?;
        if let Some(message) = message {
            self.core.emit(CoreEvent::MessageUpserted { message });
        }
        let seq = self.seq();
        self.outgoing.insert(
            t.id.clone(),
            Out {
                t: t.clone(),
                seq,
                chunk,
                offered: false,
                user_paused: false,
                held_request: None,
                file: None,
                throttle: Throttle::default(),
            },
        );
        self.emit(&t.id);
        self.spawn_hash(t.id.clone(), abs);
        Ok(t)
    }

    async fn expect_share(
        &mut self,
        peer_id: String,
        xfer_id: String,
        dest: PathBuf,
        size: Option<u64>,
        link: ShareLink,
    ) -> Result<Transfer, TransferError> {
        if self.transfer(&xfer_id).is_some() {
            return Err(TransferError::InvalidState(xfer_id));
        }
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let mut t = Transfer {
            id: xfer_id.clone(),
            peer_id,
            direction: Direction::Incoming,
            mime: Some(guess_mime(&name).to_owned()),
            file_name: name,
            file_size: size.unwrap_or(0),
            local_path: dest.to_string_lossy().into_owned(),
            state: TransferState::Pending,
            started_at: Some(self.clock.now_secs()),
            ..Transfer::default()
        };
        link.apply(&mut t);
        let row = t.clone();
        self.store
            .call(move |c| repo::transfers::upsert(c, &row))
            .await?;
        self.incoming.insert(
            xfer_id.clone(),
            In {
                t: t.clone(),
                chunk: V1_CHUNK,
                total: 0,
                next: 0,
                accepted: false,
                user_paused: false,
                verifying: false,
                file: None,
                throttle: Throttle::default(),
            },
        );
        self.emit(&xfer_id);
        Ok(t)
    }

    /// The offer of an expected share transfer: accepted into its target
    /// at once, unless it does not match what was asked for.
    async fn share_offered(&mut self, peer_id: &str, offer: FileOffer) {
        let id = offer.xfer_id.clone();
        let Some(i) = self.incoming.get_mut(&id) else {
            return;
        };
        let size_ok = i.t.file_size == 0 || i.t.file_size == offer.size;
        let chunk_ok = offer.chunk_size != 0 && offer.chunk_size as usize <= MAX_FRAME_PAYLOAD;
        if !size_ok || !chunk_ok {
            i.t.state = TransferState::Failed;
            i.t.finished_at = Some(self.clock.now_secs());
            self.send(
                peer_id,
                Wire::FileReject {
                    xfer_id: id.clone(),
                    reason: "unexpected offer".into(),
                },
            )
            .await;
            self.changed(&id).await;
            return;
        }
        i.t.file_size = offer.size;
        i.t.sha256 = Some(offer.sha256).filter(|s| !s.is_empty());
        if !offer.mime.is_empty() {
            i.t.mime = Some(offer.mime);
        }
        i.t.chunk_size = Some(offer.chunk_size);
        i.chunk = offer.chunk_size;
        i.total = chunk_count(offer.size, offer.chunk_size);
        let target = PathBuf::from(&i.t.local_path);
        if let Err(e) = self.receive_into(&id, target).await {
            if let Some(i) = self.incoming.get_mut(&id) {
                i.t.state = TransferState::Failed;
                i.t.finished_at = Some(self.clock.now_secs());
            }
            self.send(
                peer_id,
                Wire::FileReject {
                    xfer_id: id.clone(),
                    reason: "cannot write".into(),
                },
            )
            .await;
            self.log(
                EventLevel::Error,
                EventKind::FileFailed,
                peer_id,
                e.to_string(),
            )
            .await;
            self.changed(&id).await;
        }
    }

    async fn expect_relay(
        &mut self,
        from_peer: String,
        from_id: String,
        to_peer: String,
        to_id: String,
        size: u64,
        link: ShareLink,
    ) -> Result<Transfer, TransferError> {
        if self.transfer(&to_id).is_some() || self.relay_src.contains_key(&from_id) {
            return Err(TransferError::InvalidState(to_id));
        }
        let name = link
            .path
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("file")
            .to_owned();
        let mut t = Transfer {
            id: to_id.clone(),
            peer_id: to_peer,
            direction: Direction::Outgoing,
            mime: Some(guess_mime(&name).to_owned()),
            file_name: name,
            file_size: size,
            // No local file: the bytes only pass through.
            local_path: String::new(),
            state: TransferState::Pending,
            started_at: Some(self.clock.now_secs()),
            ..Transfer::default()
        };
        link.apply(&mut t);
        let row = t.clone();
        self.store
            .call(move |c| repo::transfers::upsert(c, &row))
            .await?;
        self.relay_src.insert(from_id.clone(), to_id.clone());
        self.relays.insert(
            to_id.clone(),
            Relay {
                t: t.clone(),
                from_peer,
                from_id,
                offer: None,
                accepted: false,
                user_paused: false,
                pending: None,
                held: None,
                throttle: Throttle::default(),
            },
        );
        self.emit(&to_id);
        Ok(t)
    }

    /// The source offered the relayed file: accept it there and offer it
    /// to the target with the same chunks and checksum.
    async fn relay_offered(&mut self, to_id: String, offer: FileOffer) {
        let Some(r) = self.relays.get_mut(&to_id) else {
            return;
        };
        let fits = offer.chunk_size != 0
            && offer.chunk_size as usize <= MAX_FRAME_PAYLOAD
            && (r.t.file_size == 0 || r.t.file_size == offer.size);
        if !fits {
            let (from, from_id) = (r.from_peer.clone(), r.from_id.clone());
            self.send(
                &from,
                Wire::FileReject {
                    xfer_id: from_id,
                    reason: "unexpected offer".into(),
                },
            )
            .await;
            self.fail_relay(&to_id, "source offer does not match").await;
            return;
        }
        r.t.file_size = offer.size;
        r.t.sha256 = Some(offer.sha256.clone()).filter(|s| !s.is_empty());
        r.t.chunk_size = Some(offer.chunk_size);
        let to_offer = FileOffer {
            xfer_id: to_id.clone(),
            name: r.t.file_name.clone(),
            size: offer.size,
            mime: offer.mime.clone(),
            sha256: offer.sha256.clone(),
            chunk_size: offer.chunk_size,
            chunks: offer.chunks,
            thumb: None,
            width: None,
            height: None,
            caption: None,
        };
        r.offer = Some(to_offer.clone());
        let (from, from_id, to) = (r.from_peer.clone(), r.from_id.clone(), r.t.peer_id.clone());
        self.send(
            &from,
            Wire::FileAccept {
                xfer_id: from_id,
                resume_offset: 0,
            },
        )
        .await;
        self.send(&to, Wire::FileOffer(to_offer)).await;
        self.changed(&to_id).await;
    }

    /// The target asked for chunk `index`: ask the source for the same.
    async fn relay_request(&mut self, to_id: &str, index: u64) {
        let Some(r) = self.relays.get_mut(to_id) else {
            return;
        };
        if r.user_paused {
            r.held = Some(index);
            return;
        }
        r.pending = Some(index);
        let (from, from_id) = (r.from_peer.clone(), r.from_id.clone());
        self.send(
            &from,
            Wire::FileChunkReq {
                xfer_id: from_id,
                index,
            },
        )
        .await;
    }

    /// A chunk from the source: straight on to the target.
    async fn relay_chunk(&mut self, to_id: &str, index: u64, data: Bytes) {
        let Some(r) = self.relays.get_mut(to_id) else {
            return;
        };
        if r.pending != Some(index) {
            return;
        }
        r.pending = None;
        let chunk = u64::from(r.t.chunk_size.unwrap_or(V1_CHUNK));
        let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        r.t.bytes_done = (index * chunk + u64::from(len)).min(r.t.file_size);
        let was_active = r.t.state == TransferState::Active;
        r.t.state = TransferState::Active;
        let peer = r.t.peer_id.clone();
        let meta = Wire::FileChunkMeta {
            xfer_id: to_id.to_owned(),
            index,
            size: len,
        };
        if let Some(s) = self.sessions.get(&peer) {
            let _ = s.send_with_binary(meta, data).await;
        }
        if was_active {
            self.progressed(to_id).await;
        } else {
            self.changed(to_id).await;
        }
    }

    async fn fail_relay(&mut self, to_id: &str, reason: &str) {
        let Some(r) = self.relays.get_mut(to_id) else {
            return;
        };
        r.t.state = TransferState::Failed;
        r.t.finished_at = Some(self.clock.now_secs());
        let to = r.t.peer_id.clone();
        self.send(
            &to,
            Wire::FileReject {
                xfer_id: to_id.to_owned(),
                reason: reason.to_owned(),
            },
        )
        .await;
        self.log(
            EventLevel::Error,
            EventKind::FileFailed,
            &to,
            reason.to_owned(),
        )
        .await;
        self.changed(to_id).await;
    }

    /// A peer came back: re-ask the source for a lost chunk, re-offer to
    /// a target that has not accepted yet.
    async fn relays_up(&mut self, peer_id: &str) {
        let mut asks = Vec::new();
        let mut offers = Vec::new();
        for r in self.relays.values() {
            if r.from_peer == peer_id
                && let Some(i) = r.pending
            {
                asks.push((r.from_id.clone(), i));
            }
            if r.t.peer_id == peer_id
                && !r.accepted
                && let Some(o) = &r.offer
            {
                offers.push(o.clone());
            }
        }
        for (xfer_id, index) in asks {
            self.send(peer_id, Wire::FileChunkReq { xfer_id, index })
                .await;
        }
        for o in offers {
            self.send(peer_id, Wire::FileOffer(o)).await;
        }
    }

    /// Relay traffic; `true` when the message was one.
    async fn relay_wire(&mut self, peer_id: &str, msg: &Wire) -> bool {
        let to_side = |s: &Self, id: &str| s.relays.get(id).is_some_and(|r| r.t.peer_id == peer_id);
        let from_side = |s: &Self, id: &str| {
            s.relay_src
                .get(id)
                .and_then(|to| s.relays.get(to))
                .is_some_and(|r| r.from_peer == peer_id)
                .then(|| s.relay_src[id].clone())
        };
        match msg {
            Wire::FileAccept {
                xfer_id,
                resume_offset,
            } if to_side(self, xfer_id) => {
                let r = self.relays.get_mut(xfer_id).expect("checked");
                r.accepted = true;
                r.t.state = if r.user_paused {
                    TransferState::Paused
                } else {
                    TransferState::Active
                };
                r.t.bytes_done = (*resume_offset).min(r.t.file_size);
                self.changed(xfer_id).await;
            }
            Wire::FileChunkReq { xfer_id, index } if to_side(self, xfer_id) => {
                self.relay_request(xfer_id, *index).await;
            }
            Wire::FileComplete { xfer_id, ok, .. } if to_side(self, xfer_id) => {
                let r = self.relays.get_mut(xfer_id).expect("checked");
                r.t.state = if *ok {
                    TransferState::Done
                } else {
                    TransferState::Failed
                };
                r.t.finished_at = Some(self.clock.now_secs());
                if *ok {
                    r.t.bytes_done = r.t.file_size;
                }
                let (from, from_id, name) = (
                    r.from_peer.clone(),
                    r.from_id.clone(),
                    r.t.file_name.clone(),
                );
                self.send(
                    &from,
                    Wire::FileComplete {
                        xfer_id: from_id,
                        ok: *ok,
                        sha256_ok: *ok,
                    },
                )
                .await;
                let (level, kind) = if *ok {
                    (EventLevel::Info, EventKind::FileCompleted)
                } else {
                    (EventLevel::Error, EventKind::FileFailed)
                };
                self.log(level, kind, peer_id, name).await;
                self.changed(xfer_id).await;
            }
            Wire::FileReject { xfer_id, reason } if to_side(self, xfer_id) => {
                let r = self.relays.get_mut(xfer_id).expect("checked");
                r.t.state = TransferState::Cancelled;
                r.t.finished_at = Some(self.clock.now_secs());
                let (from, from_id) = (r.from_peer.clone(), r.from_id.clone());
                self.send(
                    &from,
                    Wire::FileReject {
                        xfer_id: from_id,
                        reason: reason.clone(),
                    },
                )
                .await;
                self.changed(xfer_id).await;
            }
            Wire::FilePause { xfer_id } if to_side(self, xfer_id) => {
                let r = self.relays.get_mut(xfer_id).expect("checked");
                r.t.state = TransferState::Paused;
                self.changed(xfer_id).await;
            }
            Wire::FileResume { xfer_id } if to_side(self, xfer_id) => {
                let r = self.relays.get_mut(xfer_id).expect("checked");
                if !r.user_paused {
                    r.t.state = TransferState::Active;
                }
                self.changed(xfer_id).await;
            }
            Wire::FileChunkMeta {
                xfer_id,
                index,
                size,
            } if from_side(self, xfer_id).is_some() => {
                self.expected
                    .insert(peer_id.to_owned(), (xfer_id.clone(), *index, *size));
            }
            Wire::FileReject { xfer_id, .. } if from_side(self, xfer_id).is_some() => {
                let to_id = from_side(self, xfer_id).expect("checked");
                self.fail_relay(&to_id, "the source cancelled").await;
            }
            Wire::FilePause { xfer_id } | Wire::FileResume { xfer_id }
                if from_side(self, xfer_id).is_some() => {}
            _ => return false,
        }
        true
    }

    /// The downloads folder from the settings (read on use, so a change
    /// applies to the next offer), else the platform default.
    async fn downloads_dir(&self) -> PathBuf {
        self.store
            .call(|c| settings::get(c, &settings::DOWNLOADS_DIR))
            .await
            .ok()
            .filter(|d| !d.is_empty())
            .map_or_else(|| self.default_dir.clone(), PathBuf::from)
    }

    async fn accept(&mut self, id: &str, dir: Option<PathBuf>) -> Result<Transfer, TransferError> {
        let dir = match dir {
            Some(d) => d,
            None => self.downloads_dir().await,
        };
        let input = self
            .incoming
            .get_mut(id)
            .ok_or_else(|| TransferError::NotFound(id.to_owned()))?;
        // Share transfers go into their exact path once the offer comes
        // (share_offered); nobody may redirect them.
        if input.accepted || input.t.share_id.is_some() {
            return Err(TransferError::InvalidState(id.to_owned()));
        }
        let dest_err = |path: &Path, e: std::io::Error| TransferError::Destination {
            path: path.to_path_buf(),
            reason: e.to_string(),
        };
        std::fs::create_dir_all(&dir).map_err(|e| dest_err(&dir, e))?;
        let target = unique_save_path(&dir, &input.t.file_name);
        self.receive_into(id, target).await
    }

    /// Starts receiving an offer into `target` (`<target>.part` first).
    async fn receive_into(&mut self, id: &str, target: PathBuf) -> Result<Transfer, TransferError> {
        let input = self
            .incoming
            .get_mut(id)
            .ok_or_else(|| TransferError::NotFound(id.to_owned()))?;
        let dest_err = |path: &Path, e: std::io::Error| TransferError::Destination {
            path: path.to_path_buf(),
            reason: e.to_string(),
        };
        let part = part_path(&target);
        let file = std::fs::File::create(&part).map_err(|e| dest_err(&part, e))?;
        input.t.local_path = target.to_string_lossy().into_owned();
        input.t.state = TransferState::Active;
        input.t.started_at = Some(self.clock.now_secs());
        input.accepted = true;
        input.next = 0;
        input.file = Some(file);
        let (peer, total, t) = (input.t.peer_id.clone(), input.total, input.t.clone());
        self.send(
            &peer,
            Wire::FileAccept {
                xfer_id: id.to_owned(),
                resume_offset: 0,
            },
        )
        .await;
        self.log(
            EventLevel::Info,
            EventKind::FileAccepted,
            &peer,
            t.file_name.clone(),
        )
        .await;
        self.changed(id).await;
        if total == 0 {
            self.finish_download(id).await;
        } else {
            self.request_next(id).await;
        }
        Ok(t)
    }

    async fn reject(&mut self, id: &str) -> Result<(), TransferError> {
        let input = self
            .incoming
            .get_mut(id)
            .ok_or_else(|| TransferError::NotFound(id.to_owned()))?;
        if input.accepted {
            return Err(TransferError::InvalidState(id.to_owned()));
        }
        input.t.state = TransferState::Cancelled;
        input.t.finished_at = Some(self.clock.now_secs());
        let peer = input.t.peer_id.clone();
        self.send(
            &peer,
            Wire::FileReject {
                xfer_id: id.to_owned(),
                reason: "rejected".into(),
            },
        )
        .await;
        self.changed(id).await;
        Ok(())
    }

    async fn pause(&mut self, id: &str) -> Result<(), TransferError> {
        if let Some(r) = self.relays.get_mut(id) {
            r.user_paused = true;
            r.t.state = TransferState::Paused;
            let peer = r.t.peer_id.clone();
            // The target stops asking; a request already sent is held.
            self.send(
                &peer,
                Wire::FilePause {
                    xfer_id: id.to_owned(),
                },
            )
            .await;
            self.changed(id).await;
            return Ok(());
        }
        let peer = if let Some(i) = self.incoming.get_mut(id).filter(|i| i.accepted) {
            i.user_paused = true;
            i.t.state = TransferState::Paused;
            i.t.peer_id.clone()
        } else if let Some(o) = self.outgoing.get_mut(id) {
            o.user_paused = true;
            o.t.state = TransferState::Paused;
            o.t.peer_id.clone()
        } else {
            return Err(TransferError::NotFound(id.to_owned()));
        };
        self.send(
            &peer,
            Wire::FilePause {
                xfer_id: id.to_owned(),
            },
        )
        .await;
        self.log(
            EventLevel::Info,
            EventKind::FilePaused,
            &peer,
            id.to_owned(),
        )
        .await;
        self.changed(id).await;
        Ok(())
    }

    async fn resume(&mut self, id: &str) -> Result<(), TransferError> {
        if let Some(r) = self.relays.get_mut(id) {
            r.user_paused = false;
            if r.accepted {
                r.t.state = TransferState::Active;
            }
            let (peer, held) = (r.t.peer_id.clone(), r.held.take());
            self.send(
                &peer,
                Wire::FileResume {
                    xfer_id: id.to_owned(),
                },
            )
            .await;
            self.changed(id).await;
            if let Some(index) = held {
                self.relay_request(id, index).await;
            }
            return Ok(());
        }
        if let Some(i) = self.incoming.get_mut(id).filter(|i| i.accepted) {
            i.user_paused = false;
            let peer = i.t.peer_id.clone();
            if self.sessions.get(&peer).is_some() {
                self.resume_download(id, false).await;
            }
            return Ok(());
        }
        let o = self
            .outgoing
            .get_mut(id)
            .ok_or_else(|| TransferError::NotFound(id.to_owned()))?;
        o.user_paused = false;
        if o.offered {
            o.t.state = TransferState::Active;
        }
        let (peer, held) = (o.t.peer_id.clone(), o.held_request.take());
        self.send(
            &peer,
            Wire::FileResume {
                xfer_id: id.to_owned(),
            },
        )
        .await;
        self.log(
            EventLevel::Info,
            EventKind::FileResumed,
            &peer,
            id.to_owned(),
        )
        .await;
        self.changed(id).await;
        if let Some(index) = held {
            self.serve_chunk(id, index).await;
        }
        Ok(())
    }

    async fn cancel_transfer(&mut self, id: &str) -> Result<(), TransferError> {
        let now = self.clock.now_secs();
        if let Some(r) = self.relays.get_mut(id) {
            r.t.state = TransferState::Cancelled;
            r.t.finished_at = Some(now);
            let (to, from, from_id) = (r.t.peer_id.clone(), r.from_peer.clone(), r.from_id.clone());
            for (peer, xfer_id) in [(to, id.to_owned()), (from, from_id)] {
                self.send(
                    &peer,
                    Wire::FileReject {
                        xfer_id,
                        reason: "cancelled".into(),
                    },
                )
                .await;
            }
            self.changed(id).await;
            return Ok(());
        }
        let peer = if let Some(i) = self.incoming.get_mut(id) {
            i.t.state = TransferState::Cancelled;
            i.t.finished_at = Some(now);
            i.file = None;
            let _ = std::fs::remove_file(part_path(Path::new(&i.t.local_path)));
            i.t.peer_id.clone()
        } else if let Some(o) = self.outgoing.get_mut(id) {
            o.t.state = TransferState::Cancelled;
            o.t.finished_at = Some(now);
            o.t.peer_id.clone()
        } else {
            return Err(TransferError::NotFound(id.to_owned()));
        };
        self.send(
            &peer,
            Wire::FileReject {
                xfer_id: id.to_owned(),
                reason: "cancelled".into(),
            },
        )
        .await;
        self.changed(id).await;
        self.offer_pending(&peer).await;
        Ok(())
    }

    // ------------------------------------------------------------ internal

    async fn internal_msg(&mut self, msg: Internal) {
        match msg {
            Internal::Hashed { id, sha256, thumb } => {
                let Some(o) = self.outgoing.get_mut(&id) else {
                    return;
                };
                match sha256 {
                    Ok(hash) => {
                        o.t.sha256 = Some(hash);
                        if let Some(t) = thumb {
                            o.t.thumb = Some(t.jpeg);
                            o.t.width = Some(t.width);
                            o.t.height = Some(t.height);
                        }
                        let peer = o.t.peer_id.clone();
                        self.persist(&id).await;
                        self.offer_pending(&peer).await;
                    }
                    Err(reason) => {
                        o.t.state = TransferState::Failed;
                        let peer = o.t.peer_id.clone();
                        self.log(EventLevel::Error, EventKind::FileFailed, &peer, reason)
                            .await;
                        self.changed(&id).await;
                    }
                }
            }
            Internal::Verified { id, sha256 } => self.verified(&id, sha256).await,
        }
    }

    /// Offers queued files while parallel slots are free (FR-F4).
    async fn offer_pending(&mut self, peer_id: &str) {
        if self.sessions.get(peer_id).is_none() {
            return;
        }
        let limit = self
            .store
            .call(|c| settings::get(c, &settings::MAX_PARALLEL_TRANSFERS))
            .await
            .unwrap_or(3)
            .max(1);
        let busy = self
            .outgoing
            .values()
            .filter(|o| o.t.peer_id == peer_id && o.offered)
            .count();
        let mut candidates: Vec<(u64, String, bool)> = self
            .outgoing
            .values()
            .filter(|o| o.t.peer_id == peer_id && !o.offered)
            .map(|o| (o.seq, o.t.id.clone(), o.t.sha256.is_some()))
            .collect();
        candidates.sort();
        // Strictly in queue order: a file still being hashed holds back
        // the ones behind it, so a small later file never jumps ahead.
        let with_thumb = self.peer_has(peer_id, caps::THUMB).await;
        // The chunk size is chosen now, for the session the offer meets
        // (T-911): the setting for v2, at most 0.1.9's 64 KiB for v1.
        let encrypted = self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted());
        let setting = self
            .store
            .call(|c| settings::get(c, &settings::CHUNK_SIZE))
            .await
            .unwrap_or(V1_CHUNK)
            .clamp(MIN_CHUNK, MAX_FRAME_PAYLOAD as u32);
        let chunk = if encrypted {
            setting
        } else {
            setting.min(V1_CHUNK)
        };
        for (_, id, _) in candidates
            .into_iter()
            .take_while(|(_, _, hashed)| *hashed)
            .take((limit as usize).saturating_sub(busy))
        {
            let o = self.outgoing.get_mut(&id).expect("candidate exists");
            o.chunk = chunk;
            o.t.chunk_size = Some(chunk);
            let thumb = o.t.thumb.as_ref().filter(|_| with_thumb);
            let offer = FileOffer {
                xfer_id: id.clone(),
                name: o.t.file_name.clone(),
                size: o.t.file_size,
                mime: o.t.mime.clone().unwrap_or_default(),
                sha256: o.t.sha256.clone().unwrap_or_default(),
                chunk_size: o.chunk,
                chunks: chunk_count(o.t.file_size, o.chunk),
                thumb: thumb.map(|b| STANDARD.encode(b)),
                width: thumb.and(o.t.width),
                height: thumb.and(o.t.height),
                caption: None,
            };
            let (name, msg_id) = (o.t.file_name.clone(), o.t.message_id.clone());
            if !self.send(peer_id, Wire::FileOffer(offer)).await {
                break;
            }
            self.outgoing.get_mut(&id).expect("exists").offered = true;
            self.log(EventLevel::Info, EventKind::FileOffered, peer_id, name)
                .await;
            self.set_item_status(msg_id, MessageStatus::Sent).await;
            self.changed(&id).await;
        }
    }

    async fn request_next(&mut self, id: &str) {
        let Some(i) = self.incoming.get(id) else {
            return;
        };
        if i.user_paused || i.t.state != TransferState::Active || i.next >= i.total {
            return;
        }
        let (peer, index) = (i.t.peer_id.clone(), i.next);
        self.send(
            &peer,
            Wire::FileChunkReq {
                xfer_id: id.to_owned(),
                index,
            },
        )
        .await;
    }

    async fn resume_download(&mut self, id: &str, announce_offset: bool) {
        let Some(i) = self.incoming.get_mut(id) else {
            return;
        };
        if i.file.is_none() {
            let part = part_path(Path::new(&i.t.local_path));
            match std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&part)
            {
                Ok(f) => i.file = Some(f),
                Err(e) => {
                    i.t.state = TransferState::Failed;
                    let peer = i.t.peer_id.clone();
                    self.log(
                        EventLevel::Error,
                        EventKind::FileFailed,
                        &peer,
                        e.to_string(),
                    )
                    .await;
                    self.changed(id).await;
                    return;
                }
            }
        }
        i.t.state = TransferState::Active;
        let peer = i.t.peer_id.clone();
        let offset = (i.next * u64::from(i.chunk)).min(i.t.file_size);
        if announce_offset {
            self.send(
                &peer,
                Wire::FileAccept {
                    xfer_id: id.to_owned(),
                    resume_offset: offset,
                },
            )
            .await;
        } else {
            self.send(
                &peer,
                Wire::FileResume {
                    xfer_id: id.to_owned(),
                },
            )
            .await;
        }
        self.log(
            EventLevel::Info,
            EventKind::FileResumed,
            &peer,
            id.to_owned(),
        )
        .await;
        self.changed(id).await;
        self.request_next(id).await;
    }

    async fn serve_chunk(&mut self, id: &str, index: u64) {
        let Some(o) = self.outgoing.get_mut(id) else {
            return;
        };
        if o.user_paused {
            o.held_request = Some(index);
            return;
        }
        let offset = index * u64::from(o.chunk);
        if offset >= o.t.file_size && o.t.file_size > 0 {
            return;
        }
        let read = (|| -> std::io::Result<Vec<u8>> {
            if o.file.is_none() {
                o.file = Some(std::fs::File::open(&o.t.local_path)?);
            }
            let f = o.file.as_mut().expect("opened");
            f.seek(SeekFrom::Start(offset))?;
            let mut buf = Vec::with_capacity(o.chunk as usize);
            f.take(u64::from(o.chunk)).read_to_end(&mut buf)?;
            Ok(buf)
        })();
        let peer = o.t.peer_id.clone();
        let data = match read {
            Ok(d) => d,
            Err(e) => {
                o.t.state = TransferState::Failed;
                self.log(
                    EventLevel::Error,
                    EventKind::FileFailed,
                    &peer,
                    e.to_string(),
                )
                .await;
                self.send(
                    &peer,
                    Wire::FileReject {
                        xfer_id: id.to_owned(),
                        reason: "read error".into(),
                    },
                )
                .await;
                self.changed(id).await;
                return;
            }
        };
        let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        o.t.bytes_done = (offset + u64::from(len)).min(o.t.file_size);
        let was_active = o.t.state == TransferState::Active;
        o.t.state = TransferState::Active;
        let meta = Wire::FileChunkMeta {
            xfer_id: id.to_owned(),
            index,
            size: len,
        };
        if let Some(s) = self.sessions.get(&peer) {
            let _ = s.send_with_binary(meta, Bytes::from(data)).await;
        }
        if was_active {
            self.progressed(id).await
        } else {
            self.changed(id).await
        }
    }

    async fn write_chunk(&mut self, peer_id: &str, data: Bytes) {
        let Some((id, index, size)) = self.expected.remove(peer_id) else {
            return;
        };
        if data.len() != size as usize {
            return;
        }
        if let Some(to_id) = self.relay_src.get(&id).cloned() {
            self.relay_chunk(&to_id, index, data).await;
            return;
        }
        let Some(i) = self.incoming.get_mut(&id) else {
            return;
        };
        if !i.accepted || index != i.next || i.verifying {
            return;
        }
        let offset = index * u64::from(i.chunk);
        let written = (|| -> std::io::Result<()> {
            let f = i
                .file
                .as_mut()
                .ok_or_else(|| std::io::Error::other("file closed"))?;
            f.seek(SeekFrom::Start(offset))?;
            f.write_all(&data)
        })();
        if let Err(e) = written {
            i.t.state = TransferState::Failed;
            let peer = i.t.peer_id.clone();
            self.log(
                EventLevel::Error,
                EventKind::FileFailed,
                &peer,
                e.to_string(),
            )
            .await;
            self.send(
                &peer,
                Wire::FileReject {
                    xfer_id: id.clone(),
                    reason: "write error".into(),
                },
            )
            .await;
            self.changed(&id).await;
            return;
        }
        i.next += 1;
        i.t.bytes_done = offset + data.len() as u64;
        if i.next >= i.total {
            self.finish_download(&id).await;
        } else {
            self.progressed(&id).await;
            self.request_next(&id).await;
        }
    }

    async fn finish_download(&mut self, id: &str) {
        let Some(i) = self.incoming.get_mut(id) else {
            return;
        };
        i.verifying = true;
        if let Some(f) = i.file.take() {
            let _ = f.sync_all();
        }
        let part = part_path(Path::new(&i.t.local_path));
        let internal = self.internal.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let sha256 =
                tokio::task::spawn_blocking(move || sha256_file(&part).map_err(|e| e.to_string()))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
            let _ = internal.send(Internal::Verified { id, sha256 }).await;
        });
    }

    async fn verified(&mut self, id: &str, actual: Result<String, String>) {
        let Some(i) = self.incoming.get_mut(id) else {
            return;
        };
        let expected = i.t.sha256.clone().unwrap_or_default();
        let sums_match =
            matches!(&actual, Ok(h) if expected.is_empty() || h.eq_ignore_ascii_case(&expected));
        let ok = sums_match;
        let target = PathBuf::from(&i.t.local_path);
        let part = part_path(&target);
        let ok = ok && {
            let final_path = if target.exists() && !i.t.share_replace {
                unique_save_path(target.parent().unwrap_or(Path::new(".")), &i.t.file_name)
            } else {
                target.clone()
            };
            let renamed = std::fs::rename(&part, &final_path).is_ok();
            if renamed {
                i.t.local_path = final_path.to_string_lossy().into_owned();
            }
            renamed
        };
        if !ok {
            let _ = std::fs::remove_file(&part);
        }
        i.t.state = if ok {
            TransferState::Done
        } else {
            TransferState::Failed
        };
        i.t.finished_at = Some(self.clock.now_secs());
        let (peer, name) = (i.t.peer_id.clone(), i.t.file_name.clone());
        self.send(
            &peer,
            Wire::FileComplete {
                xfer_id: id.to_owned(),
                ok,
                // The sender can then say why it failed (T-1615).
                sha256_ok: sums_match,
            },
        )
        .await;
        if ok {
            self.log(EventLevel::Info, EventKind::FileCompleted, &peer, name)
                .await;
        } else {
            self.log(
                EventLevel::Error,
                EventKind::FileFailed,
                &peer,
                format!("{name}: checksum mismatch"),
            )
            .await;
        }
        self.changed(id).await;
    }

    // ------------------------------------------------------------- inbound

    async fn inbound(&mut self, Inbound { peer_id, event }: Inbound) {
        match event {
            InboundEvent::Message(Wire::Trusted {}) => {
                // The peer trusts us now (T-1606): offers it dropped before
                // (never answered) go again; it ignores ones it has.
                for o in self.outgoing.values_mut().filter(|o| {
                    o.t.peer_id == peer_id
                        && o.offered
                        && o.t.state == TransferState::Pending
                        && o.t.share_id.is_none()
                }) {
                    o.offered = false;
                }
                self.offer_pending(&peer_id).await;
            }
            InboundEvent::SessionUp => {
                let resumable: Vec<String> = self
                    .incoming
                    .values()
                    .filter(|i| {
                        i.t.peer_id == peer_id
                            && i.accepted
                            && !i.user_paused
                            && i.t.state == TransferState::Paused
                    })
                    .map(|i| i.t.id.clone())
                    .collect();
                for id in resumable {
                    self.resume_download(&id, true).await;
                }
                self.offer_pending(&peer_id).await;
                self.relays_up(&peer_id).await;
            }
            InboundEvent::SessionDown => {
                self.expected.remove(&peer_id);
                let ids: Vec<String> = self
                    .incoming
                    .values()
                    .map(|i| &i.t)
                    .chain(self.outgoing.values().map(|o| &o.t))
                    .filter(|t| t.peer_id == peer_id && t.state == TransferState::Active)
                    .map(|t| t.id.clone())
                    .collect();
                // A relay waits while either end is away.
                let relays: Vec<String> = self
                    .relays
                    .values()
                    .filter(|r| {
                        (r.t.peer_id == peer_id || r.from_peer == peer_id)
                            && r.t.state == TransferState::Active
                    })
                    .map(|r| r.t.id.clone())
                    .collect();
                for id in relays {
                    if let Some(r) = self.relays.get_mut(&id) {
                        r.t.state = TransferState::Paused;
                    }
                    self.changed(&id).await;
                }
                for id in ids {
                    if let Some(i) = self.incoming.get_mut(&id) {
                        i.t.state = TransferState::Paused;
                    }
                    if let Some(o) = self.outgoing.get_mut(&id) {
                        o.t.state = TransferState::Paused;
                    }
                    self.changed(&id).await;
                }
            }
            InboundEvent::Binary(data) => self.write_chunk(&peer_id, data).await,
            InboundEvent::Message(msg) => self.wire(&peer_id, msg).await,
        }
    }

    async fn wire(&mut self, peer_id: &str, msg: Wire) {
        if self.relay_wire(peer_id, &msg).await {
            return;
        }
        let mine_out =
            |s: &Self, id: &str| s.outgoing.get(id).is_some_and(|o| o.t.peer_id == peer_id);
        let mine_in =
            |s: &Self, id: &str| s.incoming.get(id).is_some_and(|i| i.t.peer_id == peer_id);
        match msg {
            Wire::FileOffer(offer) => self.offered(peer_id, offer).await,
            Wire::FileAccept {
                xfer_id,
                resume_offset,
            } if mine_out(self, &xfer_id) => {
                let o = self.outgoing.get_mut(&xfer_id).expect("checked");
                o.t.state = if o.user_paused {
                    TransferState::Paused
                } else {
                    TransferState::Active
                };
                o.t.bytes_done = resume_offset.min(o.t.file_size);
                let msg_id = o.t.message_id.clone();
                self.set_item_status(msg_id, MessageStatus::Delivered).await;
                self.changed(&xfer_id).await;
            }
            Wire::FileReject { xfer_id, reason } => {
                let now = self.clock.now_secs();
                if mine_out(self, &xfer_id) {
                    let o = self.outgoing.get_mut(&xfer_id).expect("checked");
                    o.t.state = TransferState::Cancelled;
                    o.t.finished_at = Some(now);
                    let name = o.t.file_name.clone();
                    self.log(
                        EventLevel::Info,
                        EventKind::FileRejected,
                        peer_id,
                        format!("{name}: {reason}"),
                    )
                    .await;
                    self.changed(&xfer_id).await;
                    self.offer_pending(peer_id).await;
                } else if mine_in(self, &xfer_id) {
                    let i = self.incoming.get_mut(&xfer_id).expect("checked");
                    i.t.state = TransferState::Cancelled;
                    i.t.finished_at = Some(now);
                    i.file = None;
                    let _ = std::fs::remove_file(part_path(Path::new(&i.t.local_path)));
                    self.changed(&xfer_id).await;
                }
            }
            Wire::FileChunkReq { xfer_id, index } if mine_out(self, &xfer_id) => {
                self.serve_chunk(&xfer_id, index).await
            }
            Wire::FileChunkMeta {
                xfer_id,
                index,
                size,
            } if mine_in(self, &xfer_id) => {
                self.expected
                    .insert(peer_id.to_owned(), (xfer_id, index, size));
            }
            Wire::FilePause { xfer_id } | Wire::FileResume { xfer_id }
                if !mine_out(self, &xfer_id) && !mine_in(self, &xfer_id) => {}
            Wire::FilePause { xfer_id } => {
                if let Some(o) = self.outgoing.get_mut(&xfer_id) {
                    o.t.state = TransferState::Paused;
                }
                if let Some(i) = self.incoming.get_mut(&xfer_id).filter(|i| i.accepted) {
                    i.t.state = TransferState::Paused;
                    i.user_paused = true; // paused by the sender
                }
                self.changed(&xfer_id).await;
            }
            Wire::FileResume { xfer_id } => {
                if let Some(o) = self.outgoing.get_mut(&xfer_id).filter(|o| !o.user_paused) {
                    o.t.state = TransferState::Active;
                }
                if let Some(i) = self.incoming.get_mut(&xfer_id).filter(|i| i.accepted) {
                    i.user_paused = false;
                    i.t.state = TransferState::Active;
                }
                self.changed(&xfer_id).await;
                self.request_next(&xfer_id).await;
            }
            Wire::FileComplete {
                xfer_id,
                ok,
                sha256_ok,
            } if mine_out(self, &xfer_id) => {
                let o = self.outgoing.get_mut(&xfer_id).expect("checked");
                o.t.state = if ok {
                    TransferState::Done
                } else {
                    TransferState::Failed
                };
                o.t.finished_at = Some(self.clock.now_secs());
                if ok {
                    o.t.bytes_done = o.t.file_size;
                }
                let name = if ok {
                    o.t.file_name.clone()
                } else {
                    failure_text(&o.t.file_name, sha256_ok)
                };
                let kind = if ok {
                    EventKind::FileCompleted
                } else {
                    EventKind::FileFailed
                };
                let level = if ok {
                    EventLevel::Info
                } else {
                    EventLevel::Error
                };
                self.log(level, kind, peer_id, name).await;
                self.changed(&xfer_id).await;
                self.offer_pending(peer_id).await;
            }
            _ => {}
        }
    }

    async fn offered(&mut self, peer_id: &str, offer: FileOffer) {
        if let Some(to_id) = self.relay_src.get(&offer.xfer_id).cloned() {
            if self
                .relays
                .get(&to_id)
                .is_some_and(|r| r.from_peer == peer_id)
            {
                self.relay_offered(to_id, offer).await;
            }
            return;
        }
        if let Some(i) = self.incoming.get(&offer.xfer_id) {
            if i.t.peer_id == peer_id && i.t.share_id.is_some() && !i.accepted {
                self.share_offered(peer_id, offer).await;
            }
            return; // otherwise a duplicate offer after a reconnect
        }
        let exists = {
            let id = offer.xfer_id.clone();
            self.store
                .call(move |c| repo::transfers::get(c, &id))
                .await
                .ok()
                .flatten()
                .is_some()
        };
        if exists {
            return;
        }
        if offer.chunk_size == 0 || offer.chunk_size as usize > MAX_FRAME_PAYLOAD {
            self.send(
                peer_id,
                Wire::FileReject {
                    xfer_id: offer.xfer_id,
                    reason: "invalid chunk size".into(),
                },
            )
            .await;
            return;
        }
        let name = sanitize_file_name(&offer.name);
        let downloads = self.downloads_dir().await;
        let now = self.clock.now_secs();
        let message = Message {
            id: uuid::Uuid::new_v4().hyphenated().to_string(),
            peer_id: peer_id.to_owned(),
            direction: Direction::Incoming,
            body: file_item_body(&name, offer.size),
            ts: now,
            status: MessageStatus::Delivered,
            kind: MessageKind::File,
            ..Message::default()
        };
        let t = Transfer {
            id: offer.xfer_id.clone(),
            message_id: Some(message.id.clone()),
            peer_id: peer_id.to_owned(),
            direction: Direction::Incoming,
            local_path: downloads.join(&name).to_string_lossy().into_owned(),
            file_name: name.clone(),
            file_size: offer.size,
            mime: Some(offer.mime).filter(|m| !m.is_empty()),
            sha256: Some(offer.sha256).filter(|s| !s.is_empty()),
            state: TransferState::Pending,
            started_at: Some(now),
            chunk_size: Some(offer.chunk_size),
            ..Transfer::default()
        };
        let mut t = t;
        // A thumbnail is kept only if it really is a small picture, and
        // only from an encrypted session (v2 fields, §14).
        let encrypted = self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted());
        if let Some(bytes) = offer
            .thumb
            .as_deref()
            .filter(|_| encrypted)
            .and_then(|b| STANDARD.decode(b).ok())
            && thumbs::check(&bytes).is_some()
        {
            t.thumb = Some(bytes);
            let dim = |v: Option<u32>| v.filter(|d| (1..=100_000).contains(d));
            t.width = dim(offer.width);
            t.height = dim(offer.height);
        }
        let (row_m, row_t) = (message.clone(), t.clone());
        if let Err(e) = self
            .store
            .call(move |c| {
                repo::messages::insert(c, &row_m)?;
                repo::transfers::upsert(c, &row_t)
            })
            .await
        {
            tracing::warn!(error = %e, "failed to store incoming offer");
            return;
        }
        self.core.emit(CoreEvent::MessageUpserted { message });
        let total = chunk_count(t.file_size, offer.chunk_size);
        let id = t.id.clone();
        self.incoming.insert(
            id.clone(),
            In {
                t,
                chunk: offer.chunk_size,
                total,
                next: 0,
                accepted: false,
                user_paused: false,
                verifying: false,
                file: None,
                throttle: Throttle::default(),
            },
        );
        self.log(EventLevel::Info, EventKind::FileOffered, peer_id, name)
            .await;
        self.emit(&id);

        let auto = self
            .store
            .call(|c| settings::get(c, &settings::FILES_AUTO_ACCEPT))
            .await
            .unwrap_or(false);
        let limit_mb = self
            .store
            .call(|c| settings::get(c, &settings::FILES_AUTO_ACCEPT_MAX_MB))
            .await
            .unwrap_or(0);
        if auto && offer.size <= u64::from(limit_mb) * 1024 * 1024 {
            let _ = self.accept(&id, None).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_names_are_neutralised() {
        assert_eq!(sanitize_file_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_file_name("..\\..\\boot.ini"), "boot.ini");
        assert_eq!(
            sanitize_file_name("a<b>c:d\"e|f?g*h.txt"),
            "a_b_c_d_e_f_g_h.txt"
        );
        assert_eq!(sanitize_file_name("line\nbreak.txt"), "line_break.txt");
        assert_eq!(sanitize_file_name(".."), "file");
        assert_eq!(sanitize_file_name("   "), "file");
        assert_eq!(sanitize_file_name(".hidden"), "hidden");
        assert_eq!(sanitize_file_name("отчёт 2026.pdf"), "отчёт 2026.pdf");
        assert_eq!(sanitize_file_name(&"x".repeat(500)).len(), 200);
    }

    #[test]
    fn a_failure_says_why() {
        // T-1615: the sender's log said nothing but the name.
        assert_eq!(failure_text("a.txt", false), "a.txt: checksum mismatch");
        assert_eq!(
            failure_text("a.txt", true),
            "a.txt: the peer could not save it"
        );
    }

    #[test]
    fn save_paths_get_numbered_suffixes() {
        let dir = std::env::temp_dir().join(format!("nt-unique-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_save_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), b"").unwrap();
        std::fs::write(dir.join("a (1).txt.part"), b"").unwrap();
        assert_eq!(
            unique_save_path(&dir, "a.txt"),
            dir.join("a (2).txt"),
            ".part counts as taken"
        );
        std::fs::write(dir.join("noext"), b"").unwrap();
        assert_eq!(unique_save_path(&dir, "noext"), dir.join("noext (1)"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn helpers() {
        assert_eq!(chunk_count(0, 65_536), 0);
        assert_eq!(chunk_count(65_536, 65_536), 1);
        assert_eq!(chunk_count(65_537, 65_536), 2);
        assert_eq!(guess_mime("Photo.JPG"), "image/jpeg");
        assert_eq!(guess_mime("archive.tar.xz"), "application/octet-stream");
        assert_eq!(file_item_body("a.pdf", 10), "📎 a.pdf (10 bytes)");
    }
}
