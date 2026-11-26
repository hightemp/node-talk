//! Discovery datagrams (UDP broadcast + multicast): raw compact JSON, no
//! framing. A `bye` is an `announce` with `"subtype":"bye"` (0.1.9).

use super::{PROTO_VERSION, lenient, to_qt_json};
use crate::proto::ProtoError;
use serde::{Deserialize, Serialize};

const ANNOUNCE: &str = "announce";
const BYE: &str = "bye";

/// Periodic presence announcement. The optional v2 fields
/// (docs/PROTOCOL.md §9) are omitted when unset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Announce {
    pub proto: u32,
    pub peer_id: String,
    pub fingerprint: String,
    pub nick: String,
    pub tcp_port: u16,
    pub ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proto_max: Option<u32>,
    /// Static public key (a hint: only the handshake proves it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pk: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps: Option<Vec<String>>,
}

/// A parsed discovery datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Datagram {
    Announce(Announce),
    Bye { peer_id: String },
}

#[derive(Serialize, Deserialize)]
struct Wire {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subtype: Option<String>,
    #[serde(default)]
    peer_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "opt_u32"
    )]
    proto: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nick: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "opt_u64"
    )]
    tcp_port: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "opt_i64"
    )]
    ts: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app_version: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt_u32"
    )]
    proto_max: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    pk: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    platform: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::opt"
    )]
    caps: Option<Vec<String>>,
}

fn opt_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    lenient::u32(d).map(Some)
}
fn opt_u64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    lenient::u64(d).map(Some)
}
fn opt_i64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    lenient::i64(d).map(Some)
}

impl Datagram {
    /// Parses a datagram, applying the same validity rules as 0.1.9:
    /// non-empty `peer_id`; announces need a fingerprint and a TCP port.
    pub fn parse(bytes: &[u8]) -> Result<Self, ProtoError> {
        let w: Wire = serde_json::from_slice(bytes)?;
        if w.kind != ANNOUNCE {
            return Err(ProtoError::Datagram("not an announce"));
        }
        if w.peer_id.is_empty() {
            return Err(ProtoError::Datagram("missing peer_id"));
        }
        if w.subtype.as_deref() == Some(BYE) {
            return Ok(Self::Bye { peer_id: w.peer_id });
        }
        let fingerprint = w.fingerprint.filter(|f| !f.is_empty());
        let fingerprint = fingerprint.ok_or(ProtoError::Datagram("missing fingerprint"))?;
        let tcp_port = w
            .tcp_port
            .filter(|p| *p != 0)
            .and_then(|p| u16::try_from(p).ok())
            .ok_or(ProtoError::Datagram("invalid tcp_port"))?;
        Ok(Self::Announce(Announce {
            proto: w.proto.unwrap_or(PROTO_VERSION),
            peer_id: w.peer_id,
            fingerprint,
            nick: w.nick.unwrap_or_default(),
            tcp_port,
            ts: w.ts.unwrap_or(0),
            app_version: w.app_version,
            proto_max: w.proto_max,
            pk: w.pk,
            platform: w.platform,
            caps: w.caps,
        }))
    }

    /// Serializes like 0.1.9 (compact JSON, sorted keys).
    pub fn to_bytes(&self) -> Vec<u8> {
        let wire = match self {
            Self::Announce(a) => Wire {
                kind: ANNOUNCE.into(),
                subtype: None,
                peer_id: a.peer_id.clone(),
                proto: Some(a.proto),
                fingerprint: Some(a.fingerprint.clone()),
                nick: Some(a.nick.clone()),
                tcp_port: Some(u64::from(a.tcp_port)),
                ts: Some(a.ts),
                app_version: a.app_version.clone(),
                proto_max: a.proto_max,
                pk: a.pk.clone(),
                platform: a.platform.clone(),
                caps: a.caps.clone(),
            },
            Self::Bye { peer_id } => Wire {
                kind: ANNOUNCE.into(),
                subtype: Some(BYE.into()),
                peer_id: peer_id.clone(),
                proto: None,
                fingerprint: None,
                nick: None,
                tcp_port: None,
                ts: None,
                app_version: None,
                proto_max: None,
                pk: None,
                platform: None,
                caps: None,
            },
        };
        to_qt_json(&wire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<Datagram, ProtoError> {
        Datagram::parse(json.as_bytes())
    }

    #[test]
    fn rejects_what_0_1_9_drops() {
        assert!(parse(r#"{"type":"hello","peer_id":"p"}"#).is_err());
        assert!(parse(r#"{"type":"announce","fingerprint":"f","tcp_port":1}"#).is_err());
        assert!(parse(r#"{"type":"announce","peer_id":"p","tcp_port":1}"#).is_err());
        assert!(
            parse(r#"{"type":"announce","peer_id":"p","fingerprint":"","tcp_port":1}"#).is_err()
        );
        assert!(
            parse(r#"{"type":"announce","peer_id":"p","fingerprint":"f","tcp_port":0}"#).is_err()
        );
        assert!(
            parse(r#"{"type":"announce","peer_id":"p","fingerprint":"f","tcp_port":70000}"#)
                .is_err()
        );
        assert!(parse("garbage").is_err());
    }

    #[test]
    fn minimal_announce_gets_defaults() {
        let d = parse(r#"{"type":"announce","peer_id":"p","fingerprint":"f","tcp_port":45823}"#)
            .unwrap();
        assert_eq!(
            d,
            Datagram::Announce(Announce {
                proto: 1,
                peer_id: "p".into(),
                fingerprint: "f".into(),
                tcp_port: 45_823,
                ..Announce::default()
            })
        );
    }

    #[test]
    fn v2_fields_are_read_leniently() {
        let d = parse(
            r#"{"type":"announce","peer_id":"p","fingerprint":"f","tcp_port":1,"proto_max":2,"pk":"k","platform":"android","caps":["reply","md"]}"#,
        )
        .unwrap();
        let Datagram::Announce(a) = d else { panic!() };
        assert_eq!(a.proto_max, Some(2));
        assert_eq!(a.pk.as_deref(), Some("k"));
        assert_eq!(a.caps, Some(vec!["reply".into(), "md".into()]));
        let odd =
            parse(r#"{"type":"announce","peer_id":"p","fingerprint":"f","tcp_port":1,"caps":5}"#)
                .unwrap();
        let Datagram::Announce(a) = odd else { panic!() };
        assert_eq!(a.caps, None, "a broken extension reads as absent");
    }

    #[test]
    fn bye_needs_only_a_peer_id() {
        assert_eq!(
            parse(r#"{"type":"announce","subtype":"bye","peer_id":"p"}"#).unwrap(),
            Datagram::Bye {
                peer_id: "p".into()
            }
        );
    }
}
