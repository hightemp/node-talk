# NodeTalk

[![CI](https://github.com/hightemp/node-talk/actions/workflows/ci.yml/badge.svg)](https://github.com/hightemp/node-talk/actions/workflows/ci.yml)
[![Release](https://github.com/hightemp/node-talk/actions/workflows/release.yml/badge.svg)](https://github.com/hightemp/node-talk/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/hightemp/node-talk?sort=semver)](https://github.com/hightemp/node-talk/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/hightemp/node-talk/total?label=downloads)](https://github.com/hightemp/node-talk/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Qt 6](https://img.shields.io/badge/Qt-6.4%2B-41cd52?logo=qt&logoColor=white)](https://www.qt.io/)
[![C++17](https://img.shields.io/badge/C%2B%2B-17-blue.svg?logo=c%2B%2B&logoColor=white)](https://en.cppreference.com/w/cpp/17)
[![Platforms](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey.svg)](#releases)
![](https://asdertasd.site/counter/node-talk)

**English** | [Русский](README.ru.md)

A serverless cross-platform peer-to-peer LAN messenger built with Qt 6
and C++17.

> **NodeTalk 1.0 is being rewritten** on Rust + Tauri 2 + Svelte 5 with
> Android support, themes, a custom titlebar, encrypted protocol v2 and
> backward compatibility with 0.1.x. See [PRD.md](PRD.md),
> [TASKS.md](TASKS.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
> The description below covers the current Qt release (0.1.x).

* No central server. Peers discover each other via UDP broadcast +
  multicast on the local subnet (sent on every up, non-loopback IPv4
  interface — works correctly even when a VPN owns the default route).
* Direct LAN TCP transport — never goes through `HTTP_PROXY` /
  `HTTPS_PROXY` even when those env vars are set.
* 1-to-1 chat with delivery / read receipts and typing indicator.
* Resumable file transfer with SHA-256 integrity validation.
* Persistent peer identity (UUID + fingerprint) decoupled from IP.
* Explicit trust UX, per-peer block list, manual add by IP.
* SQLite-backed history, settings, transfers and event log.
* System tray integration with desktop notifications and single-instance
  guard.
* English and Russian UI with **runtime language switching** (no restart).
* Single window UI built with Qt Widgets, palette-aware chat bubbles
  that stay readable on both light and dark system themes.

![](screenshots/2026-04-18_21-36.png)

![](screenshots/2026-04-18_21-37.png)

## Quick start

```bash
git clone https://github.com/hightemp/node-talk.git
cd node-talk/legacy/qt
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
./build/NodeTalk
```

Requires **Qt 6.4+** and a C++17 compiler. Detailed instructions per
platform are in [docs/BUILD.md](docs/BUILD.md).

### Developing 1.0 (Tauri, in progress)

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
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | Wire protocol reference |
| [docs/BUILD.md](docs/BUILD.md) | How to build on each OS |
| [docs/PACKAGING.md](docs/PACKAGING.md) | How installers are produced |
| [docs/RELEASE.md](docs/RELEASE.md) | Tagging and publishing releases |
| [docs/TESTING.md](docs/TESTING.md) | Test strategy and how to run them |

## Releases

Tag a commit with `vX.Y.Z` and the GitHub Release workflow will build
and upload:

* Linux x86_64: `.AppImage`, dependency-bundled runtime `.tar.gz`,
  native `.deb`
* Windows x86_64: portable `.zip` + Inno Setup `.exe` installer, both
  with Qt/MSVC runtime files bundled
* macOS Intel x86_64: zipped `.app` bundle + `.dmg`, both produced after
  `macdeployqt`

Each release also includes `RELEASE-MANIFEST.md` and `SHA256SUMS.txt`.

Latest builds are on the
[Releases page](https://github.com/hightemp/node-talk/releases).

## License

[MIT](LICENSE)
