//! Device identity (T-504, PRD §5.2): `peer_id` (UUID v4) and the legacy
//! v1 `fingerprint` live in the settings table with 0.1.x keys; the X25519
//! static key used by protocol v2 lives in `identity.key` (mode 0600).

use crate::store::{StoreError, settings};
use base64::Engine;
use blake2::{Blake2b512, Digest};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use x25519_dalek::{PublicKey, StaticSecret};

const KEY_FILE_HEADER: &str = "nodetalk-identity-v1";

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("identity key file {path}: {reason}")]
    KeyFile { path: PathBuf, reason: String },
    #[error("system random number generator failed: {0}")]
    Random(String),
}

fn random_bytes<const N: usize>() -> Result<[u8; N], IdentityError> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|e| IdentityError::Random(e.to_string()))?;
    Ok(buf)
}

/// This device's identity.
pub struct Identity {
    peer_id: String,
    fingerprint: String,
    secret: StaticSecret,
    public: PublicKey,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("peer_id", &self.peer_id)
            .field("fingerprint", &self.fingerprint)
            .field("public", &self.public_key_b64())
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// Loads the identity, generating whatever is missing. Returns `true`
    /// as the second value when a new key was created. A key file that
    /// exists but cannot be read is an error: silently replacing it would
    /// break every trust binding.
    pub fn load_or_create(
        conn: &Connection,
        key_file: &Path,
    ) -> Result<(Self, bool), IdentityError> {
        let mut peer_id = settings::get(conn, &settings::PEER_ID)?;
        if peer_id.is_empty() {
            peer_id = uuid::Uuid::new_v4().hyphenated().to_string();
            settings::set(conn, &settings::PEER_ID, &peer_id)?;
        }
        let mut fingerprint = settings::get(conn, &settings::FINGERPRINT)?;
        if fingerprint.is_empty() {
            fingerprint = hex::encode(random_bytes::<32>()?);
            settings::set(conn, &settings::FINGERPRINT, &fingerprint)?;
        }
        let (secret, created) = match read_key(key_file)? {
            Some(secret) => (secret, false),
            None => {
                let secret = StaticSecret::from(random_bytes::<32>()?);
                write_key(key_file, &secret)?;
                tracing::info!("generated a new identity key");
                (secret, true)
            }
        };
        let public = PublicKey::from(&secret);
        Ok((
            Self {
                peer_id,
                fingerprint,
                secret,
                public,
            },
            created,
        ))
    }

    pub fn peer_id(&self) -> &str {
        &self.peer_id
    }

    /// Legacy v1 fingerprint (64 lowercase hex chars).
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn public_key(&self) -> &[u8; 32] {
        self.public.as_bytes()
    }

    /// Standard base64 of the public key (`pk` field of protocol v2).
    pub fn public_key_b64(&self) -> String {
        base64::engine::general_purpose::STANDARD.encode(self.public.as_bytes())
    }

    /// Raw secret for the Noise handshake (T-902).
    pub fn secret_bytes(&self) -> [u8; 32] {
        self.secret.to_bytes()
    }

    pub fn safety_code(&self) -> String {
        safety_code(self.public.as_bytes())
    }
}

/// Safety code of a peer key as stored in the database (64 hex chars).
pub fn safety_code_hex(public_key_hex: &str) -> Option<String> {
    let bytes = hex::decode(public_key_hex).ok()?;
    let key: [u8; 32] = bytes.try_into().ok()?;
    Some(safety_code(&key))
}

/// Human-comparable code for a public key (FR-I2): BLAKE2b-512 of the key,
/// split into 12 big-endian 5-byte chunks, each reduced mod 100 000 and
/// printed as 5 digits.
pub fn safety_code(public_key: &[u8; 32]) -> String {
    let digest = Blake2b512::digest(public_key);
    digest
        .as_chunks::<5>()
        .0
        .iter()
        .take(12)
        .map(|chunk| {
            let v = chunk.iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
            format!("{:05}", v % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn key_error(path: &Path, reason: impl Into<String>) -> IdentityError {
    IdentityError::KeyFile {
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

fn read_key(path: &Path) -> Result<Option<StaticSecret>, IdentityError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(key_error(path, e.to_string())),
    };
    let mut lines = text.lines();
    if lines.next() != Some(KEY_FILE_HEADER) {
        return Err(key_error(path, "unrecognised format"));
    }
    let bytes = lines
        .next()
        .and_then(|l| hex::decode(l.trim()).ok())
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .ok_or_else(|| key_error(path, "malformed key"))?;
    Ok(Some(StaticSecret::from(bytes)))
}

/// Writes atomically (temp file + rename) with owner-only permissions.
fn write_key(path: &Path, secret: &StaticSecret) -> Result<(), IdentityError> {
    let tmp = path.with_extension("key.tmp");
    let body = format!("{KEY_FILE_HEADER}\n{}\n", hex::encode(secret.to_bytes()));
    let write = || -> std::io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        std::io::Write::write_all(&mut f, body.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| key_error(path, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_file_errors_are_reported() {
        let dir = std::env::temp_dir().join(format!("nt-idkey-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("identity.key");
        std::fs::write(&path, format!("{KEY_FILE_HEADER}\nzz\n")).unwrap();
        assert!(matches!(
            read_key(&path),
            Err(IdentityError::KeyFile { .. })
        ));
        std::fs::write(&path, format!("{KEY_FILE_HEADER}\n{}\n", "00".repeat(31))).unwrap();
        assert!(read_key(&path).is_err(), "wrong length");
        // A directory where the file should be cannot be read.
        assert!(read_key(&dir).is_err());
        assert!(
            write_key(
                &dir.join("missing/identity.key"),
                &StaticSecret::from([7; 32])
            )
            .is_err()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn debug_output_never_contains_the_secret() {
        let secret = StaticSecret::from([0xab; 32]);
        let id = Identity {
            peer_id: "p".into(),
            fingerprint: "f".into(),
            public: PublicKey::from(&secret),
            secret,
        };
        let dbg = format!("{id:?}");
        assert!(
            !dbg.contains(&hex::encode([0xab; 32])) && !dbg.contains("171"),
            "{dbg}"
        );
    }
}
