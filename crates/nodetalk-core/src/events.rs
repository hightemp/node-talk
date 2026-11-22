//! Event log (T-511, FR-N5): one place that persists user-visible events
//! and publishes them on the core bus. Kind names match 0.1.x.

use crate::clock::SharedClock;
use crate::model::{Event, EventLevel};
use crate::store::{Store, repo};
use crate::{Core, CoreEvent};

macro_rules! kinds {
    ($($variant:ident = $name:literal),+ $(,)?) => {
        /// Kinds of logged events.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum EventKind { $($variant),+ }

        impl EventKind {
            pub const ALL: &'static [EventKind] = &[$(EventKind::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(EventKind::$variant => $name),+ }
            }

            pub fn from_str_opt(s: &str) -> Option<Self> {
                match s { $($name => Some(EventKind::$variant),)+ _ => None }
            }
        }
    };
}

kinds! {
    PeerDiscovered = "peer_discovered",
    PeerLost = "peer_lost",
    TrustAccepted = "trust_accepted",
    KeyChanged = "key_changed",
    ProtoUpgraded = "proto_upgraded",
    DowngradeRejected = "downgrade_rejected",
    FileOffered = "file_offered",
    FileAccepted = "file_accepted",
    FileRejected = "file_rejected",
    FilePaused = "file_paused",
    FileResumed = "file_resumed",
    FileFailed = "file_failed",
    FileCompleted = "file_completed",
    QueueFlushed = "queue_flushed",
    ImportDone = "import_done",
}

/// Clonable logger shared by the services.
#[derive(Debug, Clone)]
pub struct EventLog {
    core: Core,
    store: Store,
    clock: SharedClock,
}

impl EventLog {
    pub fn new(core: Core, store: Store, clock: SharedClock) -> Self {
        Self { core, store, clock }
    }

    /// Persists the event and publishes it with its database id. Storage
    /// failures are logged, never propagated: the event log must not break
    /// the operation being logged.
    pub async fn log(
        &self,
        level: EventLevel,
        kind: EventKind,
        peer_id: Option<&str>,
        text: Option<String>,
    ) {
        let mut event = Event {
            id: 0,
            ts: self.clock.now_secs(),
            level,
            kind: kind.as_str().to_owned(),
            peer_id: peer_id.map(str::to_owned),
            text,
        };
        let row = event.clone();
        match self
            .store
            .call(move |c| repo::events::insert(c, &row))
            .await
        {
            Ok(id) => {
                event.id = id;
                self.core.emit(CoreEvent::EventLogged { event });
            }
            Err(e) => tracing::warn!(error = %e, kind = kind.as_str(), "failed to log event"),
        }
    }
}
