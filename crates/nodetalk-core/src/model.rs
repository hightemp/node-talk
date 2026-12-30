//! Domain types persisted by the store and exposed through the core API.
//! Integer codes match the 0.1.9 schema (PRD §8).

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::Serialize;

macro_rules! int_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $code:expr),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "specta", derive(specta::Type))]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            #[default]
            $($(#[$vm])* $variant = $code),+
        }

        impl $name {
            pub fn code(self) -> i64 {
                self as i64
            }

            pub fn from_code(code: i64) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(ToSqlOutput::from(self.code()))
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                let code = value.as_i64()?;
                Self::from_code(code).ok_or(FromSqlError::OutOfRange(code))
            }
        }
    };
}

int_enum!(
    /// Local trust decision about a peer.
    Trust { Unknown = 0, Trusted = 1, Blocked = 2 }
);
int_enum!(
    /// Direction of a message or transfer relative to this device.
    Direction { Outgoing = 0, Incoming = 1 }
);
int_enum!(
    /// Message delivery state (`Queued` added in schema v2).
    MessageStatus { Sending = 0, Sent = 1, Delivered = 2, Read = 3, Failed = 4, Queued = 5 }
);
int_enum!(MessageKind { Text = 0, File = 1 });
int_enum!(MessageFormat { Plain = 0, Markdown = 1 });
int_enum!(TransferState { Pending = 0, Active = 1, Paused = 2, Done = 3, Failed = 4, Cancelled = 5 });
int_enum!(EventLevel { Info = 0, Warn = 1, Error = 2 });

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Peer {
    pub id: String,
    pub fingerprint: String,
    pub nickname: String,
    pub display_name: Option<String>,
    pub trust: Trust,
    pub last_ip: Option<String>,
    pub last_port: Option<u16>,
    pub last_seen: Option<i64>,
    pub created_at: i64,
    pub pubkey: Option<String>,
    pub proto_max: u32,
    pub caps: Vec<String>,
    pub platform: Option<String>,
    pub app_version: Option<String>,
    pub pinned: bool,
    pub muted: bool,
    pub allow_downgrade: bool,
}

impl Default for Peer {
    fn default() -> Self {
        Self {
            id: String::new(),
            fingerprint: String::new(),
            nickname: String::new(),
            display_name: None,
            trust: Trust::Unknown,
            last_ip: None,
            last_port: None,
            last_seen: None,
            created_at: 0,
            pubkey: None,
            proto_max: 1,
            caps: Vec::new(),
            platform: None,
            app_version: None,
            pinned: false,
            muted: false,
            allow_downgrade: false,
        }
    }
}

impl Peer {
    /// Local display name if set, otherwise the remote nickname (FR-I8).
    pub fn shown_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.nickname)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Message {
    pub id: String,
    pub peer_id: String,
    pub direction: Direction,
    pub body: String,
    pub ts: i64,
    pub status: MessageStatus,
    pub kind: MessageKind,
    pub format: MessageFormat,
    pub reply_to: Option<String>,
    pub edited_at: Option<i64>,
    pub deleted_at: Option<i64>,
    /// Reactions on this message, oldest first (T-907); filled when the
    /// message is read with [`crate::store::repo::messages`] queries.
    pub reactions: Vec<Reaction>,
}

fn has_bytes<S: serde::Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_bool(v.is_some())
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Transfer {
    pub id: String,
    pub message_id: Option<String>,
    pub peer_id: String,
    pub direction: Direction,
    pub file_name: String,
    pub file_size: u64,
    pub mime: Option<String>,
    pub sha256: Option<String>,
    pub local_path: String,
    pub bytes_done: u64,
    pub state: TransferState,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub caption: Option<String>,
    /// JPEG thumbnail (T-909). Sent to the UI only as `has_thumb`; the
    /// bytes come from `transfer_thumb` so progress events stay small.
    #[serde(rename = "has_thumb", serialize_with = "has_bytes")]
    #[cfg_attr(feature = "specta", specta(type = bool))]
    pub thumb: Option<Vec<u8>>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Chunk size negotiated in the offer (needed to resume).
    pub chunk_size: Option<u32>,
    /// The shared folder this file goes to or comes from (M15); `None`
    /// for chat files, which have a chat item instead.
    pub share_id: Option<String>,
    /// Its path inside that share.
    pub share_path: Option<String>,
    /// The share is ours (a peer downloads from or uploads to it).
    pub share_mine: bool,
    /// An existing file at the target is replaced, not kept beside.
    pub share_replace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Event {
    pub id: i64,
    pub ts: i64,
    pub level: EventLevel,
    pub kind: String,
    pub peer_id: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Reaction {
    pub msg_id: String,
    /// `"self"` or the reacting peer's id.
    pub author: String,
    pub emoji: String,
    pub ts: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Draft {
    pub peer_id: String,
    pub body: String,
    pub reply_to: Option<String>,
    pub updated_at: i64,
}

/// Which events to export (T-808); `None` fields match everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EventFilter {
    pub kind: Option<String>,
    pub peer_id: Option<String>,
    pub level: Option<EventLevel>,
}

/// File format of an event log export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Json,
}

/// A file on this device, described for the pre-send preview (T-806).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LocalFile {
    pub path: String,
    pub name: String,
    pub size: u64,
}

/// LAN discovery state (T-814: "discovery down" banner).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DiscoveryStatus {
    Active,
    /// Turned off for this run (`NODETALK_NO_LAN`, tests).
    Disabled,
    /// The sockets could not be opened; manual add still works.
    Failed {
        error: String,
    },
}

/// Network and storage health for empty/error states and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NetworkStatus {
    pub discovery: DiscoveryStatus,
    /// TCP port this node listens on.
    pub tcp_port: u16,
    /// Own non-loopback IPv4 addresses (to give to a peer for "add by IP"),
    /// without those of virtual bridges.
    pub addresses: Vec<String>,
    /// Addresses of virtual bridges (Docker, libvirt, VirtualBox, VMware,
    /// WSL…): rarely the one a peer can reach (T-1609).
    pub other_addresses: Vec<String>,
    /// Effective downloads folder.
    pub downloads_dir: String,
    /// The folder exists (or can be created) and accepts new files.
    pub downloads_writable: bool,
    /// `ip:port` of other NodeTalk copies using our identity (T-1005).
    pub identity_conflicts: Vec<String>,
    /// On Wi-Fi or Ethernet, as the OS reports it; `None` where the shell
    /// does not know (desktop). Filled in by the Android shell (T-1102).
    pub local_network: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_unknown_codes_are_rejected() {
        for s in [
            MessageStatus::Sending,
            MessageStatus::Read,
            MessageStatus::Queued,
        ] {
            assert_eq!(MessageStatus::from_code(s.code()), Some(s));
        }
        assert_eq!(Trust::from_code(3), None);
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let bad: rusqlite::Result<TransferState> = conn.query_row("SELECT 9", [], |r| r.get(0));
        assert!(bad.is_err());
        let ok: TransferState = conn.query_row("SELECT 2", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, TransferState::Paused);
    }

    #[test]
    fn enums_serialize_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&TransferState::Cancelled).unwrap(),
            "\"cancelled\""
        );
        assert_eq!(
            serde_json::to_string(&EventLevel::Warn).unwrap(),
            "\"warn\""
        );
    }
}
