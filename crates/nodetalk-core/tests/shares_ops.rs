//! T-1502: what the owner answers to `share_*` requests (PRD FR-SH2,
//! FR-SH3, FR-SH8). Tested on the file system directly; the network
//! path is in `shares_net.rs`.
mod support;

use nodetalk_core::proto::v1::Message;
use nodetalk_core::proto::v2::share::Conflict;
use nodetalk_core::proto::v2::share::{
    EntryKind, MAX_LS_PAGE, Right, Rights, ShareErrorCode, ShareInfo, ShareResult,
};
use nodetalk_core::shares::ops::{self, Activity, ShareOp, Start};
use nodetalk_core::shares::{Share, ShareKind, SharePeer};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

const P: &str = "peer-p";
const Q: &str = "peer-q";

struct Fx {
    _dir: support::TempDir,
    root: PathBuf,
    data: PathBuf,
    shares: Vec<Share>,
    trashed: RefCell<Vec<PathBuf>>,
}

/// Share "s" over root/ (docs/a.txt, docs/b.txt, the owner's NodeTalk
/// data in home/nodetalk); P has `rights`, Q is not on the list.
fn fx(rights: Rights) -> Fx {
    let dir = support::TempDir::new("nt-share-ops");
    let root = dir.path().join("root");
    let data = root.join("home/nodetalk");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("docs/a.txt"), "aaa").unwrap();
    fs::write(root.join("docs/b.txt"), "b").unwrap();
    fs::write(data.join("identity.key"), "k").unwrap();
    let share = Share {
        id: "s".into(),
        name: "Root".into(),
        kind: ShareKind::Folder,
        root: root.to_string_lossy().into_owned(),
        trash: true,
        created_at: 1,
        peers: vec![SharePeer {
            peer_id: P.into(),
            rights,
        }],
    };
    Fx {
        _dir: dir,
        root,
        data,
        shares: vec![share],
        trashed: RefCell::new(Vec::new()),
    }
}

impl Fx {
    fn ask(&self, peer: &str, msg: Message) -> (ShareResult, Option<Activity>) {
        let trash = |p: &Path| {
            self.trashed.borrow_mut().push(p.to_path_buf());
            fs::rename(p, self.root.parent().unwrap().join("trashed"))
        };
        let out = ops::handle(
            &self.shares,
            peer,
            std::slice::from_ref(&self.data),
            &trash,
            &msg,
        );
        (out.result, out.activity)
    }

    fn result(&self, peer: &str, msg: Message) -> ShareResult {
        self.ask(peer, msg).0
    }
}

fn ls(path: &str, offset: Option<u64>, limit: Option<u32>) -> Message {
    Message::ShareLs {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
        offset,
        limit,
    }
}

fn mkdir(path: &str) -> Message {
    Message::ShareMkdir {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
    }
}

fn rename(path: &str, to: &str, overwrite: bool) -> Message {
    Message::ShareRename {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
        to: to.into(),
        overwrite: Some(overwrite),
    }
}

fn delete(path: &str) -> Message {
    Message::ShareDelete {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
    }
}

fn err(r: &ShareResult) -> Option<ShareErrorCode> {
    assert_eq!(r.req_id, "r");
    (!r.ok).then(|| r.error.expect("failure has a code"))
}

fn names(r: &ShareResult) -> Vec<String> {
    r.entries
        .as_ref()
        .unwrap()
        .iter()
        .map(|e| e.name.clone())
        .collect()
}

#[test]
fn a_peer_lists_only_the_shares_it_is_on() {
    let mut f = fx(Rights::from([Right::List]));
    f.shares.push(Share {
        id: "empty".into(),
        name: "No rights".into(),
        peers: vec![SharePeer {
            peer_id: P.into(),
            rights: Rights::default(),
        }],
        ..f.shares[0].clone()
    });
    let msg = Message::ShareList { req_id: "r".into() };
    let r = f.result(P, msg.clone());
    assert_eq!(
        r.shares,
        Some(vec![ShareInfo {
            id: "s".into(),
            name: "Root".into(),
            rights: Rights::from([Right::List]),
        }])
    );
    assert_eq!(f.result(Q, msg).shares, Some(vec![]));
}

#[test]
fn listing_is_sorted_paged_and_hides_nodetalk_data() {
    let f = fx(Rights::from([Right::List]));
    let (r, activity) = f.ask(P, ls("", None, None));
    assert_eq!(err(&r), None);
    assert_eq!(names(&r), vec!["docs", "home"]);
    assert_eq!(r.more, Some(false));
    assert_eq!(
        activity,
        Some(Activity {
            op: ShareOp::Browse,
            share_id: "s".into(),
            share_name: "Root".into(),
            path: String::new(),
            to: None,
            allowed: true,
        })
    );

    let r = f.result(P, ls("docs", None, None));
    let e = &r.entries.as_ref().unwrap()[0];
    assert_eq!(
        (e.name.as_str(), e.kind, e.size),
        ("a.txt", EntryKind::File, 3)
    );
    assert!(e.mtime > 1_600_000_000);

    let r = f.result(P, ls("docs", Some(1), Some(1)));
    assert_eq!((names(&r), r.more), (vec!["b.txt".to_owned()], Some(false)));
    let r = f.result(P, ls("docs", Some(0), Some(1)));
    assert_eq!((names(&r), r.more), (vec!["a.txt".to_owned()], Some(true)));

    // NodeTalk's data folder is not there.
    assert!(names(&f.result(P, ls("home", None, None))).is_empty());
    assert_eq!(
        err(&f.result(P, ls("home/nodetalk", None, None))),
        Some(ShareErrorCode::NotFound)
    );
}

#[test]
fn pages_are_capped() {
    let f = fx(Rights::from([Right::List]));
    for i in 0..(MAX_LS_PAGE + 5) {
        fs::write(f.root.join(format!("docs/f{i:04}")), "").unwrap();
    }
    let r = f.result(P, ls("docs", None, Some(10_000)));
    assert_eq!(r.entries.unwrap().len(), MAX_LS_PAGE as usize);
    assert_eq!(r.more, Some(true));
}

#[test]
fn shares_off_the_list_do_not_exist_and_missing_rights_are_denied() {
    let f = fx(Rights::from([Right::Download]));
    assert_eq!(
        err(&f.result(Q, ls("", None, None))),
        Some(ShareErrorCode::NotFound)
    );
    let (r, activity) = f.ask(P, ls("", None, None));
    assert_eq!(err(&r), Some(ShareErrorCode::Denied));
    assert!(!activity.unwrap().allowed, "denials are logged");
    let other = Message::ShareLs {
        req_id: "r".into(),
        share: "nope".into(),
        path: String::new(),
        offset: None,
        limit: None,
    };
    assert_eq!(err(&f.result(P, other)), Some(ShareErrorCode::NotFound));
    let (r, activity) = f.ask(Q, mkdir("x"));
    assert_eq!(err(&r), Some(ShareErrorCode::NotFound));
    assert_eq!(activity, None, "a peer off the list leaves no trace");
}

#[test]
fn stat_describes_one_item() {
    let f = fx(Rights::from([Right::List]));
    let stat = |path: &str| Message::ShareStat {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
    };
    let e = f.result(P, stat("docs/a.txt")).entry.unwrap();
    assert_eq!(
        (e.name.as_str(), e.kind, e.size),
        ("a.txt", EntryKind::File, 3)
    );
    let e = f.result(P, stat("")).entry.unwrap();
    assert_eq!((e.name.as_str(), e.kind), ("Root", EntryKind::Dir));
    assert_eq!(
        err(&f.result(P, stat("../x"))),
        Some(ShareErrorCode::Invalid)
    );
    assert_eq!(
        err(&f.result(P, ls("docs/a.txt", None, None))),
        Some(ShareErrorCode::Invalid),
        "a file is not listed"
    );
}

#[test]
fn folders_are_created_with_the_upload_right() {
    let f = fx(Rights::from([Right::List]));
    assert_eq!(
        err(&f.result(P, mkdir("docs/new"))),
        Some(ShareErrorCode::Denied)
    );

    let f = fx(Rights::from([Right::Upload]));
    let (r, activity) = f.ask(P, mkdir("docs/new"));
    assert_eq!(err(&r), None);
    assert!(f.root.join("docs/new").is_dir());
    assert_eq!(activity.unwrap().op, ShareOp::Mkdir);
    assert_eq!(
        err(&f.result(P, mkdir("docs/new"))),
        Some(ShareErrorCode::Exists)
    );
    assert_eq!(
        err(&f.result(P, mkdir("docs/a.txt"))),
        Some(ShareErrorCode::Exists)
    );
    assert_eq!(
        err(&f.result(P, mkdir("none/x"))),
        Some(ShareErrorCode::NotFound)
    );
    assert_eq!(err(&f.result(P, mkdir(""))), Some(ShareErrorCode::Invalid));
}

#[test]
fn rename_moves_inside_the_share_and_respects_overwrite() {
    let f = fx(Rights::from([Right::Rename]));
    assert_eq!(
        err(&f.result(P, rename("docs/a.txt", "docs/b.txt", false))),
        Some(ShareErrorCode::Exists)
    );
    assert_eq!(
        err(&f.result(P, rename("docs/a.txt", "docs/b.txt", true))),
        Some(ShareErrorCode::Denied),
        "replacing needs the overwrite right"
    );
    let (r, activity) = f.ask(P, rename("docs/a.txt", "c.txt", false));
    assert_eq!(err(&r), None);
    assert_eq!(fs::read_to_string(f.root.join("c.txt")).unwrap(), "aaa");
    let a = activity.unwrap();
    assert_eq!(
        (a.op, a.path.as_str(), a.to.as_deref()),
        (ShareOp::Rename, "docs/a.txt", Some("c.txt"))
    );
    assert_eq!(
        err(&f.result(P, rename("docs/zzz", "x", false))),
        Some(ShareErrorCode::NotFound)
    );
    assert_eq!(
        err(&f.result(P, rename("", "x", false))),
        Some(ShareErrorCode::Invalid)
    );

    let f = fx(Rights::from([Right::Rename, Right::Overwrite]));
    assert_eq!(
        err(&f.result(P, rename("docs/a.txt", "docs/b.txt", true))),
        None
    );
    assert_eq!(
        fs::read_to_string(f.root.join("docs/b.txt")).unwrap(),
        "aaa"
    );
    assert!(!f.root.join("docs/a.txt").exists());
}

#[test]
fn nodetalk_data_cannot_be_moved_deleted_or_replaced() {
    let f = fx(Rights::all());
    for msg in [
        rename("home", "elsewhere", false),
        delete("home"),
        rename("docs", "home", true),
    ] {
        assert_eq!(
            err(&f.result(P, msg.clone())),
            Some(ShareErrorCode::Denied),
            "{msg:?}"
        );
    }
    assert!(f.data.join("identity.key").exists());
    assert!(f.trashed.borrow().is_empty());
}

#[test]
fn delete_goes_to_the_trash_unless_the_share_says_otherwise() {
    let f = fx(Rights::from([Right::Delete]));
    let (r, activity) = f.ask(P, delete("docs/a.txt"));
    assert_eq!(err(&r), None);
    assert_eq!(
        *f.trashed.borrow(),
        vec![fs::canonicalize(f.root.join("docs")).unwrap().join("a.txt")]
    );
    assert_eq!(activity.unwrap().op, ShareOp::Delete);
    assert_eq!(err(&f.result(P, delete(""))), Some(ShareErrorCode::Invalid));
    assert_eq!(
        err(&f.result(P, delete("docs/a.txt"))),
        Some(ShareErrorCode::NotFound)
    );

    let mut f = fx(Rights::from([Right::Delete]));
    f.shares[0].trash = false;
    assert_eq!(err(&f.result(P, delete("docs"))), None);
    assert!(
        !f.root.join("docs").exists(),
        "folders go with their contents"
    );
    assert!(f.trashed.borrow().is_empty());

    let f = fx(Rights::from([Right::List]));
    assert_eq!(
        err(&f.result(P, delete("docs/a.txt"))),
        Some(ShareErrorCode::Denied)
    );
    assert!(f.root.join("docs/a.txt").exists());
}

#[cfg(unix)]
#[test]
fn deleting_a_link_keeps_what_it_points_to() {
    let mut f = fx(Rights::from([Right::Delete, Right::List]));
    f.shares[0].trash = false;
    std::os::unix::fs::symlink(f.root.join("docs"), f.root.join("inside")).unwrap();
    assert_eq!(err(&f.result(P, delete("inside"))), None);
    assert!(!f.root.join("inside").exists());
    assert!(f.root.join("docs/a.txt").exists());
}

fn get(path: &str) -> Message {
    Message::ShareGet {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
        xfer_id: "x".into(),
    }
}

fn put(path: &str, conflict: Conflict) -> Message {
    Message::SharePut {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
        xfer_id: "x".into(),
        size: 3,
        conflict,
    }
}

impl Fx {
    fn start(&self, peer: &str, msg: Message) -> (ShareResult, Option<Start>) {
        let out = ops::handle(
            &self.shares,
            peer,
            std::slice::from_ref(&self.data),
            &|_| Ok(()),
            &msg,
        );
        (out.result, out.start)
    }
}

#[test]
fn downloads_start_for_files_with_the_right() {
    let f = fx(Rights::from([Right::List]));
    assert_eq!(
        err(&f.result(P, get("docs/a.txt"))),
        Some(ShareErrorCode::Denied)
    );

    let f = fx(Rights::from([Right::Download]));
    let (r, start) = f.start(P, get("docs/a.txt"));
    assert_eq!(err(&r), None);
    assert_eq!(
        start,
        Some(Start::Send {
            share_id: "s".into(),
            xfer_id: "x".into(),
            path: fs::canonicalize(f.root.join("docs/a.txt")).unwrap(),
            share_path: "docs/a.txt".into(),
        })
    );
    let (r, a) = f.ask(P, get("docs/a.txt"));
    assert_eq!(err(&r), None);
    assert_eq!(a.unwrap().op, ShareOp::Download);
    let (r, start) = f.start(P, get("docs"));
    assert_eq!(
        (err(&r), start),
        (Some(ShareErrorCode::Invalid), None),
        "folders are listed"
    );
    assert_eq!(
        err(&f.result(P, get("home/nodetalk/identity.key"))),
        Some(ShareErrorCode::NotFound)
    );
}

#[test]
fn uploads_resolve_the_target_and_the_conflict() {
    let f = fx(Rights::from([Right::List]));
    assert_eq!(
        err(&f.result(P, put("docs/n.txt", Conflict::Fail))),
        Some(ShareErrorCode::Denied)
    );

    let f = fx(Rights::from([Right::Upload]));
    let docs = fs::canonicalize(f.root.join("docs")).unwrap();
    let (r, start) = f.start(P, put("docs/n.txt", Conflict::Fail));
    assert_eq!((err(&r), r.path.as_deref()), (None, Some("docs/n.txt")));
    assert_eq!(
        start,
        Some(Start::Receive {
            share_id: "s".into(),
            xfer_id: "x".into(),
            dest: docs.join("n.txt"),
            size: 3,
            share_path: "docs/n.txt".into(),
            replace: false,
        })
    );
    let (r, _) = f.start(P, put("docs/a.txt", Conflict::Fail));
    assert_eq!(err(&r), Some(ShareErrorCode::Exists));
    let (r, start) = f.start(P, put("docs/a.txt", Conflict::KeepBoth));
    assert_eq!(r.path.as_deref(), Some("docs/a (1).txt"));
    assert!(
        matches!(start, Some(Start::Receive { ref dest, replace: false, .. }) if *dest == docs.join("a (1).txt"))
    );
    let (r, _) = f.start(P, put("docs/a.txt", Conflict::Replace));
    assert_eq!(
        err(&r),
        Some(ShareErrorCode::Denied),
        "replacing needs overwrite"
    );
    let (r, _) = f.start(P, put("docs", Conflict::Replace));
    assert_eq!(err(&r), Some(ShareErrorCode::Denied));
    let (r, _) = f.start(P, put("nope/x.txt", Conflict::Fail));
    assert_eq!(err(&r), Some(ShareErrorCode::NotFound));

    let f = fx(Rights::from([Right::Upload, Right::Overwrite]));
    let (r, start) = f.start(P, put("docs/a.txt", Conflict::Replace));
    assert_eq!(err(&r), None);
    assert!(matches!(start, Some(Start::Receive { replace: true, .. })));
    let (r, _) = f.start(P, put("docs/sub", Conflict::Replace));
    assert_eq!(err(&r), None, "{r:?}");
    fs::create_dir_all(f.root.join("docs/dir")).unwrap();
    let (r, _) = f.start(P, put("docs/dir", Conflict::Replace));
    assert_eq!(
        err(&r),
        Some(ShareErrorCode::Exists),
        "a folder is not replaced by a file"
    );
    let (r, _) = f.start(P, put("home", Conflict::Replace));
    assert_ne!(err(&r), None, "never over NodeTalk's data");
}

fn thumb(path: &str) -> Message {
    Message::ShareThumb {
        req_id: "r".into(),
        share: "s".into(),
        path: path.into(),
    }
}

/// T-1509: a thumbnail shows the picture, so it needs the download
/// right; it is not logged (opening the folder already is).
#[test]
fn thumbnails_need_the_download_right_and_a_picture() {
    let f = fx(Rights::from([Right::List]));
    fs::write(f.root.join("docs/cat.jpg"), "not really").unwrap();
    assert_eq!(
        err(&f.result(P, thumb("docs/cat.jpg"))),
        Some(ShareErrorCode::Denied)
    );
    assert_eq!(
        err(&f.result(Q, thumb("docs/cat.jpg"))),
        Some(ShareErrorCode::NotFound)
    );

    let f = fx(Rights::from([Right::List, Right::Download]));
    fs::write(f.root.join("docs/cat.jpg"), "not really").unwrap();
    let (r, start) = f.start(P, thumb("docs/cat.jpg"));
    assert_eq!(err(&r), None);
    assert_eq!(
        start,
        Some(Start::Thumb {
            path: fs::canonicalize(f.root.join("docs/cat.jpg")).unwrap(),
        })
    );
    let (_, activity) = f.ask(P, thumb("docs/cat.jpg"));
    assert_eq!(activity, None, "thumbnails are not logged");
    for (path, code) in [
        ("docs/a.txt", ShareErrorCode::Invalid),
        ("docs", ShareErrorCode::Invalid),
        ("docs/none.jpg", ShareErrorCode::NotFound),
        ("../x.jpg", ShareErrorCode::Invalid),
        ("home/nodetalk/identity.key", ShareErrorCode::NotFound),
    ] {
        assert_eq!(err(&f.result(P, thumb(path))), Some(code), "{path}");
    }
}

#[test]
fn a_name_handed_to_one_upload_is_not_handed_to_another() {
    // T-1603: a folder with `a.txt` and `a (1).txt` uploaded with "keep
    // both" got the same free name for both files.
    let f = fx(Rights::from([Right::Upload]));
    let (r, _) = f.start(P, put("docs/a.txt", Conflict::KeepBoth));
    assert_eq!(r.path.as_deref(), Some("docs/a (1).txt"));
    let (r, _) = f.start(P, put("docs/a (1).txt", Conflict::KeepBoth));
    assert_eq!(r.path.as_deref(), Some("docs/a (1) (1).txt"));
    let (r, _) = f.start(P, put("docs/a (1).txt", Conflict::Fail));
    assert_eq!(err(&r), Some(ShareErrorCode::Exists));
    let (r, _) = f.start(P, put("docs/n.txt", Conflict::Fail));
    assert_eq!(err(&r), None);
    let (r, _) = f.start(P, put("docs/n.txt", Conflict::Fail));
    assert_eq!(
        err(&r),
        Some(ShareErrorCode::Exists),
        "a second upload to a name being received"
    );
}
