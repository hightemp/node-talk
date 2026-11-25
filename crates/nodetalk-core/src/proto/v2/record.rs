//! The `0x04` record layer: v1-format inner frames (up to 4 MiB) form a
//! plaintext stream that is cut into records of at most 65 519 bytes, each
//! sealed as one Noise transport message.

use super::{KIND_RECORD, MAX_INNER_FRAME, MAX_NOISE_MESSAGE, MAX_RECORD_PLAINTEXT};
use crate::proto::ProtoError;
use crate::proto::v1::{Frame, FrameKind};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use snow::StatelessTransportState;
use std::sync::Arc;

const HEADER_LEN: usize = 5;

/// An inner frame in the §2 format: `u32 BE len | kind | payload`.
pub fn encode_inner(frame: &Frame, dst: &mut BytesMut) -> Result<(), ProtoError> {
    let len = frame.payload.len();
    if len > MAX_INNER_FRAME {
        return Err(ProtoError::InnerFrameTooLarge(len));
    }
    dst.reserve(HEADER_LEN + len);
    #[allow(clippy::cast_possible_truncation)] // len <= 4 MiB
    dst.put_u32(len as u32);
    dst.put_u8(frame.kind.byte());
    dst.extend_from_slice(&frame.payload);
    Ok(())
}

fn crypto(e: snow::Error) -> ProtoError {
    ProtoError::Crypto(e.to_string())
}

/// Sealing side of an encrypted session (one per direction).
#[derive(Debug)]
pub struct RecordWriter {
    state: Arc<StatelessTransportState>,
    nonce: u64,
}

impl RecordWriter {
    pub fn new(state: Arc<StatelessTransportState>) -> Self {
        Self { state, nonce: 0 }
    }

    /// Seals frames into outer `0x04` frames, filling records.
    pub fn seal(&mut self, frames: &[Frame]) -> Result<Vec<Frame>, ProtoError> {
        let mut plain = BytesMut::new();
        for f in frames {
            encode_inner(f, &mut plain)?;
        }
        let mut out = Vec::with_capacity(plain.len() / MAX_RECORD_PLAINTEXT + 1);
        let mut buf = vec![0u8; MAX_NOISE_MESSAGE];
        for chunk in plain.chunks(MAX_RECORD_PLAINTEXT) {
            let n = self
                .state
                .write_message(self.nonce, chunk, &mut buf)
                .map_err(crypto)?;
            self.nonce += 1;
            out.push(Frame {
                kind: FrameKind::of(KIND_RECORD),
                payload: Bytes::copy_from_slice(&buf[..n]),
            });
        }
        Ok(out)
    }
}

/// Opening side: decrypts records and yields the inner frames.
#[derive(Debug)]
pub struct RecordReader {
    state: Arc<StatelessTransportState>,
    nonce: u64,
    plain: BytesMut,
}

impl RecordReader {
    pub fn new(state: Arc<StatelessTransportState>) -> Self {
        Self {
            state,
            nonce: 0,
            plain: BytesMut::new(),
        }
    }

    /// Decrypts one outer frame (must be a `0x04` record).
    pub fn open(&mut self, outer: &Frame) -> Result<(), ProtoError> {
        if outer.kind.byte() != KIND_RECORD {
            return Err(ProtoError::UnexpectedKind(outer.kind.byte()));
        }
        let mut buf = vec![0u8; outer.payload.len()];
        let n = self
            .state
            .read_message(self.nonce, &outer.payload, &mut buf)
            .map_err(crypto)?;
        self.nonce += 1;
        self.plain.extend_from_slice(&buf[..n]);
        Ok(())
    }

    /// The next complete inner frame, if one has been decrypted.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, ProtoError> {
        if self.plain.len() < HEADER_LEN {
            return Ok(None);
        }
        let p = &self.plain;
        let len = u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
        if len > MAX_INNER_FRAME {
            return Err(ProtoError::InnerFrameTooLarge(len));
        }
        if self.plain.len() < HEADER_LEN + len {
            return Ok(None);
        }
        let kind = FrameKind::of(self.plain[4]);
        self.plain.advance(HEADER_LEN);
        let payload = self.plain.split_to(len).freeze();
        Ok(Some(Frame { kind, payload }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::v2::NOISE_PARAMS;
    use snow::Builder;

    /// A finished XX handshake between two fresh key pairs.
    pub(crate) fn pair() -> (Arc<StatelessTransportState>, Arc<StatelessTransportState>) {
        let params = NOISE_PARAMS.parse().unwrap();
        let ka = Builder::new(NOISE_PARAMS.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let kb = Builder::new(NOISE_PARAMS.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let mut a = Builder::new(params)
            .local_private_key(&ka.private)
            .unwrap()
            .build_initiator()
            .unwrap();
        let mut b = Builder::new(NOISE_PARAMS.parse().unwrap())
            .local_private_key(&kb.private)
            .unwrap()
            .build_responder()
            .unwrap();
        let (mut m, mut p) = (vec![0u8; 65_535], vec![0u8; 65_535]);
        let n = a.write_message(&[], &mut m).unwrap();
        b.read_message(&m[..n], &mut p).unwrap();
        let n = b.write_message(&[], &mut m).unwrap();
        a.read_message(&m[..n], &mut p).unwrap();
        let n = a.write_message(&[], &mut m).unwrap();
        b.read_message(&m[..n], &mut p).unwrap();
        (
            Arc::new(a.into_stateless_transport_mode().unwrap()),
            Arc::new(b.into_stateless_transport_mode().unwrap()),
        )
    }

    fn json(s: &str) -> Frame {
        Frame {
            kind: FrameKind::Json,
            payload: Bytes::copy_from_slice(s.as_bytes()),
        }
    }

    #[test]
    fn frames_survive_sealing_and_opening() {
        let (a, b) = pair();
        let (mut w, mut r) = (RecordWriter::new(a), RecordReader::new(b));
        let frames = [
            json(r#"{"type":"bye"}"#),
            json(r#"{"active":true,"type":"typing"}"#),
        ];
        let records = w.seal(&frames).unwrap();
        assert_eq!(records.len(), 1, "small frames share one record");
        assert!(records.iter().all(|f| f.kind.byte() == KIND_RECORD));
        r.open(&records[0]).unwrap();
        assert_eq!(r.next_frame().unwrap(), Some(frames[0].clone()));
        assert_eq!(r.next_frame().unwrap(), Some(frames[1].clone()));
        assert_eq!(r.next_frame().unwrap(), None);
    }

    #[test]
    fn big_frames_are_split_across_records() {
        let (a, b) = pair();
        let (mut w, mut r) = (RecordWriter::new(a), RecordReader::new(b));
        let body = Frame {
            kind: FrameKind::Binary,
            payload: Bytes::from(vec![0xab; 3 * 1024 * 1024]),
        };
        let records = w.seal(std::slice::from_ref(&body)).unwrap();
        assert_eq!(
            records.len(),
            (3usize * 1024 * 1024 + 5).div_ceil(MAX_RECORD_PLAINTEXT)
        );
        assert!(records.iter().all(|f| f.payload.len() <= MAX_NOISE_MESSAGE));
        for (i, rec) in records.iter().enumerate() {
            assert_eq!(
                r.next_frame().unwrap(),
                None,
                "incomplete before record {i}"
            );
            r.open(rec).unwrap();
        }
        assert_eq!(r.next_frame().unwrap(), Some(body));
    }

    #[test]
    fn tampering_reordering_and_oversize_are_errors() {
        let (a, b) = pair();
        let mut w = RecordWriter::new(a);
        let one = w.seal(&[json("{}")]).unwrap().remove(0);
        let two = w.seal(&[json("{}")]).unwrap().remove(0);

        let mut flipped = one.payload.to_vec();
        flipped[0] ^= 1;
        let mut r = RecordReader::new(b.clone());
        let bad = Frame {
            kind: one.kind,
            payload: Bytes::from(flipped),
        };
        assert!(matches!(r.open(&bad), Err(ProtoError::Crypto(_))));

        let mut r = RecordReader::new(b.clone());
        assert!(
            matches!(r.open(&two), Err(ProtoError::Crypto(_))),
            "nonce order"
        );

        let mut r = RecordReader::new(b);
        assert!(matches!(
            r.open(&json("{}")),
            Err(ProtoError::UnexpectedKind(1))
        ));

        let huge = Frame {
            kind: FrameKind::Binary,
            payload: Bytes::from(vec![0; MAX_INNER_FRAME + 1]),
        };
        assert!(matches!(
            w.seal(&[huge]),
            Err(ProtoError::InnerFrameTooLarge(_))
        ));
    }
}
