//! TCP transport: listener, per-connection sessions and reconnect backoff.

mod backoff;
mod session;

pub use backoff::Backoff;
pub use session::{
    CloseReason, HandshakeError, Listener, PendingSession, SendError, Session, SessionConfig,
    SessionEvent, SessionSender,
};
