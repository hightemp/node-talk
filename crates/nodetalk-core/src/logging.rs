//! Structured logging (`tracing`) to a daily-rotated file in the logs
//! directory (NFR-7). Message bodies must never be logged.

use crate::CoreError;
use std::path::Path;
use tracing::Subscriber;
use tracing_appender::non_blocking::WorkerGuard;

/// Guard that flushes the log writer when dropped.
pub type LogGuard = WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

/// Number of rotated log files kept.
pub const MAX_LOG_FILES: usize = 7;

/// Builds a subscriber writing to `logs_dir/nodetalk.<date>.log` with the
/// given `EnvFilter` directive (e.g. `"info"`, `"nodetalk_core=debug"`).
/// Keep the returned guard alive: dropping it flushes and stops the writer.
pub fn subscriber(
    logs_dir: &Path,
    filter: &str,
) -> Result<(impl Subscriber + Send + Sync + use<>, WorkerGuard), CoreError> {
    let filter = EnvFilter::builder()
        .parse(filter)
        .map_err(|e| CoreError::Logging(format!("invalid filter {filter:?}: {e}")))?;
    std::fs::create_dir_all(logs_dir).map_err(|source| CoreError::DataDir {
        path: logs_dir.to_path_buf(),
        source,
    })?;
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("nodetalk")
        .filename_suffix("log")
        .max_log_files(MAX_LOG_FILES)
        .build(logs_dir)
        .map_err(|e| CoreError::Logging(e.to_string()))?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let layer = fmt::layer()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true);
    Ok((
        tracing_subscriber::registry().with(filter).with(layer),
        guard,
    ))
}

/// Installs [`subscriber`] as the process-wide default.
pub fn init(logs_dir: &Path, filter: &str) -> Result<WorkerGuard, CoreError> {
    let (subscriber, guard) = subscriber(logs_dir, filter)?;
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|e| CoreError::Logging(e.to_string()))?;
    Ok(guard)
}
