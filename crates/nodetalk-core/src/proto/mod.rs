//! Wire protocols. `v1` is frozen and byte-compatible with NodeTalk 0.1.9
//! (PRD §7.1); `v2` is the Noise-encrypted upgrade (docs/PROTOCOL.md
//! Part II).

pub mod v1;
pub mod v2;

/// Errors raised while encoding or decoding protocol data.
#[derive(Debug, thiserror::Error)]
pub enum ProtoError {
    #[error("frame payload too large: {0} bytes (max {max})", max = v1::MAX_FRAME_PAYLOAD)]
    FrameTooLarge(usize),
    #[error("malformed JSON message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid discovery datagram: {0}")]
    Datagram(&'static str),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("inner frame too large: {0} bytes (max {max})", max = v2::MAX_INNER_FRAME)]
    InnerFrameTooLarge(usize),
    #[error("encryption failure: {0}")]
    Crypto(String),
    #[error("unexpected frame kind 0x{0:02x}")]
    UnexpectedKind(u8),
}
