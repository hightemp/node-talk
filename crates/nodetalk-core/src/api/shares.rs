//! Facade for shared folders (M15, PRD §5.4.1): this device's shares and
//! requests to a peer's shares. UI types use plain strings for rights and
//! kinds so the bindings stay simple.

use super::{ApiError, ApiErrorKind, NodeTalk};
use crate::model::{Transfer, Trust};
use crate::proto::v2::share::{
    Conflict, EntryKind, Right, Rights, ShareEntry, ShareErrorCode, ShareInfo,
};
use crate::shares::service::ShareError;
use crate::shares::{Share, ShareKind, SharePeer};
use crate::store::repo;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Longest share name, in characters.
const MAX_NAME_CHARS: usize = 100;

/// One of this device's shares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShareConfig {
    /// Empty when creating one.
    pub id: String,
    pub name: String,
    /// `/`, or every drive on Windows; `root` is then ignored.
    pub whole_computer: bool,
    pub root: String,
    /// Deletes go to the system trash.
    pub trash: bool,
    /// Set by the core.
    pub created_at: i64,
    pub peers: Vec<SharePeerConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SharePeerConfig {
    pub peer_id: String,
    /// `list`, `download`, `upload`, `overwrite`, `rename`, `delete`.
    pub rights: Vec<String>,
}

/// A share a peer lets us open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RemoteShare {
    pub id: String,
    pub name: String,
    pub rights: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RemoteEntry {
    pub name: String,
    /// `file`, `dir` or `other`.
    pub kind: String,
    pub size: u64,
    /// Unix seconds.
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RemoteListing {
    pub entries: Vec<RemoteEntry>,
    /// More entries follow this page.
    pub more: bool,
}

impl From<ShareError> for ApiError {
    fn from(e: ShareError) -> Self {
        let kind = match &e {
            ShareError::Unsupported(_) => ApiErrorKind::InvalidState,
            ShareError::Remote(code) => match code {
                ShareErrorCode::NotFound => ApiErrorKind::NotFound,
                ShareErrorCode::Denied => ApiErrorKind::Denied,
                ShareErrorCode::Exists => ApiErrorKind::Exists,
                ShareErrorCode::Invalid => ApiErrorKind::InvalidInput,
                ShareErrorCode::Io | ShareErrorCode::Other => ApiErrorKind::Io,
            },
            ShareError::Exists(_) => ApiErrorKind::Exists,
            ShareError::Local(_) => ApiErrorKind::Io,
            ShareError::Transfer(_) => ApiErrorKind::InvalidState,
            ShareError::Timeout | ShareError::Disconnected => ApiErrorKind::Network,
            ShareError::Stopped => ApiErrorKind::Stopped,
        };
        Self::new(kind, e)
    }
}

fn invalid(msg: impl ToString) -> ApiError {
    ApiError::new(ApiErrorKind::InvalidInput, msg)
}

fn rights_from_names(names: &[String]) -> Result<Rights, ApiError> {
    names.iter().try_fold(Rights::default(), |acc, n| {
        let r = Right::from_name(n).ok_or_else(|| invalid(format!("unknown right {n}")))?;
        Ok(Rights::from_bits(acc.bits() | Rights::from([r]).bits()))
    })
}

fn names(r: Rights) -> Vec<String> {
    r.names().into_iter().map(str::to_owned).collect()
}

fn to_config(s: Share) -> ShareConfig {
    ShareConfig {
        id: s.id,
        name: s.name,
        whole_computer: s.kind == ShareKind::WholeComputer,
        root: s.root,
        trash: s.trash,
        created_at: s.created_at,
        peers: s
            .peers
            .into_iter()
            .map(|p| SharePeerConfig {
                peer_id: p.peer_id,
                rights: names(p.rights),
            })
            .collect(),
    }
}

fn remote_share(s: ShareInfo) -> RemoteShare {
    RemoteShare {
        id: s.id,
        name: s.name,
        rights: names(s.rights),
    }
}

fn remote_entry(e: ShareEntry) -> RemoteEntry {
    RemoteEntry {
        kind: match e.kind {
            EntryKind::File => "file",
            EntryKind::Dir => "dir",
            EntryKind::Other => "other",
        }
        .to_owned(),
        name: e.name,
        size: e.size,
        mtime: e.mtime,
    }
}

/// `fail`, `replace` or `keep_both` (FR-SH7).
fn conflict(policy: &str) -> Result<Conflict, ApiError> {
    match policy {
        "fail" => Ok(Conflict::Fail),
        "replace" => Ok(Conflict::Replace),
        "keep_both" => Ok(Conflict::KeepBoth),
        other => Err(invalid(format!("unknown conflict policy {other}"))),
    }
}

/// `path` is NodeTalk's data folder or inside it.
fn inside(path: &Path, data: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(path).starts_with(canon(data))
}

impl NodeTalk {
    // ------------------------------------------------------ shared folders

    /// This device's shares, oldest first.
    pub async fn shares(&self) -> Result<Vec<ShareConfig>, ApiError> {
        let shares = self.store.call(|c| repo::shares::list(c)).await?;
        Ok(shares.into_iter().map(to_config).collect())
    }

    /// Creates (empty `id`) or replaces a share. The folder must exist and
    /// not be NodeTalk's data; peers must be trusted; rights known.
    pub async fn save_share(&self, config: ShareConfig) -> Result<ShareConfig, ApiError> {
        let name = config.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(invalid("a share needs a name of 1–100 characters"));
        }
        let kind = if config.whole_computer {
            ShareKind::WholeComputer
        } else {
            let root = PathBuf::from(&config.root);
            if !root.is_absolute() || !root.is_dir() {
                return Err(invalid(format!("{} is not a folder", config.root)));
            }
            if inside(&root, self.core.paths().data_dir()) {
                return Err(invalid("NodeTalk's own data cannot be shared"));
            }
            ShareKind::Folder
        };
        let id = if config.id.is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else {
            config.id
        };
        let lookup = id.clone();
        let existing = self
            .store
            .call(move |c| repo::shares::get(c, &lookup))
            .await?;
        let mut peers = Vec::with_capacity(config.peers.len());
        for p in &config.peers {
            // A peer already on the share may have lost our trust since: it
            // keeps its place (no access until trusted again, T-1605).
            let kept = existing
                .as_ref()
                .is_some_and(|s| s.peers.iter().any(|x| x.peer_id == p.peer_id));
            let trusted = self
                .peers
                .get(&p.peer_id)
                .await?
                .is_some_and(|v| v.peer.trust == Trust::Trusted);
            if !trusted && !kept {
                return Err(invalid(format!("{} is not a trusted peer", p.peer_id)));
            }
            peers.push(SharePeer {
                peer_id: p.peer_id.clone(),
                rights: rights_from_names(&p.rights)?,
            });
        }
        let now = self.clock.now_secs();
        let share = Share {
            id,
            name,
            kind,
            root: if kind == ShareKind::Folder {
                config.root
            } else {
                String::new()
            },
            trash: config.trash,
            created_at: existing.map_or(now, |s| s.created_at),
            peers,
        };
        let row = share.clone();
        self.store
            .call(move |c| repo::shares::save(c, &row))
            .await?;
        self.enforce_share_access().await?;
        Ok(to_config(share))
    }

    /// Stops transfers of our shares that a peer may no longer make:
    /// sharing off, share removed, or the peer taken off its list
    /// (FR-SH9).
    pub(super) async fn enforce_share_access(&self) -> Result<(), ApiError> {
        let keep = self
            .store
            .call(|c| {
                if !crate::store::settings::get(c, &crate::store::settings::SHARING_ENABLED)? {
                    return Ok(Vec::new());
                }
                Ok(repo::shares::list(c)?
                    .into_iter()
                    .flat_map(|s| {
                        s.peers
                            .into_iter()
                            .filter(|p| !p.rights.is_empty())
                            .map(move |p| (s.id.clone(), p.peer_id))
                    })
                    .collect())
            })
            .await?;
        self.transfers.cancel_shares(keep).await?;
        // Open views of our shares on other devices reload (T-1511).
        self.shares.changed().await;
        Ok(())
    }

    pub async fn delete_share(&self, id: &str) -> Result<(), ApiError> {
        let id = id.to_owned();
        let removed = self
            .store
            .call(move |c| repo::shares::delete(c, &id))
            .await?;
        if removed {
            self.enforce_share_access().await
        } else {
            Err(ApiError::new(ApiErrorKind::NotFound, "no such share"))
        }
    }

    /// The shares `peer_id` lets us open.
    pub async fn remote_shares(&self, peer_id: &str) -> Result<Vec<RemoteShare>, ApiError> {
        let list = self.shares.list(peer_id).await?;
        Ok(list.into_iter().map(remote_share).collect())
    }

    /// One page of a folder in a peer's share.
    pub async fn remote_ls(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        offset: u64,
    ) -> Result<RemoteListing, ApiError> {
        let (entries, more) = self.shares.ls(peer_id, share, path, offset).await?;
        Ok(RemoteListing {
            entries: entries.into_iter().map(remote_entry).collect(),
            more,
        })
    }

    /// A thumbnail of a picture in a peer's share (T-1509).
    pub async fn remote_thumb(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<super::Thumbnail, ApiError> {
        self.thumbs_on().await?;
        let t = self.shares.thumb(peer_id, share, path).await?;
        Ok(super::Thumbnail::of_jpeg(&t.jpeg, t.width, t.height))
    }

    pub async fn remote_stat(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<RemoteEntry, ApiError> {
        Ok(remote_entry(self.shares.stat(peer_id, share, path).await?))
    }

    pub async fn remote_mkdir(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<(), ApiError> {
        Ok(self.shares.mkdir(peer_id, share, path).await?)
    }

    pub async fn remote_rename(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        to: &str,
        overwrite: bool,
    ) -> Result<(), ApiError> {
        Ok(self
            .shares
            .rename(peer_id, share, path, to, overwrite)
            .await?)
    }

    pub async fn remote_delete(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
    ) -> Result<(), ApiError> {
        Ok(self.shares.delete(peer_id, share, path).await?)
    }

    /// Downloads a file of a peer's share to `dest` (a file path);
    /// `conflict_policy` says what to do when it exists.
    pub async fn remote_download(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        dest: &Path,
        conflict_policy: &str,
    ) -> Result<Transfer, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self.shares.download(peer_id, share, path, dest, c).await?)
    }

    /// Downloads a folder into `dest_dir/<folder>/…`.
    pub async fn remote_download_dir(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        dest_dir: &Path,
        conflict_policy: &str,
    ) -> Result<Vec<Transfer>, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self
            .shares
            .download_dir(peer_id, share, path, dest_dir, c)
            .await?)
    }

    /// Uploads a local file to `path` in a peer's share.
    pub async fn remote_upload(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        src: &Path,
        conflict_policy: &str,
    ) -> Result<Transfer, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self.shares.upload(peer_id, share, path, src, c).await?)
    }

    /// Uploads a local folder into `path/<folder>/…` of a peer's share.
    pub async fn remote_upload_dir(
        &self,
        peer_id: &str,
        share: &str,
        path: &str,
        src_dir: &Path,
        conflict_policy: &str,
    ) -> Result<Vec<Transfer>, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self
            .shares
            .upload_dir(peer_id, share, path, src_dir, c)
            .await?)
    }

    /// Copies a file from one peer's share to another's through this
    /// device: `from` and `to` are (peer, share, path).
    pub async fn remote_copy(
        &self,
        from: (&str, &str, &str),
        to: (&str, &str, &str),
        conflict_policy: &str,
    ) -> Result<Transfer, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self.shares.copy(from, to, c).await?)
    }

    /// Copies a folder between two peers' shares into `to/<folder>/…`.
    pub async fn remote_copy_dir(
        &self,
        from: (&str, &str, &str),
        to: (&str, &str, &str),
        conflict_policy: &str,
    ) -> Result<Vec<Transfer>, ApiError> {
        let c = conflict(conflict_policy)?;
        Ok(self.shares.copy_dir(from, to, c).await?)
    }
}
