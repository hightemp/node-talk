//! T-1501: paths in a share resolve inside its root only (PRD FR-SH3):
//! no `..`, no symlinks out, NodeTalk's own data never reachable, and
//! nothing that would destroy it (deleting a folder that contains it).
mod support;

use nodetalk_core::shares::path::{Located, PathError, Resolver, ShareRoot, drive_root, split};
use proptest::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture {
    _dir: support::TempDir,
    root: PathBuf,
    data: PathBuf,
    /// Symlink targets (the symlink tests are Unix only).
    #[cfg_attr(not(unix), allow(dead_code))]
    outside: PathBuf,
}

/// root/ with docs/a.txt, data/ (NodeTalk's data dir) inside the root,
/// and outside/secret.txt next to it.
fn fixture() -> Fixture {
    let dir = support::TempDir::new("nt-share-path");
    let root = dir.path().join("root");
    let data = root.join("home/.local/share/nodetalk");
    let outside = dir.path().join("outside");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(root.join("docs/a.txt"), "a").unwrap();
    fs::write(data.join("identity.key"), "k").unwrap();
    fs::write(outside.join("secret.txt"), "s").unwrap();
    Fixture {
        _dir: dir,
        root,
        data,
        outside,
    }
}

fn resolver(f: &Fixture) -> Resolver {
    Resolver::new(
        ShareRoot::Dir(f.root.clone()),
        std::slice::from_ref(&f.data),
    )
}

fn path(l: Located) -> PathBuf {
    match l {
        Located::Path(p) => p,
        Located::Drives => panic!("not a drive list"),
    }
}

fn canon(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap()
}

#[test]
fn split_accepts_plain_relative_paths() {
    assert_eq!(split("").unwrap(), Vec::<&str>::new());
    assert_eq!(split("/").unwrap(), Vec::<&str>::new());
    assert_eq!(split("docs/a.txt").unwrap(), vec!["docs", "a.txt"]);
    assert_eq!(split("/docs/").unwrap(), vec!["docs"]);
    assert_eq!(
        split("Фото 2026/кот.jpg").unwrap(),
        vec!["Фото 2026", "кот.jpg"]
    );
}

#[test]
fn split_rejects_escapes_and_odd_names() {
    for bad in [
        "..",
        "docs/../..",
        "./docs",
        "docs//a",
        "docs\\a",
        "a\0b",
        &"x".repeat(256),
        &format!("{}/a", "d/".repeat(2100)),
    ] {
        assert_eq!(split(bad), Err(PathError::Invalid), "{bad:?}");
    }
}

#[test]
fn drive_roots_are_letters_with_a_colon() {
    assert_eq!(drive_root("C:"), Some(PathBuf::from("C:\\")));
    assert_eq!(drive_root("d:"), Some(PathBuf::from("D:\\")));
    for bad in ["C", "CC:", "1:", "C:\\", ":"] {
        assert_eq!(drive_root(bad), None, "{bad}");
    }
}

#[test]
fn existing_paths_resolve_inside_the_root() {
    let f = fixture();
    let r = resolver(&f);
    assert_eq!(path(r.existing("").unwrap()), canon(&f.root));
    assert_eq!(
        path(r.existing("docs/a.txt").unwrap()),
        canon(&f.root.join("docs/a.txt"))
    );
    assert_eq!(r.existing("docs/missing"), Err(PathError::NotFound));
    assert_eq!(r.existing("../outside"), Err(PathError::Invalid));
}

#[test]
fn nodetalk_data_is_never_reachable() {
    let f = fixture();
    let r = resolver(&f);
    for p in [
        "home/.local/share/nodetalk",
        "home/.local/share/nodetalk/identity.key",
    ] {
        assert_eq!(r.existing(p), Err(PathError::NotFound), "{p}");
        assert_eq!(r.target(p), Err(PathError::NotFound), "{p}");
    }
    assert_eq!(
        r.target("home/.local/share/nodetalk/new.txt"),
        Err(PathError::NotFound)
    );
    // Its parents are visible, but listing hides it and it can be
    // neither deleted nor moved along with them.
    let share = path(r.existing("home/.local/share").unwrap());
    assert!(!r.visible(&share.join("nodetalk")));
    for p in ["home", "home/.local/share", ""] {
        let target = path(r.existing(p).unwrap());
        assert!(r.contains_protected(&target), "{p}");
    }
    assert!(!r.contains_protected(&path(r.existing("docs").unwrap())));
}

#[test]
fn new_targets_need_an_existing_parent_folder() {
    let f = fixture();
    let r = resolver(&f);
    assert_eq!(
        r.target("docs/new.txt").unwrap(),
        canon(&f.root.join("docs")).join("new.txt")
    );
    assert_eq!(r.target("nope/new.txt"), Err(PathError::NotFound));
    assert_eq!(r.target("docs/a.txt/x"), Err(PathError::NotFound));
    // An existing target resolves like an existing path.
    assert_eq!(
        r.target("docs/a.txt").unwrap(),
        canon(&f.root.join("docs/a.txt"))
    );
    // The root itself is no target.
    assert_eq!(r.target(""), Err(PathError::Invalid));
}

#[cfg(unix)]
#[test]
fn symlinks_leaving_the_root_are_not_followed() {
    let f = fixture();
    std::os::unix::fs::symlink(&f.outside, f.root.join("escape")).unwrap();
    std::os::unix::fs::symlink(f.outside.join("secret.txt"), f.root.join("docs/s.txt")).unwrap();
    std::os::unix::fs::symlink(f.root.join("docs"), f.root.join("inside")).unwrap();
    std::os::unix::fs::symlink(&f.data, f.root.join("to-data")).unwrap();
    std::os::unix::fs::symlink(f.root.join("gone"), f.root.join("broken")).unwrap();
    let r = resolver(&f);

    for p in [
        "escape",
        "escape/secret.txt",
        "docs/s.txt",
        "to-data/identity.key",
    ] {
        assert_eq!(r.existing(p), Err(PathError::NotFound), "{p}");
    }
    assert_eq!(r.target("escape/new.txt"), Err(PathError::NotFound));
    // A link that stays inside works.
    assert_eq!(
        path(r.existing("inside/a.txt").unwrap()),
        canon(&f.root.join("docs/a.txt"))
    );

    let root = canon(&f.root);
    assert!(!r.visible(&root.join("escape")));
    assert!(!r.visible(&root.join("to-data")));
    assert!(!r.visible(&root.join("broken")));
    assert!(r.visible(&root.join("inside")));
    assert!(r.visible(&root.join("docs")));
}

#[cfg(unix)]
#[test]
fn a_root_given_through_a_symlink_still_works() {
    let f = fixture();
    let link = f.outside.join("root-link");
    std::os::unix::fs::symlink(&f.root, &link).unwrap();
    let r = Resolver::new(ShareRoot::Dir(link), std::slice::from_ref(&f.data));
    assert_eq!(
        path(r.existing("docs/a.txt").unwrap()),
        canon(&f.root.join("docs/a.txt"))
    );
}

#[test]
fn a_missing_root_finds_nothing() {
    let f = fixture();
    let r = Resolver::new(ShareRoot::Dir(f.root.join("gone")), &[]);
    assert_eq!(r.existing(""), Err(PathError::NotFound));
    assert_eq!(r.target("x"), Err(PathError::NotFound));
}

#[test]
fn the_drives_root_lists_drives_and_rejects_other_names() {
    let r = Resolver::new(ShareRoot::Drives, &[]);
    assert_eq!(r.existing(""), Ok(Located::Drives));
    assert_eq!(r.existing("Users"), Err(PathError::NotFound));
    assert_eq!(r.target("C:"), Err(PathError::Invalid), "no new drives");
    // A drive is a name of the virtual root, not a file name: on Windows
    // `:` is no file name character, yet `C:` must resolve (T-1508 check).
    assert_eq!(r.existing("Q:"), Err(PathError::NotFound));
    assert_eq!(r.existing("Q:/docs"), Err(PathError::NotFound));
    #[cfg(windows)]
    {
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        assert!(matches!(r.existing(&sys), Ok(Located::Path(_))), "{sys}");
        assert!(matches!(
            r.existing(&format!("{sys}/Windows")),
            Ok(Located::Path(_))
        ));
        assert_eq!(r.existing(&format!("{sys}/a:b")), Err(PathError::Invalid));
        assert!(r.target(&format!("{sys}/new.txt")).is_ok());
    }
}

proptest! {
    /// Whatever the request, a resolved path stays under the root and
    /// outside NodeTalk's data.
    #[test]
    fn resolved_paths_never_leave_the_root(
        parts in prop::collection::vec(
            prop::sample::select(vec![
                "docs", "a.txt", "..", ".", "", "home", ".local", "share",
                "nodetalk", "identity.key", "outside", "secret.txt", "x"
            ]),
            0..6,
        ),
        lead in any::<bool>(),
    ) {
        let f = fixture();
        let r = resolver(&f);
        let rel = format!("{}{}", if lead { "/" } else { "" }, parts.join("/"));
        let root = canon(&f.root);
        let data = canon(&f.data);
        for p in [r.existing(&rel).map(path), r.target(&rel)].into_iter().flatten() {
            prop_assert!(p.starts_with(&root), "{rel} -> {}", p.display());
            prop_assert!(!p.starts_with(&data), "{rel} -> {}", p.display());
        }
    }
}

#[test]
fn entries_are_the_items_themselves() {
    let f = fixture();
    let r = resolver(&f);
    let root = canon(&f.root);
    assert_eq!(r.entry("docs/a.txt").unwrap(), root.join("docs/a.txt"));
    assert_eq!(r.entry("docs").unwrap(), root.join("docs"));
    assert_eq!(r.entry("docs/missing"), Err(PathError::NotFound));
    assert_eq!(r.entry(""), Err(PathError::Invalid), "the root is no entry");
    assert_eq!(
        r.entry("home/.local/share/nodetalk"),
        Err(PathError::NotFound)
    );
}

#[cfg(unix)]
#[test]
fn an_entry_that_is_a_symlink_is_the_link_not_its_target() {
    let f = fixture();
    std::os::unix::fs::symlink(f.root.join("docs"), f.root.join("inside")).unwrap();
    std::os::unix::fs::symlink(&f.outside, f.root.join("escape")).unwrap();
    std::os::unix::fs::symlink(&f.data, f.root.join("to-data")).unwrap();
    let r = resolver(&f);
    let root = canon(&f.root);
    // Deleting or moving "inside" touches the link, never docs/.
    assert_eq!(r.entry("inside").unwrap(), root.join("inside"));
    // Links out of the root (or to NodeTalk's data) are invisible.
    assert_eq!(r.entry("escape"), Err(PathError::NotFound));
    assert_eq!(r.entry("to-data"), Err(PathError::NotFound));
}
