//! Managed application state.

use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::{CoreEvent, CorePaths};
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, Runtime};

pub struct AppState {
    pub node: NodeTalk,
}

impl AppState {
    /// Starts the core in `data_dir`, downloading into `downloads_dir`;
    /// `legacy_db` lists where 0.1.x data may be (see [`legacy_candidates`]).
    pub async fn start(
        data_dir: &Path,
        downloads_dir: PathBuf,
        lan: bool,
        legacy_db: Vec<PathBuf>,
        updates: Option<nodetalk_core::api::UpdateConfig>,
    ) -> Result<Self, nodetalk_core::api::ApiError> {
        let config = NodeTalkConfig {
            lan_discovery: lan,
            legacy_db,
            updates,
            ..NodeTalkConfig::new(CorePaths::new(data_dir, downloads_dir))
        };
        Ok(Self {
            node: NodeTalk::start(config).await?,
        })
    }
}

/// Where NodeTalk 0.1.x may have left its database; the first one found
/// is copied in on the first start (T-1001). `NODETALK_NO_IMPORT` turns
/// this off for local runs.
#[cfg(not(test))]
pub fn legacy_candidates() -> Vec<PathBuf> {
    if std::env::var_os("NODETALK_NO_IMPORT").is_some() {
        return Vec::new();
    }
    use nodetalk_core::import;
    import::candidates(std::env::consts::OS, &import::LegacyRoots::from_env())
}

/// The update signing key compiled into the app (T-1203, FR-UP3).
#[cfg_attr(test, allow(dead_code))]
pub const UPDATER_PUBKEY: &str = include_str!("../updater.pub");

/// The update service for this build. `NODETALK_NO_UPDATES` keeps local
/// runs from checking on a schedule ("Check now" still works).
#[cfg(not(test))]
pub fn update_config() -> nodetalk_core::api::UpdateConfig {
    nodetalk_core::api::UpdateConfig {
        base_url: nodetalk_core::update::DEFAULT_BASE_URL.to_owned(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        pubkeys: vec![UPDATER_PUBKEY.trim().to_owned()],
        allow_http: false,
        schedule: std::env::var_os("NODETALK_NO_UPDATES").is_none(),
    }
}

/// The single typed event carrying every core event to the UI.
#[derive(Debug, Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct CoreEventPayload(pub CoreEvent);

/// Forwards core events to all windows until the core stops.
#[cfg_attr(test, allow(dead_code))]
pub fn spawn_event_bridge<R: Runtime, E: Emitter<R> + Manager<R> + Send + 'static>(
    emitter: E,
    state: &AppState,
) {
    let mut rx = state.node.subscribe();
    tauri::async_runtime::spawn(async move {
        use tauri_specta::Event as _;
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if let Err(e) = CoreEventPayload(event).emit(&emitter) {
                        tracing::warn!(error = %e, "failed to emit core event");
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(skipped = n, "UI event bridge lagged");
                }
                Err(_) => break,
            }
        }
    });
}
