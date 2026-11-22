# NodeTalk 1.0 — Architecture

Target architecture of the Tauri rewrite. Requirements live in
[PRD.md](../PRD.md) (Russian: [PRD.ru.md](../PRD.ru.md)); the work
breakdown is in [TASKS.md](../TASKS.md). The Qt 0.1.x architecture is archived in
[legacy/ARCHITECTURE.qt.md](legacy/ARCHITECTURE.qt.md).

## 1. Repository layout

```
node-talk/
├─ Cargo.toml                 # workspace
├─ package.json               # pnpm workspace root: task scripts (dev/test/coverage/lint/build/bindings/i18n:check)
├─ crates/
│  ├─ nodetalk-core/          # protocol, discovery, sessions, storage, transfers — no Tauri
│  │  └─ src/{proto/{v1,v2}, net/, discovery/, store/, chat/, xfer/, identity/, events/, api.rs}
│  └─ nodetalk-cli/           # headless test peer (interop, Android smoke, scripting)
├─ src-tauri/                 # Tauri 2 shell: commands, events, tray, window, plugins
│  ├─ src/{main.rs, lib.rs, commands/, events.rs, tray.rs, window.rs, notify.rs, platform/}
│  ├─ capabilities/           # per-window permission sets
│  ├─ gen/android/            # generated Android project (+ Kotlin plugin)
│  └─ tauri.conf.json
├─ plugins/
│  └─ tauri-plugin-nodetalk-android/   # Kotlin: FGS, MulticastLock, SAF, share intent
├─ ui/                        # SvelteKit SPA (Svelte 5, TS)
│  ├─ messages/{en,ru}.json   # Paraglide catalogs
│  └─ src/
│     ├─ lib/ipc/             # generated bindings.ts + wrappers + mock
│     ├─ lib/stores/          # runes-based stores (peers, chats, transfers, settings, theme)
│     ├─ lib/ui/              # design system components
│     ├─ lib/icons/           # semantic icon registry
│     ├─ lib/theme/           # tokens.css, palettes, theme engine, schema
│     ├─ lib/features/        # chat/, peers/, transfers/, events/, settings/, onboarding/
│     ├─ lib/shell/           # AppShell, Titlebar, Rail, panels, shortcuts, palette
│     └─ routes/              # +layout.svelte, single SPA route + /dev/kit (dev only)
├─ assets/icon/              # master SVGs: app icon, glyph, Android adaptive, tray variants
├─ legacy/qt/                 # Qt 0.1.x (until 1.0.0; v1 interop reference)
└─ docs/
```

## 2. Layers

```
┌──────────────────────── WebView (Svelte 5) ─────────────────────────┐
│ Shell (titlebar, rail, panels) · Features · UI kit · Theme · i18n    │
│ Stores (runes)  ◄── events / channels ──  IPC wrappers (bindings.ts) │
└───────────────────────────────▲──────────────────────────────────────┘
                     invoke()   │   emit / Channel<T>
┌───────────────────────────────┴──────── src-tauri ──────────────────┐
│ commands/*  ·  event bridge  ·  tray  ·  window/titlebar  ·  notify  │
│ plugins: single-instance, window-state, notification, dialog, opener,│
│          clipboard-manager, os, autostart, updater, nodetalk-android │
└───────────────────────────────▲──────────────────────────────────────┘
                     CoreHandle │  broadcast<CoreEvent>
┌───────────────────────────────┴──────── nodetalk-core ──────────────┐
│ PeerManager ─ Discovery (UDP bcast+mcast, socket2)                   │
│      │      ─ Listener / Session actors (TCP, v1 codec, Noise v2)    │
│ ChatService · TransferService · EventLog · Identity · Settings       │
│ Store actor (rusqlite, single writer, WAL, migrations, FTS5)         │
└──────────────────────────────────────────────────────────────────────┘
```

Rules:
- `nodetalk-core` has **no Tauri dependency**. It is testable headless and
  reused by `nodetalk-cli`.
- **Actors over shared locks.** Each long-lived component is a tokio task
  that owns its state and is driven through an `mpsc` command channel.
  Fan-out goes through `broadcast<CoreEvent>`.
- **One connection** for SQLite, owned by the store thread; all reads
  and writes run there in order (`Store::call`). A read-only connection
  pool is added only if profiling shows a need (T-1302).
- **Blocking work** (SHA-256, thumbnail encoding, file I/O on large
  chunks) runs in `spawn_blocking`.
- **The UI is a projection.** Stores hold view state only; the core is
  the source of truth. Restarting the WebView (e.g. on Android) must not
  lose state.

## 3. Core components

| Component | Responsibility |
|-----------|----------------|
| `identity` | `peer_id`, legacy `fingerprint`, X25519 keypair (`identity.key`, 0600), safety code. |
| `store` | Connection mgmt, migrations (`user_version` 1 → 2 …), backups, repositories, legacy import. |
| `proto::v1` | Frame codec (`u32 BE len | u8 typ | payload`, 1 MiB cap), serde types identical to 0.1.9 field names. |
| `proto::v2` | Hello extension fields, Noise XX handshake (`snow`), record layer (types `0x03`/`0x04`), new message types, caps. |
| `discovery` | Broadcast + multicast sockets per interface, announce/bye, self-filter, timeouts. |
| `net::session` | One actor per TCP connection: handshake, upgrade, trust gate, keepalive, routing to services. |
| `peers` | Merge discovery + sessions + DB; online state; trust/block/rename; key binding and downgrade policy. |
| `chat` | Send/receive, acks, typing, outbox queue, edits, deletes, reactions, read receipts. |
| `xfer` | Offers, receiver-driven chunk loop, queue per peer, pause/resume/cancel, resume after restart, thumbnails, throttled progress. |
| `events` | Persist + broadcast event log entries. |
| `api` | `CoreHandle` facade: async commands + `subscribe()`; all DTOs derive `serde` + `specta::Type`. |

### 3.1 Protocol negotiation (summary)

```
Initiator (v2)                           Responder
  ── JSON hello {proto:1, proto_max:2, pk, upgrade:["noise_xx"], caps} ──►
                       0.1.x responder:  ◄── hello_ack {proto:1}        → session stays v1
                       v2 responder:     ◄── hello_ack {proto:2, upgrade:"noise_xx", pk, caps}
  ══ 0x03 Noise XX msg 1..3 ══════════════════════════════════════════►
  verify remote static == hello.pk == bound key (if any)
  ══ 0x04 encrypted records carrying v1-style inner frames ═══════════►
```

Compat disabled → a v1 hello gets `bye{reason:"proto_unsupported"}`.
Known v2 key + incoming v1 session → rejected unless `allow_downgrade`.
Full spec: [PROTOCOL.md](PROTOCOL.md) (v2 section — T-901).

## 4. Tauri shell

- **Commands** (`src-tauri/src/commands/*`): thin, typed adapters to
  `CoreHandle`. No business logic.
- **Events**: one bridge task subscribes to `CoreEvent` and emits a single
  typed event `core-event-payload` (`CoreEventPayload`, a tagged union of
  every core event). Transfer progress is already throttled to ≤ 10 Hz by
  the core, so no separate `Channel` is needed.
- **Errors**: commands return `Result<T, ApiError>`; with tauri-specta's
  `ErrorHandlingMode::Result` the UI receives `{ status, data | error }`
  and `call()` in `ui/src/lib/ipc` turns errors into `ApiErrorException`.
- **Bindings**: `tauri-specta` generates `ui/src/lib/ipc/bindings.ts`
  (`pnpm bindings`); the `typescript_bindings_are_up_to_date` test fails in
  CI if it is stale.
- **Capabilities**: minimal per-window permissions; FS scope = data dir +
  downloads dir; CSP `default-src 'self'; img-src 'self' data: blob:
  asset:; connect-src ipc: http://ipc.localhost; style-src 'self'
  'unsafe-inline'` (inline styles needed for runtime theme tokens).
- **Window lifecycle**: created hidden with the theme background color;
  shown on the `ui-ready` event to avoid a white flash.

### 4.1 Titlebar per platform

| OS | Config | Our titlebar draws |
|----|--------|--------------------|
| Windows | `decorations: false`, shadow on | Drag region, min/max/close buttons, double-click maximize, right-click → window menu. No Snap Layouts flyout (documented limitation). |
| macOS | `titleBarStyle: "Overlay"`, `hiddenTitle: true`, traffic-light inset | Content to the right of traffic lights; native buttons kept. |
| Linux | `decorations: false` | Own buttons, edge/corner resize handles via `startResizeDragging`, drag via `startDragging`. |
| Any | `ui.titlebar = "system"` | Native decorations; our bar collapses into an in-content toolbar. Toggled at runtime via `set_decorations`. |
| Android | — | No titlebar; top app bar + safe-area insets. |

## 5. Frontend

- **Stack**: SvelteKit + `adapter-static` (SPA, `ssr = false`,
  `prerender` of the shell), Svelte 5 runes, TypeScript strict, Vite.
- **State**: feature stores as classes with `$state`/`$derived`;
  hydrated by initial `invoke` snapshots, then patched by events. Paged
  history is held per chat in a window around the viewport.
- **Design system**: own components on top of headless `bits-ui`
  (behavior/ARIA only, zero styles). Every visual decision goes through
  tokens.
- **Theme engine**: `tokens.css` defines semantic CSS custom properties;
  palettes are token maps (TS + JSON schema for user themes); the engine
  writes variables on `:root`, sets `data-theme`, `data-density`,
  `--ui-scale`. System mode listens to `matchMedia` and Tauri's
  `onThemeChanged`.
- **Icons**: `unplugin-icons` compiles `~icons/lucide/*` and
  `~icons/tabler/*` into Svelte components at build time.
  `lib/icons/registry.ts` maps semantic names → components;
  `<Icon name="send" />` is the only API features use.
- **i18n**: in-house typed layer (`lib/i18n`): catalogs in `ui/messages/`,
  `MessageKey` typed from `en.json`, `{placeholders}`, CLDR plurals via
  `Intl.PluralRules`, English fallback, locale in `$state` so every `t()`
  call re-renders on a switch (no reload) and `<html lang dir>` follows.
  `lib/i18n/locales.ts` is the registry (code, native name, `dir`). The
  Rust shell embeds the same catalogs (`src-tauri/src/i18n.rs`) for the
  tray and notifications; `set_language` relocalizes them live.
  `pnpm i18n:check` (completeness, placeholders, plural forms, unused
  keys) and `pnpm css:check` (logical properties only) run in CI.
- **Virtualization**: one own `VirtualList` (`lib/ui`) for the chat and
  plain lists: a Fenwick tree over row heights (`virtual.ts`), heights
  measured with `ResizeObserver` and cached by row key, scroll anchoring
  on prepends and on resizes above the viewport, optional
  stick-to-bottom.
- **Folders**: infrastructure in `lib/{ipc,stores,theme,i18n,icons,ui,
  shell}`; screens in `lib/features/<feature>/`. Features import the kit
  only from `#lib/ui/index.ts`.
- **Commands and shortcuts**: `lib/features/palette/commands.ts` is the
  single list of app commands; it feeds the command palette, the shortcut
  registry (`lib/shell/shortcuts.ts`, `Mod` = Cmd/Ctrl, physical-key
  fallback for non-Latin layouts) and the `Ctrl+/` help sheet. Features
  add scoped shortcuts with `shortcuts.register()` (latest wins).
- **Markdown**: `markdown-it` with `html: false`, linkify, no images;
  tokens rendered to Svelte nodes (no `{@html}` of untrusted strings).

### 5.1 Browser-default suppression checklist

| Default behavior | Replacement |
|------------------|-------------|
| Context menu | Global `contextmenu` handler → `ContextMenu` component (per target: message, peer, link, input). |
| Scrollbars | `ScrollArea` (overlay, themed); `scrollbar-width`/`::-webkit-scrollbar` styled as fallback. |
| `title` tooltips | `Tooltip` component (delay, keyboard focus support). |
| `<select>`, checkbox, radio, range, number spinners | `Select`/`Combobox`, `Checkbox`, `Radio`, `Switch`, `Slider`, `NumberInput`. |
| `alert` / `confirm` / `prompt` | `Dialog`, `Toast`. |
| `<input type=file>` | Native OS dialog via `tauri-plugin-dialog`. |
| Ctrl/Cmd + wheel, pinch zoom | Blocked; app zoom = `ui.scale` setting (Ctrl +/−/0 mapped to it). |
| F5 / Ctrl+R / Ctrl+P / Alt+←→ / browser Ctrl+F | Blocked (JS + WebView2 `AreBrowserAcceleratorKeysEnabled=false`); Ctrl+F opens in-app search. |
| Dropped file navigates WebView | Tauri drag-drop events → overlay → send. |
| Text selection everywhere | `user-select: none` on chrome, enabled in message bodies and inputs; `::selection` from tokens. Copy behavior: §5.2. |
| Focus outline | `:focus-visible` ring from tokens. |
| Autofill / autocomplete / spellcheck | Disabled; spellcheck follows `chat.spellcheck`. |
| Overscroll bounce / pull-to-refresh | `overscroll-behavior: none`. |
| Link click | Intercepted → `opener` (confirm for non-http(s)). |
| DevTools | Debug builds only. |
| White flash on start | Hidden window until `ui-ready`, themed window background. |

### 5.2 Copying text in chat

- Message bodies are `user-select: text`; avatars, names, timestamps,
  status icons and buttons are `user-select: none`, so a drag selection
  across messages picks up only message text.
- A `copy` listener on the timeline inspects the `Selection`:
  - inside one message → plain text (Markdown markers already absent
    from the rendered DOM);
  - across messages → `serializeTranscript(messages, range)` builds
    `[HH:MM] Name: text` lines from the store data (not the DOM), so
    virtualization gaps and formatting never leak into the clipboard.
- `Ctrl/Cmd+A` while focus is in the timeline selects the timeline
  range only.
- Context menu actions and the code block button call
  `clipboard.writeText` from `tauri-plugin-clipboard-manager` (reliable
  on WebKitGTK and Android), then show a toast.
- "Copy as Markdown" copies `message.body` verbatim.
- Multi-select mode keeps a `Set<msgId>` in the chat store; "Copy"
  serializes the selected messages in timeline order.
- Android: long-press → action sheet; "Select text" opens a sheet with
  the message in a selectable element, where system handles are
  allowed.
- `serializeTranscript` and `stripMarkdown` are pure functions with unit
  tests written first.

## 6. Android

- The Rust core runs in the app process; a **foreground service** of
  type `remoteMessaging` (Kotlin, in `tauri-plugin-nodetalk-android`)
  keeps the process alive with a persistent notification. The WebView
  activity may be destroyed and recreated; the core and its sockets are
  not tied to it.
- **MulticastLock** is acquired while discovery runs; Wi-Fi state changes
  are forwarded to the core to rebind sockets.
- **Files**: received files are written to app storage, then published to
  `Download/NodeTalk` via MediaStore (or a SAF tree chosen by the user).
  Outgoing files from `content://` URIs are streamed through the plugin.
- **Share target**: `ACTION_SEND`/`SEND_MULTIPLE` intents open a peer
  picker route in the UI.
- **Notifications**: channels (messages, files, service), inline reply
  and mark-read actions routed back to the core.
- **Permissions**: `INTERNET`, `ACCESS_WIFI_STATE`,
  `CHANGE_WIFI_MULTICAST_STATE`, `FOREGROUND_SERVICE`,
  `FOREGROUND_SERVICE_REMOTE_MESSAGING`, `POST_NOTIFICATIONS`,
  `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` (optional prompt).

## 7. Data and paths

- Data dir: Tauri `app_data_dir()` for identifier `org.nodetalk.app`
  (`nodetalk.sqlite`, `identity.key`, `logs/`, `thumbs/`, `partial/`).
- Default downloads: OS Downloads folder `/NodeTalk` on desktop,
  `Download/NodeTalk` on Android.
- Legacy import probes Qt `AppLocalDataLocation` paths (with and without
  the duplicated `NodeTalk/NodeTalk` segment) and copies, never moves.
- Schema: see PRD §8. Migrations are forward-only with a pre-migration
  backup.

## 8. Testing map

| Layer | Tooling |
|-------|---------|
| Core unit/integration | `cargo test` (two in-process cores), `cargo fuzz` for decoders |
| v1 interop | `legacy/qt` build + `nodetalk-cli` scenario in CI (later: byte fixtures) |
| UI components/stores | Vitest + Testing Library, mock IPC |
| UI visual | Playwright against Vite + mock IPC, snapshots per theme/density |
| E2E | `tauri-driver` (Linux, Windows) |
| Android | Emulator smoke in CI + manual FGS checklist |

## 9. Update system

```
release.yml ──► signs artifacts (ed25519 / minisign, key in secrets)
            ──► NodeTalk_<v>_*.{exe,msi,app.tar.gz,AppImage,apk} + .sig
            ──► <v>.ntupdate (zip: manifest + signed artifacts)
            ──► stable.json / beta.json  →  rolling release "updater"

client: UpdateService (nodetalk-core)
  schedule (start + jitter, every 12 h, "check now")
  → fetch <channel>.json (HTTPS, generic UA)
  → semver filter (channel, skip list, no downgrade, min_from)
  → verify signature (embedded pubkey, successor key rotation)
  → install path by package type:
       NSIS/MSI/.app/AppImage → tauri-plugin-updater
       deb/rpm/portable zip   → notify + link
       Android APK            → download → SHA-256 + sig → PackageInstaller (Kotlin)
       .ntupdate from file    → same verification → same install path
  → guards: defer while transfers active, DB backup, bye, restart
```

- The decision logic (channel filtering, version comparison, signature
  verification, scheduling) lives in `nodetalk-core::update` as pure,
  unit-tested code. Platform installers are thin adapters in
  `src-tauri` and the Android plugin.
- The package type is passed at build time (Cargo feature / env set by
  the bundler job) and refined at runtime (`APPIMAGE` env, install
  path).
- Post-1.0 LAN distribution (T-B01) reuses `.ntupdate` and the same
  verifier; peers only transport bytes.

## 10. Development process (TDD)

- Red → green → refactor for every task (PRD §11.1). Commits may land
  as `test:` followed by `feat:`, or together; never code without
  tests.
- `nodetalk-core` is designed for testability: time
  (`Clock` trait), randomness, file system roots and sockets are
  injectable; integration tests bind to `127.0.0.1` with port 0.
- `crates/nodetalk-core/tests/support` provides temp data dirs, fixture
  DBs (including real 0.1.x databases) and an in-process pair of cores.
- The UI is tested against the mock IPC (`lib/ipc/mock.ts`) generated
  from the same `bindings.ts` types, so UI tests compile-fail when the
  IPC contract changes.
- Coverage gates (NFR-12) run in CI via `cargo llvm-cov` and Vitest
  coverage.

