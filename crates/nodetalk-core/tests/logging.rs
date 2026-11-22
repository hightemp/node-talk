//! T-501: structured logs go to a rotating file in the logs directory.
mod support;

use nodetalk_core::logging;

#[test]
fn file_layer_writes_events_to_the_logs_dir() {
    let dir = support::TempDir::new("nt-log");
    let logs = dir.path().join("logs");
    let (subscriber, guard) = logging::subscriber(&logs, "info").unwrap();
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(peer = "p1", "peer discovered");
        tracing::debug!("filtered out at info level");
    });
    drop(guard); // flushes the non-blocking writer

    let files: Vec<_> = std::fs::read_dir(&logs)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with("nodetalk") && name.ends_with(".log"),
        "{name}"
    );
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(
        text.contains("peer discovered") && text.contains("peer=\"p1\""),
        "{text}"
    );
    assert!(!text.contains("filtered out"), "{text}");
}

#[test]
fn invalid_filter_is_reported() {
    let dir = support::TempDir::new("nt-log");
    assert!(logging::subscriber(&dir.path().join("logs"), "nodetalk=notalevel").is_err());
}
