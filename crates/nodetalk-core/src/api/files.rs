//! "This device" in the Files section (T-1506): local folders for the
//! two-pane manager. The UI is the user's own, so any path is allowed;
//! deletes go to the trash like in a file manager.

use super::{ApiError, ApiErrorKind, NodeTalk, RemoteEntry};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A starting point for browsing this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LocalRoot {
    /// `home`, `root` (`/`) or `drive` (Windows).
    pub kind: String,
    /// Shown name: empty for home and root (the UI names them), `C:` for
    /// a drive.
    pub name: String,
    pub path: String,
}

fn io(path: &Path, e: &std::io::Error) -> ApiError {
    let kind = match e.kind() {
        std::io::ErrorKind::NotFound => ApiErrorKind::NotFound,
        std::io::ErrorKind::AlreadyExists => ApiErrorKind::Exists,
        std::io::ErrorKind::PermissionDenied => ApiErrorKind::Denied,
        _ => ApiErrorKind::Io,
    };
    ApiError::new(kind, format!("{}: {e}", path.display()))
}

fn absolute(path: &Path) -> Result<(), ApiError> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(ApiError::new(
            ApiErrorKind::InvalidInput,
            format!("{} is not an absolute path", path.display()),
        ))
    }
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Lists a folder like a share listing (names that are not UTF-8 are
/// skipped; symlinks are followed for kind and size).
fn list(dir: &Path) -> std::io::Result<Vec<RemoteEntry>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)?.filter_map(Result::ok) {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let meta = std::fs::metadata(e.path()).ok();
        let kind = match &meta {
            Some(m) if m.is_dir() => "dir",
            Some(m) if m.is_file() => "file",
            _ => "other",
        };
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(0);
        out.push(RemoteEntry {
            name,
            kind: kind.to_owned(),
            size: meta.filter(|m| m.is_file()).map_or(0, |m| m.len()),
            mtime,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

impl NodeTalk {
    /// Home, then the file system root or the drives.
    pub fn local_roots(&self) -> Vec<LocalRoot> {
        let mut roots = Vec::new();
        if let Some(home) = std::env::home_dir() {
            roots.push(LocalRoot {
                kind: "home".into(),
                name: String::new(),
                path: home.to_string_lossy().into_owned(),
            });
        }
        if cfg!(windows) {
            roots.extend(
                (b'A'..=b'Z')
                    .map(|l| format!("{}:", char::from(l)))
                    .filter(|d| Path::new(&format!("{d}\\")).exists())
                    .map(|name| LocalRoot {
                        kind: "drive".into(),
                        path: format!("{name}\\"),
                        name,
                    }),
            );
        } else {
            roots.push(LocalRoot {
                kind: "root".into(),
                name: String::new(),
                path: "/".into(),
            });
        }
        roots
    }

    pub async fn local_ls(&self, dir: &Path) -> Result<Vec<RemoteEntry>, ApiError> {
        absolute(dir)?;
        let d = dir.to_path_buf();
        tokio::task::spawn_blocking(move || list(&d).map_err(|e| io(&d, &e)))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
    }

    pub async fn local_mkdir(&self, path: &Path) -> Result<(), ApiError> {
        absolute(path)?;
        if exists(path) {
            return Err(io(path, &std::io::ErrorKind::AlreadyExists.into()));
        }
        std::fs::create_dir(path).map_err(|e| io(path, &e))
    }

    /// Renames or moves; never over an existing name.
    pub async fn local_rename(&self, from: &Path, to: &Path) -> Result<(), ApiError> {
        absolute(from)?;
        absolute(to)?;
        if exists(to) {
            return Err(io(to, &std::io::ErrorKind::AlreadyExists.into()));
        }
        let (f, t) = (from.to_path_buf(), to.to_path_buf());
        tokio::task::spawn_blocking(move || std::fs::rename(&f, &t).map_err(|e| io(&f, &e)))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
    }

    /// Moves a file or folder to the trash.
    pub async fn local_delete(&self, path: &Path) -> Result<(), ApiError> {
        absolute(path)?;
        if !exists(path) {
            return Err(io(path, &std::io::ErrorKind::NotFound.into()));
        }
        let (p, trash): (PathBuf, _) = (path.to_path_buf(), self.trash.clone());
        tokio::task::spawn_blocking(move || trash(&p).map_err(|e| io(&p, &e)))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
    }
}
