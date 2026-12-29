//! T-1501: `share_*` messages (docs/PROTOCOL.md §14.8). Each golden
//! fixture decodes to the expected message and encodes back byte for
//! byte (compact JSON, sorted keys, like every other message).
mod support;

use nodetalk_core::proto::v1::Message;
use nodetalk_core::proto::v2::caps;
use nodetalk_core::proto::v2::share::{
    Conflict, EntryKind, Right, Rights, ShareEntry, ShareErrorCode, ShareInfo, ShareResult,
};

const REQ: &str = "7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f";
const SHARE: &str = "3f2e1d0c-9b8a-4765-a432-10fedcba9876";
const XFER: &str = "0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d";

fn fixture(name: &str) -> Vec<u8> {
    let path = support::fixtures_dir().join("v2/share").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn golden(name: &str, expected: &Message) {
    let bytes = fixture(name);
    assert_eq!(&Message::from_json(&bytes).unwrap(), expected, "{name}");
    assert_eq!(
        String::from_utf8(expected.to_json()).unwrap(),
        String::from_utf8(bytes).unwrap(),
        "{name}"
    );
}

fn ok() -> ShareResult {
    ShareResult {
        req_id: REQ.into(),
        ok: true,
        ..ShareResult::default()
    }
}

#[test]
fn requests_match_the_fixtures() {
    golden("list.json", &Message::ShareList { req_id: REQ.into() });
    golden(
        "ls.json",
        &Message::ShareLs {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/2026".into(),
            offset: Some(0),
            limit: Some(200),
        },
    );
    golden(
        "stat.json",
        &Message::ShareStat {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/cat.jpg".into(),
        },
    );
    golden(
        "mkdir.json",
        &Message::ShareMkdir {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/new".into(),
        },
    );
    golden(
        "rename.json",
        &Message::ShareRename {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/cat.jpg".into(),
            to: "archive/cat.jpg".into(),
            overwrite: Some(false),
        },
    );
    golden(
        "delete.json",
        &Message::ShareDelete {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/old".into(),
        },
    );
    golden(
        "get.json",
        &Message::ShareGet {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/cat.jpg".into(),
            xfer_id: XFER.into(),
        },
    );
    golden(
        "put.json",
        &Message::SharePut {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "inbox/report.pdf".into(),
            xfer_id: XFER.into(),
            size: 48_213,
            conflict: Conflict::KeepBoth,
        },
    );
}

#[test]
fn thumbnails_match_the_fixtures() {
    // T-1509: behind the `share_thumb` cap.
    assert!(caps::LOCAL.contains(&caps::SHARE_THUMB));
    golden(
        "thumb.json",
        &Message::ShareThumb {
            req_id: REQ.into(),
            share: SHARE.into(),
            path: "photos/cat.jpg".into(),
        },
    );
    golden(
        "result-thumb.json",
        &Message::ShareResult(ShareResult {
            thumb: Some("/9j/4AAQSkZJRg==".into()),
            width: Some(4032),
            height: Some(3024),
            ..ok()
        }),
    );
}

#[test]
fn strangers_and_changes_match_the_fixtures() {
    // T-1511: the owner's lists changed; no cap of its own (1.2 peers
    // ignore an unknown type).
    golden("changed.json", &Message::ShareChanged {});
    // The answer to a peer we do not trust yet.
    let list = Message::ShareList { req_id: REQ.into() };
    let empty = Message::ShareResult(nodetalk_core::shares::ops::stranger(&list).unwrap());
    golden("result-list-empty.json", &empty);
}

#[test]
fn results_match_the_fixtures() {
    golden(
        "result-list.json",
        &Message::ShareResult(ShareResult {
            shares: Some(vec![ShareInfo {
                id: SHARE.into(),
                name: "Photos".into(),
                rights: Rights::from([Right::List, Right::Download, Right::Upload]),
            }]),
            ..ok()
        }),
    );
    golden(
        "result-ls.json",
        &Message::ShareResult(ShareResult {
            entries: Some(vec![
                ShareEntry {
                    name: "2026".into(),
                    kind: EntryKind::Dir,
                    size: 0,
                    mtime: 1_736_900_000,
                },
                ShareEntry {
                    name: "cat.jpg".into(),
                    kind: EntryKind::File,
                    size: 300_000,
                    mtime: 1_736_900_060,
                },
            ]),
            more: Some(false),
            ..ok()
        }),
    );
    golden(
        "result-put.json",
        &Message::ShareResult(ShareResult {
            path: Some("inbox/report (1).pdf".into()),
            ..ok()
        }),
    );
    golden(
        "result-error.json",
        &Message::ShareResult(ShareResult {
            req_id: REQ.into(),
            ok: false,
            error: Some(ShareErrorCode::NotFound),
            ..ShareResult::default()
        }),
    );
}

#[test]
fn newer_peers_values_are_tolerated() {
    // Unknown rights, error codes and entry kinds from a newer peer do
    // not break the message.
    let m = Message::from_json(
        br#"{"type":"share_result","req_id":"r","ok":false,"error":"quota","shares":[{"id":"s","name":"n","rights":["list","future"]}],"entries":[{"name":"x","kind":"socket","size":1.0,"mtime":5}]}"#,
    )
    .unwrap();
    let Message::ShareResult(r) = m else {
        panic!("expected share_result")
    };
    assert_eq!(r.error, Some(ShareErrorCode::Other));
    assert_eq!(
        r.shares.unwrap()[0].rights,
        Rights::from([Right::List]),
        "unknown rights are dropped"
    );
    let e = &r.entries.unwrap()[0];
    assert_eq!((e.kind, e.size), (EntryKind::Other, 1));

    // An unknown conflict policy is the safe one.
    let m = Message::from_json(
        br#"{"type":"share_put","req_id":"r","share":"s","path":"a","xfer_id":"x","size":1,"conflict":"merge"}"#,
    )
    .unwrap();
    assert!(matches!(
        m,
        Message::SharePut {
            conflict: Conflict::Fail,
            ..
        }
    ));
}

#[test]
fn ids_and_paths_are_required() {
    for json in [
        r#"{"type":"share_list"}"#,
        r#"{"type":"share_ls","req_id":"r","path":""}"#,
        r#"{"type":"share_get","req_id":"r","share":"s","path":"a"}"#,
        r#"{"type":"share_thumb","req_id":"r","share":"s"}"#,
        r#"{"type":"share_result","ok":true}"#,
    ] {
        assert!(Message::from_json(json.as_bytes()).is_err(), "{json}");
    }
}

#[test]
fn rights_round_trip_as_names_and_bits() {
    let all = Rights::all();
    assert_eq!(
        all.names(),
        vec![
            "list",
            "download",
            "upload",
            "overwrite",
            "rename",
            "delete"
        ]
    );
    assert_eq!(Rights::from_bits(all.bits()), all);
    let r = Rights::from([Right::List, Right::Delete]);
    assert!(r.has(Right::Delete) && !r.has(Right::Upload));
    assert_eq!(Rights::from_bits(r.bits()), r);
    // Bits from a newer build are ignored.
    assert_eq!(Rights::from_bits(0xFF00 | r.bits()), r);
}

#[test]
fn the_share_cap_has_its_name() {
    assert_eq!(caps::SHARE, "share");
}
