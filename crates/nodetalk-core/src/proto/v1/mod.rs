//! Protocol v1 (NodeTalk 0.1.x). Frozen: must stay byte-compatible with
//! the Qt implementation in `legacy/qt/src/net` (git tag v1.0.0; golden
//! tests in `tests/proto_v1_golden.rs`).

mod discovery;
mod frame;
pub(crate) mod lenient;
mod message;

pub use discovery::{Announce, Datagram};
pub use frame::{Frame, FrameCodec, FrameKind, MAX_FRAME_PAYLOAD};
pub use message::{FileOffer, Hello, Message, TextAckStatus, Upgrade};

/// Protocol version number advertised by v1 peers.
pub const PROTO_VERSION: u32 = 1;

/// Encodes a JSON value the way Qt's `QJsonDocument::Compact` does:
/// compact, keys sorted, UTF-8 unescaped (serde_json's default map is a
/// `BTreeMap`, which yields the sorted order).
pub(crate) fn to_qt_json<T: serde::Serialize>(value: &T) -> Vec<u8> {
    let value = serde_json::to_value(value).expect("protocol types always serialize");
    serde_json::to_vec(&value).expect("JSON value always serializes")
}
