//! T-1005: another NodeTalk announcing our identity is logged and
//! reported once per address while it keeps announcing.
mod support;

use nodetalk_core::CoreEvent;
use nodetalk_core::discovery::DiscoveryEvent;
use std::net::{IpAddr, Ipv4Addr};
use support::node;

const TWIN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 77));

#[tokio::test]
async fn a_copy_of_our_identity_is_reported_once_while_it_lasts() {
    let mut a = node::start("a", &[]).await;
    let conflict = || DiscoveryEvent::Conflict {
        from: TWIN,
        tcp_port: 45_900,
    };
    a.discovery.send(conflict()).await.unwrap();
    let logged = a
        .wait_for(|e| match e {
            CoreEvent::EventLogged { event } if event.kind == "identity_conflict" => {
                Some(event.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(logged.text.as_deref(), Some("192.168.1.77:45900"));
    let address = a
        .wait_for(|e| match e {
            CoreEvent::IdentityConflict { address } => Some(address.clone()),
            _ => None,
        })
        .await;
    assert_eq!(address, "192.168.1.77:45900");
    assert_eq!(
        a.peers.identity_conflicts().await.unwrap(),
        vec!["192.168.1.77:45900"]
    );

    // Repeats while it keeps announcing are quiet.
    a.discovery.send(conflict()).await.unwrap();
    assert_eq!(a.peers.identity_conflicts().await.unwrap().len(), 1);
    while let Ok(e) = a.events.try_recv() {
        assert!(!matches!(e, CoreEvent::IdentityConflict { .. }), "{e:?}");
    }

    // Gone quiet: no longer listed; coming back is reported again.
    a.clock.advance(60);
    assert!(a.peers.identity_conflicts().await.unwrap().is_empty());
    a.discovery.send(conflict()).await.unwrap();
    a.wait_for(|e| match e {
        CoreEvent::IdentityConflict { .. } => Some(()),
        _ => None,
    })
    .await;
}
