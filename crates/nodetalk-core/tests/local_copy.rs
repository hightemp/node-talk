//! T-1510: copying and moving between two folders of this device in the
//! Files section, as background jobs with progress (`LocalJob`).
mod support;

use nodetalk_core::CorePaths;
use nodetalk_core::api::{
    ApiErrorKind, LocalJob, LocalJobState, NodeTalk, NodeTalkConfig, TrashHook,
};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Fx {
    _dir: support::TempDir,
    root: PathBuf,
    node: NodeTalk,
    trashed: Arc<Mutex<Vec<PathBuf>>>,
}

async fn fx(pause: Option<Duration>) -> Fx {
    let dir = support::TempDir::new("nt-local-copy");
    let root = dir.path().to_path_buf();
    let trashed = Arc::new(Mutex::new(Vec::new()));
    let t = trashed.clone();
    let node = NodeTalk::start(NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        trash: Some(TrashHook(Arc::new(move |p: &Path| {
            t.lock().unwrap().push(p.to_path_buf());
            std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p))
        }))),
        copy_pause: pause,
        ..NodeTalkConfig::new(CorePaths::new(root.join("data"), root.join("downloads")))
    })
    .await
    .unwrap();
    for d in ["src/sub/deep", "dst"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("src/a.txt"), "alpha").unwrap();
    std::fs::write(root.join("src/sub/b.txt"), "beta!").unwrap();
    std::fs::write(root.join("src/sub/deep/c.txt"), "gamma").unwrap();
    Fx {
        _dir: dir,
        root,
        node,
        trashed,
    }
}

/// Polls the job until it is no longer running.
async fn settled(n: &NodeTalk, id: &str) -> LocalJob {
    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let job = n
            .local_jobs()
            .into_iter()
            .find(|j| j.id == id)
            .expect("the job is listed");
        if job.state != LocalJobState::Running {
            return job;
        }
        assert!(
            tokio::time::Instant::now() < end,
            "job still running: {job:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// No `.part` leftovers or hidden temporary folders in `dir`.
fn clean(dir: &Path) {
    for e in std::fs::read_dir(dir).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(
            !name.ends_with(".part") && !name.starts_with(".nodetalk-"),
            "{name}"
        );
    }
}

#[tokio::test]
async fn a_file_and_a_folder_are_copied_with_progress() {
    let f = fx(None).await;
    let (src, dst) = (f.root.join("src"), f.root.join("dst"));
    let job = f
        .node
        .local_copy(&src.join("a.txt"), &dst, "fail", false)
        .await
        .unwrap();
    assert_eq!(job.name, "a.txt");
    let done = settled(&f.node, &job.id).await;
    assert_eq!(done.state, LocalJobState::Done, "{done:?}");
    assert_eq!((done.bytes_done, done.bytes_total), (5, 5));
    assert_eq!(read(&dst.join("a.txt")), "alpha");
    assert!(src.join("a.txt").exists(), "a copy keeps the source");

    let job = f
        .node
        .local_copy(&src.join("sub"), &dst, "fail", false)
        .await
        .unwrap();
    let done = settled(&f.node, &job.id).await;
    assert_eq!(done.state, LocalJobState::Done, "{done:?}");
    assert_eq!((done.files_done, done.files_total), (2, 2));
    assert_eq!(done.bytes_total, 10);
    assert_eq!(read(&dst.join("sub/deep/c.txt")), "gamma");
    assert_eq!(done.to, dst.join("sub").to_string_lossy());
    clean(&dst);
}

#[tokio::test]
async fn name_clashes_follow_the_conflict_policy() {
    let f = fx(None).await;
    let (src, dst) = (f.root.join("src"), f.root.join("dst"));
    std::fs::write(dst.join("a.txt"), "old").unwrap();
    assert_eq!(
        f.node
            .local_copy(&src.join("a.txt"), &dst, "fail", false)
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Exists
    );
    let job = f
        .node
        .local_copy(&src.join("a.txt"), &dst, "keep_both", false)
        .await
        .unwrap();
    settled(&f.node, &job.id).await;
    assert_eq!(read(&dst.join("a (1).txt")), "alpha");
    assert_eq!(read(&dst.join("a.txt")), "old");

    let job = f
        .node
        .local_copy(&src.join("a.txt"), &dst, "replace", false)
        .await
        .unwrap();
    assert_eq!(settled(&f.node, &job.id).await.state, LocalJobState::Done);
    assert_eq!(read(&dst.join("a.txt")), "alpha");
    assert_eq!(
        f.trashed.lock().unwrap().as_slice(),
        [dst.join("a.txt")],
        "the old one went to the trash"
    );
    assert_eq!(
        f.node
            .local_copy(&src.join("a.txt"), &dst, "merge", false)
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::InvalidInput
    );
}

#[tokio::test]
async fn a_move_removes_the_source_only_when_done() {
    let f = fx(None).await;
    let (src, dst) = (f.root.join("src"), f.root.join("dst"));
    let job = f
        .node
        .local_copy(&src.join("sub"), &dst, "fail", true)
        .await
        .unwrap();
    assert_eq!(settled(&f.node, &job.id).await.state, LocalJobState::Done);
    assert!(!src.join("sub").exists());
    assert_eq!(read(&dst.join("sub/b.txt")), "beta!");
}

#[tokio::test]
async fn a_cancelled_copy_leaves_nothing_behind() {
    let f = fx(Some(Duration::from_millis(30))).await;
    let (src, dst) = (f.root.join("src"), f.root.join("dst"));
    let job = f
        .node
        .local_copy(&src.join("sub"), &dst, "fail", false)
        .await
        .unwrap();
    assert_eq!(job.state, LocalJobState::Running);
    f.node.cancel_local_job(&job.id).unwrap();
    let done = settled(&f.node, &job.id).await;
    assert_eq!(done.state, LocalJobState::Cancelled);
    assert!(!dst.join("sub").exists());
    clean(&dst);
    assert!(
        src.join("sub/deep/c.txt").exists(),
        "the source is untouched"
    );
    // Cancelling a finished or unknown job is an error.
    assert_eq!(
        f.node.cancel_local_job(&job.id).unwrap_err().kind,
        ApiErrorKind::NotFound
    );
    assert_eq!(
        f.node.cancel_local_job("nope").unwrap_err().kind,
        ApiErrorKind::NotFound
    );
}

#[tokio::test]
async fn impossible_copies_are_refused() {
    let f = fx(None).await;
    let src = f.root.join("src");
    for (from, to, kind) in [
        (
            src.join("sub"),
            src.join("sub/deep"),
            ApiErrorKind::InvalidInput,
        ),
        (src.join("sub"), src.join("sub"), ApiErrorKind::InvalidInput),
        (src.join("none"), f.root.join("dst"), ApiErrorKind::NotFound),
        (
            src.join("a.txt"),
            f.root.join("nowhere"),
            ApiErrorKind::NotFound,
        ),
        (
            PathBuf::from("rel.txt"),
            f.root.join("dst"),
            ApiErrorKind::InvalidInput,
        ),
    ] {
        assert_eq!(
            f.node
                .local_copy(&from, &to, "fail", false)
                .await
                .unwrap_err()
                .kind,
            kind,
            "{} -> {}",
            from.display(),
            to.display()
        );
    }
    // Copying into the folder it is already in, without a new name.
    assert_eq!(
        f.node
            .local_copy(&src.join("a.txt"), &src, "fail", false)
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Exists
    );
}

#[tokio::test]
async fn jobs_are_reported_as_events() {
    let f = fx(None).await;
    let mut rx = f.node.subscribe();
    let job = f
        .node
        .local_copy(
            &f.root.join("src/a.txt"),
            &f.root.join("dst"),
            "fail",
            false,
        )
        .await
        .unwrap();
    let last = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(nodetalk_core::CoreEvent::LocalJobUpdated { job: j }) = rx.recv().await
                && j.id == job.id
                && j.state == LocalJobState::Done
            {
                return j;
            }
        }
    })
    .await
    .expect("a done event");
    assert_eq!(last.bytes_done, 5);
}

#[tokio::test]
async fn a_copy_never_touches_a_users_file_named_like_its_temporary_one() {
    // T-1608: the temporary file was `<name>.part` in the target folder,
    // created over (and on failure deleted) a file of the user's.
    let f = fx(Some(Duration::from_millis(30))).await;
    let (src, dst) = (f.root.join("src"), f.root.join("dst"));
    std::fs::write(dst.join("a.txt.part"), "mine").unwrap();
    let job = f
        .node
        .local_copy(&src.join("a.txt"), &dst, "fail", false)
        .await
        .unwrap();
    f.node.cancel_local_job(&job.id).unwrap();
    settled(&f.node, &job.id).await;
    assert_eq!(read(&dst.join("a.txt.part")), "mine");
    let job = f
        .node
        .local_copy(&src.join("a.txt"), &dst, "fail", false)
        .await
        .unwrap();
    assert_eq!(settled(&f.node, &job.id).await.state, LocalJobState::Done);
    assert_eq!(read(&dst.join("a.txt")), "alpha");
    assert_eq!(read(&dst.join("a.txt.part")), "mine");
}
