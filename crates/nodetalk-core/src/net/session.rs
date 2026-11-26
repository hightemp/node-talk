//! One TCP connection to a peer (T-507): v1 handshake, optionally
//! upgraded to an encrypted v2 session (T-902, docs/PROTOCOL.md §10), then
//! a writer and a reader task. Trust decisions are made by the caller
//! between [`PendingSession`] and [`PendingSession::accept`].

use crate::proto::ProtoError;
use crate::proto::v1::{Frame, FrameCodec, FrameKind, Hello, Message, Upgrade};
use crate::proto::v2::{
    self, KIND_HANDSHAKE, MAX_NOISE_MESSAGE, NOISE_PARAMS, PROTO_MAX, RecordReader, RecordWriter,
    StaticKeys, UPGRADE_NOISE_XX,
};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use snow::{HandshakeState, StatelessTransportState};
use socket2::{SockRef, TcpKeepalive};
use std::net::SocketAddr;
use std::sync::Arc;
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
    /// Static key for v2; `None` speaks v1 only.
    pub keys: Option<Arc<StaticKeys>>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            handshake_timeout: Duration::from_secs(10),
            keepalive: Some(Duration::from_secs(30)),
            outbound_queue: 256,
            keys: None,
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
    /// The Noise static key differs from the `pk` the peer announced.
    #[error("peer key does not match its hello")]
    KeyMismatch,
    #[error("noise handshake failed: {0}")]
    Noise(String),
}

impl From<snow::Error> for HandshakeError {
    fn from(e: snow::Error) -> Self {
        Self::Noise(e.to_string())
    }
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

/// Reads a JSON handshake message and keeps its exact bytes (prologue).
async fn read_message(t: &mut Transport) -> Result<(Message, Bytes), HandshakeError> {
    match t.next().await {
        None => Err(HandshakeError::Closed),
        Some(Err(e)) => Err(e.into()),
        Some(Ok(frame)) if frame.kind == FrameKind::Json => {
            Ok((Message::from_json(&frame.payload)?, frame.payload))
        }
        Some(Ok(_)) => Err(HandshakeError::Protocol(
            "non-JSON frame during handshake".into(),
        )),
    }
}

/// Sends a JSON handshake message; returns the bytes sent.
async fn send_message(t: &mut Transport, msg: &Message) -> Result<Bytes, HandshakeError> {
    let frame = Frame::json(msg)?;
    let bytes = frame.payload.clone();
    t.send(frame).await?;
    Ok(bytes)
}

fn offers_noise(h: &Hello) -> bool {
    matches!(&h.upgrade, Some(Upgrade::Offer(list)) if list.iter().any(|u| u == UPGRADE_NOISE_XX))
}

fn accepts_noise(h: &Hello) -> bool {
    h.proto == PROTO_MAX && matches!(&h.upgrade, Some(Upgrade::Accept(u)) if u == UPGRADE_NOISE_XX)
}

/// A hello without any v2 field (answers to v1 peers stay pure v1).
fn plain(mut h: Hello) -> Hello {
    h.proto = crate::proto::v1::PROTO_VERSION;
    h.proto_max = None;
    h.pk = None;
    h.upgrade = None;
    h.caps = None;
    h.platform = None;
    h
}

async fn write_handshake(t: &mut Transport, hs: &mut HandshakeState) -> Result<(), HandshakeError> {
    let mut buf = vec![0u8; MAX_NOISE_MESSAGE];
    let n = hs.write_message(&[], &mut buf)?;
    buf.truncate(n);
    t.send(Frame {
        kind: FrameKind::of(KIND_HANDSHAKE),
        payload: Bytes::from(buf),
    })
    .await?;
    Ok(())
}

async fn read_handshake(t: &mut Transport, hs: &mut HandshakeState) -> Result<(), HandshakeError> {
    let frame = match t.next().await {
        None => return Err(HandshakeError::Closed),
        Some(Err(e)) => return Err(e.into()),
        Some(Ok(f)) => f,
    };
    if frame.kind.byte() != KIND_HANDSHAKE {
        return Err(HandshakeError::Protocol(format!(
            "expected a noise handshake frame, got kind 0x{:02x}",
            frame.kind.byte()
        )));
    }
    let mut buf = vec![0u8; MAX_NOISE_MESSAGE];
    hs.read_message(&frame.payload, &mut buf)?;
    Ok(())
}

/// Runs Noise XX over the transport and checks the remote static key
/// against `expected` (the peer's `pk`). Returns the transport state.
async fn noise(
    t: &mut Transport,
    keys: &StaticKeys,
    prologue: &[u8],
    initiator: bool,
    expected: [u8; 32],
) -> Result<Arc<StatelessTransportState>, HandshakeError> {
    let builder = snow::Builder::new(
        NOISE_PARAMS
            .parse()
            .map_err(|e: snow::Error| HandshakeError::Noise(e.to_string()))?,
    )
    .local_private_key(&keys.secret)?
    .prologue(prologue)?;
    let mut hs = if initiator {
        builder.build_initiator()?
    } else {
        builder.build_responder()?
    };
    if initiator {
        write_handshake(t, &mut hs).await?;
        read_handshake(t, &mut hs).await?;
        write_handshake(t, &mut hs).await?;
    } else {
        read_handshake(t, &mut hs).await?;
        write_handshake(t, &mut hs).await?;
        read_handshake(t, &mut hs).await?;
    }
    if hs.get_remote_static() != Some(&expected[..]) {
        return Err(HandshakeError::KeyMismatch);
    }
    Ok(Arc::new(hs.into_stateless_transport_mode()?))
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
    remote_bytes: Bytes,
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
            (Message::Hello(remote), remote_bytes) => Ok(Self {
                transport,
                remote,
                remote_bytes,
                peer_addr,
                config,
            }),
            (other, _) => Err(HandshakeError::Protocol(format!(
                "expected hello, got {other:?}"
            ))),
        }
    }

    /// The peer offered the Noise upgrade (and we can do it).
    pub fn will_encrypt(&self) -> bool {
        self.config.keys.is_some()
            && offers_noise(&self.remote)
            && self.remote.pk.as_deref().and_then(v2::decode_pk).is_some()
    }

    pub fn remote(&self) -> &Hello {
        &self.remote
    }

    pub fn peer_addr(&self) -> SocketAddr {
        self.peer_addr
    }

    /// Answers with `hello_ack` and starts the session: encrypted when the
    /// peer offered the upgrade and we have a key, plain v1 otherwise.
    pub async fn accept(mut self, local: Hello) -> Result<Session, HandshakeError> {
        let timeout = self.config.handshake_timeout;
        let (keys, expected) = match (
            self.will_encrypt(),
            self.config.keys.clone(),
            self.remote.pk.as_deref().and_then(v2::decode_pk),
        ) {
            (true, Some(keys), Some(pk)) => (keys, pk),
            _ => {
                send_message(&mut self.transport, &Message::HelloAck(plain(local))).await?;
                return Ok(Session::spawn(
                    self.transport,
                    self.remote,
                    self.peer_addr,
                    &self.config,
                    None,
                ));
            }
        };
        let ack = Hello {
            proto: PROTO_MAX,
            proto_max: Some(PROTO_MAX),
            pk: Some(v2::encode_pk(&keys.public)),
            upgrade: Some(Upgrade::Accept(UPGRADE_NOISE_XX.into())),
            ..local
        };
        let ack_bytes = send_message(&mut self.transport, &Message::HelloAck(ack)).await?;
        let prologue = v2::prologue(&self.remote_bytes, &ack_bytes);
        let state = tokio::time::timeout(
            timeout,
            noise(&mut self.transport, &keys, &prologue, false, expected),
        )
        .await
        .map_err(|_| HandshakeError::Timeout)??;
        Ok(Session::spawn(
            self.transport,
            self.remote,
            self.peer_addr,
            &self.config,
            Some((state, expected)),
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
    encrypted: bool,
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

    /// The session is v2 (Noise); v2 message fields may be used.
    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }
}

/// An established session.
#[derive(Debug)]
pub struct Session {
    remote: Hello,
    peer_addr: SocketAddr,
    /// Verified static key of an encrypted session.
    remote_key: Option<[u8; 32]>,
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
        let hello = match &config.keys {
            Some(keys) => Hello {
                proto_max: Some(PROTO_MAX),
                pk: Some(v2::encode_pk(&keys.public)),
                upgrade: Some(Upgrade::Offer(vec![UPGRADE_NOISE_XX.into()])),
                ..local
            },
            None => plain(local),
        };
        let hello_bytes = send_message(&mut transport, &Message::Hello(hello)).await?;
        let timeout = config.handshake_timeout;
        let reply = tokio::time::timeout(timeout, read_message(&mut transport))
            .await
            .map_err(|_| HandshakeError::Timeout)??;
        let (remote, ack_bytes) = match reply {
            (Message::HelloAck(remote), bytes) => (remote, bytes),
            (Message::Bye { reason }, _) => return Err(HandshakeError::Rejected(reason)),
            (other, _) => {
                return Err(HandshakeError::Protocol(format!(
                    "expected hello_ack, got {other:?}"
                )));
            }
        };
        if !accepts_noise(&remote) {
            return Ok(Self::spawn(transport, remote, addr, &config, None));
        }
        let Some(keys) = config.keys.clone() else {
            return Err(HandshakeError::Protocol(
                "upgrade answer to a v1 hello".into(),
            ));
        };
        let expected = remote
            .pk
            .as_deref()
            .and_then(v2::decode_pk)
            .ok_or_else(|| HandshakeError::Protocol("upgrade without a valid pk".into()))?;
        let prologue = v2::prologue(&hello_bytes, &ack_bytes);
        let state = tokio::time::timeout(
            timeout,
            noise(&mut transport, &keys, &prologue, true, expected),
        )
        .await
        .map_err(|_| HandshakeError::Timeout)??;
        Ok(Self::spawn(
            transport,
            remote,
            addr,
            &config,
            Some((state, expected)),
        ))
    }

    fn spawn(
        transport: Transport,
        remote: Hello,
        peer_addr: SocketAddr,
        config: &SessionConfig,
        encrypted: Option<(Arc<StatelessTransportState>, [u8; 32])>,
    ) -> Self {
        let (sink, stream) = transport.split();
        let (tx, out_rx) = mpsc::channel(config.outbound_queue.max(1));
        let (ev_tx, events) = mpsc::channel(256);
        let closed = CancellationToken::new();
        let (seal, open, remote_key) = match encrypted {
            Some((state, key)) => (
                Some(RecordWriter::new(state.clone())),
                Some(RecordReader::new(state)),
                Some(key),
            ),
            None => (None, None, None),
        };
        tokio::spawn(writer(sink, out_rx, closed.clone(), seal));
        tokio::spawn(reader(stream, ev_tx, closed.clone(), open));
        Self {
            remote,
            peer_addr,
            remote_key,
            sender: SessionSender {
                tx,
                closed,
                encrypted: remote_key.is_some(),
            },
            events,
        }
    }

    /// The peer's verified static key when the session is encrypted (v2).
    pub fn remote_key(&self) -> Option<[u8; 32]> {
        self.remote_key
    }

    pub fn is_encrypted(&self) -> bool {
        self.remote_key.is_some()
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

async fn writer(
    mut sink: Sink,
    mut rx: mpsc::Receiver<Outbound>,
    closed: CancellationToken,
    mut seal: Option<RecordWriter>,
) {
    loop {
        let out = tokio::select! {
            () = closed.cancelled() => break,
            out = rx.recv() => out,
        };
        let (frames, last) = match out {
            Some(Outbound::Frame(f)) => (vec![f], false),
            Some(Outbound::Pair(a, b)) => (vec![a, b], false),
            Some(Outbound::Close(reason)) => match Frame::json(&Message::Bye { reason }) {
                Ok(bye) => (vec![bye], true),
                Err(_) => break,
            },
            None => break,
        };
        // Encrypted sessions seal the frames into records; a pair shares
        // records, so nothing can come between a chunk header and its body.
        let frames = match seal.as_mut() {
            Some(w) => match w.seal(&frames) {
                Ok(records) => records,
                Err(_) => break,
            },
            None => frames,
        };
        let mut ok = true;
        for f in frames {
            if sink.feed(f).await.is_err() {
                ok = false;
                break;
            }
        }
        if !ok || sink.flush().await.is_err() || last {
            break;
        }
    }
    let _ = sink.close().await;
    closed.cancel();
}

/// Next v1-format frame: straight from the wire, or decrypted from records.
async fn next_frame(
    stream: &mut Stream,
    open: &mut Option<RecordReader>,
) -> Option<Result<Frame, ProtoError>> {
    let Some(r) = open.as_mut() else {
        return stream.next().await;
    };
    loop {
        match r.next_frame() {
            Ok(Some(f)) => return Some(Ok(f)),
            Ok(None) => {}
            Err(e) => return Some(Err(e)),
        }
        match stream.next().await? {
            Ok(outer) => {
                if let Err(e) = r.open(&outer) {
                    return Some(Err(e));
                }
            }
            Err(e) => return Some(Err(e)),
        }
    }
}

async fn reader(
    mut stream: Stream,
    events: mpsc::Sender<SessionEvent>,
    closed: CancellationToken,
    mut open: Option<RecordReader>,
) {
    let encrypted = open.is_some();
    let reason = loop {
        let item = tokio::select! {
            () = closed.cancelled() => break CloseReason::Local,
            item = next_frame(&mut stream, &mut open) => item,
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
            // Inside an encrypted session only JSON and binary inner frames exist.
            FrameKind::Other(k) if encrypted => {
                break CloseReason::Error(format!("unexpected inner frame kind 0x{k:02x}"));
            }
            FrameKind::Other(_) => continue,
        };
        if events.send(event).await.is_err() {
            break CloseReason::Local;
        }
    };
    closed.cancel();
    let _ = events.send(SessionEvent::Closed(reason)).await;
}
