//! T-902: the v2 upgrade — Noise XX negotiated inside the v1 handshake,
//! encrypted records, fallback to v1 in both directions, key checks and
//! tamper resistance of the plaintext negotiation.
mod support;

use bytes::Bytes;
use nodetalk_core::net::{
    CloseReason, HandshakeError, Listener, Session, SessionConfig, SessionEvent,
};
use nodetalk_core::proto::v1::{Hello, Message};
use nodetalk_core::proto::v2::{StaticKeys, decode_pk};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use x25519_dalek::{PublicKey, StaticSecret};

fn keys(seed: u8) -> Arc<StaticKeys> {
    let secret = StaticSecret::from([seed; 32]);
    Arc::new(StaticKeys {
        secret: secret.to_bytes(),
        public: PublicKey::from(&secret).to_bytes(),
    })
}

fn hello(peer: &str) -> Hello {
    Hello {
        proto: 1,
        peer_id: peer.into(),
        fingerprint: format!("fp-{peer}"),
        nick: format!("nick-{peer}"),
        app_version: Some("1.0.0".into()),
        caps: Some(vec!["md".into()]),
        platform: Some("linux".into()),
        ..Hello::default()
    }
}

fn config(keys: Option<Arc<StaticKeys>>) -> SessionConfig {
    SessionConfig {
        handshake_timeout: Duration::from_secs(2),
        keys,
        ..SessionConfig::default()
    }
}

async fn listener(keys: Option<Arc<StaticKeys>>) -> (Listener, SocketAddr) {
    let l = Listener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), config(keys))
        .await
        .unwrap();
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, l.local_port()));
    (l, addr)
}

/// Connects `a` (initiator) to `b` (responder) with the given keys.
async fn pair(
    ka: Option<Arc<StaticKeys>>,
    kb: Option<Arc<StaticKeys>>,
) -> (
    Result<Session, HandshakeError>,
    Result<Session, HandshakeError>,
) {
    let (mut l, addr) = listener(kb).await;
    tokio::join!(Session::connect(addr, hello("a"), config(ka)), async {
        l.accept().await?.accept(hello("b")).await
    })
}

async fn event(s: &mut Session) -> SessionEvent {
    tokio::time::timeout(Duration::from_secs(5), s.recv())
        .await
        .expect("event within 5 s")
        .expect("event")
}

fn text(id: &str) -> Message {
    Message::Text {
        msg_id: id.into(),
        ts: 1,
        body: format!("secret body {id}"),
        reply_to: None,
        format: None,
        queued: None,
    }
}

#[tokio::test]
async fn v2_peers_upgrade_and_exchange_traffic_encrypted() {
    let (ka, kb) = (keys(1), keys(2));
    let (a, b) = pair(Some(ka.clone()), Some(kb.clone())).await;
    let (mut a, mut b) = (a.unwrap(), b.unwrap());
    assert!(a.is_encrypted() && b.is_encrypted());
    assert_eq!(a.remote_key(), Some(kb.public));
    assert_eq!(b.remote_key(), Some(ka.public));
    // The responder sees the v2 fields of the hello.
    assert_eq!(b.remote().proto_max, Some(2));
    assert_eq!(
        b.remote().pk.as_deref().and_then(decode_pk),
        Some(ka.public)
    );
    assert_eq!(b.remote().caps, Some(vec!["md".into()]));
    assert_eq!(a.remote().proto, 2);

    for i in 0..20 {
        a.sender().send(text(&format!("m{i}"))).await.unwrap();
    }
    for i in 0..20 {
        assert_eq!(
            event(&mut b).await,
            SessionEvent::Message(text(&format!("m{i}")))
        );
    }
    // A 1 MiB chunk spans many records and stays glued to its header.
    let meta = Message::FileChunkMeta {
        xfer_id: "x".into(),
        index: 0,
        size: 1024 * 1024,
    };
    let body = Bytes::from(vec![0x5a; 1024 * 1024]);
    b.sender()
        .send_with_binary(meta.clone(), body.clone())
        .await
        .unwrap();
    assert_eq!(event(&mut a).await, SessionEvent::Message(meta));
    assert_eq!(event(&mut a).await, SessionEvent::Binary(body));

    a.sender().close(Some("shutdown".into())).await;
    assert_eq!(
        event(&mut b).await,
        SessionEvent::Closed(CloseReason::Bye(Some("shutdown".into())))
    );
}

#[tokio::test]
async fn v2_initiator_falls_back_to_v1_with_a_v1_responder() {
    let (a, b) = pair(Some(keys(1)), None).await;
    let (a, mut b) = (a.unwrap(), b.unwrap());
    assert!(!a.is_encrypted() && !b.is_encrypted());
    // The v1 answer carries no v2 field.
    assert_eq!(a.remote().proto, 1);
    assert_eq!(
        (a.remote().pk.clone(), a.remote().upgrade.clone()),
        (None, None)
    );
    a.sender().send(text("plain")).await.unwrap();
    assert_eq!(event(&mut b).await, SessionEvent::Message(text("plain")));
}

#[tokio::test]
async fn v1_initiator_gets_a_plain_v1_session_from_a_v2_responder() {
    let (a, b) = pair(None, Some(keys(2))).await;
    let (a, mut b) = (a.unwrap(), b.unwrap());
    assert!(!a.is_encrypted() && !b.is_encrypted());
    assert_eq!(b.remote().upgrade, None);
    assert_eq!(a.remote().pk, None, "no v2 fields towards a v1 peer");
    a.sender().send(text("hi")).await.unwrap();
    assert_eq!(event(&mut b).await, SessionEvent::Message(text("hi")));
}

#[tokio::test]
async fn a_key_that_does_not_match_the_hello_is_refused() {
    // Announces key 3 but owns key 1.
    let liar = Arc::new(StaticKeys {
        secret: keys(1).secret,
        public: keys(3).public,
    });
    let (a, b) = pair(Some(liar), Some(keys(2))).await;
    assert!(matches!(b, Err(HandshakeError::KeyMismatch)), "{b:?}");
    // XX ends with the initiator's message, so the liar only learns it was
    // refused when the responder drops the connection.
    if let Ok(mut a) = a {
        assert!(matches!(event(&mut a).await, SessionEvent::Closed(_)));
    }
}

/// TCP proxy that records client→server bytes and can rewrite them.
async fn proxy(target: SocketAddr, rewrite: fn(&mut Vec<u8>)) -> (SocketAddr, Arc<Mutex<Vec<u8>>>) {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = l.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        let (client, _) = l.accept().await.unwrap();
        let server = TcpStream::connect(target).await.unwrap();
        let (mut cr, mut cw) = client.into_split();
        let (mut sr, mut sw) = server.into_split();
        tokio::spawn(async move {
            let _ = tokio::io::copy(&mut sr, &mut cw).await;
        });
        let mut buf = vec![0u8; 64 * 1024];
        let mut first = true;
        loop {
            let n = match cr.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let mut chunk = buf[..n].to_vec();
            if first {
                rewrite(&mut chunk);
                first = false;
            }
            log.lock().unwrap().extend_from_slice(&chunk);
            if sw.write_all(&chunk).await.is_err() {
                break;
            }
        }
    });
    (addr, seen)
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[tokio::test]
async fn nothing_after_the_handshake_is_readable_on_the_wire() {
    let (mut l, server) = listener(Some(keys(2))).await;
    let (addr, seen) = proxy(server, |_| {}).await;
    let (a, b) = tokio::join!(
        Session::connect(addr, hello("a"), config(Some(keys(1)))),
        async { l.accept().await.unwrap().accept(hello("b")).await.unwrap() }
    );
    let (a, mut b) = (a.unwrap(), b);
    a.sender().send(text("needle")).await.unwrap();
    assert_eq!(event(&mut b).await, SessionEvent::Message(text("needle")));
    let wire = seen.lock().unwrap().clone();
    assert!(
        find(&wire, br#""upgrade":["noise_xx"]"#),
        "hello is plaintext"
    );
    assert!(!find(&wire, b"secret body"), "message text leaked");
    // hello (0x01), three handshake messages, then records only.
    let mut kinds = Vec::new();
    let mut rest = &wire[..];
    while rest.len() >= 5 {
        let len = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        kinds.push(rest[4]);
        rest = &rest[(5 + len).min(rest.len())..];
    }
    assert_eq!(&kinds[..3], &[0x01, 0x03, 0x03]);
    assert!(kinds[3..].iter().all(|&k| k == 0x04), "{kinds:?}");
}

#[tokio::test]
async fn tampering_with_the_plaintext_hello_breaks_the_handshake() {
    let (mut l, server) = listener(Some(keys(2))).await;
    // Same length, different nick: the prologues differ.
    let (addr, _) = proxy(server, |bytes| {
        if let Some(i) = bytes.windows(6).position(|w| w == b"nick-a") {
            bytes[i + 5] = b'z';
        }
    })
    .await;
    let (a, b) = tokio::join!(
        Session::connect(addr, hello("a"), config(Some(keys(1)))),
        async { l.accept().await.unwrap().accept(hello("b")).await }
    );
    assert!(
        a.is_err(),
        "initiator must fail: {:?}",
        a.map(|s| s.is_encrypted())
    );
    assert!(b.is_err(), "responder must fail");
}
