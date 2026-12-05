//! Filesystem locations used by the core. The shell decides the roots
//! (Tauri `app_data_dir()`, OS downloads folder); everything else is
//! derived here so tests can point the core at a temp directory.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorePaths {
    data_dir: PathBuf,
    downloads_dir: PathBuf,
}

impl CorePaths {
    pub fn new(data_dir: impl Into<PathBuf>, downloads_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            downloads_dir: downloads_dir.into(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn downloads_dir(&self) -> &Path {
        &self.downloads_dir
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn db_file(&self) -> PathBuf {
        self.data_dir.join("nodetalk.sqlite")
    }

    /// Files pasted from the clipboard and camera photos are kept here (the
    /// sender opens them later). Android shares it via FileProvider.
    pub fn outbox_dir(&self) -> PathBuf {
        self.data_dir.join("outbox")
    }

    pub fn identity_key_file(&self) -> PathBuf {
        self.data_dir.join("identity.key")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Open" on Android hands files to other apps through the plugin's
    /// FileProvider, which serves only the folders in its paths file. On
    /// Android the data dir is the parent of `filesDir`.
    #[test]
    fn android_can_hand_out_files_from_the_outbox() {
        const PROVIDER: &str = include_str!(
            "../../tauri-plugin-nodetalk-android/android/src/main/res/xml/nodetalk_file_paths.xml"
        );
        let p = CorePaths::new("/data/data/org.nodetalk.app", "/sdcard/Download");
        let outbox = p.outbox_dir();
        assert_eq!(outbox.parent(), Some(p.data_dir()));
        let name = outbox.file_name().unwrap().to_str().unwrap();
        let root = format!(r#"<files-path name="outbox" path="../{name}/" />"#);
        assert!(
            PROVIDER.contains(&root),
            "missing FileProvider root: {root}"
        );
    }

    #[test]
    fn derived_paths_live_in_the_data_dir() {
        let p = CorePaths::new("/d", "/dl");
        assert_eq!(p.logs_dir(), Path::new("/d/logs"));
        assert_eq!(p.db_file(), Path::new("/d/nodetalk.sqlite"));
        assert_eq!(p.identity_key_file(), Path::new("/d/identity.key"));
        assert_eq!(p.downloads_dir(), Path::new("/dl"));
    }
}
