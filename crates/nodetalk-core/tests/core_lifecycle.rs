//! T-501: core start/shutdown, event bus and data directories.
mod support;

use nodetalk_core::{Core, CoreConfig, CoreError, CoreEvent, CorePaths};
use std::time::Duration;

fn paths(dir: &support::TempDir) -> CorePaths {
    CorePaths::new(dir.path().join("data"), dir.path().join("downloads"))
}

async fn next_event(rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> CoreEvent {
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("event within 2 s")
        .expect("bus open")
}

#[tokio::test]
async fn start_creates_directories_and_announces_started() {
    let dir = support::TempDir::new("nt-core");
    let p = paths(&dir);
    let core = Core::start(CoreConfig::default(), p.clone()).await.unwrap();
    assert!(p.data_dir().is_dir());
    assert!(p.downloads_dir().is_dir());
    assert!(p.logs_dir().starts_with(p.data_dir()));
    // Late subscribers still learn the current state.
    assert!(core.is_running());
    core.shutdown().await;
}

#[tokio::test]
async fn shutdown_emits_stopping_and_closes_the_bus() {
    let dir = support::TempDir::new("nt-core");
    let core = Core::start(CoreConfig::default(), paths(&dir))
        .await
        .unwrap();
    let mut rx = core.subscribe();
    let handle = core.clone();
    handle.shutdown().await;
    assert_eq!(next_event(&mut rx).await, CoreEvent::Stopping);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap(),
        Err(tokio::sync::broadcast::error::RecvError::Closed)
    ));
    assert!(!core.is_running());
    // Idempotent.
    core.shutdown().await;
}

#[tokio::test]
async fn events_reach_every_subscriber() {
    let dir = support::TempDir::new("nt-core");
    let core = Core::start(CoreConfig::default(), paths(&dir))
        .await
        .unwrap();
    let (mut a, mut b) = (core.subscribe(), core.subscribe());
    core.emit(CoreEvent::Log {
        message: "hello".into(),
    });
    assert_eq!(
        next_event(&mut a).await,
        CoreEvent::Log {
            message: "hello".into()
        }
    );
    assert_eq!(
        next_event(&mut b).await,
        CoreEvent::Log {
            message: "hello".into()
        }
    );
    core.shutdown().await;
}

#[tokio::test]
async fn start_fails_when_the_data_dir_is_a_file() {
    let dir = support::TempDir::new("nt-core");
    std::fs::write(dir.path().join("data"), b"not a dir").unwrap();
    let err = Core::start(CoreConfig::default(), paths(&dir))
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::DataDir { .. }), "{err}");
}
