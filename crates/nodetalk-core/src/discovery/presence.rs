//! Online/offline bookkeeping from announces (FR-D3): a peer is online
//! while announces arrive and for `timeout` seconds after the last one.
//! Pure and clock-driven so it is tested without sleeping.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Presence {
    timeout_secs: i64,
    last_seen: HashMap<String, i64>,
}

impl Presence {
    pub fn new(timeout_secs: u32) -> Self {
        Self {
            timeout_secs: i64::from(timeout_secs),
            last_seen: HashMap::new(),
        }
    }

    /// Records an announce. Returns `true` if the peer just came online.
    pub fn seen(&mut self, peer_id: &str, now: i64) -> bool {
        self.last_seen.insert(peer_id.to_owned(), now).is_none()
    }

    /// Handles a `bye`. Returns `true` if the peer was online.
    pub fn bye(&mut self, peer_id: &str) -> bool {
        self.last_seen.remove(peer_id).is_some()
    }

    /// Removes and returns peers whose timeout elapsed, sorted by id.
    pub fn expire(&mut self, now: i64) -> Vec<String> {
        let timeout = self.timeout_secs;
        let mut gone: Vec<String> = self
            .last_seen
            .iter()
            .filter(|(_, seen)| now - **seen > timeout)
            .map(|(id, _)| id.clone())
            .collect();
        gone.sort();
        for id in &gone {
            self.last_seen.remove(id);
        }
        gone
    }

    pub fn is_online(&self, peer_id: &str) -> bool {
        self.last_seen.contains_key(peer_id)
    }

    pub fn set_timeout(&mut self, timeout_secs: u32) {
        self.timeout_secs = i64::from(timeout_secs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers_go_online_and_expire_after_the_timeout() {
        let mut p = Presence::new(20);
        assert!(p.seen("a", 100));
        assert!(!p.seen("a", 105), "already online");
        assert!(p.seen("b", 110));
        assert!(
            p.expire(125).is_empty(),
            "exactly at the limit is still online"
        );
        assert_eq!(p.expire(126), ["a"]);
        assert!(!p.is_online("a") && p.is_online("b"));
        assert_eq!(p.expire(200), ["b"]);
    }

    #[test]
    fn bye_takes_a_peer_offline_immediately() {
        let mut p = Presence::new(20);
        p.seen("a", 1);
        assert!(p.bye("a"));
        assert!(!p.bye("a"));
        assert!(p.seen("a", 2), "comes back online");
    }

    #[test]
    fn timeout_can_change_at_runtime() {
        let mut p = Presence::new(60);
        p.seen("a", 0);
        assert!(p.expire(30).is_empty());
        p.set_timeout(10);
        assert_eq!(p.expire(30), ["a"]);
    }
}
