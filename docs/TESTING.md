# Testing

## NodeTalk 1.0 — test-driven development

Every task follows **red → green → refactor** (PRD §11.1):

1. Turn the task's acceptance criteria into tests and watch them fail.
2. Write the minimal code that makes them pass.
3. Refactor with the tests green. Run `pnpm lint` and `pnpm coverage`.

Rules:
- A bug fix starts with a regression test that reproduces it.
- Protocol code starts with golden byte fixtures / test vectors;
  storage code with migration tests on fixture databases.
- UI code starts with component or store tests against the mock IPC.
- A task is done only when its tests are committed and CI is green.
- Coverage gates (NFR-12): `nodetalk-core` ≥ 85 % lines,
  `ui/src/lib` ≥ 80 % lines.

Where tests live:

| Layer | Location | Runner |
|-------|----------|--------|
| Core unit | `crates/nodetalk-core/src/**` (`#[cfg(test)]`) | `cargo test` |
| Core integration | `crates/nodetalk-core/tests/` (+ `tests/support`) | `cargo test` |
| Tauri commands | `src-tauri/src/**` | `cargo test` |
| UI logic | `ui/src/**/*.spec.ts` | Vitest (node) |
| UI components | `ui/src/**/*.svelte.spec.ts` | Vitest browser mode (Chromium) |
| Repo scripts | `scripts/tests/*.test.mjs` | `node --test` |
| Update service | `crates/nodetalk-core/tests/update.rs` (minisign fixtures from the Tauri signer, local HTTP server) | `cargo test` |
| Android (Kotlin) | `src-tauri/gen/android/app/src/test` | `make android-unit` |
| Android smoke | `scripts/android-smoke.sh` on an emulator/device with a `nodetalk-cli` peer | `make android-smoke`, CI job "Android smoke" |
| NSIS hooks | `scripts/tests/nsis-hooks-check.nsi` | `makensis` (CI) |
| Accessibility, keyboard | `ui/e2e/a11y.spec.ts`, `ui/e2e/keyboard.spec.ts` on the demo UI | Playwright + axe, `make test-e2e` |
| Visual snapshots | `ui/e2e/visual.spec.ts`, images in `ui/e2e/__screenshots__` | Playwright in Docker, `make test-visual` |
| Timeline performance | `ui/e2e/perf.spec.ts` (100 000 messages) | Playwright, `make test-e2e` |
| App E2E | `tests/app-e2e/` (real app + `nodetalk-cli` on loopback) | `tauri-driver`, `make test-app-e2e`, CI job "App E2E" (Linux, Windows) |

Interop with NodeTalk 0.1.x runs the real Qt networking stack through a
headless peer (`legacy/qt/tools/qt_peer.cpp`):

```bash
cmake -S legacy/qt -B legacy/qt/build -DNODETALK_BUILD_TOOLS=ON
cmake --build legacy/qt/build --target qt_peer
NODETALK_QT_PEER=legacy/qt/build/qt_peer cargo test -p nodetalk-core --test interop_qt -- --ignored
```

Golden v1 fixtures and the 0.1.9 database fixture are regenerated with the
`dump_v1_fixtures` / `dump_v1_db` tools from the same build.

Browser E2E (T-1301, T-1303) runs the built UI (`vite preview`) on the
in-memory demo backend. URL parameters set the scene: `ui.*` / `i18n.*`
seed settings (`?ui.theme_mode=dark&ui.density=compact&i18n.language=ru`),
`onboarding` opens the wizard, `calm` turns off the timed demo trust
request. `ui/e2e/scenes.ts` lists the screens both suites visit.

- `make test-e2e`: the axe audit (WCAG 2.1 AA + best practices) of every
  screen in light and dark, the contrast of all built-in palettes, phone
  width, and keyboard-only flows (Tab order, palette, dialogs, menus).
- `make test-visual`: snapshots of the chat in 7 palettes × 3 densities,
  key screens in light/dark, Russian and phone layouts. Fonts differ
  between systems, so they run only in the pinned
  `mcr.microsoft.com/playwright` container (`scripts/ui-visual.sh`,
  same in CI). After an intended UI change run `make test-visual-update`
  and review the changed PNGs in the diff. A failing CI run uploads the
  diffs as the `ui-visual-diff` artifact.

App E2E (T-1304) drives the real app (Tauri, core and UI) through
`tauri-driver` with a small W3C WebDriver client (`tests/app-e2e/webdriver.mjs`,
no dependencies): onboarding, adding `nodetalk-cli` by IP and trusting
it, a chat answered by the CLI's echo, a file from the CLI accepted and
saved, theme and language switching. `scripts/app-e2e.sh` runs it on
Xvfb in its own D-Bus session with a throwaway `HOME`/XDG dirs and no
LAN discovery; it needs `WebKitWebDriver` (package `webkit2gtk-driver`;
without root, `apt download webkit2gtk-driver` and put the extracted
binary at `target/tools/WebKitWebDriver`) and `cargo install tauri-driver`.
A debug app binary must embed the UI:
`cargo build -p nodetalk-app --features tauri/custom-protocol`, then
`NODETALK_BIN=target/debug/nodetalk make test-app-e2e`.

Performance (T-1302, PRD NFR-1…4):

| What | How | Last result (dev laptop, Linux) |
|------|-----|------------------|
| NFR-1 start | `make measure-startup` (release build on Xvfb, own D-Bus session, throwaway profile, no LAN); the app logs `startup: core running / window ready after N ms` | core ≈ 0.55 s, window ready ≈ 0.95 s |
| NFR-2 timeline | `ui/e2e/perf.spec.ts`: 100 000 messages (`?bulk=100000`), fast wheel scrolling back through ~5 000 of them | median frame 16 ms, ≤ 40 DOM rows |
| NFR-3 memory | `make measure-startup`: RSS, PSS and private memory of the app process (WebKit processes reported apart) | RSS 187 MB, PSS 101 MB, private 66 MB |
| NFR-4 transfer | `make bench` (v2 over loopback, encrypted, to disk) | 113–157 MB/s ≥ 100 MB/s |
| Bundle | `pnpm ui:size` after the UI build (CI): budget JS 340 KB, CSS 20 KB, one chunk 130 KB, gzipped | JS 288 KB, CSS 12 KB |

The Android start (NFR-1, ≤ 2.5 s) is in the app log on the device (the
debug build, with Rust optimized as in release):

```sh
CARGO_PROFILE_DEV_OPT_LEVEL=s CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false \
  pnpm tauri android build --debug --apk --target aarch64
adb shell am force-stop org.nodetalk.app.debug
adb shell am start -W -n org.nodetalk.app.debug/org.nodetalk.app.MainActivity   # TotalTime: first frame
adb shell "run-as org.nodetalk.app.debug sh -c 'cat logs/*'" | grep startup:
```

Last result (Galaxy A16, Android 15, 2026-11-29): core 0.45–0.66 s, UI
ready 1.1–1.5 s (1.7 s on the first launch after install), the
activity's first frame 0.75–0.94 s.

Gotcha: a `beforeEach(() => mock.mockReset())` arrow returns the mock,
which Vitest treats as a teardown hook and calls. Use a block body.


## Legacy Qt 0.1.x

The Qt sources live in `legacy/qt/`; run the commands below from that
directory.

### Layers

| Test | What it covers | Type |
| --- | --- | --- |
| `tst_protocol`     | `encodeJson` / `encodeBinary` round-trip; `FrameReader` chunked / multi-frame / oversize | Unit |
| `tst_database`     | Schema migration; peer / message / transfer repositories | Unit (SQLite on disk) |
| `tst_identity`     | Identity persists across `Database` reload | Unit |
| `tst_filetransfer` | TCP frame-level chunk transfer round-trip | Integration |
| `tst_smoke`        | `app::Application::initialize()` + `shutdown()` under offscreen QPA | Smoke |

### Conventions

* Each test is a separate Qt Test executable so failures are isolated
  and `ctest -j` parallelizes them.
* Tests run with `QT_QPA_PLATFORM=offscreen` (set per-test in
  `tests/CMakeLists.txt`).
* `Database` instances use unique connection names so multiple tests
  may run concurrently without clashing on the global Qt SQL registry.
* No test reaches the public network. UDP discovery and multicast are
  exercised only in interactive manual smoke tests.

### Running

```bash
cmake -S . -B build -DNODETALK_BUILD_TESTS=ON
cmake --build build --parallel
ctest --test-dir build --output-on-failure
```

Add `-j8` to parallelize. To re-run a single test verbosely:

```bash
ctest --test-dir build -R tst_protocol -V
```

### Adding a test

1. Create `tests/tst_<name>.cpp` with a `QTEST_GUILESS_MAIN(...)` (or
   `QTEST_MAIN(...)` for tests that need `QApplication`).
2. Append `tst_<name>` to `NODETALK_TESTS` in `tests/CMakeLists.txt`.
3. Run `cmake --build build` — the new target is picked up automatically.
