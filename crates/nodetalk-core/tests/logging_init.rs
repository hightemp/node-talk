//! `logging::init` installs the global subscriber exactly once per process
//! (separate test binary because the global default cannot be reset).
mod support;

use nodetalk_core::{CoreError, logging};

#[test]
fn init_installs_once_and_reports_a_second_attempt() {
    let dir = support::TempDir::new("nt-log-init");
    let logs = dir.path().join("logs");
    let guard = logging::init(&logs, "info").unwrap();
    tracing::info!("global subscriber active");
    let second = logging::init(&logs, "info");
    assert!(matches!(second, Err(CoreError::Logging(_))));
    drop(guard);
    let text: String = std::fs::read_dir(&logs)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert!(text.contains("global subscriber active"), "{text}");
}

#[test]
fn logs_dir_that_is_a_file_is_an_error() {
    let dir = support::TempDir::new("nt-log-init");
    let file = dir.path().join("logs");
    std::fs::write(&file, b"x").unwrap();
    assert!(matches!(
        logging::subscriber(&file, "info"),
        Err(CoreError::DataDir { .. })
    ));
}
