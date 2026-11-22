//! One TCP connection to a peer (T-507): v1 handshake, then a writer and
//! a reader task. Trust decisions are made by the caller between
//! [`PendingSession`] and [`PendingSession::accept`].

use crate::proto::ProtoError;
use crate::proto::v1::{Frame, FrameCodec, FrameKind, Hello, Message};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use socket2::{SockRef, TcpKeepalive};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_util::codec::Framed;
use tokio_util::sync::CancellationToken;

type Transport = Framed<TcpStream, FrameCodec>;

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub connect_timeout: Duration,
    pub handshake_timeout: Duration,
    /// TCP keepalive idle time (v1 has no ping message).
    pub keepalive: Option<Duration>,
    pub outbound_queue: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            handshake_timeout: Duration::from_secs(10),
            keepalive: Some(Duration::from_secs(30)),
            outbound_queue: 256,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HandshakeError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("handshake timed out")]
    Timeout,
    #[error("rejected by peer ({0:?})")]
    Rejected(Option<String>),
    #[error("protocol violation: {0}")]
    Protocol(String),
    #[error("connection closed during handshake")]
    Closed,
}

impl From<ProtoError> for HandshakeError {
    fn from(e: ProtoError) -> Self {
        match e {
            ProtoError::Io(io) => Self::Io(io),
            other => Self::Protocol(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseReason {
    /// Peer sent `bye` (optional reason).
    Bye(Option<String>),
    /// Peer closed the connection.
    Eof,
    /// Transport or protocol error.
    Error(String),
    /// Closed from this side.
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    Message(Message),
    /// Binary frame (follows a `file_chunk_meta`).
    Binary(Bytes),
    /// Final event; the stream ends after it.
    Closed(CloseReason),
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error("session closed")]
    Closed,
    #[error(transparent)]
    Proto(#[from] ProtoError),
}

#[derive(Debug)]
enum Outbound {
    Frame(Frame),
    Pair(Frame, Frame),
    Close(Option<String>),
}

fn configure(stream: &TcpStream, config: &SessionConfig) {
    let _ = stream.set_nodelay(true);
    if let Some(idle) = config.keepalive {
        let _ = SockRef::from(stream).set_tcp_keepalive(&TcpKeepalive::new().with_time(idle));
    }
}

async fn read_message(t: &mut Transport) -> Result<Message, HandshakeError> {
    match t.next().await {
        None => Err(HandshakeError::Closed),
        Some(Err(e)) => Err(e.into()),
        Some(Ok(frame)) if frame.kind == FrameKind::Json => Ok(Message::from_json(&frame.payload)?),
        Some(Ok(_)) => Err(HandshakeError::Protocol(
            "non-JSON frame during handshake".into(),
        )),
    }
}

/// Accepts incoming TCP connections.
#[derive(Debug)]
pub struct Listener {
    inner: TcpListener,
    config: SessionConfig,
}

impl Listener {
    pub async fn bind(addr: SocketAddr, config: SessionConfig) -> std::io::Result<Self> {
        Ok(Self {
            inner: TcpListener::bind(addr).await?,
            config,
        })
    }

    pub fn local_port(&self) -> u16 {
        self.inner.local_addr().map(|a| a.port()).unwrap_or(0)
    }

    /// Accepts one TCP connection without reading from it. Run the
    /// handshake ([`PendingSession::from_stream`]) on its own task so a
    /// slow peer cannot stall the accept loop.
    pub async fn accept_raw(&self) -> std::io::Result<(TcpStream, SocketAddr)> {
        self.inner.accept().await
    }

    /// Accepts a connection and reads its `hello`.
    pub async fn accept(&mut self) -> Result<PendingSession, HandshakeError> {
        let (stream, addr) = self.accept_raw().await?;
        PendingSession::from_stream(stream, addr, self.config.clone()).await
    }
}

/// An incoming connection whose `hello` has been read but not answered.
#[derive(Debug)]
pub struct PendingSession {
    transport: Transport,
    remote: Hello,
    peer_addr: SocketAddr,
    config: SessionConfig,
}

impl PendingSession {
    pub async fn from_stream(
        stream: TcpStream,
        peer_addr: SocketAddr,
        config: SessionConfig,
    ) -> Result<Self, HandshakeError> {
        configure(&stream, &config);
        let mut transport = Framed::new(stream, FrameCodec);
        let first = tokio::time::timeout(config.handshake_timeout, read_message(&mut transport))
            .await
            .map_err(|_| HandshakeError::Timeout)??;
        match first {
            Message::Hello(remote) => Ok(Self {
                transport,
                remote,
                peer_addr,
                config,
            }),
            other => Err(HandshakeError::Protocol(format!(
                "expected hello, got {other:?}"
            ))),
        }
    }

    pub fn remote(&self) -> &Hello {
        &self.remote
    }

    pub fn peer_addr(&self) -> SocketAddr {
        self.peer_addr
    }

    /// Answers with `hello_ack` and starts the session.
    pub async fn accept(mut self, local: Hello) -> Result<Session, HandshakeError> {
        self.transport
            .send(Frame::json(&Message::HelloAck(local))?)
            .await?;
        Ok(Session::spawn(
            self.transport,
            self.remote,
            self.peer_addr,
            &self.config,
        ))
    }

    /// Answers with `bye{reason}` and closes (e.g. blocked peers).
    pub async fn reject(mut self, reason: &str) {
        if let Ok(frame) = Frame::json(&Message::Bye {
            reason: Some(reason.to_owned()),
        }) {
            let _ = self.transport.send(frame).await;
        }
        let _ = self.transport.close().await;
    }
}

/// Clonable handle for sending on a session.
#[derive(Debug, Clone)]
pub struct SessionSender {
    tx: mpsc::Sender<Outbound>,
    closed: CancellationToken,
}

impl SessionSender {
    async fn push(&self, out: Outbound) -> Result<(), SendError> {
        if self.closed.is_cancelled() {
            return Err(SendError::Closed);
        }
        self.tx.send(out).await.map_err(|_| SendError::Closed)
    }

    pub async fn send(&self, msg: Message) -> Result<(), SendError> {
        self.push(Outbound::Frame(Frame::json(&msg)?)).await
    }

    /// Sends a JSON message immediately followed by a binary frame (file
    /// chunk), with nothing interleaved between them.
    pub async fn send_with_binary(&self, msg: Message, data: Bytes) -> Result<(), SendError> {
        let binary = Frame::binary(data);
        if binary.payload.len() > crate::proto::v1::MAX_FRAME_PAYLOAD {
            return Err(ProtoError::FrameTooLarge(binary.payload.len()).into());
        }
        self.push(Outbound::Pair(Frame::json(&msg)?, binary)).await
    }

    /// Sends `bye` and waits until the connection is shut down.
    pub async fn close(&self, reason: Option<String>) {
        let _ = self.tx.send(Outbound::Close(reason)).await;
        self.closed.cancelled().await;
    }

    pub fn is_closed(&self) -> bool {
        self.closed.is_cancelled()
    }
}

/// An established session.
#[derive(Debug)]
pub struct Session {
    remote: Hello,
    peer_addr: SocketAddr,
    sender: SessionSender,
    events: mpsc::Receiver<SessionEvent>,
}

impl Session {
    /// Connects, sends `hello` and waits for `hello_ack`.
    pub async fn connect(
        addr: SocketAddr,
        local: Hello,
        config: SessionConfig,
    ) -> Result<Self, HandshakeError> {
        let stream = tokio::time::timeout(config.connect_timeout, TcpStream::connect(addr))
            .await
            .map_err(|_| HandshakeError::Timeout)??;
        configure(&stream, &config);
        let mut transport = Framed::new(stream, FrameCodec);
        transport.send(Frame::json(&Message::Hello(local))?).await?;
        let reply = tokio::time::timeout(config.handshake_timeout, read_message(&mut transport))
            .await
            .map_err(|_| HandshakeError::Timeout)??;
        match reply {
            Message::HelloAck(remote) => Ok(Self::spawn(transport, remote, addr, &config)),
            Message::Bye { reason } => Err(HandshakeError::Rejected(reason)),
            other => Err(HandshakeError::Protocol(format!(
                "expected hello_ack, got {other:?}"
            ))),
        }
    }

    fn spawn(
        transport: Transport,
        remote: Hello,
        peer_addr: SocketAddr,
        config: &SessionConfig,
    ) -> Self {
        let (sink, stream) = transport.split();
        let (tx, out_rx) = mpsc::channel(config.outbound_queue.max(1));
        let (ev_tx, events) = mpsc::channel(256);
        let closed = CancellationToken::new();
        tokio::spawn(writer(sink, out_rx, closed.clone()));
        tokio::spawn(reader(stream, ev_tx, closed.clone()));
        Self {
            remote,
            peer_addr,
            sender: SessionSender { tx, closed },
            events,
        }
    }

    pub fn remote(&self) -> &Hello {
        &self.remote
    }

    pub fn peer_addr(&self) -> SocketAddr {
        self.peer_addr
    }

    pub fn sender(&self) -> SessionSender {
        self.sender.clone()
    }

    /// Next event; `None` after [`SessionEvent::Closed`].
    pub async fn recv(&mut self) -> Option<SessionEvent> {
        self.events.recv().await
    }

    pub fn into_parts(
        self,
    ) -> (
        Hello,
        SocketAddr,
        SessionSender,
        mpsc::Receiver<SessionEvent>,
    ) {
        (self.remote, self.peer_addr, self.sender, self.events)
    }
}

type Sink = futures_util::stream::SplitSink<Transport, Frame>;
type Stream = futures_util::stream::SplitStream<Transport>;

async fn writer(mut sink: Sink, mut rx: mpsc::Receiver<Outbound>, closed: CancellationToken) {
    loop {
        let out = tokio::select! {
            () = closed.cancelled() => break,
            out = rx.recv() => out,
        };
        let result = match out {
            Some(Outbound::Frame(f)) => sink.send(f).await,
            Some(Outbound::Pair(a, b)) => match sink.feed(a).await {
                Ok(()) => sink.send(b).await,
                Err(e) => Err(e),
            },
            Some(Outbound::Close(reason)) => {
                if let Ok(bye) = Frame::json(&Message::Bye { reason }) {
                    let _ = sink.send(bye).await;
                }
                break;
            }
            None => break,
        };
        if result.is_err() {
            break;
        }
    }
    let _ = sink.close().await;
    closed.cancel();
}

async fn reader(mut stream: Stream, events: mpsc::Sender<SessionEvent>, closed: CancellationToken) {
    let reason = loop {
        let item = tokio::select! {
            () = closed.cancelled() => break CloseReason::Local,
            item = stream.next() => item,
        };
        let frame = match item {
            None => break CloseReason::Eof,
            Some(Err(e)) => break CloseReason::Error(e.to_string()),
            Some(Ok(frame)) => frame,
        };
        let event = match frame.kind {
            FrameKind::Json => match Message::from_json(&frame.payload) {
                Ok(Message::Bye { reason }) => break CloseReason::Bye(reason),
                Ok(Message::Unknown) => continue,
                Ok(msg) => SessionEvent::Message(msg),
                Err(e) => break CloseReason::Error(e.to_string()),
            },
            FrameKind::Binary => SessionEvent::Binary(frame.payload),
            FrameKind::Other(_) => continue,
        };
        if events.send(event).await.is_err() {
            break CloseReason::Local;
        }
    };
    closed.cancel();
    let _ = events.send(SessionEvent::Closed(reason)).await;
}
