# Building NodeTalk

## NodeTalk 1.0 (Rust + Tauri 2 + Svelte 5)

Prerequisites:
- Rust (the version is pinned in `rust-toolchain.toml`; rustup installs it);
- Node.js 24 (`.nvmrc`) and pnpm 10;
- Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
  libxdo-dev libssl-dev` (bundling also needs `patchelf rpm`); Windows:
  WebView2 (preinstalled on Windows 11); macOS: Xcode command line tools;
- Android: Android SDK + NDK (`NDK_HOME`), JDK 17 and the Rust Android
  targets; release signing: [PACKAGING.md](PACKAGING.md).

Behind an HTTP proxy, `make dev` exempts `localhost` from it: WebKitGTK
would otherwise load the dev server through the proxy. Release bundles
and signing are in [PACKAGING.md](PACKAGING.md).

```bash
pnpm install
pnpm dev            # run the app (Vite dev server + Tauri)
pnpm dev:ui         # UI only, in a browser
pnpm build          # release bundles for the host OS
```

| Script | Purpose |
|--------|---------|
| `pnpm test` | scripts tests + `cargo test --workspace` + UI tests |
| `pnpm test:watch` | UI tests in watch mode |
| `pnpm coverage` | coverage with gates (core ≥ 85 %, `ui/src/lib` ≥ 80 %) |
| `pnpm lint` | rustfmt, clippy `-D warnings`, cargo-deny, Prettier, ESLint, svelte-check |
| `pnpm format` | apply rustfmt + Prettier |
| `pnpm icons` | regenerate all icons from `assets/icon/*.svg` |
| `pnpm bindings` | regenerate `ui/src/lib/ipc/bindings.ts` from the Rust commands |
| `pnpm version:set vX.Y.Z` / `version:check` | sync / verify versions in all manifests |
| `pnpm legacy:build` | build the Qt 0.1.x app and its tests |

Headless peer for scripting and interop tests (JSON lines on stdout):

```bash
cargo run -p nodetalk-cli -- --data /tmp/robot --nick robot --auto-trust --echo --accept-files
```


## Legacy Qt 0.1.x

The Qt sources live in `legacy/qt/`; run the commands below from that
directory.

### Prerequisites

* CMake **3.21+**
* Qt **6.4+** (Core, Gui, Widgets, Network, Sql, LinguistTools, Test)
* A C++17 compiler (GCC 11+, Clang 14+, MSVC 2019+)

### Common

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
```

The executable is `build/NodeTalk` (Linux/Windows) or
`build/NodeTalk.app` (macOS).

To run tests:

```bash
ctest --test-dir build --output-on-failure
```

### Linux

```bash
sudo apt install build-essential cmake qt6-base-dev qt6-tools-dev \
  qt6-tools-dev-tools libgl1-mesa-dev
cmake -S . -B build -DCMAKE_PREFIX_PATH=/usr/lib/qt6
cmake --build build --parallel
```

### Windows

Open *x64 Native Tools Command Prompt* and ensure Qt's `bin\` is on
`PATH` (or pass `-DCMAKE_PREFIX_PATH=C:\Qt\6.7.2\msvc2019_64`).

```cmd
cmake -S . -B build -G "Visual Studio 17 2022" -A x64
cmake --build build --config Release
```

### macOS

```bash
brew install qt cmake
cmake -S . -B build -DCMAKE_PREFIX_PATH="$(brew --prefix qt)"
cmake --build build --parallel
open build/NodeTalk.app
```

### Build options

| Option | Default | Effect |
| --- | --- | --- |
| `NODETALK_BUILD_TESTS` | `ON` | Build the Qt Test suite |
| `CMAKE_BUILD_TYPE`     | `Release` | Standard CMake setting |

### Translations

`.ts` files live under `resources/i18n/`. They are compiled to `.qm`
automatically by `qt_add_translations` during the build. To refresh
translatable strings from sources, run:

```bash
cmake --build build --target update_translations
```
