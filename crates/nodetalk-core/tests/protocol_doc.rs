//! T-901: `docs/PROTOCOL.md` is checked against the code. Every v1
//! example decodes with the frozen v1 codec and re-encodes to the same
//! bytes; every v2 example is tolerated by it (0.1.x-style readers must
//! not choke on v2 traffic); test vectors match the fixtures.
mod support;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nodetalk_core::identity::safety_code;
use nodetalk_core::proto::v1::{Datagram, Message};

fn doc() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/PROTOCOL.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Fenced blocks as (info string, body).
fn blocks(doc: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut lines = doc.lines();
    while let Some(line) = lines.next() {
        let Some(info) = line.trim_start().strip_prefix("```") else {
            continue;
        };
        let info = info.trim().to_owned();
        let mut body = Vec::new();
        for l in lines.by_ref() {
            if l.trim_start().starts_with("```") {
                break;
            }
            body.push(l.trim());
        }
        out.push((info, body.join("\n")));
    }
    out
}

fn tagged(tag: &str) -> Vec<String> {
    blocks(&doc())
        .into_iter()
        .filter(|(info, _)| info == &format!("json {tag}"))
        .map(|(_, body)| body)
        .collect()
}

/// Bytes of a hex dump block (`00 01 …  ascii` per line).
fn hex_dump(body: &str) -> Vec<u8> {
    body.lines()
        .flat_map(|l| l.split("   ").next().unwrap_or("").split_whitespace())
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(support::fixtures_dir().join("v1").join(name)).unwrap()
}

#[test]
fn v1_frame_examples_round_trip_exactly() {
    let examples = tagged("v1-frame");
    assert!(examples.len() >= 13, "found {} v1 frames", examples.len());
    for json in examples {
        let msg = Message::from_json(json.as_bytes()).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_ne!(msg, Message::Unknown, "{json}");
        assert_eq!(String::from_utf8(msg.to_json()).unwrap(), json);
    }
}

#[test]
fn v1_datagram_examples_round_trip_exactly() {
    let examples = tagged("v1-datagram");
    assert_eq!(examples.len(), 2);
    for json in examples {
        let d = Datagram::parse(json.as_bytes()).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(String::from_utf8(d.to_bytes()).unwrap(), json);
    }
}

#[test]
fn v2_examples_are_tolerated_by_the_v1_codec() {
    let frames = tagged("v2-frame");
    assert!(frames.len() >= 9, "found {} v2 frames", frames.len());
    for json in frames {
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(value["type"].is_string(), "{json}");
        Message::from_json(json.as_bytes()).unwrap_or_else(|e| panic!("{json}: {e}"));
    }
    for json in tagged("v2-datagram") {
        assert!(matches!(
            Datagram::parse(json.as_bytes()).unwrap(),
            Datagram::Announce(_)
        ));
    }
}

#[test]
fn keys_in_examples_are_32_byte_base64() {
    for json in tagged("v2-frame").into_iter().chain(tagged("v2-datagram")) {
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        if let Some(pk) = value["pk"].as_str() {
            assert_eq!(STANDARD.decode(pk).unwrap().len(), 32, "{pk}");
        }
    }
}

#[test]
fn safety_code_vector_matches_the_code_and_fixture() {
    let doc = doc();
    let line = |prefix: &str| {
        doc.lines()
            .find_map(|l| l.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("no `{prefix}` line"))
            .trim()
            .to_owned()
    };
    assert_eq!(line("pk           "), STANDARD.encode([0u8; 32]));
    let code = line("safety code  ");
    assert_eq!(code, safety_code(&[0u8; 32]));
    let fixture =
        std::fs::read_to_string(support::fixtures_dir().join("safety_code_zero_key.txt")).unwrap();
    assert_eq!(code, fixture.trim());
}

#[test]
fn hex_dumps_match_the_fixtures() {
    let dumps: Vec<Vec<u8>> = blocks(&doc())
        .into_iter()
        .filter(|(info, body)| info.is_empty() && body.starts_with("00 00 00"))
        .map(|(_, body)| hex_dump(&body))
        .collect();
    assert_eq!(dumps.len(), 2);
    assert_eq!(dumps[0], fixture("typing_on.frame"));
    assert_eq!(dumps[1], fixture("bye.frame"));
}
