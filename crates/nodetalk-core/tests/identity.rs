//! T-504: persistent identity (peer_id, legacy fingerprint, X25519 key).
mod support;

use nodetalk_core::identity::{Identity, IdentityError, safety_code, safety_code_hex};
use nodetalk_core::store::{self, settings};

fn setup(dir: &support::TempDir) -> (rusqlite::Connection, std::path::PathBuf) {
    let conn = store::open_and_migrate(&dir.path().join("db.sqlite"))
        .unwrap()
        .0;
    (conn, dir.path().join("identity.key"))
}

#[test]
fn first_run_generates_and_persists_a_complete_identity() {
    let dir = support::TempDir::new("nt-id");
    let (conn, key) = setup(&dir);
    let (id, created) = Identity::load_or_create(&conn, &key).unwrap();
    assert!(created);
    let uuid = uuid::Uuid::parse_str(id.peer_id()).unwrap();
    assert_eq!(uuid.get_version_num(), 4);
    assert_eq!(
        id.peer_id(),
        uuid.hyphenated().to_string(),
        "lowercase, no braces (0.1.x)"
    );
    assert_eq!(id.fingerprint().len(), 64);
    assert!(
        id.fingerprint()
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert!(key.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(
        settings::get(&conn, &settings::PEER_ID).unwrap(),
        id.peer_id()
    );
    assert_eq!(
        settings::get(&conn, &settings::FINGERPRINT).unwrap(),
        id.fingerprint()
    );
}

#[test]
fn later_runs_reload_the_same_identity() {
    let dir = support::TempDir::new("nt-id");
    let (conn, key) = setup(&dir);
    let (a, _) = Identity::load_or_create(&conn, &key).unwrap();
    let (b, created) = Identity::load_or_create(&conn, &key).unwrap();
    assert!(!created);
    assert_eq!(
        (a.peer_id(), a.fingerprint(), a.public_key()),
        (b.peer_id(), b.fingerprint(), b.public_key())
    );
    assert_eq!(a.safety_code(), b.safety_code());
}

#[test]
fn identity_imported_from_0_1_9_is_kept_and_gains_a_key() {
    let dir = support::TempDir::new("nt-id");
    let db = dir.path().join("nodetalk.sqlite");
    std::fs::copy(
        support::fixtures_dir().join("v1/nodetalk-0.1.9.sqlite"),
        &db,
    )
    .unwrap();
    let conn = store::open_and_migrate(&db).unwrap().0;
    let (id, created) = Identity::load_or_create(&conn, &dir.path().join("identity.key")).unwrap();
    assert!(
        created,
        "a key is new even though peer_id/fingerprint are imported"
    );
    assert_eq!(id.peer_id(), "11111111-2222-4333-8444-555555555555");
    assert_eq!(
        id.fingerprint(),
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
    );
}

#[test]
fn a_corrupt_key_file_is_an_error_and_is_left_untouched() {
    let dir = support::TempDir::new("nt-id");
    let (conn, key) = setup(&dir);
    std::fs::write(&key, "garbage").unwrap();
    let err = Identity::load_or_create(&conn, &key).unwrap_err();
    assert!(matches!(err, IdentityError::KeyFile { .. }), "{err}");
    assert_eq!(std::fs::read_to_string(&key).unwrap(), "garbage");
}

#[test]
fn public_key_is_derived_from_the_stored_secret() {
    let dir = support::TempDir::new("nt-id");
    let (conn, key) = setup(&dir);
    let (id, _) = Identity::load_or_create(&conn, &key).unwrap();
    let text = std::fs::read_to_string(&key).unwrap();
    let secret_hex = text.lines().nth(1).unwrap();
    let secret: [u8; 32] = hex::decode(secret_hex).unwrap().try_into().unwrap();
    let public = x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(secret));
    assert_eq!(id.public_key(), public.as_bytes());
    assert_eq!(id.public_key_b64().len(), 44);
}

#[test]
fn safety_code_is_twelve_groups_of_five_digits_and_stable() {
    let code = safety_code(&[0u8; 32]);
    let groups: Vec<&str> = code.split(' ').collect();
    assert_eq!(groups.len(), 12);
    assert!(
        groups
            .iter()
            .all(|g| g.len() == 5 && g.chars().all(|c| c.is_ascii_digit()))
    );
    assert_eq!(code, safety_code(&[0u8; 32]));
    assert_ne!(code, safety_code(&[1u8; 32]));
    // Golden vector: the algorithm is part of the user-visible contract.
    assert_eq!(
        code,
        include_str!("fixtures/safety_code_zero_key.txt").trim()
    );
}

#[test]
fn safety_code_from_a_stored_hex_key() {
    assert_eq!(
        safety_code_hex(&"00".repeat(32)),
        Some(safety_code(&[0u8; 32]))
    );
    assert_eq!(safety_code_hex("zz"), None);
    assert_eq!(safety_code_hex(&"00".repeat(31)), None);
}
