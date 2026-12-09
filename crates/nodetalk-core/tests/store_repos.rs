//! T-503: typed repositories over the migrated schema.
mod support;

use nodetalk_core::model::{
    Direction, Draft, Event, EventLevel, Message, MessageFormat, MessageKind, MessageStatus, Peer,
    Transfer, TransferState, Trust,
};
use nodetalk_core::shares::{Share, ShareKind, SharePeer};
use nodetalk_core::store::{self, repo, settings};
use rusqlite::Connection;

fn db(dir: &support::TempDir) -> Connection {
    store::open_and_migrate(&dir.path().join("db.sqlite"))
        .unwrap()
        .0
}

fn qt_db(dir: &support::TempDir) -> Connection {
    let dst = dir.path().join("nodetalk.sqlite");
    std::fs::copy(
        support::fixtures_dir().join("v1/nodetalk-0.1.9.sqlite"),
        &dst,
    )
    .unwrap();
    store::open_and_migrate(&dst).unwrap().0
}

fn peer(id: &str) -> Peer {
    Peer {
        id: id.into(),
        fingerprint: format!("fp-{id}"),
        nickname: format!("nick-{id}"),
        created_at: 100,
        ..Peer::default()
    }
}

fn msg(id: &str, peer: &str, ts: i64, body: &str) -> Message {
    Message {
        id: id.into(),
        peer_id: peer.into(),
        direction: Direction::Outgoing,
        body: body.into(),
        ts,
        status: MessageStatus::Sent,
        ..Message::default()
    }
}

// ---------------------------------------------------------------- peers

#[test]
fn peers_upsert_get_and_list() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    let mut p = peer("p1");
    p.caps = vec!["noise".into(), "reply".into()];
    p.pubkey = Some("pk".into());
    p.proto_max = 2;
    repo::peers::upsert(&c, &p).unwrap();
    assert_eq!(repo::peers::get(&c, "p1").unwrap(), Some(p.clone()));
    assert_eq!(repo::peers::get(&c, "nope").unwrap(), None);

    p.nickname = "renamed".into();
    repo::peers::upsert(&c, &p).unwrap();
    repo::peers::upsert(&c, &peer("p0")).unwrap();
    let all = repo::peers::list(&c).unwrap();
    assert_eq!(
        all.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["p0", "p1"]
    );
    assert_eq!(all[1].nickname, "renamed");
}

#[test]
fn peers_targeted_updates() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::set_trust(&c, "p", Trust::Blocked).unwrap();
    repo::peers::set_display_name(&c, "p", Some("Pat")).unwrap();
    repo::peers::touch(&c, "p", "10.0.0.5", 45823, 999).unwrap();
    repo::peers::set_flags(&c, "p", true, true).unwrap();
    let got = repo::peers::get(&c, "p").unwrap().unwrap();
    assert_eq!(got.trust, Trust::Blocked);
    assert_eq!(got.display_name.as_deref(), Some("Pat"));
    assert_eq!(
        (got.last_ip.as_deref(), got.last_port, got.last_seen),
        (Some("10.0.0.5"), Some(45823), Some(999))
    );
    assert!(got.pinned && got.muted);
    assert_eq!(got.shown_name(), "Pat");
    repo::peers::set_display_name(&c, "p", None).unwrap();
    assert_eq!(
        repo::peers::get(&c, "p").unwrap().unwrap().shown_name(),
        "nick-p"
    );
    assert!(
        !repo::peers::set_trust(&c, "missing", Trust::Trusted).unwrap(),
        "reports missing rows"
    );
}

#[test]
fn peers_written_by_0_1_9_are_readable() {
    let dir = support::TempDir::new("nt-repo");
    let c = qt_db(&dir);
    let all = repo::peers::list(&c).unwrap();
    assert_eq!(all.len(), 3);
    let alice = repo::peers::get(&c, "aaaaaaaa-0000-4000-8000-000000000001")
        .unwrap()
        .unwrap();
    assert_eq!(alice.trust, Trust::Trusted);
    assert_eq!(alice.shown_name(), "Alice (office)");
    assert_eq!(alice.last_port, Some(45823));
    assert_eq!(alice.proto_max, 1);
    assert!(alice.caps.is_empty());
    let bob = repo::peers::get(&c, "aaaaaaaa-0000-4000-8000-000000000002")
        .unwrap()
        .unwrap();
    assert_eq!(bob.display_name, None, "empty display name reads as None");
    let mallory = repo::peers::get(&c, "aaaaaaaa-0000-4000-8000-000000000003")
        .unwrap()
        .unwrap();
    assert_eq!(mallory.trust, Trust::Blocked);
}

// ------------------------------------------------------------- messages

#[test]
fn messages_insert_get_and_update_status() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    let mut m = msg("m1", "p", 10, "hello");
    m.format = MessageFormat::Markdown;
    m.reply_to = Some("m0".into());
    repo::messages::insert(&c, &m).unwrap();
    assert_eq!(repo::messages::get(&c, "m1").unwrap(), Some(m.clone()));
    assert!(
        repo::messages::insert(&c, &m).is_err(),
        "duplicate ids are rejected"
    );
    assert!(!repo::messages::insert_if_absent(&c, &m).unwrap());
    repo::messages::set_status(&c, "m1", MessageStatus::Read).unwrap();
    assert_eq!(
        repo::messages::get(&c, "m1").unwrap().unwrap().status,
        MessageStatus::Read
    );
}

#[test]
fn messages_page_backwards_in_chronological_order() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::upsert(&c, &peer("q")).unwrap();
    for i in 1..=10 {
        repo::messages::insert(&c, &msg(&format!("m{i:02}"), "p", i / 2, "x")).unwrap(); // duplicate ts
    }
    repo::messages::insert(&c, &msg("other", "q", 5, "x")).unwrap();
    let ids = |v: Vec<Message>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();

    let last = repo::messages::page(&c, "p", None, 4).unwrap();
    assert_eq!(ids(last), ["m07", "m08", "m09", "m10"]);
    let before = repo::messages::page(&c, "p", Some("m07"), 4).unwrap();
    assert_eq!(ids(before), ["m03", "m04", "m05", "m06"]);
    let first = repo::messages::page(&c, "p", Some("m03"), 4).unwrap();
    assert_eq!(ids(first), ["m01", "m02"]);
    assert!(repo::messages::page(&c, "p", Some("unknown"), 4).is_err());
}

#[test]
fn messages_edit_delete_and_queue() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    let mut q1 = msg("q1", "p", 20, "later 1");
    q1.status = MessageStatus::Queued;
    let mut q2 = msg("q2", "p", 10, "later 2");
    q2.status = MessageStatus::Queued;
    repo::messages::insert(&c, &q1).unwrap();
    repo::messages::insert(&c, &q2).unwrap();
    repo::messages::insert(&c, &msg("s", "p", 5, "sent")).unwrap();
    let queued: Vec<_> = repo::messages::queued(&c, "p")
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(queued, ["q2", "q1"], "oldest first");

    repo::messages::edit(&c, "s", "edited", 30).unwrap();
    let s = repo::messages::get(&c, "s").unwrap().unwrap();
    assert_eq!((s.body.as_str(), s.edited_at), ("edited", Some(30)));

    repo::messages::mark_deleted(&c, "s", 40).unwrap();
    let s = repo::messages::get(&c, "s").unwrap().unwrap();
    assert_eq!(
        (s.body.as_str(), s.deleted_at),
        ("", Some(40)),
        "deleted for everyone keeps a tombstone"
    );
    repo::messages::delete(&c, "q1").unwrap();
    assert_eq!(repo::messages::get(&c, "q1").unwrap(), None);
}

#[test]
fn messages_search_uses_fts_and_ignores_deleted() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::upsert(&c, &peer("q")).unwrap();
    repo::messages::insert(&c, &msg("a", "p", 1, "Quarterly report draft")).unwrap();
    repo::messages::insert(&c, &msg("b", "p", 2, "Отчёт за квартал")).unwrap();
    repo::messages::insert(&c, &msg("c", "q", 3, "report from q")).unwrap();
    repo::messages::insert(&c, &msg("d", "p", 4, "old report")).unwrap();
    repo::messages::mark_deleted(&c, "d", 5).unwrap();
    let ids = |v: Vec<Message>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();

    assert_eq!(
        ids(repo::messages::search(&c, None, "report", 10).unwrap()),
        ["c", "a"],
        "newest first"
    );
    assert_eq!(
        ids(repo::messages::search(&c, Some("p"), "repo", 10).unwrap()),
        ["a"],
        "prefix match, peer filter"
    );
    assert_eq!(
        ids(repo::messages::search(&c, None, "ОТЧЁТ", 10).unwrap()),
        ["b"],
        "case-insensitive cyrillic"
    );
    // FTS syntax characters in user input never error.
    assert!(repo::messages::search(&c, None, "\"report OR (", 10).is_ok());
    // Input without word characters falls back to substring search.
    repo::messages::insert(&c, &msg("e", "p", 6, "price: 100% :)")).unwrap();
    assert_eq!(
        ids(repo::messages::search(&c, None, "%", 10).unwrap()),
        ["e"]
    );
    assert!(
        repo::messages::search(&c, None, "   ", 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn messages_written_by_0_1_9_are_readable() {
    let dir = support::TempDir::new("nt-repo");
    let c = qt_db(&dir);
    let page = repo::messages::page(&c, "aaaaaaaa-0000-4000-8000-000000000001", None, 50).unwrap();
    assert_eq!(page.len(), 4);
    assert_eq!(page[1].direction, Direction::Incoming);
    assert_eq!(page[2].status, MessageStatus::Failed);
    assert_eq!(page[3].kind, MessageKind::File);
    assert_eq!(page[0].format, MessageFormat::Plain);
}

// ------------------------------------------------------------ transfers

fn xfer(id: &str, state: TransferState) -> Transfer {
    Transfer {
        id: id.into(),
        peer_id: "p".into(),
        direction: Direction::Incoming,
        file_name: format!("{id}.bin"),
        file_size: 6_442_450_944,
        local_path: format!("/tmp/{id}"),
        state,
        started_at: Some(1),
        ..Transfer::default()
    }
}

#[test]
fn transfers_lifecycle() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    let mut t = xfer("t1", TransferState::Pending);
    t.thumb = Some(vec![1, 2, 3]);
    t.width = Some(320);
    repo::transfers::upsert(&c, &t).unwrap();
    assert_eq!(repo::transfers::get(&c, "t1").unwrap(), Some(t.clone()));
    repo::transfers::upsert(&c, &xfer("t2", TransferState::Done)).unwrap();
    repo::transfers::upsert(&c, &xfer("t3", TransferState::Paused)).unwrap();

    repo::transfers::set_progress(&c, "t1", 1024, TransferState::Active).unwrap();
    let active: Vec<_> = repo::transfers::active(&c)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(active, ["t1", "t3"]);
    repo::transfers::finish(&c, "t1", TransferState::Failed, 50).unwrap();
    let t1 = repo::transfers::get(&c, "t1").unwrap().unwrap();
    assert_eq!(
        (t1.bytes_done, t1.state, t1.finished_at),
        (1024, TransferState::Failed, Some(50))
    );
    assert_eq!(repo::transfers::for_peer(&c, "p").unwrap().len(), 3);

    // T-807: the transfers screen lists newest first and can hide
    // finished rows without losing them (chat file cards keep working).
    let mut late = xfer("t4", TransferState::Cancelled);
    late.started_at = Some(9);
    repo::transfers::upsert(&c, &late).unwrap();
    let ids = |v: Vec<Transfer>| v.into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(
        ids(repo::transfers::recent(&c, 10).unwrap()),
        ["t4", "t3", "t2", "t1"]
    );
    assert_eq!(ids(repo::transfers::recent(&c, 2).unwrap()), ["t4", "t3"]);
    // Only finished ones can be hidden; a paused one stays.
    assert_eq!(
        repo::transfers::hide(&c, Some(&["t2".into(), "t3".into()])).unwrap(),
        1
    );
    assert_eq!(
        ids(repo::transfers::recent(&c, 10).unwrap()),
        ["t4", "t3", "t1"]
    );
    assert_eq!(repo::transfers::hide(&c, None).unwrap(), 2);
    assert_eq!(ids(repo::transfers::recent(&c, 10).unwrap()), ["t3"]);
    assert_eq!(repo::transfers::for_peer(&c, "p").unwrap().len(), 4);
    assert!(repo::transfers::get(&c, "t2").unwrap().is_some());
}

#[test]
fn transfers_written_by_0_1_9_are_readable() {
    let dir = support::TempDir::new("nt-repo");
    let c = qt_db(&dir);
    let t = repo::transfers::get(&c, "x0000001-0000-4000-8000-000000000002")
        .unwrap()
        .unwrap();
    assert_eq!(
        (t.state, t.file_size, t.bytes_done),
        (TransferState::Paused, 6_442_450_944, 1_048_576)
    );
    assert_eq!(t.message_id, None);
    let done = repo::transfers::get(&c, "x0000001-0000-4000-8000-000000000001")
        .unwrap()
        .unwrap();
    assert_eq!(
        done.message_id.as_deref(),
        Some("m0000001-0000-4000-8000-000000000004")
    );
}

// --------------------------------------------------------------- events

#[test]
fn events_insert_and_filter() {
    let dir = support::TempDir::new("nt-repo");
    let c = qt_db(&dir);
    let id = repo::events::insert(
        &c,
        &Event {
            id: 0,
            ts: 1_736_900_100,
            level: EventLevel::Warn,
            kind: "key_changed".into(),
            peer_id: Some("x".into()),
            text: None,
        },
    )
    .unwrap();
    assert!(id > 4);
    let recent = repo::events::recent(&c, &repo::events::Filter::default(), 3).unwrap();
    assert_eq!(
        recent.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["key_changed", "file_failed", "file_paused"]
    );
    assert_eq!(recent[1].peer_id, None, "empty peer id reads as None");
    let warns = repo::events::recent(
        &c,
        &repo::events::Filter {
            level: Some(EventLevel::Warn),
            ..Default::default()
        },
        10,
    )
    .unwrap();
    assert_eq!(warns.len(), 2);
    let alice = repo::events::recent(
        &c,
        &repo::events::Filter {
            peer_id: Some("aaaaaaaa-0000-4000-8000-000000000001".into()),
            kind: Some("trust_accepted".into()),
            ..Default::default()
        },
        10,
    )
    .unwrap();
    assert_eq!(alice.len(), 1);
}

// ------------------------------------------------- reactions and drafts

#[test]
fn reactions_toggle_and_group_by_message() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::messages::insert(&c, &msg("m", "p", 1, "x")).unwrap();
    repo::messages::insert(&c, &msg("n", "p", 2, "y")).unwrap();
    repo::reactions::add(&c, "m", "self", "👍", 3).unwrap();
    repo::reactions::add(&c, "m", "self", "👍", 4).unwrap(); // idempotent
    repo::reactions::add(&c, "m", "p", "🔥", 5).unwrap();
    repo::reactions::add(&c, "n", "p", "👍", 6).unwrap();
    repo::reactions::remove(&c, "n", "p", "👍").unwrap();
    let map = repo::reactions::for_messages(&c, &["m", "n"]).unwrap();
    let m: Vec<_> = map["m"]
        .iter()
        .map(|r| (r.author.as_str(), r.emoji.as_str()))
        .collect();
    assert_eq!(m, [("self", "👍"), ("p", "🔥")]);
    assert!(!map.contains_key("n"));
}

#[test]
fn drafts_save_get_clear() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    assert_eq!(repo::drafts::get(&c, "p").unwrap(), None);
    let d = Draft {
        peer_id: "p".into(),
        body: "half-typed".into(),
        reply_to: Some("m".into()),
        updated_at: 7,
    };
    repo::drafts::save(&c, &d).unwrap();
    assert_eq!(repo::drafts::get(&c, "p").unwrap(), Some(d));
    repo::drafts::clear(&c, "p").unwrap();
    assert_eq!(repo::drafts::get(&c, "p").unwrap(), None);
}

// ------------------------------------------------------------- settings

#[test]
fn settings_typed_keys_with_defaults() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    assert_eq!(
        settings::get(&c, &settings::DISCOVERY_PORT).unwrap(),
        45_821
    );
    assert_eq!(
        settings::get(&c, &settings::MULTICAST_GROUP).unwrap(),
        "239.255.42.99"
    );
    assert!(settings::get(&c, &settings::NOTIFICATIONS_ENABLED).unwrap());
    assert_eq!(
        settings::get(&c, &settings::LANGUAGE).unwrap(),
        "en",
        "English by default (FR-L1)"
    );
    settings::set(&c, &settings::TCP_PORT, &45_900).unwrap();
    settings::set(&c, &settings::CLOSE_TO_TRAY, &true).unwrap();
    assert_eq!(settings::get(&c, &settings::TCP_PORT).unwrap(), 45_900);
    assert!(settings::get(&c, &settings::CLOSE_TO_TRAY).unwrap());
    let raw: String = c
        .query_row(
            "SELECT value FROM settings WHERE key='tray.close_to_tray'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(raw, "1", "bools stored like 0.1.x");
    // Garbage falls back to the default instead of failing.
    settings::set_raw(&c, "net.peer_timeout", "soon").unwrap();
    assert_eq!(settings::get(&c, &settings::PEER_TIMEOUT_SECS).unwrap(), 20);
    assert_eq!(
        settings::get_raw(&c, "net.peer_timeout")
            .unwrap()
            .as_deref(),
        Some("soon")
    );
}

#[test]
fn settings_written_by_0_1_9_are_honoured() {
    let dir = support::TempDir::new("nt-repo");
    let c = qt_db(&dir);
    assert_eq!(
        settings::get(&c, &settings::PEER_ID).unwrap(),
        "11111111-2222-4333-8444-555555555555"
    );
    assert_eq!(
        settings::get(&c, &settings::DISPLAY_NAME).unwrap(),
        "me@desk"
    );
    assert_eq!(settings::get(&c, &settings::TCP_PORT).unwrap(), 45_900);
    assert_eq!(
        settings::get(&c, &settings::MAX_PARALLEL_TRANSFERS).unwrap(),
        2
    );
    assert!(!settings::get(&c, &settings::NOTIFICATIONS_ENABLED).unwrap());
    assert_eq!(settings::get(&c, &settings::LANGUAGE).unwrap(), "ru");
}

#[test]
fn unread_counts_incoming_not_read_and_not_deleted() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::upsert(&c, &peer("q")).unwrap();
    let incoming = |id: &str, peer: &str, status: MessageStatus| Message {
        direction: Direction::Incoming,
        status,
        ..msg(id, peer, 1, "x")
    };
    repo::messages::insert(&c, &incoming("a", "p", MessageStatus::Delivered)).unwrap();
    repo::messages::insert(&c, &incoming("b", "p", MessageStatus::Delivered)).unwrap();
    repo::messages::insert(&c, &incoming("c", "q", MessageStatus::Delivered)).unwrap();
    repo::messages::insert(&c, &incoming("d", "p", MessageStatus::Read)).unwrap();
    repo::messages::insert(&c, &msg("e", "p", 2, "mine")).unwrap();
    repo::messages::insert(&c, &incoming("f", "p", MessageStatus::Delivered)).unwrap();
    repo::messages::mark_deleted(&c, "f", 3).unwrap();
    assert_eq!(repo::messages::unread_count(&c, None).unwrap(), 3);
    assert_eq!(repo::messages::unread_count(&c, Some("p")).unwrap(), 2);
    let mut by_peer = repo::messages::unread_by_peer(&c).unwrap();
    by_peer.sort();
    assert_eq!(by_peer, vec![("p".to_owned(), 2), ("q".to_owned(), 1)]);
}

#[test]
fn deleting_a_peer_removes_its_history() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::upsert(&c, &peer("q")).unwrap();
    repo::messages::insert(&c, &msg("m1", "p", 1, "hello")).unwrap();
    repo::messages::insert(&c, &msg("m2", "q", 2, "keep")).unwrap();
    repo::transfers::upsert(&c, &xfer("t1", TransferState::Done)).unwrap();
    repo::drafts::save(
        &c,
        &nodetalk_core::model::Draft {
            peer_id: "p".into(),
            body: "draft".into(),
            reply_to: None,
            updated_at: 1,
        },
    )
    .unwrap();

    assert!(repo::peers::delete(&c, "p").unwrap());
    assert!(repo::peers::get(&c, "p").unwrap().is_none());
    assert!(repo::messages::get(&c, "m1").unwrap().is_none());
    assert!(repo::messages::get(&c, "m2").unwrap().is_some());
    assert!(repo::transfers::get(&c, "t1").unwrap().is_none());
    assert!(repo::drafts::get(&c, "p").unwrap().is_none());
    assert!(!repo::peers::delete(&c, "p").unwrap());
}

// ---------------------------------------------------------------- shares (T-1501)

fn share(id: &str, peers: &[(&str, nodetalk_core::proto::v2::share::Rights)]) -> Share {
    Share {
        id: id.into(),
        name: format!("Share {id}"),
        kind: ShareKind::Folder,
        root: format!("/data/{id}"),
        trash: true,
        created_at: 10,
        peers: peers
            .iter()
            .map(|(p, r)| SharePeer {
                peer_id: (*p).into(),
                rights: *r,
            })
            .collect(),
    }
}

#[test]
fn shares_round_trip_with_their_peers() {
    use nodetalk_core::proto::v2::share::{Right, Rights};
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    repo::peers::upsert(&c, &peer("q")).unwrap();
    let read = Rights::from([Right::List, Right::Download]);
    let mut a = share("a", &[("p", read), ("q", Rights::all())]);
    repo::shares::save(&c, &a).unwrap();
    let mut whole = share("w", &[("p", Rights::all())]);
    whole.kind = ShareKind::WholeComputer;
    whole.trash = false;
    whole.created_at = 20;
    repo::shares::save(&c, &whole).unwrap();

    assert_eq!(repo::shares::get(&c, "a").unwrap(), Some(a.clone()));
    assert_eq!(
        repo::shares::list(&c).unwrap(),
        vec![a.clone(), whole.clone()]
    );

    // Saving again replaces the name, settings and peer list.
    a.name = "Renamed".into();
    a.trash = false;
    a.peers = vec![SharePeer {
        peer_id: "q".into(),
        rights: read,
    }];
    repo::shares::save(&c, &a).unwrap();
    assert_eq!(repo::shares::get(&c, "a").unwrap(), Some(a.clone()));

    // A removed peer leaves every share's list.
    repo::peers::delete(&c, "q").unwrap();
    assert!(
        repo::shares::get(&c, "a")
            .unwrap()
            .unwrap()
            .peers
            .is_empty()
    );

    assert!(repo::shares::delete(&c, "a").unwrap());
    assert!(!repo::shares::delete(&c, "a").unwrap());
    assert_eq!(repo::shares::list(&c).unwrap(), vec![whole]);
}

#[test]
fn sharing_is_off_by_default() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    assert!(!settings::get(&c, &settings::SHARING_ENABLED).unwrap());
}

#[test]
fn share_transfers_keep_their_share() {
    let dir = support::TempDir::new("nt-repo");
    let c = db(&dir);
    repo::peers::upsert(&c, &peer("p")).unwrap();
    let mut t = xfer("s1", TransferState::Pending);
    t.share_id = Some("share".into());
    t.share_path = Some("docs/a.txt".into());
    t.share_mine = true;
    t.share_replace = true;
    repo::transfers::upsert(&c, &t).unwrap();
    assert_eq!(repo::transfers::get(&c, "s1").unwrap(), Some(t));
    // Chat files have none.
    repo::transfers::upsert(&c, &xfer("c1", TransferState::Pending)).unwrap();
    let plain = repo::transfers::get(&c, "c1").unwrap().unwrap();
    assert_eq!(
        (plain.share_id, plain.share_mine, plain.share_replace),
        (None, false, false)
    );
}
