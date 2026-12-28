//! Shared folders (`share` cap, docs/PROTOCOL.md §14.8, PRD §5.4.1).
//! Requests carry a `req_id` and are answered by one `share_result`.
//! Downloads and uploads use the file chunk loop: the `xfer_id` named in
//! `share_get` / `share_put` is the `file_offer` that follows.

use crate::proto::v1::lenient;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Largest page of a `share_ls` answer.
pub const MAX_LS_PAGE: u32 = 500;
/// Longest relative path in a request, in bytes.
pub const MAX_PATH_BYTES: usize = 4096;

/// What a peer may do in a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Right {
    List,
    Download,
    Upload,
    Overwrite,
    Rename,
    Delete,
}

impl Right {
    pub const ALL: [Right; 6] = [
        Right::List,
        Right::Download,
        Right::Upload,
        Right::Overwrite,
        Right::Rename,
        Right::Delete,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Right::List => "list",
            Right::Download => "download",
            Right::Upload => "upload",
            Right::Overwrite => "overwrite",
            Right::Rename => "rename",
            Right::Delete => "delete",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }

    fn bit(self) -> u32 {
        1 << (self as u32)
    }
}

/// A set of [`Right`]s: names on the wire, bits in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rights(u32);

impl Rights {
    pub fn all() -> Self {
        Self::from(Right::ALL)
    }

    pub fn has(self, r: Right) -> bool {
        self.0 & r.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn bits(self) -> u32 {
        self.0
    }

    /// Unknown bits (from a newer build) are dropped.
    pub fn from_bits(bits: u32) -> Self {
        Self(bits & Self::all().0)
    }

    pub fn names(self) -> Vec<&'static str> {
        Right::ALL
            .into_iter()
            .filter(|r| self.has(*r))
            .map(Right::name)
            .collect()
    }
}

impl<const N: usize> From<[Right; N]> for Rights {
    fn from(rights: [Right; N]) -> Self {
        Self(rights.iter().fold(0, |acc, r| acc | r.bit()))
    }
}

impl Serialize for Rights {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.names().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Rights {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let names = Vec::<String>::deserialize(d)?;
        Ok(Self(
            names
                .iter()
                .filter_map(|n| Right::from_name(n))
                .fold(0, |acc, r| acc | r.bit()),
        ))
    }
}

/// What `share_put` does when the target name exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    Replace,
    /// Store as `name (1).ext`; `share_result.path` says where.
    KeepBoth,
    /// Answer `exists`; also any policy this build does not know.
    #[default]
    #[serde(other)]
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    #[default]
    File,
    Dir,
    #[serde(other)]
    Other,
}

/// One item of a folder listing, or a `share_stat` answer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShareEntry {
    pub name: String,
    pub kind: EntryKind,
    /// Bytes for files, 0 for folders.
    #[serde(default, deserialize_with = "lenient::u64")]
    pub size: u64,
    /// Modification time, Unix seconds.
    #[serde(default, deserialize_with = "lenient::i64")]
    pub mtime: i64,
}

/// A share the asking peer may open, with its rights there.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShareInfo {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rights: Rights,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareErrorCode {
    /// No such share for this peer (also when it is not on the list),
    /// or no such path.
    NotFound,
    /// The share is visible but lacks the right.
    Denied,
    /// The target exists (`share_put` with `fail`, `share_mkdir`,
    /// `share_rename` without `overwrite`).
    Exists,
    /// A malformed path or request.
    Invalid,
    /// The file system refused.
    Io,
    /// Anything newer.
    #[serde(other)]
    Other,
}

/// The one answer to every `share_*` request.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShareResult {
    pub req_id: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub error: Option<ShareErrorCode>,
    /// `share_list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shares: Option<Vec<ShareInfo>>,
    /// `share_ls`, sorted by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<ShareEntry>>,
    /// `share_ls`: there are entries after this page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<bool>,
    /// `share_stat`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<ShareEntry>,
    /// `share_put`: the path the file is stored at (after `keep_both`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `share_thumb`: a JPEG (≤ 320 px, ≤ 32 KiB), base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    /// `share_thumb`: the size of the original picture.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    pub width: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    pub height: Option<u32>,
}

impl ShareResult {
    pub fn ok(req_id: impl Into<String>) -> Self {
        Self {
            req_id: req_id.into(),
            ok: true,
            ..Self::default()
        }
    }

    pub fn error(req_id: impl Into<String>, code: ShareErrorCode) -> Self {
        Self {
            req_id: req_id.into(),
            ok: false,
            error: Some(code),
            ..Self::default()
        }
    }
}
