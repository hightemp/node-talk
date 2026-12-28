//! NodeTalk core.
//!
//! Network discovery, peer sessions, wire protocol, storage and file
//! transfer. This crate has no Tauri dependency so it can be tested
//! headless and reused by `nodetalk-cli` (see `docs/ARCHITECTURE.md`).

pub mod api;
pub mod chat;
pub mod clock;
mod core;
pub mod discovery;
mod error;
pub mod events;
pub mod identity;
pub mod import;
pub mod localcopy;
pub mod logging;
pub mod model;
pub mod net;
mod paths;
pub mod peers;
pub mod proto;
pub mod shares;
pub mod store;
pub mod thumbs;
pub mod transfers;
pub mod update;

pub use crate::core::{Core, CoreConfig, CoreEvent};
pub use error::CoreError;
pub use paths::CorePaths;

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
