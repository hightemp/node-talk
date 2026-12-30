# NodeTalk 1.0 — Implementation Plan (TASKS)

> **Primary task list.** Russian translation: [TASKS.ru.md](TASKS.ru.md)
> (keep it in sync). Requirements: [PRD.md](PRD.md); architecture:
> [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

Rules:
- `[ ]` not started, `[~]` in progress, `[x]` done.
- Format: **T-NNN Title** _(deps: …)_ — acceptance criteria.
- **TDD**: acceptance criteria are turned into failing tests first; a
  task is done only when its tests are committed, CI is green and the
  coverage gates hold (PRD §11.1).
- Order within a milestone = recommended execution order.
- New tasks go into the matching milestone with the next free number.

---

## Archive: Qt 0.1.x (M1–M3)

The Qt plan is in [docs/legacy/TASKS.qt.md](docs/legacy/TASKS.qt.md).
M1 and M2 are done (release 0.1.9). M3 (Qt UI polish, T-201…T-214) is
**cancelled**: the rewrite supersedes it, and its ideas moved to M7/M8.
T-301 is done.

---

## M4 — Repository preparation

- [x] **T-401 en/ru documents** — English `PRD.md`/`TASKS.md` are
  primary; Russian translations `PRD.ru.md`/`TASKS.ru.md`. Old Qt docs
  moved to `docs/legacy/`. `AGENTS.md` updated.
- [x] **T-402 Move Qt code to legacy** _(deps: T-401)_ — `src/`,
  `tests/`, `cmake/`, `CMakeLists.txt`, `Makefile`, `packaging/`,
  `resources/` (except source icons) → `legacy/qt/`. Legacy builds from
  `legacy/qt` (`cmake -S legacy/qt`); the `legacy` CI job is green.
- [x] **T-403 Monorepo skeleton** _(deps: T-402)_ — Cargo workspace
  (`crates/nodetalk-core`, `src-tauri`), pnpm workspace (`ui/`),
  `rust-toolchain.toml`, `.editorconfig`, `.nvmrc`. `pnpm tauri dev`
  opens an empty window on Linux/Windows/macOS.
- [x] **T-404 Linters and formatters** _(deps: T-403)_ — `rustfmt`,
  `clippy -D warnings`, `eslint` (svelte, strict ts), `prettier`,
  `svelte-check`, `cargo deny`. `pnpm lint`.
- [x] **T-405 Task runner** _(deps: T-403)_ — root `package.json`
  scripts: `dev`, `dev:android`, `test`, `test:watch`, `coverage`,
  `lint`, `build`, `legacy:build`, `bindings`, `i18n:check`. Documented
  in `docs/BUILD.md`.
  `bindings` and `i18n:check` scripts are added with T-602 / T-708.
- [x] **T-406 CI skeleton** _(deps: T-404)_ — `ci.yml`: lint + test
  (Rust, TS) on ubuntu/windows/macos, cargo/pnpm caching, `legacy` job.
- [x] **T-407 Version sync** _(deps: T-403)_ — a `scripts/set-version`
  script writes the version into `Cargo.toml`, `tauri.conf.json` and
  `package.json`. CI checks that they match the tag.
- [x] **T-408 README in English + Russian** _(deps: T-401)_ —
  `README.md` (English, primary) links to `README.ru.md`; both mention
  the 1.0 rewrite.
- [x] **T-409 TDD infrastructure** _(deps: T-403)_ — `cargo-llvm-cov`
  and Vitest coverage with thresholds (NFR-12) enforced in CI; test
  helpers (temp dirs, fixture DBs, in-process core pair) in
  `crates/nodetalk-core/tests/support`; `pnpm test:watch`. TDD rules
  in `docs/TESTING.md`.
- [x] **T-410 New app icon** _(deps: -)_ — master SVGs in
  `assets/icon/` per PRD FR-IC5 (full color, monochrome glyph, Android
  adaptive foreground/background, tray normal/unread/DND); a script
  generates all platform rasters (`tauri icon` + tray). Old icons stay
  only in `legacy/qt`.

## M5 — Rust core (`nodetalk-core`)

- [x] **T-501 Core skeleton and runtime** _(deps: T-403)_ — tokio,
  `tracing` + rotating log file, `Core::start(config, paths)` /
  `shutdown()`, event bus `broadcast::Sender<CoreEvent>`, error types
  (`thiserror`). No Tauri dependency.
- [x] **T-502 Storage and migrations** _(deps: T-501)_ — `rusqlite`
  (bundled, FTS5), single writer thread (actor), WAL. Migrations by
  `PRAGMA user_version`: schema v1 identical to 0.1.9, then v2
  (PRD §8). Backup before migrating. Tests: fresh DB, v1 → v2 DB,
  idempotency.
- [x] **T-503 Repositories** _(deps: T-502)_ — Peers, Messages (paging,
  FTS search with LIKE fallback), Transfers, Events, Settings (typed
  keys compatible with 0.1.x), Reactions, Drafts. Prepared statements
  only. CRUD tests.
- [x] **T-504 Identity** _(deps: T-503)_ — generate `peer_id`, legacy
  `fingerprint`, X25519 key (`identity.key`, mode 0600), safety code
  (BLAKE2b-512 → 12×5 digits). Persistence tests.
- [x] **T-505 Protocol v1 codec** _(deps: T-501)_ —
  `tokio_util::codec` for `u32|u8|payload` frames, 1 MiB cap, serde for
  all v1 messages with field names as in the 0.1.9 code. Golden tests on
  byte fixtures captured from 0.1.9. Fuzz target (`cargo fuzz`) for the
  decoder.
  _Done: fixtures are dumped by `legacy/qt/tools/dump_v1_fixtures.cpp`
  (`-DNODETALK_BUILD_TOOLS=ON`) into `crates/nodetalk-core/tests/fixtures/v1`;
  encoding is byte-identical to 0.1.9. Decoder robustness is covered by
  proptest on stable; a nightly `cargo fuzz` target is T-B05._
- [x] **T-506 Discovery** _(deps: T-505, T-504)_ — `socket2`: broadcast
  + multicast, reuse addr, interface selection, announce every 5 s, bye
  (`subtype:"bye"`), drop own packets (peer_id and fingerprint), peer
  timeout. The v2 announce is a superset of v1. Loopback test.
- [x] **T-507 Transport and sessions** _(deps: T-505)_ — TCP listener
  (port 0 = auto), one `Session` actor per connection: hello/hello_ack
  handshake, keepalive, clean close, limits, timeouts. Outgoing
  connections with backoff.
- [x] **T-508 PeerManager** _(deps: T-506, T-507, T-503)_ — merges
  discovery, sessions and the DB into one peer list. Trust checks before
  any non-hello traffic, blocking, fingerprint change → trust prompt.
  API: `send_text`, `typing`, `mark_read`, `connect_manual`, `trust`,
  `block`, `rename`.
- [x] **T-509 Chat service** _(deps: T-508)_ — send/receive, states,
  `text_ack`, debounced typing, **offline queue** (`queued`, flush on
  session establishment, TTL, cancel).
- [x] **T-510 File transfer** _(deps: T-508)_ — offer/accept/reject,
  receiver-driven chunk loop, per-peer parallelism, pause/resume/cancel,
  resume after disconnect and restart, SHA-256 (streaming, in
  `spawn_blocking`), pending offers to offline peers, progress
  throttling (≤ 10 Hz). Test: multi-MB file with a mid-transfer
  disconnect.
  _Done. Additions vs 0.1.9: peer file names are sanitised, downloads go
  to `<name>.part` and are renamed after the SHA-256 check, empty files
  complete immediately, auto-accept (FR-F8). v1 limitation: a 0.1.x
  receiver ignores a sender-side cancel (`file_reject`) and keeps
  waiting — surface this in the UI (T-1004)._
- [x] **T-511 Event log** _(deps: T-503)_ — persist every event from
  PRD §5.9 and publish it on the bus.
- [x] **T-512 Public core API** _(deps: T-509, T-510, T-511)_ — the
  `CoreHandle` facade (commands + `CoreEvent` stream), DTOs with
  `serde` + `specta::Type`. Rustdoc.
- [x] **T-513 `nodetalk-cli` test peer** _(deps: T-512)_ — headless
  binary (`crates/nodetalk-cli`): announces, auto-trust via a flag, echo
  messages, receives files. Used by the interop and Android tests.
- [x] **T-514 0.1.x interop in CI** _(deps: T-513, T-402)_ — CI builds
  legacy; scenario: text and file in both directions, pause/resume.
  Required job.

## M6 — Tauri shell (`src-tauri`)

- [x] **T-601 Core integration** _(deps: T-512)_ — start the core in
  `setup`, `CoreHandle` in `tauri::State`, clean shutdown on exit. Core
  events are forwarded to the frontend (`emit`); transfer progress goes
  through `tauri::ipc::Channel`.
- [x] **T-602 Typed IPC** _(deps: T-601)_ — `tauri-specta`: all
  commands and events generate `ui/src/lib/ipc/bindings.ts`.
  `pnpm bindings`; CI checks the bindings are current.
- [x] **T-603 Capabilities and CSP** _(deps: T-601)_ — minimal
  permissions per window, strict CSP, scoped FS (downloads folder and
  data dir), no remote URLs.
- [x] **T-604 Window and custom titlebar (backend)** _(deps: T-601)_ —
  Windows/Linux: `decorations:false`. macOS: `titleBarStyle:"Overlay"`,
  `hiddenTitle`, traffic-light position. The window is shown only after
  a `ui-ready` event, with a themed background. A command switches to
  the system titlebar at runtime.
- [x] **T-605 Window state** _(deps: T-604)_ —
  `tauri-plugin-window-state` + layout params (panel widths) in
  settings.
- [x] **T-606 Tray** _(deps: T-601)_ — tray icon (normal/unread/DND),
  menu: show/hide, DND, quit. Feature detection. Minimize/close to tray
  per settings.
- [x] **T-607 Notifications and badges** _(deps: T-601)_ —
  `tauri-plugin-notification`; clicking a notification opens the chat
  (desktop and Android). Badges: Windows taskbar overlay, macOS Dock,
  Linux launcher count where supported.
  _Done, except click-to-open on desktop: tauri-plugin-notification 2.x
  does not report clicks on desktop. Revisit with a native backend or
  plugin update (Android actions come with T-1107)._
- [x] **T-608 Single instance and autostart** _(deps: T-601)_ —
  `tauri-plugin-single-instance` (focus the existing window),
  `tauri-plugin-autostart`, "start minimized".
- [x] **T-609 Other plugins** _(deps: T-603)_ — `dialog` (file/folder
  pickers), `opener` (open file/folder/link), `clipboard-manager` (text
  and images), `os`, window drag-drop events into the core.
  _Done: dialog + clipboard write via JS with explicit permissions;
  opening files/links only through `open_transfer` / `reveal_transfer` /
  `open_url` (known transfers, http(s)/mailto). The os plugin was not
  needed (`app_info` reports the platform)._
- [x] **T-610 Browser behavior lockdown (backend)** _(deps: T-604)_ —
  DevTools in debug only; WebView2 browser accelerator keys disabled
  (`AreBrowserAcceleratorKeysEnabled=false`), zoom and swipe navigation
  disabled. Dropped files never open in the WebView.
  _Done: navigation guard (app origin + dev server in debug), zoom
  hotkeys off, drag-drop as events, no link preview, devtools debug-only;
  locked by tests. WebView2 accelerator keys: see T-611._
- [ ] **T-611 WebView2 browser accelerator keys** _(deps: T-610, Windows CI)_ —
  set `AreBrowserAcceleratorKeysEnabled=false` via `with_webview`
  (`ICoreWebView2Settings3`) as defense in depth; verify on Windows CI.
  Until then the JS layer (T-707) suppresses them with `preventDefault`,
  which WebView2 honours.

## M7 — UI foundation (`ui/`)

- [x] **T-701 SvelteKit skeleton** _(deps: T-403)_ — Svelte 5 (runes),
  SvelteKit + `adapter-static` (SPA, `ssr=false`), strict TypeScript,
  `#lib/*` subpath imports, feature-based structure (`lib/features/*`).
  _Infrastructure lives in `lib/{ipc,stores,theme,i18n,icons,ui,shell}`;
  screens go to `lib/features/<feature>/` (first: `palette`)._
- [x] **T-702 Design tokens** _(deps: T-701)_ — `tokens.css`: colors
  (semantic: `--bg`, `--surface-1..3`, `--text`, `--text-muted`,
  `--accent`, `--danger`…), spacing, radii, shadows, typography, z
  layers, durations. Density and scale are driven by variables.
- [x] **T-703 Theme engine** _(deps: T-702)_ — theme store,
  system/light/dark modes (`matchMedia` + the OS theme-change event from
  Tauri), built-in palettes (PRD FR-T2), accent with automatic
  contrasting text, JSON schema for user themes, import/export,
  `prefers-reduced-motion`, high contrast.
- [x] **T-704 Icon system** _(deps: T-701)_ — `unplugin-icons` +
  `@iconify-json/lucide` + `@iconify-json/tabler`, semantic name
  registry `lib/icons/registry.ts`, `<Icon name size>` component, and a
  test that every registry name resolves.
- [x] **T-705 Base UI kit** _(deps: T-702, T-704)_ — Button,
  IconButton, Input, Textarea (auto-grow), Select/Combobox, Checkbox,
  Radio, Switch, Slider, NumberInput, Tabs, Tooltip, Popover, Menu,
  ContextMenu, Dialog, Sheet, Toast, Avatar, Badge, Progress, Spinner,
  Kbd, Separator, EmptyState. Complex a11y behavior comes from headless
  `bits-ui` (no styles). Showcase page `/dev/kit` (dev only).
- [x] **T-706 ScrollArea and VirtualList** _(deps: T-705)_ — custom
  scrollbars; virtualization with variable heights and reverse order
  (chat sticks to the bottom, loads upward while keeping position).
  Benchmark with 100k items.
  _Fenwick tree over row heights (O(log n) offset/lookup), heights
  measured by ResizeObserver and cached by key, anchoring on prepend and
  on resizes above the viewport, `onreachstart/end`, ARIA list with
  `aria-setsize/posinset`. Benchmarks in tests: 100k model build + 20k
  queries < 250 ms; 100k-row render keeps < 60 rows in the DOM. One
  component for chat and plain lists (no `@tanstack/svelte-virtual`)._
- [x] **T-707 Browser UI suppression (frontend)** _(deps: T-705)_ —
  global `contextmenu` → own menus, input context menu, block
  Ctrl+wheel/pinch/F5/Ctrl+R/Ctrl+P/browser Ctrl+F, `user-select` only
  where needed, styled `::selection`/`caret-color`/`:focus-visible`,
  `overscroll-behavior: none`, `autocomplete=off`, `spellcheck` per
  setting, links via opener. Checklist in `docs/ARCHITECTURE.md`.
- [x] **T-708 i18n** _(deps: T-701)_ — in-house typed i18n (was: Paraglide JS), `messages/en.json`
  (default, fallback) and `ru.json`, runtime switching, `Intl` for dates
  and sizes. Locale registry (code, native name, direction): adding a
  language = one catalog + one registry entry (test proves it with a
  fixture locale). CSS logical properties only (lint rule). A
  `pnpm i18n:check` script (completeness, unused keys, placeholders)
  runs in CI. Shared catalog for Rust-side strings (tray,
  notifications, Android service).
- [x] **T-709 IPC layer and stores** _(deps: T-602, T-701)_ — wrappers
  over the bindings; reactive stores (`peers`, `chats`, `transfers`,
  `events`, `settings`) built on runes; core event subscriptions; a mock
  IPC for Vitest/Playwright/in-browser development.
- [x] **T-710 Layout shell and custom titlebar** _(deps: T-705,
  T-604)_ — `AppShell`: titlebar (drag region, double-click, window
  menu, own buttons on Win/Linux, inset for macOS traffic lights,
  network indicator, DND, palette trigger), rail, list, content, and a
  right panel with resizable widths. Breakpoints per PRD FR-U2. Resize
  handles on Linux.
  _Done. Not yet: the window menu on titlebar right-click (Tauri exposes
  no system menu API) and the palette action itself (T-711)._
- [x] **T-711 Shortcuts and command palette** _(deps: T-710)_ —
  shortcut registry (platform-aware Cmd/Ctrl), Ctrl/Cmd+K palette,
  `Ctrl+/` help sheet.
  _One command list feeds the palette, the registry and the help sheet.
  Shortcuts match the physical key on non-Latin layouts (Ctrl+K on a
  Russian layout). Bound now: Mod+K, Mod+/, Mod+1..3, Mod+, (settings),
  Ctrl+Tab / Alt+↑↓ (next/prev chat), Mod+Shift+D (DND), Mod+Shift+L
  (theme); zoom keys stay in the lockdown. Ctrl+N, Ctrl+F and
  Ctrl+Shift+F arrive with their screens (T-801, T-805)._

## M8 — Screens and UI features

- [x] **T-801 Peer list** _(deps: T-709, T-710)_ — colored-initial
  avatars, online dot with tooltip (last seen, IP, version, platform,
  v1/v2), unread, pin, mute, search, filters, context menu (rename,
  block, remove, copy safety code).
  _Core gained `set_peer_flags`, `remove_peer` (deletes history and
  transfer records, files stay; emits `peer_removed`) and
  `peer_safety_code` (null for v1 peers, so the menu item is disabled
  until M9). Filters: all / online / unread / blocked (blocked peers are
  hidden elsewhere). Search covers name, nick and IP._
- [x] **T-802 Chat timeline** _(deps: T-706, T-709)_ — bubble and list
  styles, day separators, author grouping (5 min), status icons, links,
  text selection, message context menu (PRD FR-C13), jump to latest,
  read receipts by visibility.
  _On `VirtualList` (new `onvisible`). Menu now: reply, copy text, cancel
  sending (queued), info; edit/delete/react come with v2 (M9), copy
  selection with T-816. Style setting `chat.message_style`
  (`bubbles`/`list`)._
- [x] **T-803 Chat header** _(deps: T-802)_ — avatar, name, online/
  typing, encryption marker (lock / "open connection"), buttons: in-chat
  search, info, files.
  _Done: avatar, name, online/last seen/typing, lock marker with tooltip,
  the peer menu, back button on narrow layouts, the search button
  (T-811), the info and shared-files buttons opening the peer card
  (T-815)._
- [x] **T-804 Composer** _(deps: T-802)_ — auto-grow up to ~8 lines,
  configurable send key, length counter near the limit, drafts,
  clipboard paste, attach button (native dialog), emoji picker, locked
  without trust. For an offline peer, a hint about the queue.
  _Core: `MAX_TEXT_CHARS` = 16 000 (`TooLong` → `invalid_input`) and
  draft commands. Send key setting `chat.send_key` (`enter`/`mod_enter`).
  Replies to v1 peers are sent with a `> name: quote` line (FR-C6).
  Emoji: a quick set of 40 (a searchable picker is backlog). Pasting
  files arrives with T-806._
- [x] **T-805 Files in chat** _(deps: T-802, T-510)_ — file card with
  progress, speed, ETA, pause/resume/cancel and accept/reject buttons.
  Open, show in folder, save as.
  _Core: `peer_transfers` (history overlaid with live state),
  `finished_file` (outgoing source or a finished download; partial files
  are never opened) and `save_transfer_as`. Speed is smoothed in the UI
  from progress events. "Save to…" accepts into a picked folder; the
  message menu adds open/show/save as and "copy file name"._
- [x] **T-806 Drag & drop overlay** _(deps: T-805, T-609)_ — covers the
  whole window, "Drop files to send to <peer>", a hint when no peer is
  selected. Pre-send preview with caption.
  _Tauri drops come from the webview's native drag-drop events (real
  paths); the browser demo uses HTML drag events. Untrusted peers get a
  "trust first" hint. Attach and clipboard paste go through the same
  preview (`Outbox` store); pasted data is written by `stage_file` to
  `<data>/outbox/` (32 MiB max). Protocol v1 has no caption in the
  offer, so the caption is sent as a text message after the files; v2
  can carry it in the offer (M9). Clearing old outbox files is backlog._
- [x] **T-807 Transfers screen** _(deps: T-805)_ — all active and recent
  transfers, filters, bulk actions, clear.
  _Schema v3 adds `transfers.hidden`: "clear" hides finished rows from
  the screen but keeps them for chat file cards. Core:
  `recent_transfers` (newest first, unfinished work always included) and
  `clear_transfers`. Filters: state (all/active/completed/failed),
  direction, text (file or peer name); bulk pause/resume/cancel/clear.
  Fixed: queued offers now go out strictly in order (a file still being
  hashed holds back later ones; the test was flaky)._
- [x] **T-808 Event log screen** _(deps: T-709)_ — virtualized table,
  filters by kind/peer/level, export.
  _Kind, peer and level are filtered in the core (`filtered_events`),
  text search in the UI over up to 5 000 loaded events. Export writes
  every matching event, oldest first, as CSV or JSON with ISO 8601 UTC
  times and peer names (`export_events`). `log_event` lets UI-driven
  actions (import) write to the same log. Fixed a flaky discovery test
  (a repeated announce could arrive before `bye`)._
- [x] **T-809 Trust prompt** _(deps: T-801)_ — non-modal card/banner
  with nick, IP, safety code, "Trust"/"Reject"/"Block" buttons. A
  separate "key changed" variant with a warning.
  _Cards stack at the top end of the window, one per pending request.
  The safety code is shown in rows of three groups; v1 peers without a
  key show the fingerprint. "Reject" only hides the request (trust stays
  `unknown`, the peer list still says "wants to connect"); the card also
  opens the chat. The key-changed card has a warning border and an
  `alert` hint._
- [x] **T-810 Add peer by IP** _(deps: T-801)_ — dialog with
  validation and attempt status; the result feeds the normal trust flow.
  _IP literal and port required (the core listens on a random port by
  default). Ctrl/Cmd+N and a palette command open it; success opens the
  chat._
- [x] **T-811 Search** _(deps: T-802)_ — inline in-chat search
  (highlight, ↑↓) and global (Ctrl+Shift+F), results jump to the
  message.
  _Both use the core FTS5 search (prefix match per word, `LIKE`
  fallback). In-chat: bar under the header (Ctrl+F or the header
  button), hits newest first, Enter / ↑ = older, Shift+Enter / ↓ =
  newer, Esc closes. Hits are painted with the CSS Custom Highlight API
  (no DOM changes; unpainted where unsupported) and the current message
  gets an outline. Jumping loads history in 500-message pages until the
  message is in memory. Global: palette-style dialog with peer, time and
  a marked snippet; choosing a result opens the chat at the message._
- [x] **T-812 Settings screen** _(deps: T-709, T-703)_ — all sections
  of PRD §5.8, settings search, live apply, network field validation,
  theme preview.
  _Sections: profile (name, peer ID, safety code), appearance (theme
  mode, light/dark palette cards drawn in their own colors, accent,
  density, scale, message style, titlebar), chat (send key, read
  receipts, queue lifetime), files (downloads folder, auto-accept and
  its limit, parallel transfers), notifications (on, text preview, DND,
  while focused), system (desktop only: autostart, tray), network,
  peers and trust (trusted/blocked lists), language, about. The search
  matches labels, section titles and English keywords in any locale.
  Changes save at once and roll back if the core refuses. The core now
  validates known keys in `set_setting` (ports, timeout, multicast
  group, parallel transfers, booleans, titlebar); the UI mirrors the
  network checks and flags port clashes. Network values apply after a
  restart (the screen says so). Items whose features do not exist yet
  are left to their tasks: updates (T-1210), Android (T-1103),
  compatibility switches and v1→v2 policy (T-1003, T-903), 0.x import
  (T-1002), Markdown (T-908), reactions (T-907), chunk size (T-911);
  the rest is T-817._
- [x] **T-813 Onboarding** _(deps: T-812)_ — first-run wizard (language,
  name, theme, update mode, 0.1.x import, firewall, Android
  permissions).
  _Steps: language (English preselected, a supported system language
  is offered), name, theme (mode + palette cards), a firewall hint on
  Windows, then a short "how it works". Choices apply at once; "Skip
  setup" keeps the defaults. Completion is stored as `ui.onboarded`;
  until then the app opens the wizard instead of the shell. With a
  custom titlebar the wizard gets a minimal one (drag area + window
  buttons). The step list is built in `onboarding.ts`; the 0.1.x
  import step came with T-1002, update mode (T-1210) and Android
  permissions (T-1103, T-1107) add theirs there. Browser demo:
  `?onboarding`._
- [x] **T-814 Empty and error states** _(deps: T-801, T-802)_ — no peers
  (add-by-IP button + diagnostics), empty chat, discovery down, no
  access to the downloads folder.
  _Core: `network_status` (discovery `active`/`disabled`/`failed` with
  the error, TCP port, own IPv4 addresses, effective downloads folder
  and whether it accepts files). The downloads folder setting is now
  read on each offer, so changing it applies without a restart. UI:
  `HealthStore` (loaded on start, on window focus and after a folder
  change), a `Banner` component; peer list: discovery-down banner (add
  by IP, network settings) and diagnostics with copyable `ip:port` in
  the empty state; empty chat explains what to do (trusted / not yet);
  transfers screen and Settings → Files warn about an unwritable
  folder; Settings → Network shows the diagnostics and can be opened at
  a section. Demo: `?discovery-failed`, `?downloads-blocked`._
- [x] **T-815 Peer card (right panel)** _(deps: T-803)_ — name, safety
  code, version/platform/protocol, shared files and images, actions.
  _Opened from the chat header (Info / Shared files buttons toggle the
  tabs). Info: avatar, shown name and nickname, trust badge, safety
  code (or the v1 fingerprint) with copy, address, protocol, version,
  platform, last seen, known since, pin/mute switches, rename, trust /
  revoke / block / unblock, remove. Files: images and other files of
  this peer (failed/cancelled left out) with open, show in folder and
  "show in chat". Layout: a resizable column ≥ 1100 px (width saved as
  `ui.panel_width`), an overlay at 720–1100 px, a full sheet below;
  it takes focus, Escape and the shell's back close it. Image
  thumbnails come with T-909._
- [x] **T-816 Copying text in chat** _(deps: T-802, T-609)_ — PRD
  FR-C15: selection within and across messages (chrome excluded),
  custom `copy` handler producing plain text or a `[HH:MM] Name: text`
  transcript, Ctrl/Cmd+A scoped to the timeline, context menu items
  (copy selection / message / as Markdown / link / code / file name /
  path), code block copy button, multi-select mode, "Copied" toast,
  Android action sheet + selectable view. Unit tests for the
  transcript serializer and Markdown stripping come first.
  _Selection works within and across messages; only `.body` text
  counts. Ctrl/Cmd+C on a selection inside one message copies that
  text; across messages it copies a `[HH:MM] Name: text` transcript
  (with the date when the messages span days, extra lines indented,
  deleted messages skipped). Menu: Copy selection (when there is one),
  Copy text (Markdown markers stripped), Copy as Markdown (source), Copy
  link (the one right-clicked, else the first), Select; files: Copy file
  name, Copy path. Multi-select: Shift+click or "Select", click toggles,
  Shift+click picks a range, a bar with count / Select all / Copy /
  cancel; Ctrl/Cmd+C copies, Escape leaves. Ctrl/Cmd+A after clicking in
  the timeline selects its loaded messages only. Clipboard via the
  plugin with the "Copied" toast. The code block copy button comes with
  T-908 (no code blocks are rendered yet); the Android action sheet and
  selectable view with T-1106._
- [ ] **T-817 Remaining settings** _(deps: T-812)_ — PRD §5.8 items
  without a backend yet: identity export/import (encrypted file), font
  and animations, spellcheck, notification sound, network interfaces and
  diagnostics (socket state, discovery test; own addresses and the
  discovery state are shown since T-814), About:
  licenses, open log folder, export diagnostics.
  _Not done: postponed after M8 (decided 2026-11-25). Each item needs
  core work first; pick it up when the matching backend exists._

## M9 — Protocol v2 and new features

- [x] **T-901 v2 specification** _(deps: T-505)_ — `docs/PROTOCOL.md`:
  fix v1 (`fingerprint`, `subtype:"bye"`, `app_version`, the frame
  length covers the payload only — not the kind byte), add the v2
  section (PRD §7.2–7.4), handshake diagrams, and test vectors.
  _Part I describes v1 from the 0.1.9 code (fields, defaults, the
  discovery bye, bye reasons, timeouts); Part II specifies v2: keys and
  safety codes, announce/hello fields, negotiation rules, Noise XX with
  a prologue over the exact hello/hello_ack bytes, the `0x04` record
  layer (a plaintext stream of v1-format inner frames ≤ 4 MiB), key
  checks, capabilities with v1 fallbacks, downgrade protection
  (`bye{reason:"downgrade"}`), the compatibility switch, every new
  message and the limits. `tests/protocol_doc.rs` checks the document:
  v1 examples round-trip byte for byte through the frozen codec, v2
  examples are tolerated by it, the safety-code and hex vectors match
  the fixtures. Noise handshake/record vectors with fixed keys come with
  T-902 (`tests/fixtures/v2/`)._
- [x] **T-902 Noise upgrade** _(deps: T-901, T-507)_ — `snow`,
  negotiation inside hello, XX handshake in `0x03` frames, `0x04` record
  layer with fragmentation, key check against hello and binding. Tests:
  v2↔v2, v2↔v1 (no upgrade), key substitution.
  _`proto::v2` (prologue, `pk`, record layer), optional v2 fields on
  `Hello` (omitted when unset, so v1 bytes are unchanged; malformed ones
  read as absent), `SessionConfig.keys`; sessions offer/accept
  `noise_xx`, run XX with the prologue over the exact hello bytes,
  check the static key against `pk`, then seal frames into records
  (a chunk header and its body share records). Peer manager: binds the
  key on first v2 contact (`proto_upgraded` for trusted v1 peers),
  a different bound key → untrusted + `key_changed` + trust prompt, the
  new key replaces the binding; stores `caps`, `platform`,
  `proto_max`. Hello advertises `caps:["noise"]` only. Tests: record
  layer units, `session_v2` (v2↔v2 incl. a 1 MiB chunk, both fallbacks,
  lying key, wire capture shows only records, tampered hello fails),
  `peers_v2`, fixed-key vectors (`fixtures/v2/noise_xx.txt`); the real
  0.1.9 (`interop_qt`) still interoperates both ways. Left for later:
  v2 fields in the UDP announce (T-904), the "ask" TOFU policy and
  downgrade rejection (T-903)._
- [x] **T-903 Key binding and downgrade** _(deps: T-902, T-508)_ — TOFU
  upgrade of trusted v1 peers (auto/ask), rejecting v1 when a key is
  known, `proto_upgraded`/`downgrade_rejected`/`key_changed` events.
  _Setting `trust.v1_upgrade` (`auto` default / `ask`): with `ask` a
  trusted v1 peer's first key makes it untrusted and raises
  `TrustRequested{reason:"upgraded"}`. A plain v1 session from or to a
  peer with a bound key is refused with `bye{reason:"downgrade"}`
  (incoming: before the `hello_ack`), logged once as
  `downgrade_rejected`, backed off, and flagged on `PeerView`
  (`downgrade_rejected`); `compat.reject_downgrade` turns the rule off
  globally, `set_allow_downgrade` per peer (binding kept, session plain).
  `PeerView.encrypted` reports the live session, so the lock follows it.
  UI: "upgraded" trust card, chat banner with "Allow unencrypted
  connection", a switch in the peer card, both policies in Settings →
  Peers and trust. Tests: `peers_v2` (both downgrade directions, allow,
  ask policy), command/notification coverage, UI specs; Qt 0.1.9 interop
  still passes._
- [x] **T-904 Capabilities** _(deps: T-902)_ — `caps` exchange, stored in
  `peers.caps`, `peer_supports(cap)` API for the UI.
  _`proto::v2::caps` (names, `LOCAL` = what this build implements,
  `shared`), sent in the hello and now also in the UDP announce together
  with `proto_max`, `pk` (a hint only) and `platform`; malformed fields
  read as absent, v1 bytes unchanged (golden tests), 0.1.9 reads keys
  one by one and ignores them. The peer manager stores `caps`/
  `platform` from hellos and announces (updates on app upgrades).
  `PeerView.shared_caps` = local ∩ peer caps when the session is (or
  will be) encrypted, empty for v1 or downgraded sessions;
  `NodeTalk::peer_supports`. UI: `supports()`, `unsupportedReason()` for
  disabled-control tooltips (FR-C12), `capLabels()` and a "Features" row
  in the peer card. Only `noise` is advertised until the features
  land (T-905+ add theirs to `LOCAL`)._
- [x] **T-905 Replies** _(deps: T-904, T-802)_ — `reply_to`, quote in the
  bubble, jump to original. For v1, a text `> …` prefix.
  _`text` gains optional `reply_to`/`format`/`queued` (omitted when unset;
  v1 bytes unchanged). The core stores the plain answer plus
  `reply_to` (which must point into the same chat) and builds the wire
  form at send time, so queued replies adapt to the session they meet:
  `reply_to` for an encrypted peer with the `reply` cap, else the quote
  line `> author: text` (moved from the UI; author = the original's
  sender as the peer knows them). Incoming `reply_to` is kept even when
  the original is absent. `send_text` takes `replyTo`; `reply` joins
  the advertised caps. UI: quote block in the bubble (author, first
  line, "not available" when the original is missing) that loads
  history and jumps to it. Also fixed a test-only flake: `TempDir` names
  could collide between parallel tests and one deleted another's DB._
- [x] **T-906 Edit and delete** _(deps: T-904)_ — `msg_edit`,
  `msg_delete` (for me / for everyone), "edited" marker, "message
  deleted" placeholder, ↑ to edit the last message.
  _Wire `msg_edit`/`msg_delete`, caps `edit`/`delete`, API
  `edit_message`/`delete_message`, event `message_removed`. Only your
  own, not deleted text messages change; a queued (never sent) one is
  edited or removed locally at any time, a sent one needs a live
  encrypted session with the cap (`Unsupported` otherwise — changes are
  not queued yet). Receivers accept changes only from the author, only
  newer edits, and only on encrypted sessions. "Delete for me" removes
  the row (any message, tombstones too). UI: Edit / Delete… in the
  message menu with a reason line when unavailable (menu entries gained
  `hint`), delete dialog (for me / for everyone), composer edit mode
  that stashes and restores the draft, ↑ in an empty field edits the
  latest own message, Escape cancels._
- [x] **T-907 Reactions** _(deps: T-904)_ — `reaction`, `reactions`
  table, chips under the message, quick reactions, picker.
  _Wire `reaction`, cap `react`, API/command `react`; `Message.reactions`
  is filled by `get`/`page` in one query. Several reactions per author
  (at most 20 per message), duplicates and blank/oversized/control
  emoji rejected (`BadEmoji`), on your or the peer's messages, not on
  deleted ones; live encrypted session required (not queued), incoming
  ignored on plain sessions. UI: chips under the bubble (count, yours
  highlighted, authors in the tooltip, click toggles), "React…" in the
  menu with a reason when unavailable, a picker with six quick
  reactions first. The demo's Alice is now a v2 peer with all features._
- [x] **T-908 Markdown** _(deps: T-802)_ — `markdown-it` (html:false,
  linkify), safe rendering in Svelte, code blocks with copy and lazy
  highlighting, "show as text" toggle. Tests with XSS vectors.
  _`markdown-it` 14 with `html:false`, `breaks`, linkify; images,
  headings, tables, hr and references off; links only `http(s):`/
  `mailto:` with `rel="noopener noreferrer"`. Code blocks: a sanitized
  `data-lang`, a "Copy code" button (delegated click), highlight.js core
  with 17 languages in a separate chunk loaded on the first code block.
  16 XSS vectors are checked tag by tag. Core: setting `chat.markdown`
  (default on) marks outgoing texts as Markdown; peers with the new
  `md` cap get `format:"md"`, others the source; incoming `md` is kept.
  UI: Markdown messages render formatted (setting off, or "Show as
  text" per message, shows raw), Settings → Chat switch. The demo has a
  formatted message with code._
- [x] **T-909 Thumbnails and viewer** _(deps: T-904, T-805)_ —
  thumbnail generation in Rust (`image`, ≤ 320 px, ≤ 32 KiB), `thumb`
  in the offer, inline preview, full-screen viewer (zoom, paging,
  keyboard).
  _`image` 0.25 (jpeg/png/gif/webp/bmp, allocation limit against
  decompression bombs); `thumbs::make` resizes to ≤ 320 px and lowers
  JPEG quality until ≤ 32 KiB, computed on the hashing pass;
  `thumbs::check` accepts only small JPEG/WebP. `file_offer` gains
  optional `thumb`/`width`/`height`/`caption`; thumbnails go only to
  encrypted peers with the new `thumb` cap and are accepted only from
  encrypted sessions. `Transfer` carries `has_thumb` (bytes via
  `transfer_thumb`, so progress events stay small); `transfer_image`
  adds just that finished picture to the asset-protocol scope (enabled,
  empty by default) for `convertFileSrc`. UI: preview in the file card,
  full-screen viewer over the chat's pictures (thumbnail until the full
  picture loads, "preview only" for unaccepted files), ←/→, +/−/0,
  wheel zoom, drag to pan, Escape. Demo: a picture with a preview._
- [x] **T-910 Batched read and profile** _(deps: T-904)_ — `read_upto`,
  `profile` (nick change without reconnect).
  _Wire `read_upto`/`profile`, caps `read_upto`/`profile`. Reads of a v2
  peer are collected for 250 ms and sent as one `read_upto` (no
  per-message `text_ack{read}`); an incoming `read_upto` marks sent and
  delivered messages up to that time read (`repo::messages::
  mark_read_upto`). Changing the display name broadcasts `profile` to
  connected v2 peers; the peer manager updates the nickname (1–64
  chars, no control characters) on encrypted sessions only. Both are
  ignored on plain sessions._
- [x] **T-911 v2 chunks** _(deps: T-902, T-510)_ — configurable chunk
  size up to 1 MiB, throughput benchmark (NFR-4).
  _The chunk size is chosen when the offer is sent, for the session it
  meets: the `net.chunk_size` setting (default now 256 KiB, up to 1 MiB)
  for encrypted v2 peers, at most 64 KiB for v1 peers (0.1.9's size;
  smaller settings still apply). Settings → Files has a chunk size
  picker. `tests/chunks.rs`: 1 MiB chunks end to end, v1 capped at
  64 KiB, and an ignored release benchmark (`make bench`) that sends
  256 MiB over encrypted loopback and asserts ≥ 100 MB/s (80 % of
  1 Gbit/s). Measured here, including hashing and verification:
  64 KiB 114 MB/s, 256 KiB 152 MB/s, 1 MiB 125 MB/s._

## M10 — Compatibility and import

- [x] **T-1001 Detect and import 0.1.x DB** _(deps: T-502, T-504)_ —
  probe every path from PRD FR-X4, copy, migrate, carry over identity
  and settings, import report. 0.1.x DB fixtures in tests.
  _`nodetalk_core::import`: the candidate list follows Qt's
  `AppLocalDataLocation` (nested `NodeTalk/NodeTalk`, then flat; on Linux
  under `$XDG_DATA_HOME`, so an isolated data home isolates the probe).
  A candidate counts only with `user_version` 1 and the five 0.1.x
  tables. The original is only read: with no `-wal` file it is opened
  `immutable` (nothing is created next to it), otherwise read-only so
  rows still in the WAL come along; `VACUUM INTO` takes the snapshot.
  First start (no database yet): the first database found is copied in
  and migrated 1 → current with the usual backup, so identity, peers,
  trust, history, transfers, events and settings carry over; a failed
  import is logged and the app starts empty. Re-import
  (`NodeTalk::import_legacy`) merges a snapshot into the live database:
  rows with an existing `id` are skipped (events by content), settings
  set here are kept, invalid values are dropped, and the 0.1.x identity
  replaces this one only on request (from the next start). Imported
  peers appear without a restart. The report (counts actually added,
  identity outcome) is kept in `import.last` and logged as `import_done`.
  The app passes the candidates (`NODETALK_NO_IMPORT` turns it off;
  `make dev-sandbox` sets it); tests use the 0.1.9 fixture DB._
- [x] **T-1002 Import UI** _(deps: T-1001, T-813)_ — onboarding step and
  a Settings entry, warning about running both versions, idempotent
  re-import.
  _Commands `legacy_status` / `import_legacy`; one `LegacyImport`
  component for both places. The wizard gets an "import" step right
  after the language when 0.1.x data was copied in on this start or is
  there to import; after a first-start copy it shows only the result
  (counts with plurals) and the warning. Settings → Data → "Import from
  NodeTalk 0.1.x" shows the last import, the database found (path,
  nick, counts), "Import" / "Import again" (adds only what is missing,
  "nothing new" otherwise), "Choose file…" (native picker, `.sqlite` /
  `.db`) and, when the old identity differs, "Use the 0.1.x identity"
  (after a restart). Browser demo: `?legacy=found|imported`. Settings
  search now matches word starts ("port" no longer finds "Import")._
- [x] **T-1003 Compatibility toggle** _(deps: T-903)_ —
  `compat.v1_enabled`: when off, a v1 hello is rejected
  (`bye{reason:"proto_unsupported"}`), there are no outgoing v1
  sessions, v1 peers get an "outdated version" badge, and their queue
  is paused. Tested in both modes.
  _The peer manager keeps the setting (read at start, applied at once
  when changed through the API). Off: a hello that will not encrypt
  gets `bye{reason:"proto_unsupported"}`, an outgoing session that
  comes up plain is closed the same way, live plain sessions end, and
  only peers announcing `proto_max ≥ 2` are dialled (the announce now
  keeps `proto_max` current; a bound key keeps it at 2). `PeerView`
  gains `outdated`; sending text or files to such a peer fails with
  `invalid_state`, and queued messages stay queued until it updates or
  compatibility returns. UI: "Outdated version" badge in the list and
  the info panel, a locked composer with the reason, and Settings →
  Peers → "Compatibility with NodeTalk 0.1.x"._
- [x] **T-1004 Feature degradation for v1 peers** _(deps: T-904)_ — the
  UI disables unavailable actions with a tooltip, Markdown is sent as
  plain text, replies use a prefix. "Open connection" marker.
  _The core already degrades per send (T-905, T-908): v1 peers get a
  `> name: quote` line and Markdown source without `format`; edit,
  delete for everyone and reactions are disabled with the reason
  (T-906, T-907). Added here: the chat header says "Open connection" in
  words for a plain session; the reply chip notes "sent as a quote";
  the composer warns when the text has formatting the peer will not
  render; cancelling an outgoing file to a 0.1.x peer explains that it
  keeps waiting on their side (the T-510 limitation)._
- [x] **T-1005 Identity conflict detection** _(deps: T-506)_ — an
  announce with our own `peer_id` from another address → event and a
  "NodeTalk with your identity is running on <IP>" banner.
  _Discovery tells our own looped-back announces (our TCP port and key,
  from a local address) from another copy with our `peer_id` or
  fingerprint, e.g. 0.1.x still running next to an imported 1.0 or a
  copied data folder, and reports `Conflict{from, tcp_port}`. The peer
  manager logs `identity_conflict` and emits
  `CoreEvent::IdentityConflict{address}` once per `ip:port`, again only
  after it went quiet for the peer timeout; `NetworkStatus` lists the
  live ones. UI: a dismissible error banner under the titlebar ("NodeTalk
  with your identity is running on <IP:port>"), shown again for a new
  address. Demo: `?identity-conflict`._

## M11 — Android

- [x] **T-1101 Android init** _(deps: T-601)_ — `tauri android init`,
  minSdk 26, ABI targets, adaptive icons, splash, debug APK build in CI.
  _`src-tauri/gen/android` is committed (build output stays ignored);
  `minSdkVersion` 26 in `tauri.conf.json`, ABIs arm64-v8a, armeabi-v7a,
  x86, x86_64. Our adaptive icon replaces Tauri's (`make icons` keeps
  it in sync); the window and the Android 12+ splash use the app
  background (light/dark), so there is no white flash. Desktop-only code
  (tray, close/minimize to tray) is gated; notifications now start on
  mobile too. `make android-dev` / `make android-apk`; CI job "Android
  debug APK" uploads one APK per ABI (Rust debug info off: 60 MB
  instead of 280 MB). Checked on an Android 15 x86_64 emulator: the
  app starts, the core runs (discovery up, TCP port bound), wizard and
  peer list render. Seen for T-1106: the UI ignores safe-area insets
  (header under the status bar, bottom navigation under the gesture
  bar) and shows desktop shortcut hints. The CI job itself has not run
  yet._
- [x] **T-1102 `nodetalk-android` plugin (Kotlin)** _(deps: T-1101)_ —
  Rust ↔ Kotlin bridge: MulticastLock, Wi-Fi state, permission requests
  (POST_NOTIFICATIONS), battery optimization exemption request.
  _`crates/tauri-plugin-nodetalk-android`: a Kotlin `NodeTalkPlugin`
  called from Rust only. It takes a Wi-Fi multicast lock at plugin setup,
  before discovery starts (`dumpsys wifi` shows
  `Multicaster{nodetalk-discovery}`), reports Wi-Fi/Ethernet versus
  other networks, and reads/requests the battery optimization exemption
  (system dialog, with the settings list as fallback). On desktop it
  answers "local network, no limits". POST_NOTIFICATIONS goes through
  `tauri-plugin-notification`. Commands `device_status`,
  `request_notifications`, `request_battery_exemption`;
  `NetworkStatus.local_network` (filled on Android) makes the network
  diagnostics say "Not on Wi-Fi". UI: an Android "Stay reachable" wizard
  step and Settings → Notifications → "Android permissions", both
  re-checking when the user returns from the system screen. Checked on
  the Android 15 emulator: lock held, both system dialogs shown, statuses
  turn to "Allowed". Wi-Fi state changes are read on demand (focus), not
  pushed._
- [x] **T-1103 Foreground service** _(deps: T-1102)_ — `remoteMessaging`
  service with a persistent notification (peers online, active
  transfers); the core lives in the service and does not depend on the
  WebView lifecycle. Toggle in Settings. Verified on Android
  8/12/14/15.
  _`NodeTalkService` (in the plugin) is a `remoteMessaging` foreground
  service with a low-importance "Background connection" channel and a
  monochrome icon; tapping the notification opens the app. The Rust
  side starts it at launch when `android.foreground_service` is on (the
  default) and keeps the text current ("2 peers online · 1 active
  transfer", localized, updated at most once a second after peer or
  transfer events). The core already lives in the app process, so the
  service only has to keep that process alive. Settings → Notifications
  → "Keep running in the background" (Android) starts or stops it at
  once. Checked on the Android 15 emulator: the service is foreground
  with type `remoteMessaging`, the notification shows, and the process
  survives going home plus `am kill`; the same on Android 8.0, 12 and 14
  emulators and on a real Galaxy A16 (Android 15), where the notification
  read "1 peer online" with a desktop peer on the same Wi-Fi. The service
  is not sticky: a copy restarted by the system would have no core
  behind it, so it stops instead. Seen for T-1106: on mobile the UI never reports
  `window_ready`, so the window is shown after the timeout._
- [x] **T-1104 Files on Android** _(deps: T-1102, T-510)_ — save to
  `Download/NodeTalk` via MediaStore and to a SAF-picked folder; send
  from `content://` URIs; open files via intent.
  _Downloads go to the public `Download/NodeTalk` by path, so the core is
  unchanged: Android 11+ lets the app create files there, Android 10 gets
  `requestLegacyExternalStorage`, Android 8-9 are asked for
  WRITE_EXTERNAL_STORAGE at start. Picked `content://` documents are
  copied into the cache (keeping the name) by `local_files` /
  `send_file`, so the preview and sending work unchanged. "Open" goes
  through our own FileProvider and the system chooser, "show in folder"
  opens the downloads list (received files only), "Save as…" copies into
  the document picked in the system dialog. A downloads folder cannot be
  picked on Android (SAF trees are not paths): "accept to folder…" and
  the folder picker are hidden there; a different place is reached per
  file with "Save as…". `nodetalk-cli --send <file>` sends files to each
  trusted peer on connect (for these checks and T-1108). Checked on the
  Galaxy A16 (Android 15) with a desktop peer: a received picture lands
  in Download/NodeTalk with its preview, opens via the chooser, "Save
  as" writes a copy, and a file picked on the phone arrives intact
  (same SHA-256). Not checked on Android 8-10. Imported copies stay in
  the cache (Android may clear it) so sent files can still be opened._
- [x] **T-1105 Share target** _(deps: T-1104)_ — handle `ACTION_SEND`/
  `SEND_MULTIPLE` (files and text) → peer picker → send.
  _The activity takes shares of any type; the plugin keeps the last one
  and signals the app (`share-received`), and the UI takes it
  (`take_share`) on that signal and once at start, so a share that
  launched the app is not lost. Only `content://` URIs from other apps
  are accepted (checked in Kotlin and Rust): `file://` or our own
  provider would let the sender make us read our private files. The
  dialog lists the files, an editable message (a subject such as a page
  title goes in front of the shared link) and trusted, not outdated
  peers, online first, with search for long lists; files go first, then
  the text, and the chat opens. Unreadable documents are reported in the
  dialog. Verified on a Galaxy A16 (Android 15): a link with a title
  shared as one message, and an image shared from My Files arrived with
  the same SHA-256._
- [x] **T-1106 Mobile layout** _(deps: T-710)_ — "list → chat" stack,
  bottom navigation, back gesture/button, safe-area insets, keyboard
  handling (`visualViewport`), larger touch targets, long-press instead
  of context menu, swipe to reply. From T-816: the long-press message
  action sheet (Copy, Select text) and the selectable message view.
  _Found on a real phone (Galaxy A16, Android 15, 3-button navigation)
  and the emulator, to fix here: the UI ignores safe-area insets (header
  under the status bar, bottom navigation under the system bar); with
  the keyboard open the header scrolls away and the bottom navigation
  sits above the keyboard, and after it closes the layout stays shifted;
  the chat header and the composer overflow sideways (send button cut
  off); desktop shortcut hints (Ctrl+K) show; the default display name
  is "user" (no host name on Android: use the device name); the UI never
  reports `window_ready`, so the window waits for the timeout. Discovery,
  the encrypted session, chat both ways and the service notification
  ("1 peer online") already work over Wi-Fi with a desktop peer._
  _Done: MainActivity puts the WebView in a frame padded by the system
  bars, the display cutout and the keyboard (`adjustResize`), so nothing
  sits under the bars and the layout shrinks while typing; the strips
  behind the bars take the theme background (`ui.window_bg`, light or
  dark icons). Back (button or gesture) goes to `window.nodetalkBack()`:
  it closes an open dialog or menu, then the panel, the chat, the
  section, and on the main screen the app moves to the background
  instead of closing. An open chat hides the bottom navigation. The
  shell and content grids are `minmax(0, 1fr)` (a long titlebar had
  widened the page past the screen); below 480 px the chat header moves
  search, files and info into its menu. Touch-only screens get 44 px
  controls, a 48 px titlebar and no shortcut hints. Long press opens the
  message menu (bits-ui, 700 ms) as a floating menu rather than a bottom
  sheet; on touch the bubble text is not selectable directly, and the
  new "Select text" item shows the text in a dialog to select. Swiping a
  message left answers it. The default name on Android is the device
  name (Settings.Global.DEVICE_NAME, else the model), also replacing the
  old "user" fallback saved by earlier builds; `identity()` now follows
  renames (it returned the start-up nick). `window_ready`: the
  "did not report" warning came from the desktop fallback that shows a
  hidden window after 3 s; a phone's window is never hidden, so the
  fallback is desktop-only now (seen on a slow emulator in T-1108). Verified on the Galaxy A16: insets, keyboard, back
  through keyboard → chat → list → background, long press, "Select
  text", swipe to reply, device name seen by a desktop peer, no
  horizontal overflow at 360-412 px (also checked in Playwright). Not
  checked: a dark theme's bar icons on the phone. Follow-up fix: Settings
  crashed on the phone (each_key_duplicate) because one IP sat on two
  interfaces; the core and the diagnostics now list addresses once, and
  the notification plugin's `window.Notification` shim may read the
  permission state (it errored on every page load)._
- [x] **T-1107 Android notifications** _(deps: T-607, T-1103)_ —
  channels (messages, files, service), "Reply" (inline reply) and "Mark
  read" actions, grouping by peer.
  _Our plugin posts Android notifications (desktop keeps
  tauri-plugin-notification): channels "Messages" (high) and "Files",
  next to the service channel; one MessagingStyle conversation per peer
  (last six lines) under a group summary; "Reply" (RemoteInput) and
  "Mark read" go through a BroadcastReceiver and a Channel to Rust,
  which sends the text and marks up to the notified message as read; an
  inline reply shows in the conversation without a new sound. Tapping
  opens that chat (`open-chat` event, `take_open_chat` for a cold
  start). Reading a peer anywhere removes its notification; the lock
  screen shows "New message" only. "When focused" uses the activity's
  foreground state. Verified on the Galaxy A16 with the CLI peer's new
  `--say`: notification with both actions, inline reply delivered, Mark
  read reported to the sender, tap opens the chat, notification gone
  after reading._
- [x] **T-1109 Minimum WebView** _(deps: T-1101)_ — the UI is built for
  current engines: the Android 8.0 image's WebView (Chrome 69) shows a
  blank screen, Chrome 91 (Android 12 image) works. Pick the minimum
  (syntax needs about Chrome 80; `color-mix()` in the styles needs 111),
  check it before the UI loads and, if the WebView is older, show a
  native screen asking to update "Android System WebView" with a link to
  the store; document it in the PRD.
  _Minimum: Chromium 111. Chrome 80 was considered and rejected: beyond
  our five `color-mix()` calls, Svelte 5 emits scoped `:where()`
  selectors (88+), flex `gap` is used in about 140 places (84+), and
  logical shorthands and `translate`/`scale` need 87/104, so an 80
  build would lose whole rules. The UI build targets `chrome111`.
  `MainActivity` replaces the WebView with a native screen (title, text
  with both versions, "Update" opening the WebView's store page, falling
  back to the web page) when its major version is below 111; unknown
  versions are let through. Kotlin unit tests (`make android-unit`, CI).
  Verified on emulators: Android 12 (WebView 91) shows the screen and
  "Update" opens the store page in the browser, Android 15 loads the UI._
- [x] **T-1108 Android smoke in CI** _(deps: T-1101, T-513)_ — emulator,
  launch, discovery against `nodetalk-cli` on the host, message
  exchange.
  _`scripts/android-smoke.sh` (`make android-smoke`, CI job "Android
  smoke", API 34 x86_64 emulator) installs the debug APK, grants
  notifications and starts the app; `scripts/android-smoke.mjs` drives
  the WebView over raw DevTools (Playwright's CDP attach needs browser
  calls a WebView lacks): skips onboarding, reads the app's TCP port
  through IPC (the default is a free port), then the shell forwards it
  with `adb forward` and starts `nodetalk-cli --echo` connecting to it.
  The UI trusts the peer, opens the chat and says hello; the peer's echo
  must show in the app and the hello in the CLI log, with no page errors
  and no crash. The app speaks first because it drops messages from
  peers it does not trust yet. The CLI stays off the LAN (it
  auto-trusts and must not meet real devices); `SMOKE_DISCOVERY=1` puts
  it on the LAN and reports whether it heard the app's announce (it did
  on a local emulator), without failing. On failure a screenshot and
  logcat go to the CI artifacts. Passed twice on a local API 35
  emulator (fresh install and with data kept); the CI job has not run
  yet (nothing is pushed)._

## M12 — Packaging, update system, releases

- [x] **T-1201 Desktop bundles** _(deps: T-601)_ — `tauri.conf.json`
  bundle: NSIS + MSI (x64/arm64), universal DMG, AppImage/deb/rpm
  (x86_64/aarch64), portable Windows zip. Names per PRD §10.
  _Targets in tauri.conf.json: NSIS (current user or all users,
  English/Russian), MSI, app/DMG (macOS 11+), AppImage, deb, rpm with
  WebKitGTK dependencies; the portable zip comes from release CI. Linux
  bundles built locally (deb/rpm 5 MB, AppImage 82 MB with WebKitGTK);
  Windows and macOS build only in release CI so far._
- [x] **T-1202 Windows firewall and installer** _(deps: T-1201)_ — an
  NSIS hook adds firewall rules for UDP 45821/45822 and TCP (optional)
  and removes them on uninstall.
  _NSIS hooks (src-tauri/windows/hooks.nsh): a program rule and UDP
  45821-45822, private and domain networks, replaced on install, removed
  on uninstall; per-user installs skip them. CI compiles the hooks with
  makensis; not yet run on Windows._
- [x] **T-1203 Update service (core)** _(deps: T-1201)_ — PRD §5.12:
  manifest fetch and parsing (`stable.json`/`beta.json`, extra fields),
  semver channel logic (no downgrade on beta→stable), ed25519/minisign
  verification with the embedded key and key rotation, check schedule
  with jitter, skip version. Tests first: manifest fixtures, signature
  vectors, channel/version matrix.
  _nodetalk_core::update: manifests (Tauri format + min_from, critical,
  notes_url, android, next_key), channel/version choice, minisign
  verification with the compiled-in key (src-tauri/updater.pub) and
  endorsed successors, schedule (0-10 min jitter, then 12 h), HTTPS
  client with a version-only user agent; node API
  check_updates/update_status/skip_update/download_verified and an
  update_available event. Tests use Tauri-signer fixtures and a local
  HTTP server._
- [x] **T-1207 Desktop install paths** _(deps: T-1203)_ —
  `tauri-plugin-updater` for NSIS/MSI/`.app`/AppImage; runtime package
  type detection; notify-with-link for deb/rpm/portable; deferral while
  transfers are active, install on quit, DB backup, `bye` before
  restart.
  _tauri-plugin-updater for NSIS/MSI/.app/AppImage, verified with the
  newest trusted key; deb/rpm/portable (marker file) get a link. No
  install during transfers; install on quit runs at exit; bye before
  installing; the core backs the DB up on the first start of a new
  version (newest three kept). Not tried end to end yet (needs two
  published releases)._
- [x] **T-1208 Android in-app install** _(deps: T-1203, T-1102)_ —
  download universal APK, verify SHA-256 + signature, `PackageInstaller`
  session via the Kotlin plugin, `REQUEST_INSTALL_PACKAGES` /
  "install unknown apps" flow, error states.
  _The core downloads the universal APK and checks SHA-256 and
  signature; the Kotlin plugin installs it with a PackageInstaller
  session (REQUEST_INSTALL_PACKAGES; opens the "install unknown apps"
  switch when off). Compiles; not tried on a device yet (needs a
  published release)._
- [x] **T-1209 Offline update package** _(deps: T-1203)_ — `.ntupdate`
  format (zip: manifest + signed artifacts), produced by release CI,
  "Install update from file…" with the same verification.
  _One .ntupdate per device kind (zip: manifest naming files + signed
  artifacts), built and checked in release CI. The core opens a package
  (newer only, signature, SHA-256 for Android) before writing anything;
  Android installs via PackageInstaller, desktop runs the verified
  installer offline (NSIS /P, msiexec /passive, AppImage replace, .app
  unpack). Loopback serving to the updater plugin was dropped: it needed
  its insecure-transport flag._
- [x] **T-1210 Update UX** _(deps: T-1207, T-812)_ — titlebar
  indicator, Settings → Updates section (mode, channel, check now, last
  check, skipped version, install from file), release notes dialog,
  "What's new" after update, critical banner.
  _Titlebar indicator, critical banner, release notes dialog (install,
  on quit, download link, skip), Settings → Updates (mode, channel,
  check now, last check, un-skip, install from file), "What's new" once
  after an update, mode and channel in the first-run wizard._
- [x] **T-1211 Update manifests in CI** _(deps: T-1205)_ — release
  workflow signs artifacts, builds `stable.json`/`beta.json`, uploads
  them to the rolling `updater` release; a dry-run job validates the
  manifests against the client parser.
  _scripts/update-manifest.mjs builds stable.json/beta.json from the
  signed assets (tested), nodetalk-cli --check-manifest validates them
  with the client parser, release CI uploads them to the rolling updater
  release._
- [x] **T-1204 Android release** _(deps: T-1101)_ — keystore signing
  from secrets, universal + split APKs, AAB, names per PRD §10.
  _Gradle signs release builds from NODETALK_KEYSTORE_* (CI secrets) or
  an untracked keystore.properties; versionCode from semver (alpha <
  beta < rc < release). Release keys generated and stored as GitHub
  secrets (backups in ~/.nodetalk-release-keys). Signed universal APK
  (arm64 14.9 MB) and AAB built locally._
- [x] **T-1205 release.yml** _(deps: T-1201, T-1203, T-1204)_ —
  `tauri-action` matrix, Android job, release notes from `git log`,
  SHA-256, GitHub Release upload, pre-releases for `-alpha/-beta/-rc`.
  _release.yml: draft (pre-)release with notes from CHANGELOG.md or git
  log; Linux x64/arm64, Windows x64/arm64 (portable zip, MSI for stable
  only), macOS universal with updater signatures; signed Android
  APKs/AAB; SHA256SUMS, manifests, .ntupdate packages; then publish. Not
  run yet (no v1 tag)._
- [x] **T-1206 Documentation** _(deps: T-1205)_ — update `README.md`
  (screenshots, install for 4 platforms), `docs/BUILD.md`,
  `docs/PACKAGING.md`, `docs/RELEASE.md`, `docs/TESTING.md`,
  `CHANGELOG.md` (1.0.0 section, migrating from 0.1.x).
  _README (1.0 features, screenshots, install for four platforms,
  migrating from 0.1.x), PACKAGING and RELEASE rewritten for 1.0 with
  Russian translations, BUILD and TESTING extended, CHANGELOG
  1.0.0-alpha.1._

## M13 — Polish → 1.0.0

- [x] **T-1301 Accessibility** _(deps: M8)_ — audit keyboard navigation,
  ARIA and contrast (axe in Playwright); screen readers on
  Windows/macOS.
  _In progress. `ui/e2e/a11y.spec.ts`: axe (WCAG 2.1 AA + best
  practices) on every screen in light and dark, all palettes' contrast,
  phone width. `ui/e2e/keyboard.spec.ts`: Tab order, palette, dialogs
  (focus trap and return), menus, settings. Fixed: page title and h1,
  contrast (titlebar search, syntax colors, accent text on tints), rail
  names with the unread count, splitter inside its landmark, dialog
  header no longer a second banner, avatar no longer an extra Tab stop,
  focusable wide code blocks, a phone's chat list is the main landmark,
  trust requests docked under the titlebar on phones (they covered the
  chat header). Windows 10: the UI Automation tree Narrator reads
  (shell, peer list, settings, dialogs) checked in a VM; fixed there:
  peer rows ran name and status together and now also say pinned,
  muted and the unread count, the peer list and the settings radio
  groups had no name, a form dialog opened on its close button. macOS
  15: the accessibility tree VoiceOver reads checked over SSH; fixed:
  onboarding step dots were empty list items, the palette and search
  result lists were named "Suggestions...", palette peers were read
  twice, open select lists had no name. Not done (owner's decision,
  2026-11-29): VoiceOver speech and TalkBack by hand._
- [x] **T-1302 Performance** _(deps: M8, M9)_ — measure NFR-1…4, profile
  timeline rendering, bundle size, memory.
  _In progress. Desktop (Linux, release): window ready ≈ 0.95 s, app
  process PSS ≈ 101 MB (RSS 187 MB with the shared WebKit libraries),
  transfer 113–157 MB/s. `ui/e2e/perf.spec.ts` scrolls 100 000 messages
  (median frame 16 ms); `pnpm ui:size` holds the bundle budget in CI;
  `make measure-startup`. The profile found and fixed: history paging
  stalled on a fast scroll (a day separator that stayed first pinned
  the scroll anchor to the top, and a request during a load was
  dropped), Intl formatters created per row, a forced layout per scroll
  frame. Android (Galaxy A16, Rust optimized): UI ready 1.1–1.5 s
  (≤ 2.5 s)._
- [x] **T-1303 Visual regression** _(deps: T-703)_ — Playwright
  snapshots of key screens in every built-in theme, light/dark, three
  densities.
  _`ui/e2e/visual.spec.ts`: the chat in 7 palettes × 3 densities, 11 key
  screens in light/dark, Russian, phone (with the docked trust request).
  Runs in the pinned Playwright container (`make test-visual`, CI job
  "UI visual snapshots"); the demo takes `ui.*`/`i18n.*` URL settings
  and `?calm`._
- [x] **T-1304 E2E** _(deps: M8)_ — `tauri-driver` on Linux/Windows:
  onboarding, chat with `nodetalk-cli`, file, settings, theme and
  language switching.
  _`tests/app-e2e/` with a dependency-free WebDriver client,
  `scripts/app-e2e.sh` (Xvfb, own D-Bus session, throwaway profile, no
  LAN), `make test-app-e2e`, CI job "App E2E" on Linux and Windows.
  Green on Linux and Windows. Windows needed an app fix: WebView2
  ignores its `WEBVIEW2_*` environment overrides once the app passes
  its own options (wry always does), so msedgedriver never got its
  DevTools port; the app now forwards them itself._
- [x] **T-1305 QA matrix** _(deps: all)_ — manual checklist:
  - Windows 10/11;
  - macOS 12+ (Intel and ARM);
  - Ubuntu 22.04/24.04 (X11 and Wayland), Fedora (GNOME), KDE;
  - Android 8/12/14/15.

  Covers titlebar, tray, notifications, upgrading from 0.1.9.

  _In progress. Checklist and results in `docs/QA.md`. Done: Windows 10
  (VM: install over 0.1.7, import, update alpha.1 → alpha.2, Narrator
  tree), Ubuntu 24.04 GNOME Wayland (headless: AppImage update
  and `.ntupdate` alpha.1 → alpha.2), Android 15 (start
  time), macOS 15 on Apple M4 (over SSH: DMG, Gatekeeper, wizard, tray,
  autostart, chat and files with a Linux peer, 0.1.8 import, update
  alpha.1 → alpha.2 and `.ntupdate`; fixed: the menu bar is now in the
  UI language, Gatekeeper steps for macOS 15 in the docs). Not tested
  (no devices; owner's decision, 2026-11-29): Windows 11, macOS 12–14
  and Intel, Ubuntu 22.04, Fedora, KDE, Android 8/12/14 devices, the
  update on Android._
- [x] **T-1306 Remove legacy** _(deps: 1.0.0 release)_ — delete
  `legacy/qt`; the v1 interop test switches to frozen byte fixtures and
  `nodetalk-cli --proto 1`.
  _`legacy/qt`, `ci-legacy.yml`, `release-legacy.yml`, `pnpm
  legacy:build` and the Qt CI job removed (sources stay in git up to tag
  `v1.0.0`). `NodeTalkConfig::proto_v1_only` / `nodetalk-cli --proto 1`
  put exactly 0.1.9's hello and announce on the wire, without a key or
  capabilities. `tests/interop_v1.rs`: frozen 0.1.9 frames (hello, text)
  against a full node with the expected hello_ack and text_ack; the
  hello_ack of a v1 node has 0.1.9's fields; chat with delivery acks and
  files both ways with pause and resume against a v1 node; dialing a v1
  node. Runs in every Rust job, no Qt needed._

## M14 — 1.0.x fixes and 1.1

- [x] **T-1401 Linux: WebKitGTK DMA-BUF crash on NVIDIA** — on X11 with
  an NVIDIA GPU (RTX 40, proprietary driver) the AppImage aborts at
  start: `Could not create GBM EGL display: EGL_NOT_INITIALIZED`. Before
  the WebView starts, the Linux build sets
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` unless the user set the variable
  (any value, including `0`, wins). Unit test for the "set only if
  unset" rule; `docs/QA.md` row on the NVIDIA machine; workaround and
  note in the CHANGELOG / known limitations. Ships in 1.1.0 with T-1402 and T-1403.
  _`linux_webkit.rs`: `std::env::set_var` is unsafe and the workspace
  forbids `unsafe`, so the process re-executes itself once
  (`CommandExt::exec`: same PID, arguments and `argv[0]`) with the
  variable before Tauri starts; a failed exec starts the app as before.
  Checked on the NVIDIA machine (`docs/QA.md`). PACKAGING documents it._
- [x] **T-1402 Attach a photo from the camera** — the attach button
  opens a menu: "Files…" and "Take photo". Photo: preview from the
  chosen camera (a camera picker when there are several, the last
  choice remembered), shutter, retake / use; the photo (JPEG) goes to
  the pre-send preview like any picked file (FR-F3, FR-F13). Desktop:
  `getUserMedia` in the WebView (WebKitGTK, WKWebView, WebView2) with
  the OS permission prompt; the item hides when no camera is found or
  access is denied (with a hint). Android: the `CAMERA` permission
  requested at use, or the system camera intent. Strings in every
  catalog; component tests with a mocked `mediaDevices`; QA on each
  platform.
  _Checked on Android 15 (`docs/QA.md`); desktop cameras not tried (no
  camera on the Linux and Windows test machines). The camera list is a
  native `<select>` (the custom one did not open on Android). Shell: `camera.rs` grants only `Camera` through
  `on_permission_request` (microphone, screen and location denied),
  turns on WebKitGTK's media stream on Linux (`webkit2gtk` with
  `v2_40`); `NSCameraUsageDescription` in `Info.plist`; Android
  `CAMERA` permission and an optional `android.hardware.camera`
  feature (wry asks for the runtime permission). UI: `camera.ts`
  (devices, errors, `photo-YYYYMMDD-HHMMSS.jpg`), `CameraDialog.svelte`
  (preview, picker for several cameras remembered in `ui.camera`, retake,
  use; the shutter waits for the first frame; tracks stop on close); the
  composer shows the attach menu only when a camera exists and listens to
  `devicechange`; the photo takes the paste path (`stagePasted`). Tests
  use canvas `captureStream()` as a camera._
- [x] **T-1403 Full emoji picker with groups** — replaces the quick set
  of 40 (T-804) in the composer; reactions get a "more…" button that
  opens it (FR-C8). All RGI emoji of the current Unicode version, split into tabs
  with an icon per group: Recent, Smileys & Emotion, People & Body,
  Animals & Nature, Food & Drink, Travel & Places, Activities, Objects,
  Symbols, Flags. Search by name and keywords in the UI language (en/ru,
  CLDR annotations) across all groups; skin tone choice, remembered;
  Recent keeps the last used. Data from an MIT-licensed set (e.g.
  emojibase), loaded lazily so the start bundle does not grow; the grid
  is virtualized. Keyboard: arrows, Enter, Esc, Tab between tabs;
  accessible names per emoji. Check that `MAX_EMOJI_BYTES` (32) fits
  the longest RGI sequence (couple with skin tones is ~35 bytes) and
  raise it if not, with a test. Strings in every catalog; component
  tests for tabs, search and Recent.
  _`scripts/emoji-data.mjs` (`pnpm emoji:data`, checked in CI with
  `emoji:check`) turns emojibase-data 18 into `ui/static/emoji/`: 1 898
  emoji up to 15.1 (newer ones are tofu in Noto and Android 15 fonts),
  single-tone variants, names and keywords per locale (~85 KB gzip,
  fetched on first open as data, outside the JS budget; CSP `connect-src`
  gains `'self'` for it). `EmojiPicker.svelte`: tabs with arrow keys,
  search over all groups (every word, ё = е, name prefixes first, Enter
  picks the first), tone radio group, recent in `ui.emoji_recent`, tone
  in `ui.emoji_tone`. Only the open tab is rendered (at most 385 cells),
  so no virtualization. The reaction dialog shows the quick reactions and
  the picker below them instead of a "more" button. `MAX_EMOJI_BYTES` is
  64 (the longest RGI emoji is 35 bytes; PROTOCOL.md updated)._
  _Phone QA (2026-12-05): tones, recent and reactions fine; search found
  only English names on an English UI with a Russian system, and the
  search field brought up the keyboard. Fixed: search also covers the
  system language and English (`searchLocales`), and on touch screens
  the popover opens without focusing the field (`Popover autofocus`)._
- [x] **T-1404 Flaky `paused_download_resumes_after_receiver_restart`**
  — failed once on macOS CI (2026-12-05, release commit of 1.1.0):
  "expected event within 3 s" after the receiver restart; the suite
  normally takes 0.2 s there and passed on rerun. Find which wait hangs
  (reconnect after restart?) and fix the cause rather than the timeout.
  _2026-12-27: failed twice more on macOS CI (passed on rerun); 60 local
  runs under CPU load all passed. The test now polls state step by step
  ("timed out: b connects again" …) instead of waiting 3 s for events,
  so the next failure names the step and an event sent before a wait
  cannot be missed. Keep open until it stays green on macOS.
  2026-12-28: it failed again on macOS with "timed out: b connects
  again": after the restart, `a` gets the new announce but no session
  comes up within 10 s. Likely `a` still holds the old session (the
  closed socket not noticed yet) and ignores the announce of a peer it
  thinks is connected; look at the reconnect path together with T-B06.
  2026-12-29: reproduced locally with 8 runs in parallel (3 of 80
  failed): `a` dialled `b`'s old port while it restarted and went into
  backoff, and the announce from the restarted `b` was skipped (old
  session not yet closed, then backoff). Fixed with T-B06: the sweep
  redials, and an announce with a new address clears the backoff.
  0 of 160 failed after the fix._

- [x] **T-1405 Fixes after 1.1.0 phone testing** (1.1.1)
  - [x] Camera photos at full resolution: the preview asks for the
    largest mode (4096×3072 ideal) instead of the default 640×480, and the
    shutter takes a still with ImageCapture at the sensor's widest size
    where the WebView has it (Android), else the preview frame.
  - [x] Thumbnails upright: phone photos keep landscape pixels and the turn
    in EXIF Orientation; `thumbs::make` applies it (size reported as seen).
  - [x] AppImage: "Open" and links start host programs with the host's
    environment (`host_env`: drop `APPDIR`-paths from `LD_LIBRARY_PATH`,
    `PATH`, Qt/GTK/Python vars). gwenview died on the image's libnghttp2.
  - [x] Camera dialog fits a phone screen: the preview is capped at what
    the dialog leaves, so the shutter needs no scrolling (A16, 384×750).
  - [x] Image viewer fits portrait photos: the stage is one fixed cell, so
    an auto row no longer grows to the picture's height.
  - [x] Android: the sender's "Open" works for camera photos and pasted
    files: the FileProvider serves `<dataDir>/outbox` (it served only
    `files/` and the cache, so "Failed to find configured root").
  - [x] Android: "Check for updates" crashed the app since 1.0.0 (panic
    "Expect rustls-platform-verifier to be initialized"): the update
    client uses `update::bundled_roots()` (webpki-root-certs) there.
    Checked on the Tab S9.
  - [x] Android: sharing from Telegram showed a white screen: its share
    sheet starts the receiver with NEW_DOCUMENT | MULTIPLE_TASK, a second
    MainActivity without a WebView. `ShareActivity` (no UI) takes
    SEND / SEND_MULTIPLE and hands them, with the read grant, to the one
    MainActivity.
  - [x] Checked on the phone and the Ubuntu AppImage (docs/QA.md).

## M15 — Shared folders (1.2, optional)

Off by default (PRD §5.4.1, FR-SH1–FR-SH9). Protocol v1 is unchanged:
everything is v2 messages behind the `share` cap.

- [x] **T-1501 Protocol and core: shares** — `share` cap; `share_*`
  messages with `req_id` and `share_result` (PRD §7.4) and golden
  fixtures for them; share config in SQLite (name, root, peers, rights
  per peer); path resolution inside the root (no `..`, no symlinks out,
  the identity key and the database never served); "not found" for
  peers off the list; Windows virtual root of drives for "whole
  computer". Property tests for path resolution.
  _Done: `proto::v2::share` (rights as names on the wire and bits in
  the DB, tolerant of newer values), `Message::Share*`, golden fixtures
  in `tests/fixtures/v2/share`, docs/PROTOCOL.md §14.8; `shares::path`
  resolver (the whole data folder is protected; case-insensitive checks
  on Windows and macOS); schema v4 (`shares`, `share_peers`) and
  `share.enabled`. The `share` cap is announced only once T-1502 serves
  requests._
- [x] **T-1502 Remote operations** — list (paged for big folders), stat,
  mkdir, rename/move, delete (recursive; to the system trash unless the
  share turns that off; permanent on Android), each checked
  against the share's rights; every operation to the Event log and
  write operations to a notification (FR-SH8).
  _Done: `shares::ops` (one place for the rules: off the list =
  `not_found` without a trace, missing right = `denied` and logged;
  deletes and renames act on the entry itself, so a symlink is only the
  link), `shares::service` (serves on encrypted sessions only, re-reads
  the shares and `share.enabled` per request, logs before answering,
  `CoreEvent::ShareActivity` for writes; client requests with a 30 s
  timeout), `share_*` routed to it by `route_inbound`; facade
  `NodeTalk::{shares, save_share, delete_share, remote_*}` with
  `ApiErrorKind::{Denied, Exists}`; the trash through the `trash` crate
  (injected, so tests never touch the real one); event kinds
  `share_browse/mkdir/rename/delete/denied` with labels; write
  notifications in the shell. The `share` cap is announced now; downloads
  and uploads answer `invalid` until T-1503._
- [x] **T-1503 Download and upload** — `share_get` / `share_put` on the
  file chunk loop with resume and SHA-256; folders recursively; jobs in
  Transfers with pause, resume, cancel; name conflicts "replace / keep
  both / skip" with "apply to all" (FR-SH7).
  _Done: the asker registers the `xfer_id` it names (`expect_share`)
  and the owner's `file_offer` is accepted at once into the exact
  target; uploads are expected on the owner after `share_put`, which
  resolves the conflict (`keep_both` picks `name (1).ext`, `replace`
  needs `overwrite`, never over a folder or NodeTalk's data). Share
  transfers have no chat item and remember their share in `transfers`
  (`share_id/share_path/share_mine/share_replace`, schema v4), so they
  resume like chat files; `NodeTalk::remote_download/_dir`,
  `remote_upload/_dir` with `fail/replace/keep_both`; revoking access
  (share saved or removed, sharing off) cancels our share transfers
  (FR-SH9). They do not raise chat-file notifications, and waiting ones
  offer only "cancel" in the UI. Events `share_download/share_upload`;
  uploads notify. Not covered by a test yet: a restart in the middle of
  a share transfer (it uses the chat file resume path)._
- [x] **T-1504 Share to share** — a copy between two peers' shares
  streams through this device without a full local copy (bounded
  buffer), with one Transfers entry and resume (FR-SH6).
  _Done: a relay in the transfer service — the target's
  `file_chunk_req i` becomes the same request to the source, whose chunk
  goes straight on (one chunk in memory, nothing on disk); the source's
  size, chunk size and SHA-256 are offered to the target, which verifies
  as usual. Pause, cancel and reconnects of either end are handled (a
  lost chunk is asked again); a restart of the middle node fails the
  copy (the row has no local file). `ShareService::copy/copy_dir`,
  `NodeTalk::remote_copy/_dir`; the UI offers no "open" for such a
  transfer. Tests with three nodes, including the source dropping out
  mid-copy._
- [x] **T-1505 Settings → Sharing** — master switch (off by default),
  list of shares, add (folder picker or "Whole computer" with a
  warning), peers and rights per share, "delete to trash" (on by
  default), remove; turning off or removing
  closes sessions at once (FR-SH9).
  _Done: commands `shares/save_share/delete_share`; `features/sharing`
  (API with an in-memory mock, `SharingSettings`, `ShareEditor`): the
  switch (`share.enabled`), the list with path and peer count, "Share a
  folder…" (folder picker, named after the folder), "Share the whole
  computer…" behind a warning, per-peer access with six rights (new
  access starts with "see files" and "download"), "delete to trash",
  stop sharing with a confirmation; the core's refusals are shown in the
  editor. Saving, removing or switching off cancels transfers peers may
  no longer make (core, FR-SH9). The section is desktop only until
  T-1507. Visual scenes `settings-sharing` and `sharing-editor`; axe
  checks pass._
- [x] **T-1506 Files section: two-pane manager** — rail entry, panes
  with "This device" / a peer's share, breadcrumbs, sortable list, icons
  and thumbnails, copy/move (buttons, F5/F6, drag and drop), new folder,
  rename, delete per rights; keyboard and screen-reader access; strings
  in every catalog.
  _Done: "Files" in the rail (always there: browsing others needs no
  sharing of one's own) and in the palette (Mod+4). Each pane: location
  picker (Home, file system or drives, online peers that share), path
  breadcrumbs, sortable list (folders first). Copy/move to the other
  pane: upload, download, relay between two peers, or a rename within
  one place; a move deletes the source only when every transfer arrived
  (else it is kept and the user told). Name clashes are found in the
  target listing and ask replace / keep both / skip with "do this for
  all". New folder, rename, delete (confirmed) by rights; F5/F6/F7/F2/
  Delete, arrows, Space, Enter, Backspace; drag rows to the other pane.
  Core: `local_roots/ls/mkdir/rename/delete` (trash injectable through
  `NodeTalkConfig::trash`) and Tauri commands for all share operations.
  Not done: image thumbnails in listings (T-1509) and copying between
  two folders of this device (T-1510). Phones stack the panes until T-1507._
- [x] **T-1507 Android** — browse, download and upload to peers' shares;
  share folders picked with SAF; no "whole device"; one-pane layout on
  phones with a pane switch.
  _Done: instead of a persisted URI permission, the core keeps serving
  shares by path (no second file backend): the picked tree URI is turned
  into a path on the device's storage (`tree_uri_path`: primary, memory
  cards, the Documents "home" root, raw Downloads; cloud providers are
  refused with "not on the device"), and the app asks once for "all
  files access" (`MANAGE_EXTERNAL_STORAGE` on 11+, read/write storage on
  8-10; NodeTalk is not on Google Play). Settings → Sharing is shown on
  Android: an "Allow access…" row until access is granted (checked again
  when the app comes back from system settings), "Share a folder…" uses
  the system picker, no "whole computer", no trash option (deletes are
  permanent there). Files: "This device" lists internal storage and
  memory cards (`storage`, `card` roots), the same access row, and below
  700 px one pane at a time with a "Left pane / Right pane" switch
  (copy and move still go to the other pane). Visual scene
  `phone-files`. Checked on the Android 15 emulator against a host
  `nodetalk-cli`: "all files access" flow, SAF folder to path, browsing,
  download and upload with matching SHA-256. That check found that an
  auto-accepting owner (`--accept-files`) could redirect an expected
  share upload into Downloads; `accept` now refuses share transfers.
  The phone serving its own share was checked the same way with the new
  `nodetalk-cli --share-op` (`ls`, `get`, `put`, `mkdir`, `rm` through
  `adb forward`): all worked in `/storage/emulated/0/Documents`, and
  writes showed a notification on the phone._
- [x] **T-1509 Image thumbnails in the Files section** — FR-SH4 asks
  for thumbnails of images. Protocol: `share_thumb { req_id, share,
  path }` answered by `share_result` with `thumb` (base64 JPEG, ≤ 320
  px, ≤ 32 KiB) and the original `width`/`height`, behind a new cap
  `share_thumb`, so 1.2 peers without it just show icons; golden
  fixtures and docs/PROTOCOL.md. Owner: the same path rules as other
  requests, needs the **download** right (a thumbnail shows the
  picture), made with `thumbs::make` off the async runtime, at most two
  at a time, cached in memory by path, mtime and size; not written to
  the Event log (the listing already is). Local files get thumbnails the
  same way without the network. UI: a grid/list switch in each pane
  (remembered); thumbnails only in the **grid** (in the list a tiny one
  would show nothing, so the list keeps icons), asked only for visible
  tiles (at most four in flight), cached per location. A setting turns
  them off (Settings → **Files**, "Show thumbnails", `files.thumbs`, on
  by default): then no `share_thumb` is sent, no local thumbnail is
  made, and the grid shows icons.
  _Done: as above; the owner checks the path and the right, the service
  makes the thumbnail (cache of 500, two at a time) and answers
  `invalid` for files it cannot read. `remote_thumb`/`local_thumb` give
  a data URL and refuse while `files.thumbs` is off. UI: `ThumbLoader`
  (four in flight, once per name/size/date, queued ones dropped when a
  tile scrolls away, cleared per location), `wantsThumb` (pictures;
  download right in a peer's share), List/Grid switch per pane stored as
  `ui.files_view.0/1`, arrows move by row in the grid. Tests: protocol
  fixtures, ops, network (cache by mtime, fake pictures, no cap), API
  and setting, loader, Files and Settings components, visual scene
  `files-grid`, app E2E with a thumbnail from the CLI's share._
- [x] **T-1510 Copy and move between two folders of this device** —
  in the Files section, F5/F6 between two panes on this device copy or
  move files and folders (recursively) instead of being disabled: core
  `local_copy(from, to_dir, conflict)` running in the background with
  progress in Transfers (one entry per job), the same conflict question
  (replace / keep both / skip, for all), cancel; a move within one drive
  stays a rename. Tests for conflicts, folders and cancel.
  _Done: `localcopy` in the core, one in-memory `LocalJob` per item
  (not stored: they are short and end with the app) with bytes and files
  progress, `LocalJobUpdated` events (≤ 10 Hz) and cancel. Files go to
  `name.part`, folders into a hidden `.nodetalk-…` folder, renamed when
  complete; "replace" sends the old one to the trash; a move on one
  drive is a rename, across drives the source goes after the copy; a
  folder cannot go into itself, symlinks are not followed. UI: `plan`
  gives `local` for two local panes (a move into the same folder is
  disabled), Transfers has an "On this device" section with progress,
  errors and cancel, "Clear finished" hides finished jobs. Tests: core
  (`local_copy.rs`), store, Files and Transfers components, app E2E._
- [x] **T-1511 Shares of a peer that has not trusted us yet** — today
  the owner's core drops `share_*` from a peer it does not trust (like
  all messages), so the Files section waits the full 30 s request
  timeout and then shows a timeout error (found in T-1508). Answer
  instead: `share_list` with an empty list and other `share_*` with
  `not_found`, which reveals nothing (FR-SH3) and ends the wait at once;
  the pane then says "{peer} shares nothing with you yet — they may not
  have trusted you". When the peer's trust in us arrives later (or its
  shares change), a pane showing that peer reloads its list by itself
  instead of waiting for Refresh (seen in the T-1509 Windows E2E).
  Golden fixtures, a core test (untrusted asker gets an answer within
  1 s), UI tests for the hint and the reload.
  _Done: the peer actor answers `share_*` from an untrusted encrypted
  session itself (`shares::ops::stranger`), so nothing reaches the share
  service or the log. New v2 message `share_changed` (no fields, `share`
  cap; docs/PROTOCOL.md §14.8): the owner sends it when a trusted
  session comes up and after edits to shares or the sharing switch; the
  asker emits `RemoteSharesChanged` and Files reloads panes on that
  peer. Fixtures `changed.json`, `result-list-empty.json`._

- [ ] **T-1508 Docs and QA** — user docs, `docs/PROTOCOL.md`, security
  notes (what a share exposes); QA on Linux, Windows, macOS and Android,
  including "whole computer" and share to share.
  _Progress: `docs/SHARING.md` (+ ru): how to share, rights, whole
  computer, Android, the Files section, what a share exposes, audit;
  README links; `docs/PROTOCOL.md` §14.8 was written with T-1502–T-1504.
  QA checklist items 32–38 (Shared folders). Android done on the
  emulator (see QA results). App E2E (Linux and Windows in CI): the app
  serving a share to `nodetalk-cli`, and Files opening the CLI's share
  (new CLI flags `--share-op` and `--share`). Windows 10 VM: items
  32–37 passed, including "whole computer" after fixing its drive paths
  (see QA results). Left: macOS, after the release (owner)._

## M16 — Fixes after the 1.2.0 audit (1.2.1)

Found walking through every feature of 1.2.0 (the real app on Xvfb with
`nodetalk-cli` peers, the code, the browser E2E). Fixed in this order;
each starts with a failing test.

- [x] **T-1512 Edit button does nothing after Save or Cancel** (1.2.1) —
  in Settings → Sharing the pencil opened no editor once any editor had
  been closed with Save or Cancel (found testing the 1.2.0 AppImage).
  _Done: setting the dialog's `open` does not fire its `onclose`, so the
  closed editor stayed mounted; ShareEditor now calls `onclose` itself.
  UI test: the editor opens again after Save and after Cancel._
- [x] **T-1601 Message status falls back to "Sent"** — `ChatStore.send()`
  upserts the `send_text` reply (`sent`) after the `delivered` event has
  already arrived, so the status goes back and stays there until a
  restart; on a LAN almost always. `edit()`/`react()` have the same risk.
  An upsert must not replace a newer state (status rank, edit time).
  _Done: a command's reply (send, edit, react) only adds a message the
  UI does not have yet; the core sends an event for every change, so
  events alone update it. UI test: an ack and a reaction that arrive
  before the reply stay._
- [x] **T-1602 Files: a failed copy says nothing** — `send()` ignores the
  result of `watch(copies)`; only a move reports. Show which items
  failed (and the reason when known).
  _Done: each item copied by transfers is watched on its own; one that
  does not arrive says "{name} was not copied. See Transfers." UI test._
- [x] **T-1603 Folder upload with "keep both" fails** — with `a.txt` and
  `a (1).txt` in the folder the owner picks the same free name for both;
  they write at once and all transfers fail with "checksum mismatch".
  A free name must be reserved when it is handed out.
  _Done: the owner reserves an upload's name with an empty <file>.part
  created with create_new (the transfer then fills it; removed if the
  transfer cannot start), so the next free name differs. Tests:
  shares_ops (names), shares_xfer (two keep-both uploads arrive)._
- [x] **T-1604 "Keep both" for a folder merges into it** — downloading or
  uploading a folder over an existing one renames every file inside
  (`a (1).txt`, `sub/b (1).txt`) instead of making `dir (1)` like a copy
  on this device (T-1510).
  _Done: with keep both the folder itself gets the first free name: dir
  (1) locally (unique_save_path), and in a peer's share by trying mkdir
  on dir (1), dir (2)… (mkdir refuses a taken name, so two copies never
  share one). Download, upload and relay. Tests in shares_xfer and
  shares_copy._
- [x] **T-1605 A share cannot be saved after a peer loses trust** — the
  peer stays in `share_peers`; the editor keeps it (but hides it) and
  `save_share` answers "… is not a trusted peer"; the list counts it.
  Drop or ignore such peers (and show them as "no longer trusted").
  _Done: save_share accepts a peer that is trusted or already on the
  share; one that lost trust keeps its place and rights but cannot open
  the share until trusted again (it is answered as a stranger). The list
  counts trusted peers only. Tests: shares_api, sharing-settings._
- [x] **T-1606 Messages to a peer that has not trusted us yet are lost**
  — the core sends them and marks them `sent`; the peer drops them; when
  it trusts us later nothing is sent again. Likely the same for edits,
  reactions, deletes and file offers. Keep them queued until the peer
  accepts us (a v2 signal of its trust; protocol v1 unchanged) and say
  so in the chat.
  _Done: new v2 cap and message trusted (docs/PROTOCOL.md §14.9, fixture
  v2/trusted.json): a node that starts trusting a peer sends it on the
  session; the peer then sends again its texts with no ack (status sent)
  and the file offers it never answered; duplicates were already ignored
  and acked. Peers before 1.2.1 behave as before. Left: edits, reactions
  and deletes sent while untrusted are not repeated. Tests: late_trust._
- [x] **T-1607 "Last seen" counts from the start of the session** — a
  peer gone 10 s ago shows "5 minutes ago": `last_seen` is not updated
  while connected or when the session ends.
  _Done: last_seen is set (and stored) when a session closes. Test in
  reconnect.rs._
- [x] **T-1608 Copy temp file can overwrite a user's file** — a copy on
  this device writes `<name>.part` in the target folder with
  `File::create`, truncating (and on failure deleting) an existing file
  of that name. Use a name of our own that does not exist.
  _Done: files are written to a hidden .nodetalk-<job>-<name>, like
  folders. Test in local_copy.rs._
- [x] **T-1609 "Your address" lists every interface** — docker, libvirt
  and other bridges (about 25 addresses here) hide the useful one. Put
  LAN addresses first and hide virtual bridges behind "more".
  _Done: network_status splits own addresses by interface name: virtual
  bridges (docker, br-, virbr, veth, vmnet, vboxnet, WSL, VirtualBox,
  VMware…) go to other_addresses, shown behind "N more (virtual
  adapters)". Tests: core unit test, network-diagnostics._
- [x] **T-1610 Add by IP: wrong and raw errors** — `127.0.0.1:99999` says
  "Add the port" (the port is there, out of range); a refused connection
  shows the OS text in English ("i/o error: Connection refused (os error
  111)") in every language.
  _Done: a port out of range says "Ports go from 1 to 65535."; a network
  failure says "Could not reach {address}. Check that NodeTalk runs
  there, the port is right and no firewall blocks it." in the app's
  language. UI tests._
- [x] **T-1611 A deleted message still says "edited"**.
  _Done: the edited label shows only on messages not deleted. UI test in
  chat-view._
- [x] **T-1612 Share errors shown as codes** — "the peer answered:
  Exists" (rename to a taken name) and the like: translated text with
  the item's name.
  _Done: Files turns error kinds into words with the item's name
  (exists, denied, not found, no answer); other errors keep the core's
  text. The mock files API now fails with kinds, like the core. Tests:
  errors.spec, files-screen._
- [x] **T-1613 "Select a chat" empty state is stretched** — icon at the
  top, title in the middle, text at the bottom.
  _Done: the cause was a removed peer: the open chat id stayed set, so
  the content area kept its stretched layout around the empty state. It
  now stretches only when the chat's peer exists (stretchContent, unit
  test)._
- [x] **T-1614 Files forgets its panes** — leaving the section and coming
  back puts both panes back on Home.
  _Done: the shell keeps a PaneMemory; Files saves each pane's place
  when it closes and opens them there again. UI test._
- [x] **T-1615 Event log gaps** — failed outgoing transfers have no
  reason (`error` is null; the receiver knows "checksum mismatch");
  events of a removed peer show its id instead of the name.
  _Done: the receiver reports the checksum result in
  file_complete.sha256_ok (it was a copy of ok), and the sender logs
  "<name>: checksum mismatch" or "<name>: the peer could not save it";
  events of a removed peer say "Removed peer" (the id stays in the
  tooltip). Tests: unit test, events-screen._
- [x] **T-1616 Notifications read the database on every event** —
  `notify.rs` loads four settings and all peers for each event,
  `TransferUpdated` included (~10 Hz per transfer); a lagged receiver
  drops notices silently.
  _Done: may_notify runs the notice rules on the event alone first; only
  events that can notify (new incoming texts, offers, finished or failed
  files, trust prompts, share writes) read the settings and peers. A
  lagged receiver logs how many events it missed. Unit test._
- [x] **T-1617 Chat cache survives a removed peer** — `ChatStore` ignores
  `peer_removed`, so a peer that comes back in the same session shows its
  deleted history; events that arrive while a chat's first page loads
  are lost.
  _Done: ChatStore drops a removed peer's history; events that arrive
  while a chat's first page loads are kept and merged into it, and two
  opens share one load. Store tests._
- [x] **T-1618 Release 1.2.1** — CHANGELOG, tag, the owner tests.
  Not checked in the audit (needs real hardware or a desktop session):
  tray, autostart, system notifications, window size after a restart,
  camera, Android, macOS, `.ntupdate` from a file, identity conflict.
  _Done: tag v1.2.1, release published (35 assets), updater stable.json at 1.2.1; the owner tests it._

## Backlog (post-1.0)

- [ ] **T-B01 LAN update distribution** — a node with an update shares
  the signed `.ntupdate` with peers over the session protocol (new
  `caps`: `update`); peers verify the signature before offering
  install.
- [ ] **T-B02 Group chats** — design on top of protocol v2.
- [ ] **T-B03 Add peer by QR code** (Android).
- [ ] **T-B04 OS keychain for the identity key**.
- [ ] **T-B05 `cargo fuzz` targets** for the v1/v2 decoders (nightly CI job).
- [x] **T-B06 Reconnect peers added by IP after a restart** — with LAN
  discovery off (or blocked), peers added by IP stay offline after the
  app restarts until they are added again (seen in the T-1508 Windows
  pass and on the Android emulator). Keep their last addresses (PRD §12
  "cache of last addresses") and dial them on start and with backoff;
  a test that restarts a node and finds the peer connected again.
  _Done: the peer actor's sweep redials trusted peers without a session
  at their last address, with the usual backoff (announcing peers keep
  the "lower id dials" rule; others are dialled by whoever knows the
  port). One dial per address: a manual connect joins a dial under way
  and returns the live peer if it is already connected there. Crossed
  dials (both sides at once) keep the session the lower id dialled on
  both sides. A new announced address clears the backoff. Tests in
  `tests/reconnect.rs`: restart of the dialling side, the dialled side
  coming back on its port, crossed dials keeping one working session._

## Maintenance

- [x] **T-301 Chat copy whole message action** (Qt 0.1.9) — a message
  context menu action copies the full text regardless of selection.
