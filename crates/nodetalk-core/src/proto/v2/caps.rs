//! Capability names (docs/PROTOCOL.md §11). A feature is used on a
//! session only when both sides list it.

pub const NOISE: &str = "noise";
pub const REPLY: &str = "reply";
pub const EDIT: &str = "edit";
pub const DELETE: &str = "delete";
pub const REACT: &str = "react";
pub const MD: &str = "md";
pub const THUMB: &str = "thumb";
pub const CAPTION: &str = "caption";
pub const QUEUE: &str = "queue";
pub const READ_UPTO: &str = "read_upto";
pub const PROFILE: &str = "profile";
/// Shared folders (PRD §5.4.1).
pub const SHARE: &str = "share";
/// Thumbnails of pictures in shares (`share_thumb`, T-1509).
pub const SHARE_THUMB: &str = "share_thumb";
/// The peer says `trusted` when it starts trusting us, so what it dropped
/// before is sent again (T-1606).
pub const TRUSTED: &str = "trusted";

/// Capabilities this build implements; grows as M9 features land.
pub const LOCAL: &[&str] = &[
    NOISE,
    REPLY,
    EDIT,
    DELETE,
    REACT,
    MD,
    THUMB,
    READ_UPTO,
    PROFILE,
    SHARE,
    SHARE_THUMB,
    TRUSTED,
];

/// What both sides can use: the local caps that the peer also lists.
pub fn shared(peer: &[String]) -> Vec<String> {
    LOCAL
        .iter()
        .filter(|c| peer.iter().any(|p| p == *c))
        .map(|c| (*c).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_is_the_intersection_in_local_order() {
        assert_eq!(
            shared(&["future_cap".into(), "reply".into(), "noise".into()]),
            vec!["noise", "reply"]
        );
        assert!(shared(&[]).is_empty());
    }
}
