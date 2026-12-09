//! T-1506: "This device" in the Files section — local folders listed and
//! changed through the facade (the trash is injected in tests).
mod support;

use nodetalk_core::CorePaths;
use nodetalk_core::api::{ApiErrorKind, NodeTalk, NodeTalkConfig, TrashHook};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn config(root: &Path, trashed: Arc<Mutex<Vec<PathBuf>>>) -> NodeTalkConfig {
    NodeTalkConfig {
        listen: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        lan_discovery: false,
        trash: Some(TrashHook(Arc::new(move |p: &Path| {
            trashed.lock().unwrap().push(p.to_path_buf());
            std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p))
        }))),
        ..NodeTalkConfig::new(CorePaths::new(root.join("data"), root.join("downloads")))
    }
}

#[tokio::test]
async fn local_folders_are_listed_and_changed() {
    let dir = support::TempDir::new("nt-files-api");
    let trashed = Arc::new(Mutex::new(Vec::new()));
    let node = NodeTalk::start(config(dir.path(), trashed.clone()))
        .await
        .unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(work.join("sub")).unwrap();
    std::fs::write(work.join("a.txt"), "abc").unwrap();

    let roots = node.local_roots();
    assert!(!roots.is_empty());
    assert!(roots.iter().all(|r| Path::new(&r.path).is_absolute()));

    let mut got: Vec<_> = node
        .local_ls(&work)
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.kind, e.size))
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("a.txt".to_owned(), "file".to_owned(), 3),
            ("sub".to_owned(), "dir".to_owned(), 0)
        ]
    );
    assert_eq!(
        node.local_ls(&work.join("missing")).await.unwrap_err().kind,
        ApiErrorKind::NotFound
    );

    node.local_mkdir(&work.join("new")).await.unwrap();
    assert!(work.join("new").is_dir());
    assert_eq!(
        node.local_mkdir(&work.join("new")).await.unwrap_err().kind,
        ApiErrorKind::Exists
    );

    node.local_rename(&work.join("a.txt"), &work.join("b.txt"))
        .await
        .unwrap();
    assert!(work.join("b.txt").exists());
    assert_eq!(
        node.local_rename(&work.join("b.txt"), &work.join("sub"))
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::Exists,
        "never over an existing name"
    );

    node.local_delete(&work.join("sub")).await.unwrap();
    assert!(!work.join("sub").exists());
    assert_eq!(*trashed.lock().unwrap(), vec![work.join("sub")]);
    assert_eq!(
        node.local_delete(Path::new("relative"))
            .await
            .unwrap_err()
            .kind,
        ApiErrorKind::InvalidInput
    );
    node.shutdown().await;
}
