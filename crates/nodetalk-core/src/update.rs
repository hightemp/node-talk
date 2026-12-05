//! Update service (T-1203, PRD §5.12): manifests, channel and version
//! policy, minisign signatures with key rotation, the check schedule, and
//! a small HTTPS client. Installing is platform specific and lives in the
//! app (T-1207, T-1208); everything here is pure or plain HTTP.
//!
//! Manifests use the Tauri updater format (so `tauri-plugin-updater` can
//! read them) plus `min_from`, `critical`, `notes_url`, `android` and
//! `next_key`. They are published on a rolling GitHub release `updater`:
//! `<base>/stable.json` and `<base>/beta.json`.

use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where the manifests live (FR-UP2).
pub const DEFAULT_BASE_URL: &str =
    "https://github.com/hightemp/node-talk/releases/download/updater";
/// Checks repeat this often (FR-UP5).
pub const CHECK_EVERY_SECS: u64 = 12 * 3600;
/// The first check of a run waits up to this long, at random (FR-UP5).
pub const START_JITTER_MAX_SECS: u64 = 600;
/// Manifests are small; anything bigger is not one.
const MANIFEST_MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("bad manifest: {0}")]
    Manifest(String),
    #[error("bad version {0:?}")]
    Version(String),
    #[error("signature check failed: {0}")]
    Signature(String),
    #[error("checksum mismatch")]
    Checksum,
    #[error("network: {0}")]
    Network(String),
    #[error("download larger than {0} bytes")]
    TooLarge(usize),
}

/// Update channel (FR-UP1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "UpdateChannel")]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub fn parse(s: &str) -> Self {
        if s == "beta" {
            Self::Beta
        } else {
            Self::Stable
        }
    }

    /// The channel of a build whose user has not chosen one: a pre-release
    /// (alpha, beta, rc) follows beta, so it is offered the next
    /// pre-release; a release follows stable.
    pub fn default_for(app_version: &str) -> Self {
        match parse_version(app_version) {
            Ok(v) if !v.pre.is_empty() => Self::Beta,
            _ => Self::Stable,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

/// Update mode (FR-UP4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename = "UpdateMode")]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,
    Notify,
    Auto,
}

impl Mode {
    pub fn parse(s: &str) -> Self {
        match s {
            "off" => Self::Off,
            "auto" => Self::Auto,
            _ => Self::Notify,
        }
    }
}

/// One desktop artifact in the Tauri format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformAsset {
    pub signature: String,
    pub url: String,
}

/// The universal APK (FR-UP7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidAsset {
    pub url: String,
    pub sha256: String,
    pub signature: String,
    #[serde(default)]
    pub version_code: Option<u64>,
}

/// A successor signing key, signed by the current one (FR-UP3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextKey {
    pub pubkey: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    #[serde(default)]
    pub platforms: BTreeMap<String, PlatformAsset>,
    /// Oldest version that can update to this one automatically.
    #[serde(default)]
    pub min_from: Option<String>,
    #[serde(default)]
    pub critical: bool,
    #[serde(default)]
    pub notes_url: Option<String>,
    #[serde(default)]
    pub android: Option<AndroidAsset>,
    #[serde(default)]
    pub next_key: Option<NextKey>,
}

/// `1.2.3`, also with the `v` of a tag.
pub fn parse_version(s: &str) -> Result<Version, UpdateError> {
    Version::parse(s.trim().trim_start_matches('v')).map_err(|_| UpdateError::Version(s.into()))
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, UpdateError> {
        let m: Self =
            serde_json::from_str(json).map_err(|e| UpdateError::Manifest(e.to_string()))?;
        parse_version(&m.version)?;
        if let Some(min) = &m.min_from {
            parse_version(min)?;
        }
        Ok(m)
    }

    pub fn semver(&self) -> Version {
        parse_version(&self.version).expect("checked in parse")
    }

    /// The artifact for a Tauri target such as `linux-x86_64`, preferring
    /// the installer-specific key (`windows-x86_64-nsis`).
    pub fn asset(&self, target: &str, installer: Option<&str>) -> Option<&PlatformAsset> {
        installer
            .and_then(|i| self.platforms.get(&format!("{target}-{i}")))
            .or_else(|| self.platforms.get(target))
    }
}

/// An update the user can be offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UpdateOffer {
    pub version: String,
    /// The manifest it came from.
    pub channel: Channel,
    pub notes: Option<String>,
    pub notes_url: Option<String>,
    pub critical: bool,
    /// Too old to update in place (`min_from`): offer a download link.
    pub manual: bool,
}

/// FR-UP1: picks what to offer. Stable sees stable releases only; beta
/// sees both and takes the newest. Nothing older or equal to the installed
/// version is offered, so leaving beta never downgrades; a skipped version
/// is not offered again (a newer one is).
pub fn choose<'a>(
    installed: &str,
    channel: Channel,
    stable: Option<&'a Manifest>,
    beta: Option<&'a Manifest>,
    skipped: Option<&str>,
) -> Option<(UpdateOffer, &'a Manifest)> {
    let installed = parse_version(installed).ok()?;
    let skipped = skipped.and_then(|s| parse_version(s).ok());
    let mut candidates: Vec<(Channel, &Manifest)> = Vec::new();
    if let Some(m) = stable.filter(|m| m.semver().pre.is_empty()) {
        candidates.push((Channel::Stable, m));
    }
    if channel == Channel::Beta
        && let Some(m) = beta
    {
        candidates.push((Channel::Beta, m));
    }
    let (from, best) = candidates
        .into_iter()
        .max_by(|a, b| a.1.semver().cmp(&b.1.semver()))?;
    let version = best.semver();
    if version <= installed || skipped.as_ref() == Some(&version) {
        return None;
    }
    let manual = best
        .min_from
        .as_deref()
        .and_then(|m| parse_version(m).ok())
        .is_some_and(|min| installed < min);
    Some((
        UpdateOffer {
            version: version.to_string(),
            channel: from,
            notes: best.notes.clone(),
            notes_url: best.notes_url.clone(),
            critical: best.critical,
            manual,
        },
        best,
    ))
}

/// When the next check is due (FR-UP5): `jitter` seconds after start for
/// the first check of a run, then every 12 hours.
pub fn next_check(started: u64, jitter: u64, last_check_this_run: Option<u64>) -> u64 {
    match last_check_this_run {
        None => started + jitter.min(START_JITTER_MAX_SECS),
        Some(last) => last + CHECK_EVERY_SECS,
    }
}

/// A random start-up delay in `0..=START_JITTER_MAX_SECS`.
pub fn random_jitter() -> u64 {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    u64::from_le_bytes(b) % (START_JITTER_MAX_SECS + 1)
}

/// Tauri writes keys and signatures as base64 of the minisign text files.
fn minisign_text(b64: &str) -> Result<String, UpdateError> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| UpdateError::Signature(format!("not base64: {e}")))?;
    String::from_utf8(raw).map_err(|_| UpdateError::Signature("not text".into()))
}

/// Checks `signature` (Tauri/minisign, base64) over `data` with `pubkey`.
pub fn verify_with(pubkey: &str, data: &[u8], signature: &str) -> Result<(), UpdateError> {
    let key = minisign_verify::PublicKey::decode(&minisign_text(pubkey)?)
        .map_err(|e| UpdateError::Signature(format!("bad public key: {e}")))?;
    let sig = minisign_verify::Signature::decode(&minisign_text(signature)?)
        .map_err(|e| UpdateError::Signature(format!("bad signature: {e}")))?;
    key.verify(data, &sig, false)
        .map_err(|e| UpdateError::Signature(e.to_string()))
}

/// The keys updates may be signed with: the one compiled in, plus
/// successors it endorsed (FR-UP3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRing {
    keys: Vec<String>,
}

impl KeyRing {
    pub fn new(keys: impl IntoIterator<Item = String>) -> Self {
        let mut ring = Self { keys: Vec::new() };
        for k in keys {
            ring.add(k);
        }
        ring
    }

    fn add(&mut self, key: String) {
        let key = key.trim().to_owned();
        if !key.is_empty() && !self.keys.contains(&key) {
            self.keys.push(key);
        }
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Valid if any trusted key signed it.
    pub fn verify(&self, data: &[u8], signature: &str) -> Result<(), UpdateError> {
        if self.keys.is_empty() {
            return Err(UpdateError::Signature("no update key in this build".into()));
        }
        let mut last = None;
        for k in &self.keys {
            match verify_with(k, data, signature) {
                Ok(()) => return Ok(()),
                Err(e) => last = Some(e),
            }
        }
        Err(last.expect("at least one key"))
    }

    /// Trusts a successor key if a trusted key signed it (over the key's
    /// base64 text). Returns whether the ring changed.
    pub fn rotate(&mut self, next: &NextKey) -> Result<bool, UpdateError> {
        let key = next.pubkey.trim();
        if self.keys.iter().any(|k| k == key) {
            return Ok(false);
        }
        self.verify(key.as_bytes(), &next.signature)?;
        self.add(key.to_owned());
        Ok(true)
    }
}

/// Lower-case hex SHA-256 (Android APK check).
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

/// Checks a downloaded APK: checksum and signature (FR-UP7).
pub fn verify_android(ring: &KeyRing, apk: &AndroidAsset, data: &[u8]) -> Result<(), UpdateError> {
    if !sha256_hex(data).eq_ignore_ascii_case(apk.sha256.trim()) {
        return Err(UpdateError::Checksum);
    }
    ring.verify(data, &apk.signature)
}

/// Fetches manifests and artifacts. HTTPS only outside tests; the user
/// agent carries the app version and nothing else (NFR-11).
/// Mozilla's CA roots, bundled at build time (`webpki-root-certs`): the
/// trust store of the update client on Android.
pub fn bundled_roots() -> Vec<reqwest::Certificate> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|der| reqwest::Certificate::from_der(der).ok())
        .collect()
}

#[derive(Clone)]
pub struct UpdateClient {
    http: reqwest::Client,
    base_url: String,
}

impl UpdateClient {
    pub fn new(base_url: &str, app_version: &str) -> Result<Self, UpdateError> {
        Self::build(base_url, app_version, true)
    }

    /// Plain HTTP allowed: local test servers only.
    pub fn insecure_for_tests(base_url: &str, app_version: &str) -> Result<Self, UpdateError> {
        Self::build(base_url, app_version, false)
    }

    fn build(base_url: &str, app_version: &str, https_only: bool) -> Result<Self, UpdateError> {
        let mut builder = reqwest::Client::builder()
            .user_agent(format!("NodeTalk/{app_version}"))
            .https_only(https_only)
            .timeout(std::time::Duration::from_secs(60));
        if !https_only {
            // Test servers are local; a configured HTTP proxy would not reach them.
            builder = builder.no_proxy();
        }
        // reqwest's platform verifier needs JNI set-up on Android and panics
        // without it: trust the bundled roots there.
        if cfg!(target_os = "android") {
            builder = builder.tls_certs_only(bundled_roots());
        }
        let http = builder
            .build()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    pub fn manifest_url(&self, channel: Channel) -> String {
        format!("{}/{}.json", self.base_url, channel.name())
    }

    /// The channel's manifest; `None` when it is not published (404).
    pub async fn manifest(&self, channel: Channel) -> Result<Option<Manifest>, UpdateError> {
        let resp = self
            .http
            .get(self.manifest_url(channel))
            .send()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let resp = resp
            .error_for_status()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        let body = read_limited(resp, MANIFEST_MAX_BYTES).await?;
        let text =
            String::from_utf8(body).map_err(|_| UpdateError::Manifest("not UTF-8".into()))?;
        Manifest::parse(&text).map(Some)
    }

    /// What to offer now, given the installed version and preferences.
    pub async fn check(
        &self,
        installed: &str,
        channel: Channel,
        skipped: Option<&str>,
    ) -> Result<Option<(UpdateOffer, Manifest)>, UpdateError> {
        let stable = self.manifest(Channel::Stable).await?;
        let beta = match channel {
            Channel::Beta => self.manifest(Channel::Beta).await?,
            Channel::Stable => None,
        };
        Ok(
            choose(installed, channel, stable.as_ref(), beta.as_ref(), skipped)
                .map(|(offer, m)| (offer, m.clone())),
        )
    }

    /// Downloads an artifact, at most `max_bytes`.
    pub async fn download(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        read_limited(resp, max_bytes).await
    }
}

async fn read_limited(resp: reqwest::Response, max: usize) -> Result<Vec<u8>, UpdateError> {
    use futures_util::StreamExt;
    if resp.content_length().is_some_and(|n| n as usize > max) {
        return Err(UpdateError::TooLarge(max));
    }
    let mut body = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| UpdateError::Network(e.to_string()))?;
        if body.len() + chunk.len() > max {
            return Err(UpdateError::TooLarge(max));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// An offline update package (T-1209, FR-UP9): a zip holding
/// `manifest.json` (the usual format, URLs naming files in the zip) and
/// the signed artifacts.
pub const PACKAGE_EXTENSION: &str = "ntupdate";
const PACKAGE_MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// What a package holds for this device, extracted and verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalUpdate {
    pub offer: UpdateOffer,
    pub manifest: Manifest,
    /// The artifact for this device, extracted next to the package data.
    pub artifact: std::path::PathBuf,
    pub signature: String,
}

/// Where in a package the artifact for `target` is: `None` = Android.
fn package_entry(
    manifest: &Manifest,
    target: Option<(&str, Option<&str>)>,
) -> Option<(String, String)> {
    match target {
        Some((t, installer)) => manifest
            .asset(t, installer)
            .map(|a| (a.url.clone(), a.signature.clone())),
        None => manifest
            .android
            .as_ref()
            .map(|a| (a.url.clone(), a.signature.clone())),
    }
}

/// Opens a package, picks the artifact for `target` (Tauri target and
/// installer, or `None` for Android), extracts it into `out_dir` and
/// checks it: newer than `installed`, signed by `ring` (and the SHA-256
/// for Android).
pub fn open_package(
    path: &std::path::Path,
    installed: &str,
    target: Option<(&str, Option<&str>)>,
    ring: &KeyRing,
    out_dir: &std::path::Path,
) -> Result<LocalUpdate, UpdateError> {
    use std::io::Read;
    let bad = |e: String| UpdateError::Manifest(e);
    let file = std::fs::File::open(path).map_err(|e| bad(e.to_string()))?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| bad(format!("not an update package: {e}")))?;
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .map_err(|_| bad("manifest.json missing".into()))?
        .take(MANIFEST_MAX_BYTES as u64)
        .read_to_string(&mut manifest_text)
        .map_err(|e| bad(e.to_string()))?;
    let manifest = Manifest::parse(&manifest_text)?;
    let installed_v = parse_version(installed)?;
    if manifest.semver() <= installed_v {
        return Err(UpdateError::Version(format!(
            "{} is not newer than {installed}",
            manifest.version
        )));
    }
    let (entry, signature) = package_entry(&manifest, target)
        .ok_or_else(|| bad("nothing in this package for this device".into()))?;
    // Names inside the zip only: no paths.
    if entry.contains(['/', '\\']) || entry.starts_with('.') {
        return Err(bad(format!("bad file name {entry:?}")));
    }
    let mut data = Vec::new();
    zip.by_name(&entry)
        .map_err(|_| bad(format!("{entry} missing")))?
        .take(PACKAGE_MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|e| bad(e.to_string()))?;
    if data.len() as u64 > PACKAGE_MAX_BYTES {
        return Err(UpdateError::TooLarge(PACKAGE_MAX_BYTES as usize));
    }
    match (&manifest.android, target) {
        (Some(apk), None) => verify_android(ring, apk, &data)?,
        _ => ring.verify(&data, &signature)?,
    }
    std::fs::create_dir_all(out_dir).map_err(|e| bad(e.to_string()))?;
    let artifact = out_dir.join(&entry);
    std::fs::write(&artifact, &data).map_err(|e| bad(e.to_string()))?;
    let (offer, _) = choose(installed, Channel::Beta, None, Some(&manifest), None)
        .ok_or_else(|| bad("not an update".into()))?;
    Ok(LocalUpdate {
        offer,
        manifest,
        artifact,
        signature,
    })
}
