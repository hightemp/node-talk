# Packaging NodeTalk

How the installers and packages of NodeTalk 1.0 are produced (PRD §10,
T-1201, T-1204). Release CI does all of this on a tag
([RELEASE.md](RELEASE.md)); the commands below reproduce it locally.

## Artifacts

| OS | Artifact | Updates |
| --- | --- | --- |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>-setup.exe` (NSIS, current user or all users) | in place |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>_en-US.msi` (stable versions only: WiX takes no `-alpha`) | in place |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>_portable.zip` (needs the WebView2 runtime) | download link |
| macOS 11+ | `NodeTalk_<v>_universal.dmg`, `NodeTalk_<v>_universal.app.tar.gz` (updater) | in place |
| Linux x86_64, aarch64 | `NodeTalk_<v>_<arch>.AppImage` | in place |
| Linux x86_64, aarch64 | `NodeTalk_<v>_<arch>.deb`, `NodeTalk_<v>_<arch>.rpm` | package manager |
| Android 8+ | `NodeTalk_<v>_universal.apk`, `NodeTalk_<v>_<abi>.apk`, `NodeTalk_<v>.aab` | in-app installer |
| all | `NodeTalk_<v>_<kind>.ntupdate` (offline update package), `SHA256SUMS.txt` | — |

Updater artifacts carry a `.sig` file (minisign, the release key).

## Desktop

Bundle settings live in `src-tauri/tauri.conf.json` (`bundle`):

- **Windows**: NSIS with a language selector (English, Russian) and the
  firewall hooks in `src-tauri/windows/hooks.nsh` (UDP 45821–45822 and
  the program, private and domain networks; added for all-users
  installs, removed on uninstall); MSI via WiX; WebView2 bootstrapper
  downloaded on demand. The portable zip holds `nodetalk.exe` and a
  `NodeTalk.portable` marker, so the app offers a download link instead
  of an in-place update.
- **macOS**: `.app` and DMG, minimum macOS 11. Builds are not signed or
  notarized with an Apple certificate, so a downloaded copy is blocked
  once ("Apple could not verify…", Done / Move to Trash). macOS 15+:
  System Settings → Privacy & Security → Open Anyway. macOS 14 and
  earlier: right-click → Open. Updates installed by the app are not
  blocked again.
- **Linux**: AppImage, deb (`libwebkit2gtk-4.1-0`, `libgtk-3-0`) and rpm
  (`webkit2gtk4.1`, `gtk3`). The tray needs `libayatana-appindicator3`.
  The app starts with `WEBKIT_DISABLE_DMABUF_RENDERER=1` unless that
  variable is set (WebKitGTK aborts on NVIDIA otherwise, T-1401); set it
  to `0` to keep the DMA-BUF renderer.
- **Camera** (photo attachments, T-1402): macOS shows
  `NSCameraUsageDescription` from `src-tauri/Info.plist` on first use;
  Android declares `CAMERA` (asked at first use) and an optional
  `android.hardware.camera`; Windows follows Settings → Privacy → Camera.

```bash
# Linux build dependencies (Ubuntu 22.04+)
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf rpm
pnpm tauri build --bundles appimage,deb,rpm
# Windows: pnpm tauri build --bundles nsis,msi
# macOS:   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#          pnpm tauri build --bundles app,dmg --target universal-apple-darwin
```

Updater signatures need the release key in `TAURI_SIGNING_PRIVATE_KEY`
(and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) and
`--config '{"bundle":{"createUpdaterArtifacts":true}}'`. Local builds
without it produce unsigned packages, which is fine for testing.

## Android

```bash
pnpm tauri android build --apk --aab           # universal APK + AAB
pnpm tauri android build --apk --split-per-abi # one APK per ABI
```

Release builds are signed when a keystore is configured, through
environment variables (CI) or an untracked
`src-tauri/gen/android/app/keystore.properties`:

| Variable | `keystore.properties` |
| --- | --- |
| `NODETALK_KEYSTORE_FILE` | `storeFile` |
| `NODETALK_KEYSTORE_PASSWORD` | `storePassword` |
| `NODETALK_KEY_ALIAS` | `keyAlias` |
| `NODETALK_KEY_PASSWORD` | `keyPassword` |

Without one the release APK is unsigned. Installed apps only update
from APKs signed with the same certificate: keep the keystore backed up.

`versionCode` comes from the version (`scripts/set-version.mjs`):
`((major·100 + minor)·100 + patch)·100 + stage`, where `-alpha.N` = N,
`-beta.N` = 30 + N, `-rc.N` = 60 + N and a release = 99, so every
pre-release installs over the previous one.

## Offline update packages

`scripts/update-manifest.mjs` writes, next to the update manifests, one
staging folder per device kind (`linux-x86_64`, `linux-aarch64`,
`macos-universal`, `windows-x86_64`, `windows-aarch64`, `android`); CI
zips each into `NodeTalk_<v>_<kind>.ntupdate`: `manifest.json` (the
manifest with URLs naming files in the zip) and the signed artifacts.
"Install update from file…" checks them like a download.
