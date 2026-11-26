//! TCP framing: `[u32 BE payload length][u8 kind][payload]`.
//!
//! Note: the length covers the payload only, not the kind byte (as in
//! 0.1.9 `Protocol.cpp`; `docs/PROTOCOL.md` was wrong about this).

use super::Message;
use crate::proto::ProtoError;
use bytes::{Buf, BufMut, Bytes, BytesMut};
use tokio_util::codec::{Decoder, Encoder};

/// Hard cap on a frame payload (1 MiB), enforced on both encode and decode.
pub const MAX_FRAME_PAYLOAD: usize = 1024 * 1024;

const HEADER_LEN: usize = 5;

/// Frame kind byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    /// `0x01`: UTF-8 JSON control message.
    Json,
    /// `0x02`: raw binary chunk (file transfer body).
    Binary,
    /// Any other byte. 0.1.9 accepts and ignores these; the session decides.
    Other(u8),
}

impl FrameKind {
    fn from_byte(b: u8) -> Self {
        match b {
            0x01 => Self::Json,
            0x02 => Self::Binary,
            other => Self::Other(other),
        }
    }

    /// The kind byte on the wire.
    pub fn byte(self) -> u8 {
        self.to_byte()
    }

    /// Kind for a wire byte (v2 uses `0x03` and `0x04`).
    pub fn of(byte: u8) -> Self {
        Self::from_byte(byte)
    }

    fn to_byte(self) -> u8 {
        match self {
            Self::Json => 0x01,
            Self::Binary => 0x02,
            Self::Other(b) => b,
        }
    }
}

/// One decoded frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub payload: Bytes,
}

impl Frame {
    /// JSON frame carrying `msg`, encoded exactly like 0.1.9.
    pub fn json(msg: &Message) -> Result<Self, ProtoError> {
        Self::checked(FrameKind::Json, Bytes::from(msg.to_json()))
    }

    /// Binary frame (file chunk body).
    pub fn binary(payload: Bytes) -> Self {
        Self {
            kind: FrameKind::Binary,
            payload,
        }
    }

    fn checked(kind: FrameKind, payload: Bytes) -> Result<Self, ProtoError> {
        if payload.len() > MAX_FRAME_PAYLOAD {
            return Err(ProtoError::FrameTooLarge(payload.len()));
        }
        Ok(Self { kind, payload })
    }
}

/// `tokio_util` codec for v1 frames.
#[derive(Debug, Default, Clone, Copy)]
pub struct FrameCodec;

impl Decoder for FrameCodec {
    type Item = Frame;
    type Error = ProtoError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Frame>, ProtoError> {
        if src.len() < HEADER_LEN {
            return Ok(None);
        }
        let len = u32::from_be_bytes([src[0], src[1], src[2], src[3]]) as usize;
        if len > MAX_FRAME_PAYLOAD {
            return Err(ProtoError::FrameTooLarge(len));
        }
        if src.len() < HEADER_LEN + len {
            src.reserve(HEADER_LEN + len - src.len());
            return Ok(None);
        }
        let kind = FrameKind::from_byte(src[4]);
        src.advance(HEADER_LEN);
        let payload = src.split_to(len).freeze();
        Ok(Some(Frame { kind, payload }))
    }
}

impl Encoder<Frame> for FrameCodec {
    type Error = ProtoError;

    fn encode(&mut self, frame: Frame, dst: &mut BytesMut) -> Result<(), ProtoError> {
        let len = frame.payload.len();
        if len > MAX_FRAME_PAYLOAD {
            return Err(ProtoError::FrameTooLarge(len));
        }
        dst.reserve(HEADER_LEN + len);
        #[allow(clippy::cast_possible_truncation)] // len <= 1 MiB
        dst.put_u32(len as u32);
        dst.put_u8(frame.kind.to_byte());
        dst.extend_from_slice(&frame.payload);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(len: u32, kind: u8) -> Vec<u8> {
        let mut v = len.to_be_bytes().to_vec();
        v.push(kind);
        v
    }

    #[test]
    fn waits_for_a_complete_header_and_payload() {
        let mut codec = FrameCodec;
        let mut buf = BytesMut::from(&[0u8, 0, 0][..]);
        assert!(codec.decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), 3, "partial header must not be consumed");

        let mut bytes = header(4, 0x01);
        bytes.extend_from_slice(b"{}");
        let mut buf = BytesMut::from(&bytes[..]);
        assert!(codec.decode(&mut buf).unwrap().is_none());
        buf.extend_from_slice(b"  ");
        let frame = codec.decode(&mut buf).unwrap().unwrap();
        assert_eq!(&frame.payload[..], b"{}  ");
        assert!(buf.is_empty());
    }

    #[test]
    fn decodes_back_to_back_frames() {
        let mut bytes = header(1, 0x02);
        bytes.push(0xaa);
        bytes.extend(header(2, 0x01));
        bytes.extend_from_slice(b"{}");
        let mut buf = BytesMut::from(&bytes[..]);
        let mut codec = FrameCodec;
        let a = codec.decode(&mut buf).unwrap().unwrap();
        let b = codec.decode(&mut buf).unwrap().unwrap();
        assert_eq!((a.kind, &a.payload[..]), (FrameKind::Binary, &[0xaa][..]));
        assert_eq!((b.kind, &b.payload[..]), (FrameKind::Json, &b"{}"[..]));
        assert!(codec.decode(&mut buf).unwrap().is_none());
    }

    #[test]
    fn empty_payload_and_unknown_kind_are_accepted() {
        let mut buf = BytesMut::from(&header(0, 0x07)[..]);
        let frame = FrameCodec.decode(&mut buf).unwrap().unwrap();
        assert_eq!(frame.kind, FrameKind::Other(7));
        assert!(frame.payload.is_empty());
    }

    #[test]
    fn rejects_oversized_frames_from_the_header_alone() {
        let mut buf = BytesMut::from(&header(MAX_FRAME_PAYLOAD as u32 + 1, 0x02)[..]);
        assert!(matches!(
            FrameCodec.decode(&mut buf),
            Err(ProtoError::FrameTooLarge(n)) if n == MAX_FRAME_PAYLOAD + 1
        ));
    }

    #[test]
    fn accepts_exactly_the_maximum_payload() {
        let mut bytes = header(MAX_FRAME_PAYLOAD as u32, 0x02);
        bytes.resize(HEADER_LEN + MAX_FRAME_PAYLOAD, 0);
        let mut buf = BytesMut::from(&bytes[..]);
        let frame = FrameCodec.decode(&mut buf).unwrap().unwrap();
        assert_eq!(frame.payload.len(), MAX_FRAME_PAYLOAD);
    }

    #[test]
    fn encode_rejects_oversized_payloads() {
        let frame = Frame::binary(Bytes::from(vec![0; MAX_FRAME_PAYLOAD + 1]));
        let mut out = BytesMut::new();
        assert!(matches!(
            FrameCodec.encode(frame, &mut out),
            Err(ProtoError::FrameTooLarge(_))
        ));
        assert!(out.is_empty());
    }

    #[test]
    fn json_constructor_rejects_oversized_messages() {
        let msg = Message::Text {
            msg_id: "m".into(),
            ts: 0,
            body: "x".repeat(MAX_FRAME_PAYLOAD),
            reply_to: None,
            format: None,
            queued: None,
        };
        assert!(matches!(
            Frame::json(&msg),
            Err(ProtoError::FrameTooLarge(_))
        ));
    }

    #[test]
    fn other_kind_round_trips() {
        let mut out = BytesMut::new();
        FrameCodec
            .encode(
                Frame {
                    kind: FrameKind::Other(9),
                    payload: Bytes::from_static(b"z"),
                },
                &mut out,
            )
            .unwrap();
        assert_eq!(&out[..], &[0, 0, 0, 1, 9, b'z']);
    }
}
