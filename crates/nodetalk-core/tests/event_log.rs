//! T-511: event log — persisted with the clock's timestamp and published
//! on the core bus; kinds keep their 0.1.x names.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::events::{EventKind, EventLog};
use nodetalk_core::model::EventLevel;
use nodetalk_core::store::repo;
use support::node;

#[tokio::test]
async fn logging_persists_and_publishes() {
    let mut n = node::start("a", &[]).await;
    let log = EventLog::new(n.core.clone(), n.store.clone(), n.clock.clone());
    n.clock.set(1_800_000_000);
    log.log(
        EventLevel::Warn,
        EventKind::KeyChanged,
        Some("p1"),
        Some("fingerprint changed".into()),
    )
    .await;

    let published = n
        .wait_for(|e| match e {
            CoreEvent::EventLogged { event } if event.kind == "key_changed" => Some(event.clone()),
            _ => None,
        })
        .await;
    assert_eq!(
        (published.ts, published.level),
        (1_800_000_000, EventLevel::Warn)
    );
    assert!(published.id > 0, "published with its database id");
    let stored = n
        .store
        .call(|c| repo::events::recent(c, &Default::default(), 1))
        .await
        .unwrap();
    assert_eq!(stored, vec![published]);
}

#[tokio::test]
async fn services_log_through_the_bus() {
    let mut a = node::start("a", &[]).await;
    let b = node::start("b", &[]).await;
    a.discovery.send(b.announce()).await.unwrap();
    let ev = a
        .wait_for(|e| match e {
            CoreEvent::EventLogged { event } if event.kind == "peer_discovered" => {
                Some(event.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(ev.peer_id.as_deref(), Some("b"));
}

#[test]
fn kinds_keep_their_wire_names() {
    let names: Vec<&str> = EventKind::ALL.iter().map(|k| k.as_str()).collect();
    for legacy in [
        "peer_discovered",
        "peer_lost",
        "trust_accepted",
        "file_offered",
        "file_accepted",
        "file_rejected",
        "file_paused",
        "file_resumed",
        "file_failed",
        "file_completed",
    ] {
        assert!(names.contains(&legacy), "{legacy}");
    }
    for new in [
        "key_changed",
        "proto_upgraded",
        "downgrade_rejected",
        "queue_flushed",
        "import_done",
    ] {
        assert!(names.contains(&new), "{new}");
    }
    assert_eq!(
        EventKind::from_str_opt("file_paused"),
        Some(EventKind::FilePaused)
    );
    assert_eq!(EventKind::from_str_opt("nope"), None);
}
