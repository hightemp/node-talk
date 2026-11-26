//! T-507: TCP sessions — v1 handshake, message flow, close, rejection,
//! timeouts, and interop with the byte-exact 0.1.9 handshake frames.
mod support;

use bytes::Bytes;
use nodetalk_core::net::{
    CloseReason, HandshakeError, Listener, PendingSession, Session, SessionConfig, SessionEvent,
};
use nodetalk_core::proto::v1::{Hello, Message};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn hello(peer: &str) -> Hello {
    Hello {
        proto: 1,
        peer_id: peer.into(),
        fingerprint: format!("fp-{peer}"),
        nick: format!("nick-{peer}"),
        app_version: Some("1.0.0".into()),
        ..Hello::default()
    }
}

fn config() -> SessionConfig {
    SessionConfig {
        handshake_timeout: Duration::from_secs(2),
        ..SessionConfig::default()
    }
}

async fn listener() -> (Listener, SocketAddr) {
    let l = Listener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), config())
        .await
        .unwrap();
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, l.local_port()));
    (l, addr)
}

async fn pair() -> (Session, Session) {
    let (mut l, addr) = listener().await;
    let (out, inc) = tokio::join!(Session::connect(addr, hello("a"), config()), async {
        l.accept().await.unwrap().accept(hello("b")).await.unwrap()
    });
    (out.unwrap(), inc)
}

async fn event(s: &mut Session) -> SessionEvent {
    tokio::time::timeout(Duration::from_secs(3), s.recv())
        .await
        .expect("event within 3 s")
        .expect("event")
}

fn text(id: &str) -> Message {
    Message::Text {
        msg_id: id.into(),
        ts: 1,
        body: format!("body {id}"),
        reply_to: None,
        format: None,
        queued: None,
    }
}

#[tokio::test]
async fn handshake_exchanges_hellos() {
    let (a, b) = pair().await;
    assert_eq!(a.remote().peer_id, "b");
    assert_eq!(a.remote().nick, "nick-b");
    assert_eq!(b.remote().peer_id, "a");
    assert_eq!(b.remote().fingerprint, "fp-a");
    assert_eq!(b.peer_addr().ip(), Ipv4Addr::LOCALHOST);
}

#[tokio::test]
async fn messages_and_chunks_flow_in_order_both_ways() {
    let (mut a, mut b) = pair().await;
    for i in 0..50 {
        a.sender().send(text(&format!("m{i}"))).await.unwrap();
    }
    let meta = Message::FileChunkMeta {
        xfer_id: "x".into(),
        index: 0,
        size: 3,
    };
    a.sender()
        .send_with_binary(meta.clone(), Bytes::from_static(b"abc"))
        .await
        .unwrap();
    for i in 0..50 {
        assert_eq!(
            event(&mut b).await,
            SessionEvent::Message(text(&format!("m{i}")))
        );
    }
    assert_eq!(event(&mut b).await, SessionEvent::Message(meta));
    assert_eq!(
        event(&mut b).await,
        SessionEvent::Binary(Bytes::from_static(b"abc"))
    );

    b.sender()
        .send(Message::Typing { active: true })
        .await
        .unwrap();
    assert_eq!(
        event(&mut a).await,
        SessionEvent::Message(Message::Typing { active: true })
    );
}

#[tokio::test]
async fn close_sends_bye_with_reason() {
    let (a, mut b) = pair().await;
    a.sender().close(Some("shutdown".into())).await;
    assert_eq!(
        event(&mut b).await,
        SessionEvent::Closed(CloseReason::Bye(Some("shutdown".into())))
    );
    assert!(b.recv().await.is_none(), "no events after close");
    assert!(
        a.sender().send(text("late")).await.is_err(),
        "closed sender rejects sends"
    );
}

#[tokio::test]
async fn dropped_connection_reports_eof() {
    let (a, mut b) = pair().await;
    drop(a);
    assert!(matches!(
        event(&mut b).await,
        SessionEvent::Closed(CloseReason::Eof | CloseReason::Bye(_))
    ));
}

#[tokio::test]
async fn responder_can_reject_with_a_reason() {
    let (mut l, addr) = listener().await;
    let (out, ()) = tokio::join!(Session::connect(addr, hello("a"), config()), async {
        let pending: PendingSession = l.accept().await.unwrap();
        assert_eq!(pending.remote().peer_id, "a");
        pending.reject("blocked").await;
    });
    assert!(
        matches!(out, Err(HandshakeError::Rejected(Some(ref r))) if r == "blocked"),
        "{out:?}"
    );
}

#[tokio::test]
async fn silent_peers_time_out() {
    let raw = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = raw.local_addr().unwrap();
    let cfg = SessionConfig {
        handshake_timeout: Duration::from_millis(200),
        ..config()
    };
    let hold = tokio::spawn(async move { raw.accept().await.map(|(s, _)| s) });
    let err = Session::connect(addr, hello("a"), cfg).await.unwrap_err();
    assert!(matches!(err, HandshakeError::Timeout), "{err:?}");
    drop(hold);
}

#[tokio::test]
async fn first_frame_must_be_a_hello() {
    let (mut l, addr) = listener().await;
    let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
    let frame = nodetalk_core::proto::v1::Frame::json(&text("x")).unwrap();
    raw.write_all(&encode(frame)).await.unwrap();
    assert!(matches!(l.accept().await, Err(HandshakeError::Protocol(_))));
}

#[tokio::test]
async fn malformed_json_after_handshake_closes_the_session() {
    let (mut l, addr) = listener().await;
    let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
    raw.write_all(&encode(
        nodetalk_core::proto::v1::Frame::json(&Message::Hello(hello("raw"))).unwrap(),
    ))
    .await
    .unwrap();
    let mut b = l.accept().await.unwrap().accept(hello("b")).await.unwrap();
    raw.write_all(&[0, 0, 0, 3, 1, b'{', b'x', b'}'])
        .await
        .unwrap();
    assert!(matches!(
        event(&mut b).await,
        SessionEvent::Closed(CloseReason::Error(_))
    ));
}

#[tokio::test]
async fn unknown_message_types_and_frame_kinds_are_skipped() {
    let (mut l, addr) = listener().await;
    let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
    raw.write_all(&encode(
        nodetalk_core::proto::v1::Frame::json(&Message::Hello(hello("raw"))).unwrap(),
    ))
    .await
    .unwrap();
    let mut b = l.accept().await.unwrap().accept(hello("b")).await.unwrap();
    let unknown = br#"{"type":"future_feature","msg_id":"m"}"#;
    let mut bytes = (unknown.len() as u32).to_be_bytes().to_vec();
    bytes.push(1);
    bytes.extend_from_slice(unknown);
    bytes.extend_from_slice(&[0, 0, 0, 1, 9, 0xaa]); // unknown frame kind
    bytes.extend(encode(
        nodetalk_core::proto::v1::Frame::json(&text("after")).unwrap(),
    ));
    raw.write_all(&bytes).await.unwrap();
    assert_eq!(event(&mut b).await, SessionEvent::Message(text("after")));
}

fn encode(frame: nodetalk_core::proto::v1::Frame) -> Vec<u8> {
    use tokio_util::codec::Encoder;
    let mut out = bytes::BytesMut::new();
    nodetalk_core::proto::v1::FrameCodec
        .encode(frame, &mut out)
        .unwrap();
    out.to_vec()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(support::fixtures_dir().join("v1").join(name)).unwrap()
}

async fn read_frame(raw: &mut tokio::net::TcpStream) -> Vec<u8> {
    let mut header = [0u8; 5];
    raw.read_exact(&mut header).await.unwrap();
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    let mut payload = vec![0u8; len];
    raw.read_exact(&mut payload).await.unwrap();
    assert_eq!(header[4], 1, "json frame");
    payload
}

#[tokio::test]
async fn accepts_a_0_1_9_hello_and_answers_with_a_valid_ack() {
    let (mut l, addr) = listener().await;
    let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
    raw.write_all(&fixture("hello.frame")).await.unwrap();
    let pending = l.accept().await.unwrap();
    assert_eq!(pending.remote().nick, "alice@laptop");
    assert_eq!(pending.remote().app_version.as_deref(), Some("0.1.9"));
    let _b = pending.accept(hello("b")).await.unwrap();
    let ack = Message::from_json(&read_frame(&mut raw).await).unwrap();
    assert_eq!(ack, Message::HelloAck(hello("b")));
}

#[tokio::test]
async fn connects_to_a_peer_answering_like_0_1_9() {
    let raw = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = raw.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut s, _) = raw.accept().await.unwrap();
        let hello = Message::from_json(&read_frame(&mut s).await).unwrap();
        s.write_all(&fixture("hello_ack.frame")).await.unwrap();
        s.write_all(&fixture("text.frame")).await.unwrap();
        (hello, s)
    });
    let mut a = Session::connect(addr, hello("a"), config()).await.unwrap();
    assert_eq!(a.remote().nick, "bob");
    assert!(
        matches!(event(&mut a).await, SessionEvent::Message(Message::Text { ref body, .. }) if body == "hi")
    );
    let (sent, _s) = server.await.unwrap();
    assert_eq!(sent, Message::Hello(hello("a")));
}
