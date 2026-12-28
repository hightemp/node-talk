//! "This device" in the Files section (T-1506): local folders for the
//! two-pane manager. The UI is the user's own, so any path is allowed;
//! deletes go to the trash like in a file manager.

use super::{ApiError, ApiErrorKind, NodeTalk, RemoteEntry};
use crate::localcopy::LocalJob;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A thumbnail for the Files grid (T-1509), ready for an `<img src>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Thumbnail {
    /// `data:image/jpeg;base64,…`
    pub data_url: String,
    /// Size of the original picture.
    pub width: u32,
    pub height: u32,
}

impl Thumbnail {
    pub(crate) fn of_jpeg(jpeg: &[u8], width: u32, height: u32) -> Self {
        use base64::Engine;
        Self {
            data_url: format!(
                "data:image/jpeg;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(jpeg)
            ),
            width,
            height,
        }
    }
}

/// A starting point for browsing this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LocalRoot {
    /// `home`, `root` (`/`), `drive` (Windows), or on Android `storage`
    /// (internal shared storage) and `card` (an SD card or USB drive).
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

/// Android's shared storage (T-1507): `primary` (internal), then every
/// volume under `storage` (cards; `emulated` and `self` are aliases).
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn storage_roots(storage: &Path, primary: &Path) -> Vec<LocalRoot> {
    let mut roots = vec![LocalRoot {
        kind: "storage".into(),
        name: String::new(),
        path: primary.to_string_lossy().into_owned(),
    }];
    let mut cards: Vec<_> = std::fs::read_dir(storage)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != "emulated" && n != "self")
        .collect();
    cards.sort();
    roots.extend(cards.into_iter().map(|name| LocalRoot {
        kind: "card".into(),
        path: storage.join(&name).to_string_lossy().into_owned(),
        name,
    }));
    roots
}

impl NodeTalk {
    /// Home, then the file system root or the drives; Android's shared
    /// storage and cards.
    pub fn local_roots(&self) -> Vec<LocalRoot> {
        if cfg!(target_os = "android") {
            return storage_roots(Path::new("/storage"), Path::new("/storage/emulated/0"));
        }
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

    /// Copies or moves (`remove_source`) a file or folder into `to_dir`
    /// in the background (T-1510); `conflict_policy` is `fail`,
    /// `replace` (the old one goes to the trash) or `keep_both`.
    pub async fn local_copy(
        &self,
        from: &Path,
        to_dir: &Path,
        conflict_policy: &str,
        remove_source: bool,
    ) -> Result<LocalJob, ApiError> {
        use crate::localcopy::{Clash, CopyError};
        let clash = match conflict_policy {
            "fail" => Clash::Fail,
            "replace" => Clash::Replace,
            "keep_both" => Clash::KeepBoth,
            other => {
                return Err(ApiError::new(
                    ApiErrorKind::InvalidInput,
                    format!("unknown conflict policy {other:?}"),
                ));
            }
        };
        let now = self.clock.now_secs();
        self.local_jobs
            .start(from, to_dir, clash, remove_source, now)
            .map_err(|e| {
                let kind = match &e {
                    CopyError::Invalid(_) => ApiErrorKind::InvalidInput,
                    CopyError::NotFound(_) | CopyError::UnknownJob(_) => ApiErrorKind::NotFound,
                    CopyError::Exists(_) => ApiErrorKind::Exists,
                    CopyError::Io(_) => ApiErrorKind::Io,
                };
                ApiError::new(kind, e.to_string())
            })
    }

    /// Copy and move jobs of this session, newest first.
    pub fn local_jobs(&self) -> Vec<LocalJob> {
        self.local_jobs.list()
    }

    /// Stops a running job; what it copied so far is removed.
    pub fn cancel_local_job(&self, id: &str) -> Result<(), ApiError> {
        self.local_jobs
            .cancel(id)
            .map_err(|e| ApiError::new(ApiErrorKind::NotFound, e.to_string()))
    }

    /// Fails while thumbnails are turned off (`files.thumbs`).
    pub(crate) async fn thumbs_on(&self) -> Result<(), ApiError> {
        use crate::store::settings;
        let on = self
            .store
            .call(|c| settings::get(c, &settings::FILES_THUMBS))
            .await?;
        if on {
            Ok(())
        } else {
            Err(ApiError::new(
                ApiErrorKind::InvalidState,
                "thumbnails are turned off",
            ))
        }
    }

    /// A thumbnail of a picture on this device (T-1509).
    pub async fn local_thumb(&self, path: &Path) -> Result<Thumbnail, ApiError> {
        absolute(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        if !name.is_some_and(|n| crate::thumbs::is_image_name(&n)) {
            return Err(ApiError::new(
                ApiErrorKind::InvalidInput,
                format!("{} is not a picture", path.display()),
            ));
        }
        self.thumbs_on().await?;
        let p = path.to_path_buf();
        let t = tokio::task::spawn_blocking(move || crate::thumbs::make(&p))
            .await
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
            .ok_or_else(|| {
                ApiError::new(
                    ApiErrorKind::InvalidInput,
                    format!("{}: no thumbnail", path.display()),
                )
            })?;
        Ok(Thumbnail::of_jpeg(&t.jpeg, t.width, t.height))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_lists_internal_storage_then_cards() {
        let dir = std::env::temp_dir().join(format!("nt-storage-{}", std::process::id()));
        for d in ["emulated/0", "self/primary", "1A2B-3C4D", "0000-1111"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("stray"), b"").unwrap();
        let roots = storage_roots(&dir, &dir.join("emulated/0"));
        let got: Vec<_> = roots
            .iter()
            .map(|r| (r.kind.as_str(), r.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("storage", ""),
                ("card", "0000-1111"),
                ("card", "1A2B-3C4D")
            ]
        );
        assert_eq!(roots[2].path, dir.join("1A2B-3C4D").to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
