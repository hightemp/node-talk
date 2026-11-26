//! Property tests: hostile input never panics the v1 decoders, and every
//! encodable message survives an encode/decode round trip.
use bytes::BytesMut;
use nodetalk_core::proto::v1::{Datagram, Frame, FrameCodec, Message, TextAckStatus};
use proptest::prelude::*;
use tokio_util::codec::{Decoder, Encoder};

fn arb_message() -> impl Strategy<Value = Message> {
    let s = ".{0,40}";
    prop_oneof![
        (s, any::<i64>(), ".{0,200}").prop_map(|(msg_id, ts, body)| Message::Text {
            msg_id,
            ts,
            body,
            reply_to: None,
            format: None,
            queued: None,
        }),
        (
            s,
            prop_oneof![Just(TextAckStatus::Delivered), Just(TextAckStatus::Read)]
        )
            .prop_map(|(msg_id, status)| Message::TextAck { msg_id, status }),
        any::<bool>().prop_map(|active| Message::Typing { active }),
        (s, any::<u64>()).prop_map(|(xfer_id, resume_offset)| Message::FileAccept {
            xfer_id,
            resume_offset
        }),
        (s, any::<u64>(), any::<u32>()).prop_map(|(xfer_id, index, size)| Message::FileChunkMeta {
            xfer_id,
            index,
            size
        }),
        (s, any::<bool>(), any::<bool>()).prop_map(|(xfer_id, ok, sha256_ok)| {
            Message::FileComplete {
                xfer_id,
                ok,
                sha256_ok,
            }
        }),
        proptest::option::of(s).prop_map(|reason| Message::Bye { reason }),
    ]
}

proptest! {
    #[test]
    fn frame_decoder_never_panics(chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..64), 0..16)) {
        let mut codec = FrameCodec;
        let mut buf = BytesMut::new();
        for chunk in chunks {
            buf.extend_from_slice(&chunk);
            while let Ok(Some(frame)) = codec.decode(&mut buf) {
                let _ = Message::from_json(&frame.payload);
            }
        }
    }

    #[test]
    fn json_and_datagram_parsers_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let _ = Message::from_json(&bytes);
        let _ = Datagram::parse(&bytes);
    }

    #[test]
    fn messages_round_trip_through_frames(msg in arb_message()) {
        let mut buf = BytesMut::new();
        FrameCodec.encode(Frame::json(&msg).unwrap(), &mut buf).unwrap();
        let frame = FrameCodec.decode(&mut buf).unwrap().unwrap();
        prop_assert!(buf.is_empty());
        prop_assert_eq!(Message::from_json(&frame.payload).unwrap(), msg);
    }
}
