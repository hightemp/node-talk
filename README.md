<p align="center">
  <img src="assets/icon/app.svg" width="128" height="128" alt="NodeTalk icon">
</p>

<h1 align="center">NodeTalk</h1>

<p align="center">Serverless, end-to-end encrypted messenger and file sharing for local networks.</p>

<p align="center">
  <a href="https://github.com/hightemp/node-talk/actions/workflows/ci.yml"><img src="https://github.com/hightemp/node-talk/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/hightemp/node-talk/actions/workflows/release.yml"><img src="https://github.com/hightemp/node-talk/actions/workflows/release.yml/badge.svg" alt="Release"></a>
  <a href="https://github.com/hightemp/node-talk/releases/latest"><img src="https://img.shields.io/github/v/release/hightemp/node-talk?sort=semver" alt="Latest release"></a>
  <a href="https://github.com/hightemp/node-talk/releases"><img src="https://img.shields.io/github/downloads/hightemp/node-talk/total?label=downloads" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
  <br>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Rust-Tauri%202-orange?logo=rust" alt="Rust, Tauri 2"></a>
  <a href="https://svelte.dev/"><img src="https://img.shields.io/badge/Svelte-5-ff3e00?logo=svelte&logoColor=white" alt="Svelte 5"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-lightgrey.svg" alt="Platforms"></a>
  <img src="https://asdertasd.site/counter/node-talk" alt="Visitors">
</p>

<p align="center"><b>English</b> | <a href="README.ru.md">Русский</a></p>

A serverless peer-to-peer messenger for local networks: peers find each
other automatically, chat and send files end-to-end encrypted, with no
accounts, no servers and no internet connection needed.

* **No server.** Peers discover each other by UDP broadcast and
  multicast on every LAN interface; anyone else can be added by IP.
* **Encrypted** (protocol v2, Noise XX): identities are keys, a safety
  code verifies them, and a peer that suddenly comes back unencrypted is
  refused.
* **Chat**: delivery and read receipts, typing, replies, edits, deletes,
  reactions, Markdown with code highlighting, search, offline queue.
* **Files**: drag and drop, paste, resumable transfers with integrity
  checks, image previews, parallel transfers.
* **Shared folders** (optional, off by default): open folders, or the
  whole computer, to chosen trusted peers with per-peer rights; browse,
  download, upload and copy between peers in a two-pane Files section
  ([guide](docs/SHARING.md)).
* **Desktop and Android**: one app for Windows, macOS, Linux and Android
  8+, themes (light, dark, sepia, …), its own titlebar, tray, start with
  the OS, notifications with inline reply on Android, "Share to
  NodeTalk".
* **Updates**: signed, per channel (stable/beta), in place where the
  package allows it, or from an offline `.ntupdate` file.
* **Works with 0.1.x**: talks to NodeTalk 0.1.x peers and imports 0.1.x
  history and peers on first start.
* English and Russian, switched at runtime.

![NodeTalk, light theme](screenshots/1.0-chat-light.png)

![NodeTalk, dark theme](screenshots/1.0-chat-dark.png)

<img src="screenshots/1.0-mobile.png" alt="NodeTalk on a phone" width="300">

## Install

Downloads are on the [releases page](https://github.com/hightemp/node-talk/releases);
check them against `SHA256SUMS.txt`.

| Platform | Download | Notes |
| --- | --- | --- |
| Windows 10 1809+ (x64, arm64) | `NodeTalk_<v>_x64-setup.exe` | Installs for you or for everyone; installing for everyone also adds the firewall rules. `.msi` for stable versions; `_portable.zip` needs no install (WebView2 required). |
| macOS 11+ (Apple silicon and Intel) | `NodeTalk_<v>_universal.dmg` | Not notarized yet: the first start is blocked once. macOS 15+: System Settings → Privacy & Security → Open Anyway; older: right-click NodeTalk → Open. |
| Linux (x86_64, aarch64) | `.AppImage`, `.deb`, `.rpm` | AppImage updates itself; deb/rpm go through your package manager. Needs WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+). |
| Android 8+ | `NodeTalk_<v>_universal.apk` | Allow installing from your browser or file manager. Updates install from inside the app. |

All devices must be on the same network (or reachable by IP). On Windows,
allow NodeTalk on private networks if asked.

### Coming from NodeTalk 0.1.x

Install 1.0 next to 0.1.x. On first start NodeTalk 1.0 finds the 0.1.x
database and offers to import your identity, peers and history
(Settings → Data → Import from NodeTalk 0.1.x also works later). Then
stop using 0.1.x on that device: two apps with the same identity confuse
your peers. 1.0 still talks to peers that stay on 0.1.x, without
encryption, until you turn compatibility off.

## Develop

Needs Rust (see `rust-toolchain.toml`), Node 24 (`.nvmrc`, picked up via
nvm when installed) and pnpm (`corepack enable pnpm`). Common commands
are in the `Makefile`; `make` lists them:

```bash
make install      # JS dependencies
make dev          # desktop app
make dev-ui       # UI only, in a browser, on demo data
make dev-sandbox  # app with a throwaway data dir, no LAN, no 0.1.x import (Linux)
make check        # lint + all tests, as in CI
```

Android (min. 8.0, API 26) also needs the Android SDK, the NDK
(`NDK_HOME`), JDK 17 and the Rust Android targets
(`rustup target add aarch64-linux-android armv7-linux-androideabi
i686-linux-android x86_64-linux-android`):

```bash
make android-dev  # run on a connected device or emulator
make android-apk  # debug APK per ABI
make android-unit  # Kotlin unit tests (after android-apk)
make android-smoke  # install on ANDROID_SERIAL, chat with a host CLI peer
```

## Documentation

| Document | Subject |
| --- | --- |
| [PRD.md](PRD.md) · [TASKS.md](TASKS.md) | 1.0 requirements and plan ([ru](PRD.ru.md) · [ru](TASKS.ru.md)) |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Target architecture (1.0); Qt: [docs/legacy](docs/legacy/ARCHITECTURE.qt.md) |
| [docs/SHARING.md](docs/SHARING.md) | Shared folders: how to use them, what they expose ([ru](docs/SHARING.ru.md)) |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | Wire protocol reference |
| [docs/BUILD.md](docs/BUILD.md) | How to build on each OS |
| [docs/PACKAGING.md](docs/PACKAGING.md) | Installers and packages ([ru](docs/PACKAGING.ru.md)) |
| [docs/RELEASE.md](docs/RELEASE.md) | Releases, signing keys, update manifests ([ru](docs/RELEASE.ru.md)) |
| [CHANGELOG.md](CHANGELOG.md) | Changes per version |
| [docs/TESTING.md](docs/TESTING.md) | Test strategy and how to run them |

## Releases

A `v1.2.3` (or `v1.2.3-beta.1`) tag builds every package, signs the
updater artifacts and the APK, and publishes them with `SHA256SUMS.txt`,
the update manifests and offline update packages
([docs/RELEASE.md](docs/RELEASE.md)). The Qt 0.1.x sources were
removed after 1.0.0; they remain in git history (tag `v1.0.0`,
`legacy/qt`).

## License

[MIT](LICENSE)
