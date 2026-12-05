//! T-1203: update manifests, channel/version policy, signatures with key
//! rotation, the schedule, and the HTTP client against a local server.
use nodetalk_core::update::{
    self, AndroidAsset, Channel, KeyRing, Manifest, NextKey, UpdateClient, UpdateError, choose,
};
use std::path::Path;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/update")
            .join(name),
    )
    .unwrap()
    .trim()
    .to_owned()
}

fn manifest(version: &str) -> Manifest {
    Manifest::parse(&format!(
        r#"{{"version":"{version}","notes":"n","platforms":{{}}}}"#
    ))
    .unwrap()
}

#[test]
fn manifests_parse_with_extra_fields() {
    let m = Manifest::parse(
        r#"{
          "version": "v1.2.0", "notes": "Fixes", "pub_date": "2026-11-28T12:00:00Z",
          "platforms": {
            "linux-x86_64": {"signature": "s1", "url": "https://x/a.AppImage"},
            "windows-x86_64-nsis": {"signature": "s2", "url": "https://x/a-setup.exe"},
            "windows-x86_64": {"signature": "s3", "url": "https://x/a.msi"}
          },
          "min_from": "1.0.0", "critical": true, "notes_url": "https://x/notes",
          "android": {"url": "https://x/a.apk", "sha256": "ab", "signature": "s4", "version_code": 10200},
          "next_key": {"pubkey": "k", "signature": "ks"},
          "something_new": 1
        }"#,
    )
    .unwrap();
    assert_eq!(m.semver().to_string(), "1.2.0");
    assert!(m.critical);
    assert_eq!(
        m.asset("windows-x86_64", Some("nsis")).unwrap().signature,
        "s2"
    );
    assert_eq!(
        m.asset("windows-x86_64", Some("msi")).unwrap().signature,
        "s3",
        "falls back"
    );
    assert!(m.asset("darwin-aarch64", None).is_none());
    assert_eq!(m.android.as_ref().unwrap().version_code, Some(10200));
    assert!(matches!(
        Manifest::parse(r#"{"version":"one"}"#),
        Err(UpdateError::Version(_))
    ));
    assert!(matches!(
        Manifest::parse("{"),
        Err(UpdateError::Manifest(_))
    ));
}

#[test]
fn channel_and_version_matrix() {
    let stable = manifest("1.1.0");
    let beta = manifest("1.2.0-beta.1");
    let pick = |installed, channel, skipped| {
        choose(installed, channel, Some(&stable), Some(&beta), skipped).map(|(o, _)| o.version)
    };
    assert_eq!(
        pick("1.0.0", Channel::Stable, None).as_deref(),
        Some("1.1.0")
    );
    assert_eq!(
        pick("1.0.0", Channel::Beta, None).as_deref(),
        Some("1.2.0-beta.1")
    );
    assert_eq!(pick("1.1.0", Channel::Stable, None), None, "up to date");
    // Back from beta to stable: never a downgrade, wait for a newer stable.
    assert_eq!(pick("1.2.0-beta.1", Channel::Stable, None), None);
    assert_eq!(
        pick("1.2.0-alpha.3", Channel::Beta, None).as_deref(),
        Some("1.2.0-beta.1")
    );
    // A skipped version is not offered again.
    assert_eq!(pick("1.0.0", Channel::Stable, Some("1.1.0")), None);
    assert_eq!(
        pick("1.0.0", Channel::Beta, Some("1.1.0")).as_deref(),
        Some("1.2.0-beta.1")
    );
    // A pre-release published on the stable channel by mistake is ignored.
    let odd = manifest("2.0.0-rc.1");
    assert_eq!(
        choose("1.0.0", Channel::Stable, Some(&odd), None, None),
        None
    );
    // Beta takes a newer stable over an older beta.
    let newer = manifest("1.3.0");
    let (o, _) = choose("1.0.0", Channel::Beta, Some(&newer), Some(&beta), None).unwrap();
    assert_eq!((o.version.as_str(), o.channel), ("1.3.0", Channel::Stable));
    assert_eq!(
        choose("garbage", Channel::Stable, Some(&stable), None, None),
        None
    );
}

#[test]
fn too_old_installs_get_a_manual_offer() {
    let mut m = manifest("2.0.0");
    m.min_from = Some("1.5.0".into());
    m.critical = true;
    let (o, _) = choose("1.4.0", Channel::Stable, Some(&m), None, None).unwrap();
    assert!(o.manual && o.critical);
    let (o, _) = choose("1.5.0", Channel::Stable, Some(&m), None, None).unwrap();
    assert!(!o.manual);
}

#[test]
fn signatures_from_the_tauri_signer_verify() {
    let data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let ring = KeyRing::new([fixture("k1.pub")]);
    assert!(ring.verify(&data, &fixture("payload.bin.k1.sig")).is_ok());
    assert!(
        matches!(
            ring.verify(&data, &fixture("payload.bin.k2.sig")),
            Err(UpdateError::Signature(_))
        ),
        "other key"
    );
    let mut tampered = data.clone();
    tampered[0] ^= 1;
    assert!(
        ring.verify(&tampered, &fixture("payload.bin.k1.sig"))
            .is_err()
    );
    assert!(ring.verify(&data, "not base64!").is_err());
    assert!(
        KeyRing::new([])
            .verify(&data, &fixture("payload.bin.k1.sig"))
            .is_err(),
        "no key, no install"
    );
}

#[test]
fn a_successor_key_needs_the_current_ones_signature() {
    let data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let mut ring = KeyRing::new([fixture("k1.pub")]);
    let forged = NextKey {
        pubkey: fixture("k2.pub"),
        signature: fixture("payload.bin.k1.sig"),
    };
    assert!(ring.rotate(&forged).is_err());
    assert_eq!(ring.keys().len(), 1);
    let endorsed = NextKey {
        pubkey: fixture("k2.pub"),
        signature: fixture("k2.pub.k1.sig"),
    };
    assert!(ring.rotate(&endorsed).unwrap());
    assert!(!ring.rotate(&endorsed).unwrap(), "already trusted");
    assert!(
        ring.verify(&data, &fixture("payload.bin.k2.sig")).is_ok(),
        "new key works"
    );
    assert!(
        ring.verify(&data, &fixture("payload.bin.k1.sig")).is_ok(),
        "old key still works"
    );
}

#[test]
fn android_packages_need_checksum_and_signature() {
    let data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let ring = KeyRing::new([fixture("k1.pub")]);
    let mut apk = AndroidAsset {
        url: "https://x/a.apk".into(),
        sha256: update::sha256_hex(&data).to_uppercase(),
        signature: fixture("payload.bin.k1.sig"),
        version_code: None,
    };
    assert!(update::verify_android(&ring, &apk, &data).is_ok());
    apk.sha256 = "00".repeat(32);
    assert!(matches!(
        update::verify_android(&ring, &apk, &data),
        Err(UpdateError::Checksum)
    ));
}

#[test]
fn checks_run_after_a_jitter_then_every_twelve_hours() {
    assert_eq!(update::next_check(1000, 300, None), 1300);
    assert_eq!(
        update::next_check(1000, 99_999, None),
        1000 + update::START_JITTER_MAX_SECS
    );
    assert_eq!(update::next_check(1000, 300, Some(5000)), 5000 + 12 * 3600);
    for _ in 0..50 {
        assert!(update::random_jitter() <= update::START_JITTER_MAX_SECS);
    }
    assert_eq!(Channel::parse("beta"), Channel::Beta);
    assert_eq!(Channel::parse("nonsense"), Channel::Stable);
    // A pre-release build follows the beta channel unless the user chose.
    assert_eq!(Channel::default_for("1.0.0-alpha.2"), Channel::Beta);
    assert_eq!(Channel::default_for("1.0.0-rc.1"), Channel::Beta);
    assert_eq!(Channel::default_for("1.0.0"), Channel::Stable);
    assert_eq!(Channel::default_for("garbage"), Channel::Stable);
}

#[tokio::test]
async fn a_pre_release_build_defaults_to_beta_and_keeps_a_chosen_channel() {
    use nodetalk_core::CorePaths;
    use nodetalk_core::api::{NodeTalk, NodeTalkConfig, UpdateConfig};
    let dir = support::TempDir::new("nt-update-channel");
    let config = |version: &str| NodeTalkConfig {
        listen: Some("127.0.0.1:0".parse().unwrap()),
        lan_discovery: false,
        updates: Some(UpdateConfig {
            base_url: "http://127.0.0.1:9/updater".into(),
            app_version: version.into(),
            pubkeys: vec![fixture("k1.pub")],
            allow_http: true,
            schedule: false,
        }),
        ..NodeTalkConfig::new(CorePaths::new(dir.path().join("d"), dir.path().join("dl")))
    };
    let node = NodeTalk::start(config("1.0.0-alpha.2")).await.unwrap();
    assert_eq!(node.update_status().await.unwrap().channel, Channel::Beta);
    node.set_setting("update.channel", "stable").await.unwrap();
    assert_eq!(node.update_status().await.unwrap().channel, Channel::Stable);
    node.shutdown().await;
    // A stable build without a choice follows stable.
    let dir2 = support::TempDir::new("nt-update-channel2");
    let node = NodeTalk::start(NodeTalkConfig {
        paths: CorePaths::new(dir2.path().join("d"), dir2.path().join("dl")),
        ..config("1.0.0")
    })
    .await
    .unwrap();
    assert_eq!(node.update_status().await.unwrap().channel, Channel::Stable);
    node.shutdown().await;
}

/// Serves fixed responses: path → (status, body).
async fn serve(routes: Vec<(&'static str, u16, String)>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let agent_ok = req
                    .lines()
                    .any(|l| l.eq_ignore_ascii_case("user-agent: NodeTalk/1.0.0"));
                let (status, body) = routes
                    .iter()
                    .find(|(p, _, _)| *p == path)
                    .map(|(_, s, b)| (*s, b.clone()))
                    .unwrap_or((404, String::new()));
                let status = if agent_ok { status } else { 400 };
                let resp = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/updater")
}

#[tokio::test]
async fn the_client_fetches_and_chooses() {
    let base = serve(vec![
        (
            "/updater/stable.json",
            200,
            r#"{"version":"1.1.0","platforms":{}}"#.into(),
        ),
        (
            "/updater/beta.json",
            200,
            r#"{"version":"1.2.0-rc.1","platforms":{}}"#.into(),
        ),
        ("/blob", 200, "x".repeat(100)),
    ])
    .await;
    let client = UpdateClient::insecure_for_tests(&base, "1.0.0").unwrap();
    let (offer, _) = client
        .check("1.0.0", Channel::Stable, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(offer.version, "1.1.0");
    let (offer, _) = client
        .check("1.0.0", Channel::Beta, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(offer.version, "1.2.0-rc.1");
    assert!(
        client
            .check("1.1.0", Channel::Stable, None)
            .await
            .unwrap()
            .is_none()
    );
    let origin = base.trim_end_matches("/updater");
    assert_eq!(
        client
            .download(&format!("{origin}/blob"), 1000)
            .await
            .unwrap()
            .len(),
        100
    );
    assert!(matches!(
        client.download(&format!("{origin}/blob"), 10).await,
        Err(UpdateError::TooLarge(10))
    ));
}

#[tokio::test]
async fn a_missing_manifest_is_no_update_and_https_is_required() {
    let base = serve(vec![]).await;
    let client = UpdateClient::insecure_for_tests(&base, "1.0.0").unwrap();
    assert!(
        client
            .check("1.0.0", Channel::Beta, None)
            .await
            .unwrap()
            .is_none()
    );
    let strict = UpdateClient::new(&base, "1.0.0").unwrap();
    assert!(
        matches!(
            strict.manifest(Channel::Stable).await,
            Err(UpdateError::Network(_))
        ),
        "http refused"
    );
    let bad = serve(vec![("/updater/stable.json", 200, "{".into())]).await;
    let client = UpdateClient::insecure_for_tests(&bad, "1.0.0").unwrap();
    assert!(matches!(
        client.manifest(Channel::Stable).await,
        Err(UpdateError::Manifest(_))
    ));
}

mod support;

#[tokio::test]
async fn the_api_checks_skips_rotates_and_verifies_downloads() {
    use nodetalk_core::CoreEvent;
    use nodetalk_core::CorePaths;
    use nodetalk_core::api::{NodeTalk, NodeTalkConfig, UpdateConfig};
    let payload = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let manifest = serde_json::json!({
        "version": "1.1.0",
        "notes": "Better",
        "platforms": {},
        "next_key": { "pubkey": fixture("k2.pub"), "signature": fixture("k2.pub.k1.sig") }
    })
    .to_string();
    let base = serve(vec![
        ("/updater/stable.json", 200, manifest),
        ("/payload", 200, String::from_utf8(payload.clone()).unwrap()),
    ])
    .await;
    let origin = base.trim_end_matches("/updater").to_owned();
    let dir = support::TempDir::new("nt-update-api");
    let config = || NodeTalkConfig {
        listen: Some("127.0.0.1:0".parse().unwrap()),
        lan_discovery: false,
        updates: Some(UpdateConfig {
            base_url: base.clone(),
            app_version: "1.0.0".into(),
            pubkeys: vec![fixture("k1.pub")],
            allow_http: true,
            schedule: false,
        }),
        ..NodeTalkConfig::new(CorePaths::new(dir.path().join("d"), dir.path().join("dl")))
    };
    let node = NodeTalk::start(config()).await.unwrap();
    let mut events = node.subscribe();
    let offer = node.check_updates().await.unwrap().expect("1.1.0 offered");
    assert_eq!(offer.version, "1.1.0");
    let announced = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if let Ok(CoreEvent::UpdateAvailable { offer }) = events.recv().await {
                break offer.version;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(announced, "1.1.0");
    let status = node.update_status().await.unwrap();
    assert!(status.available && status.last_check > 0);
    assert_eq!(status.offer.map(|o| o.version).as_deref(), Some("1.1.0"));
    assert!(node.update_manifest().is_some());

    // The rotated key now verifies downloads; others still fail.
    let ok = node
        .download_verified(
            &format!("{origin}/payload"),
            &fixture("payload.bin.k2.sig"),
            1 << 20,
        )
        .await;
    assert_eq!(ok.unwrap(), payload);
    // A valid signature over other data (the successor key) must fail.
    let bad = fixture("k2.pub.k1.sig");
    assert!(
        node.download_verified(&format!("{origin}/payload"), &bad, 1 << 20)
            .await
            .is_err()
    );
    // The accepted key is not settable through the generic setter.
    assert!(node.set_setting("update.keys", "[]").await.is_err());
    assert!(node.set_setting("update.mode", "sometimes").await.is_err());

    node.skip_update("1.1.0").await.unwrap();
    assert!(node.update_status().await.unwrap().offer.is_none());
    assert!(node.check_updates().await.unwrap().is_none(), "skipped");
    node.shutdown().await;

    // Restart: the successor key and the skip are remembered.
    let node = NodeTalk::start(config()).await.unwrap();
    assert_eq!(
        node.update_status().await.unwrap().skipped.as_deref(),
        Some("1.1.0")
    );
    assert!(
        node.download_verified(
            &format!("{origin}/payload"),
            &fixture("payload.bin.k2.sig"),
            1 << 20
        )
        .await
        .is_ok()
    );
    node.shutdown().await;

    // Without a key in the build there are no updates.
    let none = NodeTalk::start(NodeTalkConfig {
        updates: None,
        ..config()
    })
    .await
    .unwrap();
    assert!(!none.update_status().await.unwrap().available);
    assert!(none.check_updates().await.is_err());
    none.shutdown().await;
}

#[tokio::test]
async fn a_new_version_backs_the_database_up_first() {
    use nodetalk_core::CorePaths;
    use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
    let dir = support::TempDir::new("nt-update-backup");
    let config = || NodeTalkConfig {
        listen: Some("127.0.0.1:0".parse().unwrap()),
        lan_discovery: false,
        ..NodeTalkConfig::new(CorePaths::new(dir.path().join("d"), dir.path().join("dl")))
    };
    let node = NodeTalk::start(config()).await.unwrap();
    assert_eq!(
        node.note_app_version("1.0.0").await.unwrap(),
        None,
        "first install"
    );
    assert_eq!(
        node.note_app_version("1.0.0").await.unwrap(),
        None,
        "same version"
    );
    let backups = dir.path().join("d/backups");
    assert!(!backups.exists());
    assert_eq!(
        node.note_app_version("1.1.0").await.unwrap().as_deref(),
        Some("1.0.0")
    );
    assert!(backups.join("nodetalk-1.0.0.sqlite").is_file());
    for v in ["1.2.0", "1.3.0", "1.4.0"] {
        std::thread::sleep(std::time::Duration::from_millis(20));
        node.note_app_version(v).await.unwrap();
    }
    let kept: Vec<_> = std::fs::read_dir(&backups).unwrap().collect();
    assert_eq!(kept.len(), 3, "the newest three backups stay");
    assert!(!backups.join("nodetalk-1.0.0.sqlite").exists());
    assert!(
        node.set_setting("app.version", "0.0.1").await.is_err(),
        "not settable"
    );
    node.shutdown().await;
}

#[tokio::test]
async fn android_packages_are_verified_before_they_are_saved() {
    use nodetalk_core::CorePaths;
    use nodetalk_core::api::{NodeTalk, NodeTalkConfig, UpdateConfig};
    let payload = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let manifest = |sha: &str| {
        serde_json::json!({
            "version": "1.1.0",
            "platforms": {},
            "android": { "url": "URL", "sha256": sha, "signature": fixture("payload.bin.k1.sig") }
        })
        .to_string()
    };
    for (sha, ok) in [
        (update::sha256_hex(&payload), true),
        ("00".repeat(32), false),
    ] {
        let base = serve(vec![
            ("/updater/stable.json", 200, String::new()),
            (
                "/payload.apk",
                200,
                String::from_utf8(payload.clone()).unwrap(),
            ),
        ])
        .await;
        let origin = base.trim_end_matches("/updater").to_owned();
        let base = serve(vec![(
            "/updater/stable.json",
            200,
            manifest(&sha).replace("URL", &format!("{origin}/payload.apk")),
        )])
        .await;
        let dir = support::TempDir::new("nt-update-apk");
        let node = NodeTalk::start(NodeTalkConfig {
            listen: Some("127.0.0.1:0".parse().unwrap()),
            lan_discovery: false,
            updates: Some(UpdateConfig {
                base_url: base,
                app_version: "1.0.0".into(),
                pubkeys: vec![fixture("k1.pub")],
                allow_http: true,
                schedule: false,
            }),
            ..NodeTalkConfig::new(CorePaths::new(dir.path().join("d"), dir.path().join("dl")))
        })
        .await
        .unwrap();
        assert!(
            node.download_android_update().await.is_err(),
            "nothing offered yet"
        );
        node.check_updates().await.unwrap().unwrap();
        let saved = node.download_android_update().await;
        if ok {
            let path = saved.unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), payload);
            assert!(path.ends_with("updates/NodeTalk-1.1.0.apk"));
        } else {
            assert!(saved.is_err(), "a wrong checksum is refused");
            assert!(!dir.path().join("d/updates/NodeTalk-1.1.0.apk").exists());
        }
        node.shutdown().await;
    }
}

/// Writes a .ntupdate zip (stored entries) with `files`.
fn package(dir: &Path, files: &[(&str, &[u8])]) -> std::path::PathBuf {
    use std::io::Write;
    let path = dir.join("NodeTalk.ntupdate");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    path
}

#[test]
fn offline_packages_are_checked_like_downloads() {
    let dir = support::TempDir::new("nt-ntupdate");
    let payload = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    let ring = KeyRing::new([fixture("k1.pub")]);
    let manifest = |artifact: &str| {
        serde_json::json!({
            "version": "1.1.0",
            "platforms": { "linux-x86_64": { "url": artifact, "signature": fixture("payload.bin.k1.sig") } },
            "android": { "url": "app.apk", "sha256": update::sha256_hex(&payload), "signature": fixture("payload.bin.k1.sig") }
        })
        .to_string()
    };
    let m = manifest("app.AppImage");
    let pkg = package(
        dir.path(),
        &[
            ("manifest.json", m.as_bytes()),
            ("app.AppImage", &payload),
            ("app.apk", &payload),
        ],
    );
    let out = dir.path().join("out");
    let local =
        update::open_package(&pkg, "1.0.0", Some(("linux-x86_64", None)), &ring, &out).unwrap();
    assert_eq!(local.offer.version, "1.1.0");
    assert_eq!(std::fs::read(&local.artifact).unwrap(), payload);
    let apk = update::open_package(&pkg, "1.0.0", None, &ring, &out).unwrap();
    assert!(apk.artifact.ends_with("app.apk"));

    assert!(
        matches!(
            update::open_package(&pkg, "1.1.0", None, &ring, &out),
            Err(UpdateError::Version(_))
        ),
        "not newer"
    );
    assert!(
        update::open_package(
            &pkg,
            "1.0.0",
            Some(("windows-x86_64", Some("nsis"))),
            &ring,
            &out
        )
        .is_err(),
        "no artifact for it"
    );
    let other = KeyRing::new([fixture("k2.pub")]);
    assert!(matches!(
        update::open_package(&pkg, "1.0.0", Some(("linux-x86_64", None)), &other, &out),
        Err(UpdateError::Signature(_))
    ));

    let evil = manifest("../../evil");
    let sub = dir.path().join("evil");
    std::fs::create_dir_all(&sub).unwrap();
    let pkg3 = package(&sub, &[("manifest.json", evil.as_bytes())]);
    assert!(
        update::open_package(&pkg3, "1.0.0", Some(("linux-x86_64", None)), &ring, &out).is_err(),
        "no paths"
    );
    let junk = dir.path().join("junk.ntupdate");
    std::fs::write(&junk, b"not a zip").unwrap();
    assert!(update::open_package(&junk, "1.0.0", None, &ring, &out).is_err());
}

#[test]
fn a_tampered_artifact_in_a_package_is_refused() {
    let dir = support::TempDir::new("nt-ntupdate-bad");
    let mut data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/payload.bin"),
    )
    .unwrap();
    data[0] ^= 1;
    let m = serde_json::json!({
        "version": "1.1.0",
        "platforms": { "linux-x86_64": { "url": "app.AppImage", "signature": fixture("payload.bin.k1.sig") } }
    })
    .to_string();
    let pkg = package(
        dir.path(),
        &[("manifest.json", m.as_bytes()), ("app.AppImage", &data)],
    );
    let ring = KeyRing::new([fixture("k1.pub")]);
    let out = dir.path().join("out");
    assert!(
        update::open_package(&pkg, "1.0.0", Some(("linux-x86_64", None)), &ring, &out).is_err()
    );
    assert!(
        !out.join("app.AppImage").exists(),
        "nothing unverified is written"
    );
}

/// Android: reqwest's default verifier (rustls-platform-verifier) needs JNI
/// set-up the app does not do, and panicked on the first HTTPS request
/// ("Expect rustls-platform-verifier to be initialized"). The update client
/// there trusts Mozilla's roots bundled at build time instead.
#[test]
fn bundled_roots_make_a_working_tls_client() {
    let roots = nodetalk_core::update::bundled_roots();
    assert!(roots.len() > 100, "Mozilla's root set, got {}", roots.len());
    reqwest::Client::builder()
        .tls_certs_only(roots)
        .build()
        .expect("client with bundled roots");
}
