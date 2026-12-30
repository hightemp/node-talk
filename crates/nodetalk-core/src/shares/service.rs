//! Share service (T-1502): answers peers' `share_*` requests about our
//! shares and asks peers about theirs. Requests are honoured only from
//! trusted peers (the peer manager drops everything else) over encrypted
//! sessions, and only while sharing is on; every request re-reads the
//! shares, so turning sharing off or removing a peer takes effect at once
//! (FR-SH9).

use super::ops::{self, Activity, ShareOp, Start};
use crate::clock::SharedClock;
use crate::events::{EventKind, EventLog};
use crate::model::EventLevel;
use crate::model::Transfer;
use crate::peers::{Inbound, InboundEvent, SessionRegistry};
use crate::proto::v1::Message;
use crate::proto::v2::caps;
use crate::proto::v2::share::{
    Conflict, EntryKind, ShareEntry, ShareErrorCode, ShareInfo, ShareResult,
};
use crate::store::{Store, repo, settings};
use crate::transfers::{ShareLink, TransferService, unique_save_path};
use crate::{Core, CoreEvent};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc, oneshot};

/// How long an answer may take.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Requests served at the same time (file system work runs blocking).
const PARALLEL_REQUESTS: usize = 8;
/// Thumbnails decoded at the same time: decoding a big picture is the
/// costliest thing a peer can ask for (T-1509).
const PARALLEL_THUMBS: usize = 2;
/// Thumbnails kept in memory (≤ 32 KiB each).
const THUMB_CACHE: usize = 500;

/// A thumbnail of a picture in a peer's share (T-1509).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareThumb {
    pub jpeg: Vec<u8>,
    /// Size of the original picture.
    pub width: u32,
    pub height: u32,
}

/// Recently made thumbnails, keyed by file, mtime and size so an edited
/// picture is made again.
#[derive(Default)]
struct ThumbCache {
    map: HashMap<(PathBuf, i128, u64), Arc<crate::thumbs::Thumb>>,
    order: std::collections::VecDeque<(PathBuf, i128, u64)>,
}

impl ThumbCache {
    fn get(&self, key: &(PathBuf, i128, u64)) -> Option<Arc<crate::thumbs::Thumb>> {
        self.map.get(key).cloned()
    }

    fn put(&mut self, key: (PathBuf, i128, u64), thumb: Arc<crate::thumbs::Thumb>) {
        if self.map.insert(key.clone(), thumb).is_none() {
            self.order.push_back(key);
        }
        while self.order.len() > THUMB_CACHE {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

fn thumb_key(path: &Path) -> Option<(PathBuf, i128, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i128);
    Some((path.to_path_buf(), mtime, meta.len()))
}

/// Moves a path to the system trash (injected so tests never touch the
/// user's real trash).
pub type TrashFn = Arc<dyn Fn(&Path) -> std::io::Result<()> + Send + Sync>;

/// How our shares are served.
pub struct Serving {
    /// NodeTalk's data folder, never served.
    pub protected: Vec<PathBuf>,
    pub trash: TrashFn,
}

/// The platform trash; Android has none and deletes for good.
pub fn system_trash() -> TrashFn {
    Arc::new(|p: &Path| {
        #[cfg(not(target_os = "android"))]
        {
            trash::delete(p).map_err(|e| std::io::Error::other(e.to_string()))
        }
        #[cfg(target_os = "android")]
        {
            if p.is_dir() {
                std::fs::remove_dir_all(p)
            } else {
                std::fs::remove_file(p)
            }
        }
    })
}

#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    /// No encrypted session with a peer that has the `share` cap.
    #[error("{0} cannot share folders now (needs NodeTalk 1.2 online)")]
    Unsupported(String),
    #[error("the peer answered: {0:?}")]
    Remote(ShareErrorCode),
    #[error("the peer did not answer in time")]
    Timeout,
    #[error("the connection to the peer closed")]
    Disconnected,
    #[error("share service stopped")]
    Stopped,
    /// The local target exists and the conflict policy is `fail`.
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    /// A local file or folder could not be read or created.
    #[error("{0}")]
    Local(String),
    #[error("transfer: {0}")]
    Transfer(String),
}

impl From<crate::transfers::TransferError> for ShareError {
    fn from(e: crate::transfers::TransferError) -> Self {
        ShareError::Transfer(e.to_string())
    }
}

type Answer = Result<ShareResult, ShareError>;

enum Cmd {
    Request {
        peer_id: String,
        msg: Box<Message>,
        req_id: String,
        reply: oneshot::Sender<Answer>,
    },
    Forget {
        peer_id: String,
        req_id: String,
    },
}

/// Handle to the share service.
#[derive(Debug, Clone)]
pub struct ShareService {
    cmd: mpsc::Sender<Cmd>,
    store: Store,
    sessions: SessionRegistry,
    transfers: TransferService,
}

impl ShareService {
    pub fn start(
        core: Core,
        store: Store,
        sessions: SessionRegistry,
        clock: SharedClock,
        serve: Serving,
        transfers: TransferService,
        inbound: mpsc::Receiver<Inbound>,
    ) -> Self {
        let Serving { protected, trash } = serve;
        let (cmd, cmd_rx) = mpsc::channel(64);
        let server = Arc::new(Server {
            events: EventLog::new(core.clone(), store.clone(), clock),
            core: core.clone(),
            store: store.clone(),
            sessions: sessions.clone(),
            protected,
            trash,
            transfers: transfers.clone(),
            slots: Semaphore::new(PARALLEL_REQUESTS),
            thumb_slots: Semaphore::new(PARALLEL_THUMBS),
            thumbs: std::sync::Mutex::new(ThumbCache::default()),
        });
        let actor = Actor {
            server,
            pending: HashMap::new(),
            cancel: core.cancellation(),
        };
        tokio::spawn(actor.run(cmd_rx, inbound));
        Self {
            cmd,
            store,
            sessions,
            transfers,
        }
    }

    /// Downloads one file of a peer's share to `dest` (a file path; its
    /// folder is created). An existing `dest` follows `conflict`.
    pub async fn download(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        dest: &Path,
        conflict: Conflict,
    ) -> Result<Transfer, ShareError> {
        let parent = dest
            .parent()
            .ok_or_else(|| ShareError::Local(format!("{} has no folder", dest.display())))?;
        std::fs::create_dir_all(parent).map_err(|e| ShareError::Local(e.to_string()))?;
        let (dest, replace) = match (dest.symlink_metadata().is_ok(), conflict) {
            (false, _) => (dest.to_path_buf(), false),
            (true, Conflict::Fail) => return Err(ShareError::Exists(dest.to_path_buf())),
            (true, Conflict::Replace) => (dest.to_path_buf(), true),
            (true, Conflict::KeepBoth) => {
                let name = dest
                    .file_name()
                    .map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned());
                (unique_save_path(parent, &name), false)
            }
        };
        if !self.usable(peer_id).await {
            return Err(ShareError::Unsupported(peer_id.to_owned()));
        }
        let xfer_id = uuid::Uuid::new_v4().to_string();
        let link = ShareLink {
            share_id: share.to_owned(),
            path: path.trim_matches('/').to_owned(),
            mine: false,
            replace,
        };
        // Expected before asking: the owner's offer may come right away.
        let t = self
            .transfers
            .expect_share(peer_id, &xfer_id, &dest, None, link)
            .await?;
        let asked = self
            .ask(peer_id, |req_id| Message::ShareGet {
                req_id,
                share: share.to_owned(),
                path: path.to_owned(),
                xfer_id: xfer_id.clone(),
            })
            .await;
        if let Err(e) = asked {
            let _ = self.transfers.drop_expected(&xfer_id).await;
            return Err(e);
        }
        Ok(t)
    }

    /// Uploads a local file to `path` in a peer's share. The transfer
    /// carries the path the owner chose (`keep_both` renames).
    pub async fn upload(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        src: &Path,
        conflict: Conflict,
    ) -> Result<Transfer, ShareError> {
        let meta = std::fs::metadata(src).map_err(|e| ShareError::Local(e.to_string()))?;
        if !meta.is_file() {
            return Err(ShareError::Local(format!(
                "{} is not a file",
                src.display()
            )));
        }
        let xfer_id = uuid::Uuid::new_v4().to_string();
        let r = self
            .ask(peer_id, |req_id| Message::SharePut {
                req_id,
                share: share.to_owned(),
                path: path.to_owned(),
                xfer_id: xfer_id.clone(),
                size: meta.len(),
                conflict,
            })
            .await?;
        let link = ShareLink {
            share_id: share.to_owned(),
            path: r.path.unwrap_or_else(|| path.trim_matches('/').to_owned()),
            mine: false,
            replace: false,
        };
        Ok(self
            .transfers
            .send_share(peer_id, src, &xfer_id, link)
            .await?)
    }

    /// Downloads a folder of a peer's share into `dest_dir`, as
    /// `dest_dir/<folder name>/…`. Every file follows `conflict`.
    pub async fn download_dir(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        dest_dir: &Path,
        conflict: Conflict,
    ) -> Result<Vec<Transfer>, ShareError> {
        let name = path
            .trim_matches('/')
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("shared")
            .to_owned();
        // "Keep both" for the folder itself: a numbered one (T-1604).
        let top = if conflict == Conflict::KeepBoth {
            unique_save_path(dest_dir, &name)
        } else {
            dest_dir.join(name)
        };
        let mut todo = vec![(path.trim_matches('/').to_owned(), top)];
        let mut started = Vec::new();
        while let Some((remote, local)) = todo.pop() {
            std::fs::create_dir_all(&local).map_err(|e| ShareError::Local(e.to_string()))?;
            let mut offset = 0;
            loop {
                let (entries, more) = self.ls(peer_id, share, &remote, offset).await?;
                offset += entries.len() as u64;
                for e in entries {
                    let child = join(&remote, &e.name);
                    let target = local.join(&e.name);
                    match e.kind {
                        EntryKind::Dir => todo.push((child, target)),
                        EntryKind::File => started.push(
                            self.download(peer_id, share, &child, &target, conflict)
                                .await?,
                        ),
                        EntryKind::Other => {}
                    }
                }
                if !more {
                    break;
                }
            }
        }
        Ok(started)
    }

    /// Copies a file from one peer's share to another's through this
    /// device (FR-SH6): `from`/`to` are (peer, share, path); `to`'s path
    /// is the file in the target share. The two owners need not know each
    /// other; nothing is kept here.
    pub async fn copy(
        &self,
        from: (&str, &str, &str),
        to: (&str, &str, &str),
        conflict: Conflict,
    ) -> Result<Transfer, ShareError> {
        let (src_peer, src_share, src_path) = from;
        let (dst_peer, dst_share, dst_path) = to;
        let entry = self.stat(src_peer, src_share, src_path).await?;
        if entry.kind != EntryKind::File {
            return Err(ShareError::Remote(ShareErrorCode::Invalid));
        }
        if !self.usable(dst_peer).await {
            return Err(ShareError::Unsupported(dst_peer.to_owned()));
        }
        let to_id = uuid::Uuid::new_v4().to_string();
        let put = self
            .ask(dst_peer, |req_id| Message::SharePut {
                req_id,
                share: dst_share.to_owned(),
                path: dst_path.to_owned(),
                xfer_id: to_id.clone(),
                size: entry.size,
                conflict,
            })
            .await?;
        let link = ShareLink {
            share_id: dst_share.to_owned(),
            path: put
                .path
                .unwrap_or_else(|| dst_path.trim_matches('/').to_owned()),
            mine: false,
            replace: false,
        };
        let from_id = uuid::Uuid::new_v4().to_string();
        let t = self
            .transfers
            .expect_relay((src_peer, &from_id), (dst_peer, &to_id), entry.size, link)
            .await?;
        let asked = self
            .ask(src_peer, |req_id| Message::ShareGet {
                req_id,
                share: src_share.to_owned(),
                path: src_path.to_owned(),
                xfer_id: from_id.clone(),
            })
            .await;
        if let Err(e) = asked {
            let _ = self.transfers.drop_relay(&to_id).await;
            return Err(e);
        }
        Ok(t)
    }

    /// Copies a folder between two peers' shares, as
    /// `to path/<folder name>/…`; existing folders are reused.
    pub async fn copy_dir(
        &self,
        from: (&str, &str, &str),
        to: (&str, &str, &str),
        conflict: Conflict,
    ) -> Result<Vec<Transfer>, ShareError> {
        let (src_peer, src_share, src_path) = from;
        let (dst_peer, dst_share, dst_path) = to;
        let src_root = src_path.trim_matches('/');
        let name = src_root
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("shared");
        let top = self
            .top_folder(dst_peer, dst_share, dst_path, name, conflict)
            .await?;
        let mut todo = vec![(src_root.to_owned(), top)];
        let mut first = true;
        let mut started = Vec::new();
        while let Some((src, dst)) = todo.pop() {
            if !std::mem::take(&mut first) {
                match self.mkdir(dst_peer, dst_share, &dst).await {
                    Ok(()) | Err(ShareError::Remote(ShareErrorCode::Exists)) => {}
                    Err(e) => return Err(e),
                }
            }
            let mut offset = 0;
            loop {
                let (entries, more) = self.ls(src_peer, src_share, &src, offset).await?;
                offset += entries.len() as u64;
                for e in entries {
                    let (s_child, d_child) = (join(&src, &e.name), join(&dst, &e.name));
                    match e.kind {
                        EntryKind::Dir => todo.push((s_child, d_child)),
                        EntryKind::File => started.push(
                            self.copy(
                                (src_peer, src_share, &s_child),
                                (dst_peer, dst_share, &d_child),
                                conflict,
                            )
                            .await?,
                        ),
                        EntryKind::Other => {}
                    }
                }
                if !more {
                    break;
                }
            }
        }
        Ok(started)
    }

    /// Creates the folder a folder copy goes to in a peer's share:
    /// `parent/name`, reused when it exists, or with "keep both" the first
    /// free `name (n)` (T-1604; `mkdir` refuses a taken name, so two
    /// copies never pick the same one).
    async fn top_folder(
        &self,
        peer_id: &str,
        share: &str,
        parent: &str,
        name: &str,
        conflict: Conflict,
    ) -> Result<String, ShareError> {
        let parent = parent.trim_matches('/');
        let mut n = 0;
        loop {
            let candidate = if n == 0 {
                name.to_owned()
            } else {
                crate::transfers::numbered(name, n)
            };
            let path = join(parent, &candidate);
            match self.mkdir(peer_id, share, &path).await {
                Ok(()) => return Ok(path),
                Err(ShareError::Remote(ShareErrorCode::Exists))
                    if conflict == Conflict::KeepBoth && n < 10_000 =>
                {
                    n += 1;
                }
                Err(ShareError::Remote(ShareErrorCode::Exists)) => return Ok(path),
                Err(e) => return Err(e),
            }
        }
    }

    /// Uploads a local folder into `path` of a peer's share, as
    /// `path/<folder name>/…`; existing folders are reused, files follow
    /// `conflict`.
    pub async fn upload_dir(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        src_dir: &Path,
        conflict: Conflict,
    ) -> Result<Vec<Transfer>, ShareError> {
        let name = src_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| ShareError::Local(format!("{} has no name", src_dir.display())))?;
        let top = self
            .top_folder(peer_id, share, path, &name, conflict)
            .await?;
        let mut todo = vec![(src_dir.to_path_buf(), top)];
        let mut first = true;
        let mut started = Vec::new();
        while let Some((local, remote)) = todo.pop() {
            if !std::mem::take(&mut first) {
                match self.mkdir(peer_id, share, &remote).await {
                    Ok(()) | Err(ShareError::Remote(ShareErrorCode::Exists)) => {}
                    Err(e) => return Err(e),
                }
            }
            let mut entries: Vec<_> = std::fs::read_dir(&local)
                .map_err(|e| ShareError::Local(e.to_string()))?
                .filter_map(Result::ok)
                .collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for e in entries {
                let Ok(name) = e.file_name().into_string() else {
                    continue;
                };
                let (child, remote_child) = (e.path(), join(&remote, &name));
                // Follows symlinks like a file manager copy.
                match std::fs::metadata(&child) {
                    Ok(m) if m.is_dir() => todo.push((child, remote_child)),
                    Ok(m) if m.is_file() => started.push(
                        self.upload(peer_id, share, &remote_child, &child, conflict)
                            .await?,
                    ),
                    _ => {}
                }
            }
        }
        Ok(started)
    }

    /// The shares `peer_id` lets us open.
    pub async fn list(&self, peer_id: &str) -> Result<Vec<ShareInfo>, ShareError> {
        let r = self
            .ask(peer_id, |req_id| Message::ShareList { req_id })
            .await?;
        Ok(r.shares.unwrap_or_default())
    }

    /// One page of a folder; `true` when more entries follow.
    pub async fn ls(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        offset: u64,
    ) -> Result<(Vec<ShareEntry>, bool), ShareError> {
        let r = self
            .ask(peer_id, |req_id| Message::ShareLs {
                req_id,
                share: share.to_owned(),
                path: path.to_owned(),
                offset: Some(offset),
                limit: None,
            })
            .await?;
        Ok((r.entries.unwrap_or_default(), r.more.unwrap_or(false)))
    }

    pub async fn stat(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<ShareEntry, ShareError> {
        let r = self
            .ask(peer_id, |req_id| Message::ShareStat {
                req_id,
                share: share.to_owned(),
                path: path.to_owned(),
            })
            .await?;
        r.entry.ok_or(ShareError::Remote(ShareErrorCode::Other))
    }

    /// A thumbnail of a picture in a peer's share (T-1509); needs the
    /// `share_thumb` cap on both sides and the download right.
    pub async fn thumb(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<ShareThumb, ShareError> {
        if !self.peer_has(peer_id, caps::SHARE_THUMB).await {
            return Err(ShareError::Unsupported(peer_id.to_owned()));
        }
        let r = self
            .ask(peer_id, |req_id| Message::ShareThumb {
                req_id,
                share: share.to_owned(),
                path: path.to_owned(),
            })
            .await?;
        use base64::Engine;
        let jpeg = r
            .thumb
            .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
            .filter(|j| !j.is_empty() && j.len() <= crate::thumbs::MAX_BYTES)
            .ok_or(ShareError::Remote(ShareErrorCode::Other))?;
        Ok(ShareThumb {
            jpeg,
            width: r.width.unwrap_or(0),
            height: r.height.unwrap_or(0),
        })
    }

    pub async fn mkdir(&self, peer_id: &str, share: &str, path: &str) -> Result<(), ShareError> {
        self.ask(peer_id, |req_id| Message::ShareMkdir {
            req_id,
            share: share.to_owned(),
            path: path.to_owned(),
        })
        .await
        .map(drop)
    }

    pub async fn rename(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        to: &str,
        overwrite: bool,
    ) -> Result<(), ShareError> {
        self.ask(peer_id, |req_id| Message::ShareRename {
            req_id,
            share: share.to_owned(),
            path: path.to_owned(),
            to: to.to_owned(),
            overwrite: Some(overwrite),
        })
        .await
        .map(drop)
    }

    pub async fn delete(&self, peer_id: &str, share: &str, path: &str) -> Result<(), ShareError> {
        self.ask(peer_id, |req_id| Message::ShareDelete {
            req_id,
            share: share.to_owned(),
            path: path.to_owned(),
        })
        .await
        .map(drop)
    }

    /// Sends a request and waits for its `share_result`; a failed result
    /// becomes [`ShareError::Remote`].
    async fn ask(&self, peer_id: &str, make: impl FnOnce(String) -> Message) -> Answer {
        if !self.usable(peer_id).await {
            return Err(ShareError::Unsupported(peer_id.to_owned()));
        }
        let req_id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        self.cmd
            .send(Cmd::Request {
                peer_id: peer_id.to_owned(),
                msg: Box::new(make(req_id.clone())),
                req_id: req_id.clone(),
                reply: tx,
            })
            .await
            .map_err(|_| ShareError::Stopped)?;
        let answer = match tokio::time::timeout(REQUEST_TIMEOUT, rx).await {
            Ok(Ok(a)) => a,
            Ok(Err(_)) => Err(ShareError::Stopped),
            Err(_) => {
                let _ = self
                    .cmd
                    .send(Cmd::Forget {
                        peer_id: peer_id.to_owned(),
                        req_id,
                    })
                    .await;
                Err(ShareError::Timeout)
            }
        }?;
        if answer.ok {
            Ok(answer)
        } else {
            Err(ShareError::Remote(
                answer.error.unwrap_or(ShareErrorCode::Other),
            ))
        }
    }

    /// Tells every connected peer that our shares changed, so open
    /// views of them reload (T-1511). Only "something changed" is sent.
    pub async fn changed(&self) {
        for peer in self.sessions.ids() {
            tell_changed(&self.sessions, &self.store, &peer).await;
        }
    }

    /// An encrypted session with a peer that lists the `share` cap.
    async fn usable(&self, peer_id: &str) -> bool {
        self.peer_has(peer_id, caps::SHARE).await
    }

    /// An encrypted session with a peer that lists `cap` (ours too).
    async fn peer_has(&self, peer_id: &str, cap: &'static str) -> bool {
        if !self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted())
            || !caps::LOCAL.contains(&cap)
        {
            return false;
        }
        let id = peer_id.to_owned();
        self.store
            .call(move |c| repo::peers::get(c, &id))
            .await
            .ok()
            .flatten()
            .is_some_and(|p| p.caps.iter().any(|c| c == cap))
    }
}

struct Actor {
    server: Arc<Server>,
    /// Our requests waiting for an answer, by (peer, req_id).
    pending: HashMap<(String, String), oneshot::Sender<Answer>>,
    cancel: tokio_util::sync::CancellationToken,
}

impl Actor {
    async fn run(mut self, mut cmd_rx: mpsc::Receiver<Cmd>, mut inbound: mpsc::Receiver<Inbound>) {
        loop {
            tokio::select! {
                () = self.cancel.cancelled() => break,
                Some(cmd) = cmd_rx.recv() => self.command(cmd).await,
                Some(msg) = inbound.recv() => self.inbound(msg),
                else => break,
            }
        }
    }

    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Request {
                peer_id,
                msg,
                req_id,
                reply,
            } => {
                let Some(s) = self.server.sessions.get(&peer_id) else {
                    let _ = reply.send(Err(ShareError::Disconnected));
                    return;
                };
                if s.send(*msg).await.is_err() {
                    let _ = reply.send(Err(ShareError::Disconnected));
                    return;
                }
                self.pending.insert((peer_id, req_id), reply);
            }
            Cmd::Forget { peer_id, req_id } => {
                self.pending.remove(&(peer_id, req_id));
            }
        }
    }

    fn inbound(&mut self, msg: Inbound) {
        let Inbound { peer_id, event } = msg;
        match event {
            InboundEvent::Message(Message::ShareChanged {}) => {
                self.server
                    .core
                    .emit(crate::CoreEvent::RemoteSharesChanged { peer_id });
            }
            InboundEvent::SessionUp => {
                // The peer may have waited for our trust (T-1511).
                let server = self.server.clone();
                tokio::spawn(async move {
                    tell_changed(&server.sessions, &server.store, &peer_id).await;
                });
            }
            InboundEvent::Message(Message::ShareResult(r)) => {
                if let Some(reply) = self.pending.remove(&(peer_id, r.req_id.clone())) {
                    let _ = reply.send(Ok(r));
                }
            }
            InboundEvent::Message(request) => {
                let server = self.server.clone();
                tokio::spawn(async move { server.serve(peer_id, request).await });
            }
            InboundEvent::SessionDown => {
                let gone: Vec<_> = self
                    .pending
                    .keys()
                    .filter(|(p, _)| *p == peer_id)
                    .cloned()
                    .collect();
                for key in gone {
                    if let Some(reply) = self.pending.remove(&key) {
                        let _ = reply.send(Err(ShareError::Disconnected));
                    }
                }
            }
            InboundEvent::Binary(_) => {}
        }
    }
}

/// Sends `share_changed` to a peer that can use shares (T-1511).
async fn tell_changed(sessions: &SessionRegistry, store: &Store, peer_id: &str) {
    let Some(session) = sessions.get(peer_id).filter(|s| s.is_encrypted()) else {
        return;
    };
    let id = peer_id.to_owned();
    let can = store
        .call(move |c| repo::peers::get(c, &id))
        .await
        .ok()
        .flatten()
        .is_some_and(|p| p.caps.iter().any(|c| c == caps::SHARE));
    if can {
        let _ = session.send(Message::ShareChanged {}).await;
    }
}

/// `dir/name` in a share (`name` alone at the root).
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// The owner's side, shared by the request tasks.
struct Server {
    core: Core,
    store: Store,
    sessions: SessionRegistry,
    events: EventLog,
    protected: Vec<PathBuf>,
    trash: TrashFn,
    transfers: TransferService,
    slots: Semaphore,
    thumb_slots: Semaphore,
    thumbs: std::sync::Mutex<ThumbCache>,
}

impl Server {
    async fn serve(&self, peer_id: String, request: Message) {
        // v2 messages count only on encrypted sessions (§14).
        let Some(session) = self.sessions.get(&peer_id).filter(|s| s.is_encrypted()) else {
            return;
        };
        let Ok(_slot) = self.slots.acquire().await else {
            return;
        };
        let shares = self
            .store
            .call(|c| {
                Ok(if settings::get(c, &settings::SHARING_ENABLED)? {
                    repo::shares::list(c)?
                } else {
                    Vec::new()
                })
            })
            .await
            .unwrap_or_default();
        let (protected, trash, peer) =
            (self.protected.clone(), self.trash.clone(), peer_id.clone());
        let outcome = tokio::task::spawn_blocking(move || {
            ops::handle(&shares, &peer, &protected, &*trash, &request)
        })
        .await;
        let Ok(mut outcome) = outcome else {
            return;
        };
        if let Some(Start::Thumb { path }) = &outcome.start {
            match self.thumbnail(path).await {
                Some(t) => {
                    use base64::Engine;
                    outcome.result.thumb =
                        Some(base64::engine::general_purpose::STANDARD.encode(&t.jpeg));
                    outcome.result.width = Some(t.width);
                    outcome.result.height = Some(t.height);
                }
                // Not a picture we can read, or too big.
                None => {
                    outcome.result =
                        ShareResult::error(outcome.result.req_id, ShareErrorCode::Invalid);
                }
            }
            outcome.start = None;
        }
        // The transfer is set up before the answer: the asker's offer
        // (upload) may follow it at once.
        if let Some(start) = outcome.start.take() {
            // The empty `.part` that reserved an upload's name (T-1603).
            let reserved = match &start {
                Start::Receive { dest, .. } => Some(crate::transfers::part_path(dest)),
                _ => None,
            };
            if let Err(e) = self.start(&peer_id, start).await {
                tracing::warn!(error = %e, "share transfer could not start");
                if let Some(part) = reserved {
                    let _ = std::fs::remove_file(part);
                }
                outcome.result = ShareResult::error(outcome.result.req_id, ShareErrorCode::Io);
                outcome.activity = None;
            }
        }
        // Logged before answering, so the log is complete when the peer
        // sees the result.
        if let Some(a) = &outcome.activity {
            self.record(&peer_id, a).await;
        }
        if !outcome.result.req_id.is_empty() {
            let _ = session.send(Message::ShareResult(outcome.result)).await;
        }
    }

    /// A thumbnail of `path`, from the cache or made off the async
    /// threads, at most [`PARALLEL_THUMBS`] at a time.
    async fn thumbnail(&self, path: &Path) -> Option<Arc<crate::thumbs::Thumb>> {
        let key = thumb_key(path)?;
        if let Some(t) = self.thumbs.lock().ok()?.get(&key) {
            return Some(t);
        }
        let _slot = self.thumb_slots.acquire().await.ok()?;
        // Made while this request waited for a slot?
        if let Some(t) = self.thumbs.lock().ok()?.get(&key) {
            return Some(t);
        }
        let file = path.to_path_buf();
        let made = tokio::task::spawn_blocking(move || crate::thumbs::make(&file))
            .await
            .ok()
            .flatten()
            .map(Arc::new)?;
        self.thumbs.lock().ok()?.put(key, made.clone());
        Some(made)
    }

    async fn start(&self, peer_id: &str, start: Start) -> Result<(), ShareError> {
        match start {
            Start::Thumb { .. } => {}
            Start::Send {
                share_id,
                xfer_id,
                path,
                share_path,
            } => {
                let link = ShareLink {
                    share_id,
                    path: share_path,
                    mine: true,
                    replace: false,
                };
                self.transfers
                    .send_share(peer_id, &path, &xfer_id, link)
                    .await?;
            }
            Start::Receive {
                share_id,
                xfer_id,
                dest,
                size,
                share_path,
                replace,
            } => {
                let link = ShareLink {
                    share_id,
                    path: share_path,
                    mine: true,
                    replace,
                };
                self.transfers
                    .expect_share(peer_id, &xfer_id, &dest, Some(size), link)
                    .await?;
            }
        }
        Ok(())
    }

    async fn record(&self, peer_id: &str, a: &Activity) {
        let (level, kind) = if !a.allowed {
            (EventLevel::Warn, EventKind::ShareDenied)
        } else {
            let kind = match a.op {
                ShareOp::Browse => EventKind::ShareBrowse,
                ShareOp::Mkdir => EventKind::ShareMkdir,
                ShareOp::Rename => EventKind::ShareRename,
                ShareOp::Delete => EventKind::ShareDelete,
                ShareOp::Download => EventKind::ShareDownload,
                ShareOp::Upload => EventKind::ShareUpload,
            };
            (EventLevel::Info, kind)
        };
        let mut text = match &a.to {
            Some(to) => format!("{}: {} → {}", a.share_name, a.path, to),
            None => format!("{}: {}", a.share_name, a.path),
        };
        if !a.allowed {
            text = format!("{text} ({})", a.op.name());
        }
        self.events
            .log(level, kind, Some(peer_id), Some(text))
            .await;
        if a.allowed && a.op.writes() {
            self.core.emit(CoreEvent::ShareActivity {
                peer_id: peer_id.to_owned(),
                op: a.op,
                share: a.share_name.clone(),
                path: a.path.clone(),
                to: a.to.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumbnail_cache_drops_the_oldest() {
        let mut c = ThumbCache::default();
        let t = Arc::new(crate::thumbs::Thumb {
            jpeg: vec![1],
            width: 1,
            height: 1,
        });
        let key = |i: usize| (PathBuf::from(format!("/p{i}")), 0, 0);
        for i in 0..=THUMB_CACHE {
            c.put(key(i), t.clone());
        }
        assert!(c.get(&key(0)).is_none(), "the first one went");
        assert!(c.get(&key(1)).is_some());
        assert!(c.get(&key(THUMB_CACHE)).is_some());
        // Putting a known key again does not grow the queue.
        c.put(key(1), t.clone());
        assert_eq!(c.order.len(), THUMB_CACHE);
    }
}
