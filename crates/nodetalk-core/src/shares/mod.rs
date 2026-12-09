//! Shared folders (PRD §5.4.1, M15): this device's shares, who may open
//! them, and how a requested path maps onto the file system.

pub mod ops;
pub mod path;
pub mod service;

use crate::proto::v2::share::Rights;
use path::ShareRoot;
use std::path::PathBuf;

/// What a share exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShareKind {
    /// A chosen folder (on Android, a SAF tree URI).
    #[default]
    Folder,
    /// `/`, or every drive on Windows (FR-SH1).
    WholeComputer,
}

impl ShareKind {
    pub fn code(self) -> i64 {
        match self {
            ShareKind::Folder => 0,
            ShareKind::WholeComputer => 1,
        }
    }

    /// Unknown codes (a newer build's kinds) read as `None`.
    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(ShareKind::Folder),
            1 => Some(ShareKind::WholeComputer),
            _ => None,
        }
    }
}

/// A peer allowed to open a share, with what it may do there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharePeer {
    pub peer_id: String,
    pub rights: Rights,
}

/// One shared folder of this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub id: String,
    pub name: String,
    pub kind: ShareKind,
    /// The folder; unused for [`ShareKind::WholeComputer`].
    pub root: String,
    /// Deletes go to the system trash (FR-SH2).
    pub trash: bool,
    pub created_at: i64,
    pub peers: Vec<SharePeer>,
}

impl Share {
    /// The peer's rights here; `None` when it is not on the list (the
    /// share does not exist for it, FR-SH3).
    pub fn rights_of(&self, peer_id: &str) -> Option<Rights> {
        self.peers
            .iter()
            .find(|p| p.peer_id == peer_id)
            .map(|p| p.rights)
    }

    /// What the share's paths resolve against.
    pub fn root(&self) -> ShareRoot {
        match self.kind {
            ShareKind::Folder => ShareRoot::Dir(PathBuf::from(&self.root)),
            ShareKind::WholeComputer if cfg!(windows) => ShareRoot::Drives,
            ShareKind::WholeComputer => ShareRoot::Dir(PathBuf::from("/")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::v2::share::Right;

    #[test]
    fn rights_belong_to_listed_peers_only() {
        let s = Share {
            peers: vec![SharePeer {
                peer_id: "p".into(),
                rights: Rights::from([Right::List]),
            }],
            ..Share::default_for_test()
        };
        assert_eq!(s.rights_of("p"), Some(Rights::from([Right::List])));
        assert_eq!(s.rights_of("q"), None);
    }

    #[test]
    fn whole_computer_is_the_file_system_root() {
        let s = Share {
            kind: ShareKind::WholeComputer,
            ..Share::default_for_test()
        };
        if cfg!(windows) {
            assert_eq!(s.root(), ShareRoot::Drives);
        } else {
            assert_eq!(s.root(), ShareRoot::Dir(PathBuf::from("/")));
        }
        let f = Share {
            root: "/srv/x".into(),
            ..Share::default_for_test()
        };
        assert_eq!(f.root(), ShareRoot::Dir(PathBuf::from("/srv/x")));
    }

    #[test]
    fn kind_codes_round_trip() {
        for k in [ShareKind::Folder, ShareKind::WholeComputer] {
            assert_eq!(ShareKind::from_code(k.code()), Some(k));
        }
        assert_eq!(ShareKind::from_code(9), None);
    }

    impl Share {
        fn default_for_test() -> Self {
            Share {
                id: "s".into(),
                name: "S".into(),
                kind: ShareKind::Folder,
                root: String::new(),
                trash: true,
                created_at: 0,
                peers: Vec::new(),
            }
        }
    }
}
