//! Event log (T-511, FR-N5): one place that persists user-visible events
//! and publishes them on the core bus. Kind names match 0.1.x.

use crate::clock::SharedClock;
use crate::model::{Event, EventLevel};
use crate::store::{Store, repo};
use crate::{Core, CoreEvent};
use std::collections::HashMap;
use std::fmt::Write as _;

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
    IdentityConflict = "identity_conflict",
    // Shared folders (PRD FR-SH8): what peers did in our shares.
    ShareBrowse = "share_browse",
    ShareMkdir = "share_mkdir",
    ShareRename = "share_rename",
    ShareDelete = "share_delete",
    ShareDenied = "share_denied",
    ShareDownload = "share_download",
    ShareUpload = "share_upload",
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

// ------------------------------------------------------------- export

/// `2026-11-24T17:05:09Z` for a Unix timestamp (UTC, no time crate).
pub fn iso8601_utc(ts: i64) -> String {
    let (days, secs) = (ts.div_euclid(86_400), ts.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

fn csv_field(out: &mut String, v: &str) {
    if v.contains([',', '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&v.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(v);
    }
}

fn level_str(l: EventLevel) -> &'static str {
    match l {
        EventLevel::Info => "info",
        EventLevel::Warn => "warn",
        EventLevel::Error => "error",
    }
}

/// CSV with a header row, oldest first; `names` maps peer ids to names.
pub fn export_csv(events: &[Event], names: &HashMap<String, String>) -> String {
    let mut out = String::from("time,level,kind,peer_id,peer,text\r\n");
    for e in events {
        let peer = e.peer_id.as_deref().unwrap_or("");
        for (i, v) in [
            iso8601_utc(e.ts).as_str(),
            level_str(e.level),
            &e.kind,
            peer,
            names.get(peer).map(String::as_str).unwrap_or(""),
            e.text.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                out.push(',');
            }
            csv_field(&mut out, v);
        }
        out.push_str("\r\n");
    }
    out
}

/// A JSON array of events, oldest first, with ISO times and peer names.
pub fn export_json(events: &[Event], names: &HashMap<String, String>) -> String {
    let rows: Vec<_> = events
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "time": iso8601_utc(e.ts),
                "level": level_str(e.level),
                "kind": e.kind,
                "peer_id": e.peer_id,
                "peer": e.peer_id.as_ref().and_then(|p| names.get(p)),
                "text": e.text,
            })
        })
        .collect();
    let mut out = serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".into());
    let _ = writeln!(out);
    out
}

#[cfg(test)]
mod export_tests {
    use super::*;

    fn ev(id: i64, ts: i64, peer: Option<&str>, text: Option<&str>) -> Event {
        Event {
            id,
            ts,
            level: EventLevel::Warn,
            kind: "file_failed".into(),
            peer_id: peer.map(Into::into),
            text: text.map(Into::into),
        }
    }

    #[test]
    fn iso_times_cover_epoch_leap_days_and_today() {
        assert_eq!(iso8601_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso8601_utc(1_795_535_109), "2026-11-24T15:45:09Z");
        assert_eq!(iso8601_utc(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn csv_quotes_what_needs_quoting() {
        let names = HashMap::from([("p1".to_string(), "Алиса, ноут".to_string())]);
        let csv = export_csv(
            &[
                ev(1, 0, Some("p1"), Some("said \"hi\"\nthen left")),
                ev(2, 60, None, None),
            ],
            &names,
        );
        assert_eq!(
            csv,
            "time,level,kind,peer_id,peer,text\r\n\
             1970-01-01T00:00:00Z,warn,file_failed,p1,\"Алиса, ноут\",\"said \"\"hi\"\"\nthen left\"\r\n\
             1970-01-01T00:01:00Z,warn,file_failed,,,\r\n"
        );
    }

    #[test]
    fn json_is_an_array_with_names() {
        let names = HashMap::from([("p1".to_string(), "Alice".to_string())]);
        let json = export_json(&[ev(7, 0, Some("p1"), Some("x"))], &names);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v[0]["time"], "1970-01-01T00:00:00Z");
        assert_eq!(v[0]["peer"], "Alice");
        assert_eq!(v[0]["level"], "warn");
        assert_eq!(v[0]["id"], 7);
    }
}
