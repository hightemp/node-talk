//! Maps a path from a `share_*` request onto the file system (PRD
//! FR-SH3). A request names a share and a `/`-separated path relative to
//! its root. The result always lies under the root (after following
//! symlinks) and never in NodeTalk's own data; anything else is reported
//! as missing, so a peer learns nothing about what lies outside.

use crate::proto::v2::share::MAX_PATH_BYTES;
use std::path::{Component, Path, PathBuf};

/// Longest name of one file or folder, in bytes.
const MAX_NAME_BYTES: usize = 255;

/// What a share exposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareRoot {
    /// A folder (on Linux and macOS, "whole computer" is `/`).
    Dir(PathBuf),
    /// Windows "whole computer": a virtual root whose entries are the
    /// drives (`C:`, `D:` …).
    Drives,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// Malformed: `..`, `.`, empty segments, backslashes, too long.
    #[error("invalid path")]
    Invalid,
    /// Missing, outside the root, or NodeTalk's own data.
    #[error("not found")]
    NotFound,
}

/// A resolved existing location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    Path(PathBuf),
    /// The virtual root of a [`ShareRoot::Drives`] share.
    Drives,
}

/// Splits a request path into names. Leading and trailing `/` are
/// ignored; `""` and `"/"` are the root.
pub fn split(rel: &str) -> Result<Vec<&str>, PathError> {
    if rel.len() > MAX_PATH_BYTES {
        return Err(PathError::Invalid);
    }
    let trimmed = rel.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.iter().all(|p| valid_name(p)) {
        Ok(parts)
    } else {
        Err(PathError::Invalid)
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= MAX_NAME_BYTES
        && !name.contains(['\\', '\0'])
        && (!cfg!(windows) || windows_name(name))
}

/// Names Windows can store: no reserved characters, no trailing dot or
/// space.
fn windows_name(name: &str) -> bool {
    !name.contains(['<', '>', ':', '"', '|', '?', '*'])
        && !name.chars().any(char::is_control)
        && !name.ends_with(['.', ' '])
}

/// `C:` → `C:\`; `None` for anything else.
pub fn drive_root(name: &str) -> Option<PathBuf> {
    let b = name.as_bytes();
    (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        .then(|| PathBuf::from(format!("{}:\\", char::from(b[0].to_ascii_uppercase()))))
}

/// Resolves request paths of one share.
#[derive(Debug, Clone)]
pub struct Resolver {
    root: ShareRoot,
    /// Canonical paths that are never served (NodeTalk's data).
    protected: Vec<PathBuf>,
}

impl Resolver {
    /// `protected` paths that do not exist yet cannot be reached either,
    /// and are kept as given.
    pub fn new(root: ShareRoot, protected: &[PathBuf]) -> Self {
        let protected = protected
            .iter()
            .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
            .collect();
        Self { root, protected }
    }

    /// The names of a request path. Under [`ShareRoot::Drives`] the first
    /// one may be a drive (`C:`), which is no valid file name on Windows.
    pub fn parts<'a>(&self, rel: &'a str) -> Result<Vec<&'a str>, PathError> {
        if !matches!(self.root, ShareRoot::Drives) {
            return split(rel);
        }
        let trimmed = rel.trim_start_matches('/');
        let (first, rest) = trimmed.split_once('/').unwrap_or((trimmed, ""));
        if drive_root(first).is_none() {
            return split(rel);
        }
        if rel.len() > MAX_PATH_BYTES {
            return Err(PathError::Invalid);
        }
        let mut parts = vec![first];
        parts.extend(split(rest)?);
        Ok(parts)
    }

    /// An existing file or folder.
    pub fn existing(&self, rel: &str) -> Result<Located, PathError> {
        let parts = self.parts(rel)?;
        let (root, rest) = match &self.root {
            ShareRoot::Dir(dir) => (dir.clone(), &parts[..]),
            ShareRoot::Drives => match parts.split_first() {
                None => return Ok(Located::Drives),
                Some((drive, rest)) => (drive_root(drive).ok_or(PathError::NotFound)?, rest),
            },
        };
        let root = std::fs::canonicalize(&root).map_err(|_| PathError::NotFound)?;
        let joined = rest.iter().fold(root.clone(), |p, n| p.join(n));
        let real = std::fs::canonicalize(&joined).map_err(|_| PathError::NotFound)?;
        if !within(&real, &root) || self.is_protected(&real) {
            return Err(PathError::NotFound);
        }
        Ok(Located::Path(real))
    }

    /// Where a new file or folder goes: an existing target resolves like
    /// [`Self::existing`]; otherwise its parent must be an existing
    /// folder. The root itself (and a drive) is no target.
    pub fn target(&self, rel: &str) -> Result<PathBuf, PathError> {
        let parts = self.parts(rel)?;
        let min = match self.root {
            ShareRoot::Dir(_) => 1,
            ShareRoot::Drives => 2,
        };
        if parts.len() < min {
            return Err(PathError::Invalid);
        }
        if let Ok(Located::Path(p)) = self.existing(rel) {
            return Ok(p);
        }
        let (name, parent) = parts.split_last().ok_or(PathError::Invalid)?;
        let parent = match self.existing(&parent.join("/"))? {
            Located::Path(p) if p.is_dir() => p,
            _ => return Err(PathError::NotFound),
        };
        let path = parent.join(name);
        // A dangling symlink or other odd entry by that name.
        if path.symlink_metadata().is_ok() || self.is_protected(&path) {
            return Err(PathError::NotFound);
        }
        Ok(path)
    }

    /// An existing item itself, for deleting or moving it: the parent
    /// folder is resolved, the last name is not followed, so a symlink is
    /// the link and never what it points to. The root is no entry.
    pub fn entry(&self, rel: &str) -> Result<PathBuf, PathError> {
        let parts = self.parts(rel)?;
        let min = match self.root {
            ShareRoot::Dir(_) => 1,
            ShareRoot::Drives => 2,
        };
        if parts.len() < min {
            return Err(PathError::Invalid);
        }
        let (name, parent) = parts.split_last().ok_or(PathError::Invalid)?;
        let Located::Path(parent) = self.existing(&parent.join("/"))? else {
            return Err(PathError::Invalid);
        };
        let path = parent.join(name);
        if self.visible(&path) {
            Ok(path)
        } else {
            Err(PathError::NotFound)
        }
    }

    /// Whether a listed entry (a canonical folder joined with a name) may
    /// be shown: symlinks only when they lead inside the root, never
    /// NodeTalk's data.
    pub fn visible(&self, entry: &Path) -> bool {
        let Ok(meta) = entry.symlink_metadata() else {
            return false;
        };
        let real = if meta.file_type().is_symlink() {
            match std::fs::canonicalize(entry) {
                Ok(real) => real,
                Err(_) => return false,
            }
        } else {
            entry.to_path_buf()
        };
        let inside = match &self.root {
            ShareRoot::Dir(dir) => {
                std::fs::canonicalize(dir).is_ok_and(|root| within(&real, &root))
            }
            ShareRoot::Drives => drive_of(&real).is_some_and(|root| within(&real, &root)),
        };
        inside && !self.is_protected(&real) && !self.is_protected(entry)
    }

    /// Whether deleting, moving or replacing this (canonical) path would
    /// take NodeTalk's data with it.
    pub fn contains_protected(&self, path: &Path) -> bool {
        self.protected.iter().any(|p| within(p, path))
    }

    fn is_protected(&self, path: &Path) -> bool {
        self.protected.iter().any(|p| within(path, p))
    }
}

/// The drive root of a Windows path (`C:\…` or `\\?\C:\…`).
fn drive_of(path: &Path) -> Option<PathBuf> {
    match path.components().next()? {
        Component::Prefix(p) => {
            let s = p.as_os_str().to_string_lossy();
            drive_root(s.trim_start_matches(r"\\?\")).and_then(|d| std::fs::canonicalize(d).ok())
        }
        _ => None,
    }
}

/// `path` is `base` or lies under it. Case-insensitive where the usual
/// file systems are (Windows, macOS), so a differently cased request
/// cannot slip past the protected check.
fn within(path: &Path, base: &Path) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(path).starts_with(lower(base))
    } else {
        path.starts_with(base)
    }
}
