//! Wire protocols. `v1` is frozen and byte-compatible with NodeTalk 0.1.9
//! (PRD §7.1); `v2` arrives with T-902.

pub mod v1;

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
}
