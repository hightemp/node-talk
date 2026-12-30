//! JSON control messages (PRD §7.1). Field names and defaults mirror the
//! 0.1.9 call sites in `legacy/qt/src/net/*.cpp` (git tag v1.0.0);
//! missing optional fields fall back to the same defaults Qt uses
//! (`toString()` → "", `toInt()` → 0).

use super::{PROTO_VERSION, lenient, to_qt_json};
use crate::proto::ProtoError;
use crate::proto::v2::share::{Conflict, ShareResult};
use serde::{Deserialize, Serialize};

fn default_proto() -> u32 {
    PROTO_VERSION
}

fn default_chunk_size() -> u32 {
    65_536
}

/// `upgrade` in a v2 hello (offered list) or hello_ack (chosen one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Upgrade {
    Offer(Vec<String>),
    Accept(String),
}

/// `hello` / `hello_ack` payload. The optional v2 fields
/// (docs/PROTOCOL.md §10.1) are omitted when unset, so a v1 hello is
/// byte-identical to 0.1.9's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    #[serde(default = "default_proto", deserialize_with = "lenient::u32")]
    pub proto: u32,
    pub peer_id: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub nick: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    pub proto_max: Option<u32>,
    /// Static X25519 public key, base64.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub pk: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub upgrade: Option<Upgrade>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub caps: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub platform: Option<String>,
}

/// `file_offer` payload. The optional v2 fields (docs/PROTOCOL.md §14.6)
/// are omitted when unset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOffer {
    pub xfer_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(deserialize_with = "lenient::u64")]
    pub size: u64,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default = "default_chunk_size", deserialize_with = "lenient::u32")]
    pub chunk_size: u32,
    #[serde(default, deserialize_with = "lenient::u64")]
    pub chunks: u64,
    /// v2 (`caption` cap).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub caption: Option<String>,
    /// v2 (`thumb` cap): base64 JPEG/WebP, ≤ 320 px, ≤ 32 KiB decoded.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pub thumb: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    pub width: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    pub height: Option<u32>,
}

/// `text_ack.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAckStatus {
    Delivered,
    Read,
    /// Any other status string (ignored by 0.1.9).
    #[serde(other)]
    Unknown,
}

/// A v1 JSON control message, tagged by its `"type"` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello(Hello),
    HelloAck(Hello),
    Bye {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Text {
        msg_id: String,
        #[serde(default, deserialize_with = "lenient::i64")]
        ts: i64,
        #[serde(default)]
        body: String,
        /// v2 (`reply` cap): `msg_id` of the quoted message.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        reply_to: Option<String>,
        /// v2 (`md` cap): `"plain"` or `"md"`.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        format: Option<String>,
        /// v2 (`queue` cap): sent from the offline queue.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        queued: Option<bool>,
    },
    TextAck {
        msg_id: String,
        status: TextAckStatus,
    },
    Typing {
        #[serde(default)]
        active: bool,
    },
    FileOffer(FileOffer),
    FileAccept {
        xfer_id: String,
        #[serde(default, deserialize_with = "lenient::u64")]
        resume_offset: u64,
    },
    FileReject {
        xfer_id: String,
        #[serde(default)]
        reason: String,
    },
    FileChunkReq {
        xfer_id: String,
        #[serde(deserialize_with = "lenient::u64")]
        index: u64,
    },
    FileChunkMeta {
        xfer_id: String,
        #[serde(deserialize_with = "lenient::u64")]
        index: u64,
        #[serde(deserialize_with = "lenient::u32")]
        size: u32,
    },
    FilePause {
        xfer_id: String,
    },
    FileResume {
        xfer_id: String,
    },
    FileComplete {
        xfer_id: String,
        #[serde(default)]
        ok: bool,
        #[serde(default)]
        sha256_ok: bool,
    },
    /// v2 (`edit` cap): the author changed a sent message.
    MsgEdit {
        msg_id: String,
        #[serde(default)]
        body: String,
        #[serde(default, deserialize_with = "lenient::i64")]
        edited_ts: i64,
    },
    /// v2 (`delete` cap): "delete for everyone" (`scope` is `"all"`).
    MsgDelete {
        msg_id: String,
        #[serde(default)]
        scope: String,
    },
    /// v2 (`react` cap): add or remove a reaction (`op`: `add`/`remove`).
    Reaction {
        msg_id: String,
        #[serde(default)]
        emoji: String,
        #[serde(default)]
        op: String,
    },
    /// v2 (`read_upto` cap): everything the receiver sent with `ts` up to
    /// this one has been read.
    ReadUpto {
        #[serde(deserialize_with = "lenient::i64")]
        ts: i64,
    },
    /// v2 (`profile` cap): the sender's display name changed.
    Profile {
        #[serde(default)]
        nick: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        avatar_hint: Option<String>,
    },
    /// v2 (`share` cap): the shares this peer may open.
    ShareList {
        req_id: String,
    },
    /// v2 (`share` cap): a page of a folder listing, sorted by name.
    ShareLs {
        req_id: String,
        share: String,
        path: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        offset: Option<u64>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt_u32"
        )]
        limit: Option<u32>,
    },
    /// v2 (`share` cap): one file or folder.
    ShareStat {
        req_id: String,
        share: String,
        path: String,
    },
    /// v2 (`share` cap): create a folder.
    ShareMkdir {
        req_id: String,
        share: String,
        path: String,
    },
    /// v2 (`share` cap): rename or move inside one share.
    ShareRename {
        req_id: String,
        share: String,
        path: String,
        to: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "lenient::opt"
        )]
        overwrite: Option<bool>,
    },
    /// v2 (`share` cap): delete a file or a folder with its contents.
    ShareDelete {
        req_id: String,
        share: String,
        path: String,
    },
    /// v2 (`share` cap): download; the owner then offers the file as
    /// `file_offer` with this `xfer_id`.
    ShareGet {
        req_id: String,
        share: String,
        path: String,
        xfer_id: String,
    },
    /// v2 (`share` cap): upload; after an `ok` result the asker sends
    /// `file_offer` with this `xfer_id`.
    SharePut {
        req_id: String,
        share: String,
        path: String,
        xfer_id: String,
        #[serde(default, deserialize_with = "lenient::u64")]
        size: u64,
        #[serde(default)]
        conflict: Conflict,
    },
    /// v2 (`share_thumb` cap): a thumbnail of a picture (needs the
    /// download right).
    ShareThumb {
        req_id: String,
        share: String,
        path: String,
    },
    /// v2 (`share` cap): the sender's shares or our rights in them may
    /// have changed (or it trusts us now); list them again (T-1511).
    ShareChanged {},
    /// v2 (`share` cap): the answer to any `share_*` request.
    ShareResult(ShareResult),
    /// v2 (`trusted` cap): the sender trusts us now; texts and file offers
    /// it dropped before may be sent again (T-1606).
    Trusted {},
    /// A message type this version does not know. Ignored, for forward
    /// compatibility (v2 peers may send new types).
    #[serde(other)]
    Unknown,
}

impl Message {
    /// Parses a JSON frame payload. Unknown fields are ignored.
    pub fn from_json(payload: &[u8]) -> Result<Self, ProtoError> {
        Ok(serde_json::from_slice(payload)?)
    }

    /// Serializes like 0.1.9: compact JSON with sorted keys.
    ///
    /// # Panics
    /// Never for well-formed messages; `Unknown` cannot be sent.
    pub fn to_json(&self) -> Vec<u8> {
        assert!(
            !matches!(self, Self::Unknown),
            "cannot encode an unknown message"
        );
        to_qt_json(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<Message, ProtoError> {
        Message::from_json(json.as_bytes())
    }

    #[test]
    fn v2_hello_fields_are_optional_and_lenient() {
        let v1 = parse(r#"{"type":"hello","peer_id":"p","proto":1}"#).unwrap();
        let Message::Hello(h) = v1 else { panic!() };
        assert_eq!(
            (h.pk, h.upgrade, h.caps, h.proto_max),
            (None, None, None, None)
        );

        let v2 = parse(
            r#"{"type":"hello","peer_id":"p","proto":1,"proto_max":2.0,"pk":"k","upgrade":["noise_xx"],"caps":["md"],"platform":"linux"}"#,
        )
        .unwrap();
        let Message::Hello(h) = v2 else { panic!() };
        assert_eq!(h.proto_max, Some(2));
        assert_eq!(h.upgrade, Some(Upgrade::Offer(vec!["noise_xx".into()])));
        assert_eq!(h.caps, Some(vec!["md".into()]));

        let ack = parse(r#"{"type":"hello_ack","peer_id":"p","upgrade":"noise_xx"}"#).unwrap();
        let Message::HelloAck(h) = ack else { panic!() };
        assert_eq!(h.upgrade, Some(Upgrade::Accept("noise_xx".into())));

        // Broken extensions read as absent instead of failing the hello.
        let odd = parse(r#"{"type":"hello","peer_id":"p","caps":"md","upgrade":7,"proto_max":-1}"#)
            .unwrap();
        let Message::Hello(h) = odd else { panic!() };
        assert_eq!((h.caps, h.upgrade, h.proto_max), (None, None, None));
    }

    #[test]
    fn unknown_types_are_tolerated() {
        assert_eq!(
            parse(r#"{"type":"future_feature","x":1}"#).unwrap(),
            Message::Unknown
        );
    }

    #[test]
    fn edits_and_deletes_parse() {
        assert_eq!(
            parse(r#"{"type":"msg_edit","msg_id":"m","body":"x","edited_ts":5.0}"#).unwrap(),
            Message::MsgEdit {
                msg_id: "m".into(),
                body: "x".into(),
                edited_ts: 5
            }
        );
        assert_eq!(
            parse(r#"{"type":"msg_delete","msg_id":"m","scope":"all"}"#).unwrap(),
            Message::MsgDelete {
                msg_id: "m".into(),
                scope: "all".into()
            }
        );
    }

    #[test]
    fn missing_type_and_malformed_json_are_errors() {
        assert!(matches!(
            parse(r#"{"msg_id":"m"}"#),
            Err(ProtoError::Json(_))
        ));
        assert!(matches!(parse("{not json"), Err(ProtoError::Json(_))));
        assert!(matches!(parse("[]"), Err(ProtoError::Json(_))));
    }

    #[test]
    fn required_ids_must_be_present() {
        assert!(parse(r#"{"type":"text","body":"hi"}"#).is_err());
        assert!(parse(r#"{"type":"file_pause"}"#).is_err());
        assert!(parse(r#"{"type":"hello","nick":"x"}"#).is_err());
    }

    #[test]
    fn integral_doubles_are_accepted_for_numbers() {
        let m = parse(r#"{"type":"file_accept","xfer_id":"x","resume_offset":1048576.0}"#).unwrap();
        assert_eq!(
            m,
            Message::FileAccept {
                xfer_id: "x".into(),
                resume_offset: 1_048_576
            }
        );
        let m = parse(r#"{"type":"text","msg_id":"m","ts":1.7369e9,"body":""}"#).unwrap();
        assert_eq!(
            m,
            Message::Text {
                msg_id: "m".into(),
                ts: 1_736_900_000,
                body: String::new(),
                reply_to: None,
                format: None,
                queued: None,
            }
        );
    }

    #[test]
    fn fractional_negative_or_overflowing_numbers_are_rejected() {
        assert!(parse(r#"{"type":"file_chunk_req","xfer_id":"x","index":1.5}"#).is_err());
        assert!(parse(r#"{"type":"file_chunk_req","xfer_id":"x","index":-1}"#).is_err());
        assert!(
            parse(r#"{"type":"file_chunk_meta","xfer_id":"x","index":1,"size":4294967296}"#)
                .is_err()
        );
        assert!(parse(r#"{"type":"file_chunk_req","xfer_id":"x","index":"1"}"#).is_err());
        assert!(parse(r#"{"type":"text","msg_id":"m","ts":1e30}"#).is_err());
        assert!(parse(r#"{"type":"text","msg_id":"m","ts":18446744073709551615}"#).is_err());
    }

    #[test]
    fn negative_timestamps_are_valid_integers() {
        let m = parse(r#"{"type":"text","msg_id":"m","ts":-5}"#).unwrap();
        assert_eq!(
            m,
            Message::Text {
                msg_id: "m".into(),
                ts: -5,
                body: String::new(),
                reply_to: None,
                format: None,
                queued: None,
            }
        );
    }

    #[test]
    fn optional_fields_fall_back_to_qt_defaults() {
        let m = parse(r#"{"type":"hello","peer_id":"p"}"#).unwrap();
        assert_eq!(
            m,
            Message::Hello(Hello {
                proto: 1,
                peer_id: "p".into(),
                fingerprint: String::new(),
                nick: String::new(),
                app_version: None,
                ..Hello::default()
            })
        );
        let m = parse(r#"{"type":"file_offer","xfer_id":"x","size":10}"#).unwrap();
        let Message::FileOffer(offer) = m else {
            panic!("expected offer")
        };
        assert_eq!((offer.chunk_size, offer.chunks), (65_536, 0));
        assert_eq!(
            parse(r#"{"type":"typing"}"#).unwrap(),
            Message::Typing { active: false }
        );
    }

    #[test]
    fn extra_fields_from_newer_peers_are_ignored() {
        let m = parse(
            r#"{"type":"hello","peer_id":"p","proto":1,"proto_max":2,"pk":"abc","caps":["noise"]}"#,
        )
        .unwrap();
        assert!(matches!(m, Message::Hello(h) if h.peer_id == "p"));
    }

    #[test]
    fn unknown_ack_status_is_tolerated() {
        let m = parse(r#"{"type":"text_ack","msg_id":"m","status":"seen"}"#).unwrap();
        assert_eq!(
            m,
            Message::TextAck {
                msg_id: "m".into(),
                status: TextAckStatus::Unknown
            }
        );
    }

    #[test]
    fn bye_with_reason_round_trips() {
        let m = Message::Bye {
            reason: Some("proto_unsupported".into()),
        };
        assert_eq!(
            m.to_json(),
            br#"{"reason":"proto_unsupported","type":"bye"}"#
        );
        assert_eq!(Message::from_json(&m.to_json()).unwrap(), m);
    }

    #[test]
    #[should_panic(expected = "cannot encode an unknown message")]
    fn unknown_cannot_be_encoded() {
        let _ = Message::Unknown.to_json();
    }
}
