# Releasing NodeTalk

Releases of NodeTalk 1.0 are built by `.github/workflows/release.yml`
(T-1205, T-1211) from a `v1.2.3` or `v1.2.3-beta.1` tag. The Qt 0.1.x
releases (`v0.*` tags) were built by `release-legacy.yml`, removed
after 1.0.0 (in git history up to tag `v1.0.0`).

## Cutting a release

1. Add the version's section to [`CHANGELOG.md`](../CHANGELOG.md)
   (`## [1.2.3] - 2026-12-01`); it becomes the release notes. Without one
   the notes are the commit subjects since the previous tag.
2. Commit and push to `main`; wait for CI.
3. Tag and push:

   ```bash
   git tag -a v1.2.3 -m "NodeTalk 1.2.3"
   git push origin v1.2.3
   ```

The workflow sets the version in every manifest from the tag, so the
tag is the only place to change it (`make version-check` verifies the
committed manifests agree). To rebuild an existing tag, run the workflow
manually with that tag.

## What the workflow does

1. **prepare**: version and pre-release flag from the tag; release notes;
   a draft GitHub Release (marked pre-release for `-alpha`, `-beta`,
   `-rc`).
2. **desktop**: Linux x64/arm64, Windows x64/arm64, macOS universal
   ([PACKAGING.md](PACKAGING.md)), with updater signatures; uploads to
   the draft.
3. **android**: signed universal and per-ABI APKs and the AAB; the
   universal APK is also signed with the updater key.
4. **publish**: `SHA256SUMS.txt`; the update manifests `stable.json` /
   `beta.json` (a stable version goes to both, a pre-release to beta),
   checked with the client's parser (`nodetalk-cli --check-manifest`);
   the `.ntupdate` packages; the manifests go to the rolling `updater`
   release; the release is published (stable ones become "latest").

## Secrets

| Secret | Use |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | updater signatures (minisign); the public key is `src-tauri/updater.pub`, compiled into the app |
| `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | APK/AAB signing |

Keep offline backups of both keys. Losing the updater key means
installed apps accept no more updates (until a manual reinstall); losing
the keystore means Android cannot update installed apps.

## Update manifests

`https://github.com/hightemp/node-talk/releases/download/updater/<channel>.json`
— the Tauri updater format plus `min_from` (oldest version that may
update in place), `critical` (persistent banner, never forced),
`notes_url`, `android` (`url`, `sha256`, `signature`, `version_code`)
and optionally `next_key`. Set `UPDATE_MIN_FROM` or `UPDATE_CRITICAL=1`
in the publish job's environment when a release needs them.

**Rotating the updater key**: publish one release, signed with the
current key, whose manifest has `next_key: { pubkey, signature }`
(the new public key and its signature by the current key). Clients
that see it trust the new key from then on; switch the secrets to the
new key for the following releases.

## Checklist after publishing

- The release has every artifact and `SHA256SUMS.txt`.
- `updater/stable.json` (or `beta.json`) shows the new version.
- An installed previous version offers the update (Settings → Updates →
  Check now) and installs it.
