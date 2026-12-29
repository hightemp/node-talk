//! Core lifecycle and event bus (T-501). Long-lived components are tokio
//! tasks spawned through [`Core::spawn`]; they stop when the cancellation
//! token fires during [`Core::shutdown`].

use crate::{CoreError, CorePaths};
use serde::Serialize;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// Capacity of the event bus; slow subscribers observe `Lagged`.
const EVENT_BUS_CAPACITY: usize = 1024;

/// Runtime configuration (network settings etc. arrive with later tasks).
#[derive(Debug, Clone, Default)]
pub struct CoreConfig {}

/// Events published by the core. Grows as services are added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CoreEvent {
    /// Shutdown has begun; the bus closes right after.
    Stopping,
    /// Free-form diagnostic message.
    Log { message: String },
    /// A peer was added or its state/online status changed.
    PeerUpdated { peer: crate::peers::PeerView },
    /// A peer and its history were removed (T-801).
    PeerRemoved { peer_id: String },
    /// The user must decide whether to trust a peer (FR-I3, FR-I5).
    TrustRequested {
        peer: crate::peers::PeerView,
        reason: crate::peers::TrustReason,
    },
    /// A chat message was created, received or changed state.
    MessageUpserted { message: crate::model::Message },
    /// A message was deleted for this device only ("delete for me").
    MessageRemoved { peer_id: String, msg_id: String },
    /// Typing indicator from a peer (FR-C4).
    Typing { peer_id: String, active: bool },
    /// A file transfer changed state or progressed (throttled, ≤ 10 Hz).
    TransferUpdated { transfer: crate::model::Transfer },
    /// An entry was added to the event log.
    EventLogged { event: crate::model::Event },
    /// Another NodeTalk on the network uses our identity (T-1005);
    /// `address` is its `ip:port`. Repeats only after it went quiet.
    IdentityConflict { address: String },
    /// A peer changed something in one of our shares (FR-SH8): notify.
    /// `share` is the share's name; `to` the new path of a rename.
    ShareActivity {
        peer_id: String,
        op: crate::shares::ops::ShareOp,
        share: String,
        path: String,
        to: Option<String>,
    },
    /// A copy or move between two folders of this device progressed or
    /// ended (T-1510, ≤ 10 Hz while running).
    LocalJobUpdated { job: crate::localcopy::LocalJob },
    /// A peer says the shares it lets us open may have changed (it
    /// trusts us now, or edited them): list them again (T-1511).
    RemoteSharesChanged { peer_id: String },
    /// A newer version is available (T-1203; checks are scheduled).
    UpdateAvailable { offer: crate::update::UpdateOffer },
}

#[derive(Debug)]
struct Inner {
    paths: CorePaths,
    config: CoreConfig,
    events: Mutex<Option<broadcast::Sender<CoreEvent>>>,
    cancel: CancellationToken,
    tasks: TaskTracker,
}

/// Cheaply clonable handle to the running core.
#[derive(Debug, Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

fn ensure_dir(path: &std::path::Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(path).map_err(|source| CoreError::DataDir {
        path: path.to_path_buf(),
        source,
    })
}

impl Core {
    /// Prepares directories and starts the core services.
    pub async fn start(config: CoreConfig, paths: CorePaths) -> Result<Self, CoreError> {
        ensure_dir(paths.data_dir())?;
        ensure_dir(paths.downloads_dir())?;
        ensure_dir(&paths.logs_dir())?;
        let (tx, _) = broadcast::channel(EVENT_BUS_CAPACITY);
        let core = Self {
            inner: Arc::new(Inner {
                paths,
                config,
                events: Mutex::new(Some(tx)),
                cancel: CancellationToken::new(),
                tasks: TaskTracker::new(),
            }),
        };
        tracing::info!(data_dir = %core.inner.paths.data_dir().display(), "core started");
        Ok(core)
    }

    pub fn paths(&self) -> &CorePaths {
        &self.inner.paths
    }

    pub fn config(&self) -> &CoreConfig {
        &self.inner.config
    }

    pub fn is_running(&self) -> bool {
        !self.inner.cancel.is_cancelled()
    }

    /// Token that fires when shutdown starts; services select on it.
    pub fn cancellation(&self) -> CancellationToken {
        self.inner.cancel.clone()
    }

    /// Subscribes to core events. After shutdown the receiver is closed.
    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        let guard = self.inner.events.lock().expect("event bus lock");
        match guard.as_ref() {
            Some(tx) => tx.subscribe(),
            None => broadcast::channel(1).1,
        }
    }

    /// Publishes an event to all current subscribers (no-op when stopped).
    pub fn emit(&self, event: CoreEvent) {
        if let Some(tx) = self.inner.events.lock().expect("event bus lock").as_ref() {
            // An error only means there are no subscribers right now.
            let _ = tx.send(event);
        }
    }

    /// Spawns a service task tracked for shutdown.
    pub fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.inner.tasks.spawn(fut);
    }

    /// Stops all services, waits for them, then closes the event bus.
    /// Safe to call more than once.
    pub async fn shutdown(&self) {
        if self.inner.cancel.is_cancelled() {
            self.inner.tasks.wait().await;
            return;
        }
        tracing::info!("core stopping");
        self.emit(CoreEvent::Stopping);
        self.inner.cancel.cancel();
        self.inner.tasks.close();
        self.inner.tasks.wait().await;
        self.inner.events.lock().expect("event bus lock").take();
        tracing::info!("core stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn shutdown_cancels_and_waits_for_spawned_tasks() {
        let dir = std::env::temp_dir().join(format!("nt-core-unit-{}", std::process::id()));
        let core = Core::start(
            CoreConfig::default(),
            CorePaths::new(dir.join("d"), dir.join("dl")),
        )
        .await
        .unwrap();
        let finished = Arc::new(AtomicBool::new(false));
        let (token, flag) = (core.cancellation(), finished.clone());
        core.spawn(async move {
            token.cancelled().await;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            flag.store(true, Ordering::SeqCst);
        });
        core.shutdown().await;
        assert!(
            finished.load(Ordering::SeqCst),
            "shutdown must wait for tasks"
        );
        core.emit(CoreEvent::Log {
            message: "after stop".into(),
        }); // no panic
        let _ = std::fs::remove_dir_all(dir);
    }
}
