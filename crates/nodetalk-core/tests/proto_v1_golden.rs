//! Golden tests against byte fixtures produced by the real NodeTalk 0.1.9
//! codec (`legacy/qt/tools/dump_v1_fixtures.cpp`, git tag v1.0.0).
//! Decoding a fixture must yield the expected message, and encoding that
//! message must reproduce the fixture byte for byte (Qt writes compact
//! JSON with sorted keys).
mod support;

use bytes::{Bytes, BytesMut};
use nodetalk_core::proto::v1::{
    Announce, Datagram, FileOffer, Frame, FrameCodec, FrameKind, Hello, Message, TextAckStatus,
};
use tokio_util::codec::{Decoder, Encoder};

const PEER: &str = "550e8400-e29b-41d4-a716-446655440000";
const FP: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const MSG: &str = "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f";
const XFER: &str = "0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d";

fn fixture(name: &str) -> Vec<u8> {
    let path = support::fixtures_dir().join("v1").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn decode_single(bytes: &[u8]) -> Frame {
    let mut buf = BytesMut::from(bytes);
    let frame = FrameCodec
        .decode(&mut buf)
        .unwrap()
        .expect("complete frame");
    assert!(buf.is_empty(), "trailing bytes after frame");
    frame
}

fn encode(frame: Frame) -> Vec<u8> {
    let mut out = BytesMut::new();
    FrameCodec.encode(frame, &mut out).unwrap();
    out.to_vec()
}

fn hello(nick: &str) -> Hello {
    Hello {
        proto: 1,
        peer_id: PEER.into(),
        fingerprint: FP.into(),
        nick: nick.into(),
        app_version: Some("0.1.9".into()),
        ..Hello::default()
    }
}

fn cases() -> Vec<(&'static str, Message)> {
    vec![
        ("hello", Message::Hello(hello("alice@laptop"))),
        ("hello_ack", Message::HelloAck(hello("bob"))),
        ("bye", Message::Bye { reason: None }),
        (
            "text",
            Message::Text {
                msg_id: MSG.into(),
                ts: 1_736_900_000,
                body: "hi".into(),
                reply_to: None,
                format: None,
                queued: None,
            },
        ),
        (
            "text_unicode",
            Message::Text {
                msg_id: MSG.into(),
                ts: 1_736_900_000,
                body: "Привет 👋\n\"quoted\"\t\\ </tag>".into(),
                reply_to: None,
                format: None,
                queued: None,
            },
        ),
        (
            "text_ack_delivered",
            Message::TextAck {
                msg_id: MSG.into(),
                status: TextAckStatus::Delivered,
            },
        ),
        (
            "text_ack_read",
            Message::TextAck {
                msg_id: MSG.into(),
                status: TextAckStatus::Read,
            },
        ),
        ("typing_on", Message::Typing { active: true }),
        ("typing_off", Message::Typing { active: false }),
        (
            "file_offer",
            Message::FileOffer(FileOffer {
                xfer_id: XFER.into(),
                name: "report.pdf".into(),
                size: 4_823_917,
                mime: "application/pdf".into(),
                sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".into(),
                chunk_size: 65_536,
                chunks: 74,
                ..FileOffer::default()
            }),
        ),
        (
            "file_offer_large",
            Message::FileOffer(FileOffer {
                xfer_id: XFER.into(),
                name: "disk.img".into(),
                size: 6_442_450_944,
                mime: String::new(),
                sha256: String::new(),
                chunk_size: 65_536,
                chunks: 98_304,
                ..FileOffer::default()
            }),
        ),
        (
            "file_accept",
            Message::FileAccept {
                xfer_id: XFER.into(),
                resume_offset: 0,
            },
        ),
        (
            "file_accept_resume",
            Message::FileAccept {
                xfer_id: XFER.into(),
                resume_offset: 1_048_576,
            },
        ),
        (
            "file_reject",
            Message::FileReject {
                xfer_id: XFER.into(),
                reason: "rejected".into(),
            },
        ),
        (
            "file_pause",
            Message::FilePause {
                xfer_id: XFER.into(),
            },
        ),
        (
            "file_resume",
            Message::FileResume {
                xfer_id: XFER.into(),
            },
        ),
        (
            "file_chunk_req",
            Message::FileChunkReq {
                xfer_id: XFER.into(),
                index: 12,
            },
        ),
        (
            "file_chunk_meta",
            Message::FileChunkMeta {
                xfer_id: XFER.into(),
                index: 12,
                size: 5,
            },
        ),
        (
            "file_complete",
            Message::FileComplete {
                xfer_id: XFER.into(),
                ok: true,
                sha256_ok: true,
            },
        ),
        (
            "file_complete_failed",
            Message::FileComplete {
                xfer_id: XFER.into(),
                ok: false,
                sha256_ok: false,
            },
        ),
    ]
}

#[test]
fn every_json_fixture_decodes_to_the_expected_message() {
    for (name, expected) in cases() {
        let frame = decode_single(&fixture(&format!("{name}.frame")));
        assert_eq!(frame.kind, FrameKind::Json, "{name}");
        assert_eq!(
            Message::from_json(&frame.payload).unwrap(),
            expected,
            "{name}"
        );
    }
}

#[test]
fn every_message_encodes_to_the_qt_bytes() {
    for (name, msg) in cases() {
        let bytes = encode(Frame::json(&msg).unwrap());
        assert_eq!(
            String::from_utf8_lossy(&bytes[5..]),
            String::from_utf8_lossy(&fixture(&format!("{name}.frame"))[5..]),
            "{name}"
        );
        assert_eq!(bytes, fixture(&format!("{name}.frame")), "{name}");
    }
}

#[test]
fn binary_chunk_fixture_round_trips() {
    let raw = fixture("file_chunk_body.frame");
    let frame = decode_single(&raw);
    assert_eq!(frame.kind, FrameKind::Binary);
    assert_eq!(&frame.payload[..], &[0x00, 0x01, 0x02, 0xfe, 0xff]);
    assert_eq!(
        encode(Frame::binary(Bytes::from_static(&[0, 1, 2, 0xfe, 0xff]))),
        raw
    );
}

fn announce() -> Announce {
    Announce {
        proto: 1,
        peer_id: PEER.into(),
        fingerprint: FP.into(),
        nick: "alice@laptop".into(),
        tcp_port: 45_823,
        ts: 1_736_900_000,
        app_version: Some("0.1.9".into()),
        ..Announce::default()
    }
}

#[test]
fn announce_datagram_round_trips() {
    let raw = fixture("announce.datagram");
    assert_eq!(
        Datagram::parse(&raw).unwrap(),
        Datagram::Announce(announce())
    );
    assert_eq!(Datagram::Announce(announce()).to_bytes(), raw);
}

#[test]
fn bye_datagram_round_trips() {
    let raw = fixture("announce_bye.datagram");
    let bye = Datagram::Bye {
        peer_id: PEER.into(),
    };
    assert_eq!(Datagram::parse(&raw).unwrap(), bye);
    assert_eq!(bye.to_bytes(), raw);
}
