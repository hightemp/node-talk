//! Share service (T-1502): answers peers' `share_*` requests about our
//! shares and asks peers about theirs. Requests are honoured only from
//! trusted peers (the peer manager drops everything else) over encrypted
//! sessions, and only while sharing is on; every request re-reads the
//! shares, so turning sharing off or removing a peer takes effect at once
//! (FR-SH9).

use super::ops::{self, Activity, ShareOp};
use crate::clock::SharedClock;
use crate::events::{EventKind, EventLog};
use crate::model::EventLevel;
use crate::peers::{Inbound, InboundEvent, SessionRegistry};
use crate::proto::v1::Message;
use crate::proto::v2::caps;
use crate::proto::v2::share::{ShareEntry, ShareErrorCode, ShareInfo, ShareResult};
use crate::store::{Store, repo, settings};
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

/// Moves a path to the system trash (injected so tests never touch the
/// user's real trash).
pub type TrashFn = Arc<dyn Fn(&Path) -> std::io::Result<()> + Send + Sync>;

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
}

impl ShareService {
    /// `protected` is NodeTalk's data folder, never served.
    pub fn start(
        core: Core,
        store: Store,
        sessions: SessionRegistry,
        clock: SharedClock,
        protected: Vec<PathBuf>,
        trash: TrashFn,
        inbound: mpsc::Receiver<Inbound>,
    ) -> Self {
        let (cmd, cmd_rx) = mpsc::channel(64);
        let server = Arc::new(Server {
            events: EventLog::new(core.clone(), store.clone(), clock),
            core: core.clone(),
            store: store.clone(),
            sessions: sessions.clone(),
            protected,
            trash,
            slots: Semaphore::new(PARALLEL_REQUESTS),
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
        }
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

    /// An encrypted session with a peer that lists the `share` cap.
    async fn usable(&self, peer_id: &str) -> bool {
        if !self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted())
            || !caps::LOCAL.contains(&caps::SHARE)
        {
            return false;
        }
        let id = peer_id.to_owned();
        self.store
            .call(move |c| repo::peers::get(c, &id))
            .await
            .ok()
            .flatten()
            .is_some_and(|p| p.caps.iter().any(|c| c == caps::SHARE))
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
            InboundEvent::SessionUp | InboundEvent::Binary(_) => {}
        }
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
    slots: Semaphore,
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
        let Ok(outcome) = outcome else {
            return;
        };
        // Logged before answering, so the log is complete when the peer
        // sees the result.
        if let Some(a) = &outcome.activity {
            self.record(&peer_id, a).await;
        }
        if !outcome.result.req_id.is_empty() {
            let _ = session.send(Message::ShareResult(outcome.result)).await;
        }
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
