//! Managed application state.

use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
use nodetalk_core::{CoreEvent, CorePaths};
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, Runtime};

pub struct AppState {
    pub node: NodeTalk,
}

impl AppState {
    /// Starts the core in `data_dir`, downloading into `downloads_dir`.
    pub async fn start(
        data_dir: &Path,
        downloads_dir: PathBuf,
        lan: bool,
    ) -> Result<Self, nodetalk_core::api::ApiError> {
        let config = NodeTalkConfig {
            lan_discovery: lan,
            ..NodeTalkConfig::new(CorePaths::new(data_dir, downloads_dir))
        };
        Ok(Self {
            node: NodeTalk::start(config).await?,
        })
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
