//! NFR-1 (T-1302): time from process start to "core running" and to the
//! UI's first paint, written to the log for measurements
//! (`scripts/measure-startup.sh`, Android logcat).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);

/// Marks the process start (first call wins).
pub fn mark() {
    START.get_or_init(Instant::now);
}

/// Milliseconds since [`mark`] (0 before it).
pub fn elapsed_ms() -> u128 {
    START.get().map_or(0, |s| s.elapsed().as_millis())
}

/// The startup time on the UI's first ready signal; `None` afterwards
/// (a reload of the page reports ready again).
pub fn first_ready() -> Option<u128> {
    (!READY.swap(true, Ordering::SeqCst)).then(elapsed_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_from_the_mark_and_reports_ready_once() {
        mark();
        let first = first_ready();
        assert!(first.is_some());
        assert!(first_ready().is_none());
        assert!(elapsed_ms() >= first.unwrap());
    }
}
