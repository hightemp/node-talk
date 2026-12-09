//! Protocol v2 (docs/PROTOCOL.md Part II): negotiated inside the v1
//! handshake, then a Noise XX handshake in `0x03` frames and encrypted
//! `0x04` records carrying v1-format inner frames.

pub mod caps;
mod record;
pub mod share;

pub use record::{RecordReader, RecordWriter, encode_inner};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// Highest protocol version this build speaks.
pub const PROTO_MAX: u32 = 2;
/// The only defined upgrade.
pub const UPGRADE_NOISE_XX: &str = "noise_xx";
pub const NOISE_PARAMS: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// Frame kind of a Noise handshake message.
pub const KIND_HANDSHAKE: u8 = 0x03;
/// Frame kind of an encrypted record.
pub const KIND_RECORD: u8 = 0x04;
/// Largest Noise message (handshake message or record), tag included.
pub const MAX_NOISE_MESSAGE: usize = 65_535;
pub const TAG_LEN: usize = 16;
/// Largest plaintext in one record.
pub const MAX_RECORD_PLAINTEXT: usize = MAX_NOISE_MESSAGE - TAG_LEN;
/// Largest inner frame payload.
pub const MAX_INNER_FRAME: usize = 4 * 1024 * 1024;

const PROLOGUE_TAG: &[u8] = b"NodeTalk v2";

/// This node's static X25519 key pair for the Noise handshake.
#[derive(Clone)]
pub struct StaticKeys {
    pub secret: [u8; 32],
    pub public: [u8; 32],
}

impl std::fmt::Debug for StaticKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaticKeys")
            .field("public", &encode_pk(&self.public))
            .finish_non_exhaustive()
    }
}

/// Noise prologue: binds the exact plaintext `hello` and `hello_ack`.
pub fn prologue(hello: &[u8], hello_ack: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(PROLOGUE_TAG.len() + 8 + hello.len() + hello_ack.len());
    p.extend_from_slice(PROLOGUE_TAG);
    for part in [hello, hello_ack] {
        #[allow(clippy::cast_possible_truncation)] // handshake frames are ≤ 1 MiB
        p.extend_from_slice(&(part.len() as u32).to_be_bytes());
        p.extend_from_slice(part);
    }
    p
}

/// `pk` field: standard base64 of the 32-byte X25519 public key.
pub fn encode_pk(key: &[u8; 32]) -> String {
    STANDARD.encode(key)
}

/// Parses a `pk` field; `None` unless it is exactly 32 bytes.
pub fn decode_pk(pk: &str) -> Option<[u8; 32]> {
    STANDARD.decode(pk).ok()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prologue_is_tag_and_length_prefixed_parts() {
        let p = prologue(b"ab", b"xyz");
        assert_eq!(&p[..11], b"NodeTalk v2");
        assert_eq!(&p[11..], b"\0\0\0\x02ab\0\0\0\x03xyz");
    }

    #[test]
    fn pk_round_trips_and_rejects_wrong_sizes() {
        let key = [7u8; 32];
        assert_eq!(decode_pk(&encode_pk(&key)), Some(key));
        assert_eq!(decode_pk("AAAA"), None);
        assert_eq!(decode_pk("not base64!"), None);
    }
}
