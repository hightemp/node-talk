//! NodeTalk core.
//!
//! Network discovery, peer sessions, wire protocol, storage and file
//! transfer. This crate has no Tauri dependency so it can be tested
//! headless and reused by `nodetalk-cli` (see `docs/ARCHITECTURE.md`).

pub mod proto;

/// Version of the core crate (kept in sync with the application version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_workspace_release_line() {
        assert!(VERSION.starts_with("1."), "unexpected version {VERSION}");
    }
}
