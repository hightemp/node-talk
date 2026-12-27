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

Headless peer for scripting and interop tests (JSON lines on stdout):

```bash
cargo run -p nodetalk-cli -- --data /tmp/robot --nick robot --auto-trust --echo --accept-files
```

`--share-op` (repeatable) works in the shares of every trusted peer that
shares folders, once it connects: `ls SHARE[/PATH]`, `get SHARE/PATH`
(into the downloads folder), `put SHARE[/DIR] FILE`, `mkdir SHARE/PATH`,
`rm SHARE/PATH`; each prints a `share_op` line. `--share NAME=DIR`
(repeatable) opens a folder to every trusted peer with every right. To reach the Android
emulator, forward its port first (`adb forward tcp:47200 tcp:<port>`,
then `--connect 127.0.0.1:47200`).

`--proto 1` makes it speak like NodeTalk 0.1.x (protocol v1 only, no
encryption, key or capabilities). The Qt 0.1.x sources were removed
after 1.0.0; build them from git tag `v1.0.0` (`legacy/qt`) if needed.
