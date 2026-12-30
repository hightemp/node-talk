//! The owner's side of `share_*` requests (T-1502, PRD FR-SH2, FR-SH3,
//! FR-SH8). Blocking file system work: the service runs it off the
//! async threads. Every answer goes through here, so the rules live in
//! one place:
//!
//! 1. a share the peer is not on does not exist (`not_found`, no log);
//! 2. a missing right is `denied` (logged);
//! 3. paths resolve inside the root only ([`Resolver`]).

use super::Share;
use super::path::{Located, PathError, Resolver};
use crate::proto::v1::Message;
use crate::proto::v2::share::{
    Conflict, EntryKind, MAX_LS_PAGE, Right, ShareEntry, ShareErrorCode, ShareInfo, ShareResult,
};
use std::io;
use std::path::{Path, PathBuf};

/// What a peer did in a share, for the event log and notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ShareOp {
    Browse,
    Mkdir,
    Rename,
    Delete,
    Download,
    Upload,
}

impl ShareOp {
    pub fn name(self) -> &'static str {
        match self {
            ShareOp::Browse => "browse",
            ShareOp::Mkdir => "mkdir",
            ShareOp::Rename => "rename",
            ShareOp::Delete => "delete",
            ShareOp::Download => "download",
            ShareOp::Upload => "upload",
        }
    }

    /// Changes files (notified, FR-SH8).
    pub fn writes(self) -> bool {
        !matches!(self, ShareOp::Browse | ShareOp::Download)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub op: ShareOp,
    pub share_id: String,
    pub share_name: String,
    pub path: String,
    /// The new path of a rename.
    pub to: Option<String>,
    /// `false`: refused for a missing right.
    pub allowed: bool,
}

/// File transfer work an answer starts (the service hands it to the
/// transfer service before answering).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// `share_get`: offer this file under `xfer_id`.
    Send {
        share_id: String,
        xfer_id: String,
        path: PathBuf,
        share_path: String,
    },
    /// `share_put`: accept the offer `xfer_id` into `dest`.
    Receive {
        share_id: String,
        xfer_id: String,
        dest: PathBuf,
        size: u64,
        share_path: String,
        replace: bool,
    },
    /// `share_thumb`: answer with a thumbnail of this picture (the
    /// service makes and caches it).
    Thumb { path: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub result: ShareResult,
    pub activity: Option<Activity>,
    pub start: Option<Start>,
}

/// Moves a file or folder to the system trash.
pub type Trash<'a> = &'a dyn Fn(&Path) -> io::Result<()>;

/// Answers one request from `peer_id`. `protected` is NodeTalk's data
/// folder; `trash` is used for shares with "delete to trash".
pub fn handle(
    shares: &[Share],
    peer_id: &str,
    protected: &[PathBuf],
    trash: Trash<'_>,
    msg: &Message,
) -> Outcome {
    let Some(req) = Request::of(msg) else {
        return Outcome {
            result: ShareResult::error("", ShareErrorCode::Invalid),
            activity: None,
            start: None,
        };
    };
    if let Request::List { req_id } = req {
        return Outcome {
            result: list(shares, peer_id, req_id),
            activity: None,
            start: None,
        };
    }
    let (req_id, share_id) = req.ids();
    let fail = |code| Outcome {
        result: ShareResult::error(req_id, code),
        activity: None,
        start: None,
    };
    let Some((share, rights)) = shares
        .iter()
        .find(|s| s.id == share_id)
        .and_then(|s| s.rights_of(peer_id).map(|r| (s, r)))
        .filter(|(_, r)| !r.is_empty())
    else {
        return fail(ShareErrorCode::NotFound);
    };
    let Some((op, path, to)) = req.op() else {
        return fail(ShareErrorCode::Invalid);
    };
    let activity = |allowed| Activity {
        op,
        share_id: share.id.clone(),
        share_name: share.name.clone(),
        path: path.to_owned(),
        to: to.map(str::to_owned),
        allowed,
    };
    if !req.needs().into_iter().all(|r| rights.has(r)) {
        return Outcome {
            result: ShareResult::error(req_id, ShareErrorCode::Denied),
            activity: Some(activity(false)),
            start: None,
        };
    }
    let ctx = Ctx {
        share,
        resolver: Resolver::new(share.root(), protected),
        trash,
        overwrite_right: rights.has(Right::Overwrite),
    };
    let (mut result, start) = match ctx.run(&req) {
        Ok(r) => r,
        Err(code) => (ShareResult::error(req_id, code), None),
    };
    result.req_id = req_id.to_owned();
    // Failures other than a denial change nothing worth logging; browsing
    // is logged once per folder opened (not per page or `stat`).
    let logged = (result.ok && !req.quiet()) || result.error == Some(ShareErrorCode::Denied);
    // An upload is logged under the path it gets.
    let mut activity = logged.then(|| activity(result.ok));
    if let (Some(a), Some(p)) = (activity.as_mut(), result.path.as_ref()) {
        a.path.clone_from(p);
    }
    Outcome {
        activity,
        result,
        start,
    }
}

fn list(shares: &[Share], peer_id: &str, req_id: &str) -> ShareResult {
    ShareResult {
        shares: Some(
            shares
                .iter()
                .filter_map(|s| {
                    let rights = s.rights_of(peer_id).filter(|r| !r.is_empty())?;
                    Some(ShareInfo {
                        id: s.id.clone(),
                        name: s.name.clone(),
                        rights,
                    })
                })
                .collect(),
        ),
        ..ShareResult::ok(req_id)
    }
}

/// The answer to a `share_*` request from a peer we do not trust (yet):
/// no shares, and `not_found` for everything else, so the asker stops
/// waiting without learning anything (T-1511, FR-SH3). `None` for other
/// messages.
pub fn stranger(msg: &Message) -> Option<ShareResult> {
    let req = Request::of(msg)?;
    Some(match req {
        Request::List { req_id } => list(&[], "", req_id),
        _ => ShareResult::error(req.ids().0, ShareErrorCode::NotFound),
    })
}

/// A `share_*` request, borrowed from the message.
enum Request<'a> {
    List {
        req_id: &'a str,
    },
    Ls {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
        offset: u64,
        limit: u32,
    },
    Stat {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
    },
    Mkdir {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
    },
    Rename {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
        to: &'a str,
        overwrite: bool,
    },
    Delete {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
    },
    Get {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
        xfer_id: &'a str,
    },
    Put {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
        xfer_id: &'a str,
        size: u64,
        conflict: Conflict,
    },
    Thumb {
        req_id: &'a str,
        share: &'a str,
        path: &'a str,
    },
}

impl<'a> Request<'a> {
    fn of(msg: &'a Message) -> Option<Self> {
        Some(match msg {
            Message::ShareList { req_id } => Request::List { req_id },
            Message::ShareLs {
                req_id,
                share,
                path,
                offset,
                limit,
            } => Request::Ls {
                req_id,
                share,
                path,
                offset: offset.unwrap_or(0),
                limit: limit.unwrap_or(MAX_LS_PAGE).clamp(1, MAX_LS_PAGE),
            },
            Message::ShareStat {
                req_id,
                share,
                path,
            } => Request::Stat {
                req_id,
                share,
                path,
            },
            Message::ShareMkdir {
                req_id,
                share,
                path,
            } => Request::Mkdir {
                req_id,
                share,
                path,
            },
            Message::ShareRename {
                req_id,
                share,
                path,
                to,
                overwrite,
            } => Request::Rename {
                req_id,
                share,
                path,
                to,
                overwrite: overwrite.unwrap_or(false),
            },
            Message::ShareDelete {
                req_id,
                share,
                path,
            } => Request::Delete {
                req_id,
                share,
                path,
            },
            Message::ShareGet {
                req_id,
                share,
                path,
                xfer_id,
            } => Request::Get {
                req_id,
                share,
                path,
                xfer_id,
            },
            Message::SharePut {
                req_id,
                share,
                path,
                xfer_id,
                size,
                conflict,
            } => Request::Put {
                req_id,
                share,
                path,
                xfer_id,
                size: *size,
                conflict: *conflict,
            },
            Message::ShareThumb {
                req_id,
                share,
                path,
            } => Request::Thumb {
                req_id,
                share,
                path,
            },
            _ => return None,
        })
    }

    fn ids(&self) -> (&'a str, &'a str) {
        match *self {
            Request::List { req_id } => (req_id, ""),
            Request::Ls { req_id, share, .. }
            | Request::Stat { req_id, share, .. }
            | Request::Mkdir { req_id, share, .. }
            | Request::Rename { req_id, share, .. }
            | Request::Delete { req_id, share, .. }
            | Request::Get { req_id, share, .. }
            | Request::Put { req_id, share, .. }
            | Request::Thumb { req_id, share, .. } => (req_id, share),
        }
    }

    /// The logged operation, its path and the rename target.
    fn op(&self) -> Option<(ShareOp, &'a str, Option<&'a str>)> {
        Some(match *self {
            Request::Ls { path, .. } | Request::Stat { path, .. } | Request::Thumb { path, .. } => {
                (ShareOp::Browse, path, None)
            }
            Request::Mkdir { path, .. } => (ShareOp::Mkdir, path, None),
            Request::Rename { path, to, .. } => (ShareOp::Rename, path, Some(to)),
            Request::Delete { path, .. } => (ShareOp::Delete, path, None),
            Request::Get { path, .. } => (ShareOp::Download, path, None),
            Request::Put { path, .. } => (ShareOp::Upload, path, None),
            Request::List { .. } => return None,
        })
    }

    /// Successful requests not worth an event log entry.
    fn quiet(&self) -> bool {
        match *self {
            Request::Ls { offset, .. } => offset > 0,
            Request::Stat { .. } | Request::Thumb { .. } => true,
            _ => false,
        }
    }

    /// Rights checked before touching the file system. Replacing on a
    /// rename also needs `overwrite`, but only when the target exists.
    fn needs(&self) -> Vec<Right> {
        match self {
            Request::Ls { .. } | Request::Stat { .. } => vec![Right::List],
            Request::Mkdir { .. } => vec![Right::Upload],
            Request::Rename { .. } => vec![Right::Rename],
            Request::Delete { .. } => vec![Right::Delete],
            // A thumbnail shows the picture (T-1509).
            Request::Get { .. } | Request::Thumb { .. } => vec![Right::Download],
            Request::Put { .. } => vec![Right::Upload],
            Request::List { .. } => Vec::new(),
        }
    }
}

struct Ctx<'a> {
    share: &'a Share,
    resolver: Resolver,
    trash: Trash<'a>,
    overwrite_right: bool,
}

type Answer = Result<ShareResult, ShareErrorCode>;
type Started = Result<(ShareResult, Option<Start>), ShareErrorCode>;

impl From<PathError> for ShareErrorCode {
    fn from(e: PathError) -> Self {
        match e {
            PathError::Invalid => ShareErrorCode::Invalid,
            PathError::NotFound => ShareErrorCode::NotFound,
        }
    }
}

fn io_code(e: &io::Error) -> ShareErrorCode {
    match e.kind() {
        io::ErrorKind::NotFound => ShareErrorCode::NotFound,
        io::ErrorKind::AlreadyExists => ShareErrorCode::Exists,
        io::ErrorKind::PermissionDenied => ShareErrorCode::Denied,
        _ => ShareErrorCode::Io,
    }
}

/// Creates `<file>.part` if nobody has: `false` when it exists.
fn reserve(file: &Path) -> Result<bool, ShareErrorCode> {
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(crate::transfers::part_path(file))
    {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(io_code(&e)),
    }
}

impl Ctx<'_> {
    fn run(&self, req: &Request<'_>) -> Started {
        match *req {
            Request::Get { path, xfer_id, .. } => {
                let Located::Path(file) = self.resolver.existing(path)? else {
                    return Err(ShareErrorCode::Invalid);
                };
                if !file.is_file() {
                    return Err(ShareErrorCode::Invalid);
                }
                let start = Start::Send {
                    share_id: self.share.id.clone(),
                    xfer_id: xfer_id.to_owned(),
                    path: file,
                    share_path: path.trim_matches('/').to_owned(),
                };
                Ok((ShareResult::ok(""), Some(start)))
            }
            Request::Put {
                path,
                xfer_id,
                size,
                conflict,
                ..
            } => {
                let (dest, share_path, replace) = self.upload_target(path, conflict)?;
                let start = Start::Receive {
                    share_id: self.share.id.clone(),
                    xfer_id: xfer_id.to_owned(),
                    dest,
                    size,
                    share_path: share_path.clone(),
                    replace,
                };
                let result = ShareResult {
                    path: Some(share_path),
                    ..ShareResult::ok("")
                };
                Ok((result, Some(start)))
            }
            Request::Thumb { path, .. } => {
                let Located::Path(file) = self.resolver.existing(path)? else {
                    return Err(ShareErrorCode::Invalid);
                };
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
                if !file.is_file() || !name.is_some_and(|n| crate::thumbs::is_image_name(&n)) {
                    return Err(ShareErrorCode::Invalid);
                }
                Ok((ShareResult::ok(""), Some(Start::Thumb { path: file })))
            }
            _ => self.simple(req).map(|r| (r, None)),
        }
    }

    /// Where an upload goes: (file, its path in the share, replace?). The
    /// name is reserved with an empty `<file>.part` (which the transfer
    /// then fills), so the next upload cannot get it too (T-1603).
    fn upload_target(
        &self,
        path: &str,
        conflict: Conflict,
    ) -> Result<(PathBuf, String, bool), ShareErrorCode> {
        let parts = self.resolver.parts(path)?;
        let target = self.resolver.target(path)?;
        let taken = target.symlink_metadata().ok();
        if taken.is_none() && reserve(&target)? {
            return Ok((target, parts.join("/"), false));
        }
        match conflict {
            Conflict::Fail => Err(ShareErrorCode::Exists),
            Conflict::Replace => {
                if !self.overwrite_right || self.guarded(&target) {
                    Err(ShareErrorCode::Denied)
                } else if taken.is_none_or(|m| m.is_dir()) {
                    // A folder, or a name another upload is receiving.
                    Err(ShareErrorCode::Exists)
                } else if reserve(&target)? {
                    Ok((target, parts.join("/"), true))
                } else {
                    Err(ShareErrorCode::Exists)
                }
            }
            Conflict::KeepBoth => {
                let (name, parent) = parts.split_last().ok_or(ShareErrorCode::Invalid)?;
                let dir = target.parent().ok_or(ShareErrorCode::Invalid)?;
                // `unique_save_path` skips names with a `.part`; retry if
                // another upload reserved this one meanwhile.
                loop {
                    let free = crate::transfers::unique_save_path(dir, name);
                    if !reserve(&free)? {
                        continue;
                    }
                    let new_name = free
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or(ShareErrorCode::Io)?
                        .to_owned();
                    let mut rel: Vec<&str> = parent.to_vec();
                    rel.push(&new_name);
                    return Ok((free.clone(), rel.join("/"), false));
                }
            }
        }
    }

    fn simple(&self, req: &Request<'_>) -> Answer {
        let ok = ShareResult::ok("");
        match *req {
            Request::Ls {
                path,
                offset,
                limit,
                ..
            } => self.ls(path, offset, limit),
            Request::Stat { path, .. } => Ok(ShareResult {
                entry: Some(self.stat(path)?),
                ..ok
            }),
            Request::Mkdir { path, .. } => {
                let target = self.resolver.target(path)?;
                if target.symlink_metadata().is_ok() {
                    return Err(ShareErrorCode::Exists);
                }
                std::fs::create_dir(&target).map_err(|e| io_code(&e))?;
                Ok(ok)
            }
            Request::Rename {
                path,
                to,
                overwrite,
                ..
            } => {
                self.rename(path, to, overwrite)?;
                Ok(ok)
            }
            Request::Delete { path, .. } => {
                self.delete(path)?;
                Ok(ok)
            }
            Request::List { .. }
            | Request::Get { .. }
            | Request::Put { .. }
            | Request::Thumb { .. } => Err(ShareErrorCode::Invalid),
        }
    }

    fn ls(&self, path: &str, offset: u64, limit: u32) -> Answer {
        let mut entries = match self.resolver.existing(path)? {
            Located::Drives => drives(),
            Located::Path(dir) => {
                if !dir.is_dir() {
                    return Err(ShareErrorCode::Invalid);
                }
                let read = std::fs::read_dir(&dir).map_err(|e| io_code(&e))?;
                read.filter_map(Result::ok)
                    .filter(|e| self.resolver.visible(&e.path()))
                    .filter_map(|e| {
                        // Names that are not UTF-8 cannot be asked for.
                        let name = e.file_name().into_string().ok()?;
                        Some(describe(name, &e.path()))
                    })
                    .collect::<Vec<_>>()
            }
        };
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(entries.len());
        let end = start.saturating_add(limit as usize).min(entries.len());
        let more = end < entries.len();
        Ok(ShareResult {
            entries: Some(entries.drain(start..end).collect()),
            more: Some(more),
            ..ShareResult::ok("")
        })
    }

    fn stat(&self, path: &str) -> Result<ShareEntry, ShareErrorCode> {
        match self.resolver.existing(path)? {
            Located::Drives => Ok(ShareEntry {
                name: self.share.name.clone(),
                kind: EntryKind::Dir,
                ..ShareEntry::default()
            }),
            Located::Path(p) => {
                let parts = self.resolver.parts(path)?;
                let name = parts
                    .last()
                    .map_or_else(|| self.share.name.clone(), |n| (*n).to_owned());
                Ok(describe(name, &p))
            }
        }
    }

    fn rename(&self, path: &str, to: &str, overwrite: bool) -> Result<(), ShareErrorCode> {
        let from = self.resolver.entry(path)?;
        if self.guarded(&from) {
            return Err(ShareErrorCode::Denied);
        }
        let target = self.resolver.target(to)?;
        if target.symlink_metadata().is_ok() {
            if !overwrite {
                return Err(ShareErrorCode::Exists);
            }
            if !self.overwrite_right || self.guarded(&target) {
                return Err(ShareErrorCode::Denied);
            }
        }
        std::fs::rename(&from, &target).map_err(|e| io_code(&e))
    }

    fn delete(&self, path: &str) -> Result<(), ShareErrorCode> {
        let entry = self.resolver.entry(path)?;
        if self.guarded(&entry) {
            return Err(ShareErrorCode::Denied);
        }
        let meta = entry.symlink_metadata().map_err(|e| io_code(&e))?;
        let done = if self.share.trash {
            (self.trash)(&entry)
        } else if meta.is_dir() {
            std::fs::remove_dir_all(&entry)
        } else {
            std::fs::remove_file(&entry)
        };
        done.map_err(|e| io_code(&e))
    }

    /// An entry whose removal would take NodeTalk's data with it. A
    /// symlink is only the link.
    fn guarded(&self, entry: &Path) -> bool {
        let is_link = entry
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        !is_link && self.resolver.contains_protected(entry)
    }
}

fn describe(name: String, path: &Path) -> ShareEntry {
    // Follows a symlink (only those inside the root are listed).
    let meta = std::fs::metadata(path).ok();
    let kind = match &meta {
        Some(m) if m.is_dir() => EntryKind::Dir,
        Some(m) if m.is_file() => EntryKind::File,
        _ => EntryKind::Other,
    };
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    ShareEntry {
        name,
        kind,
        size: meta.filter(|m| m.is_file()).map_or(0, |m| m.len()),
        mtime,
    }
}

/// The drives of a Windows "whole computer" share.
fn drives() -> Vec<ShareEntry> {
    if !cfg!(windows) {
        return Vec::new();
    }
    (b'A'..=b'Z')
        .map(|l| format!("{}:", char::from(l)))
        .filter(|d| Path::new(&format!("{d}\\")).exists())
        .map(|name| ShareEntry {
            name,
            kind: EntryKind::Dir,
            ..ShareEntry::default()
        })
        .collect()
}
