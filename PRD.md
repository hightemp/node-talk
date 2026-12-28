# NodeTalk 1.0 — Product Requirements Document

> **Primary document.** Russian translation: [PRD.ru.md](PRD.ru.md)
> (keep it in sync). The Qt 0.1.x PRD is archived in
> [docs/legacy/PRD.qt.md](docs/legacy/PRD.qt.md).

## 1. Product Overview

**NodeTalk** is a peer-to-peer messenger for trusted local networks: no
server, no coordinator, no internet relay. Every instance discovers the
other NodeTalk instances on its subnet and chats and exchanges files
with them directly.

Version **1.0** is a full rewrite:

| Before (0.1.x)           | Now (1.0)                                                       |
|--------------------------|-----------------------------------------------------------------|
| C++ / Qt 6 Widgets       | **Rust** core + **Tauri 2** + **Svelte 5** (TypeScript)         |
| Linux, Windows, macOS    | Linux, Windows, macOS, **Android**                              |
| Qt system theme          | Own UI kit, **themes**, **custom titlebar**, icon sets          |
| Protocol v1 (plaintext)  | Protocol **v2** (Noise, encrypted) + **v1 compatibility**       |
| Online-only sending      | **Offline queue**, replies, edit, delete, reactions             |

Target audience is unchanged: small offices, labs, home networks,
air-gapped sites, classrooms.

## 2. Goals and Non-Goals

### 2.1 Goals
- **Cross-platform**: Windows, macOS, Linux and Android from one code
  base. Network core, storage and protocol live in one Rust crate.
- **Polished, well-designed UI**: custom components instead of
  browser/WebView defaults, a custom titlebar, a responsive layout from
  phone to wide monitor, full keyboard control.
- **Themes**: light, dark, system, accent color, density, font scale,
  user theme import/export.
- **Icon sets**: one icon system (Lucide primary, Tabler secondary) with
  semantic names.
- **New app icon**: a redesigned app icon and tray icons for every
  platform.
- **English by default, multilingual by design**: the UI ships in English
  (default) and Russian; adding a language means adding one catalog
  file. Documentation is in English with Russian translations.
- **Reliable updates**: signed updates with stable and beta channels on
  every platform, including in-app APK installs on Android and offline
  installs from a file.
- **Test-driven development**: every feature starts with a failing test
  derived from its acceptance criteria.
- **Backward compatibility**: talk to NodeTalk 0.1.x clients over
  protocol v1 and import their data. Compatibility can be turned off in
  Settings.
- **Secure by default**: v2 sessions are encrypted (Noise XX) and
  identity is bound to a static key.
- **Keep everything 0.1.x does**: discovery, trust, history, search,
  file transfer with pause/resume/integrity, tray, notifications, event
  log, en/ru with runtime switching.
- **New chat features**: replies, editing, deletion, reactions, a
  Markdown subset, image previews, clipboard paste, offline message
  queue, drafts.
- **Background operation on Android**: a foreground service receives
  messages and files while the app is in the background.
- **Automated releases** through GitHub Actions for all platforms.

### 2.2 Non-Goals (1.0)
- Servers, registration, internet delivery, NAT traversal, relays.
- Group chats and channels (candidate for the next major version;
  protocol v2 leaves room for them).
- Voice/video calls, screen sharing.
- iOS.
- Multiple accounts per device (one device = one identity).
- History sync between one's own devices.
- Loading remote content (images from links, link previews).
- Distributing updates peer-to-peer over the LAN (post-1.0; the 1.0
  offline update package is designed to be reused for it).
- Mandatory signing/notarization of desktop builds in 1.0. The Android
  APK is always signed, because it cannot be installed otherwise.

## 3. Platforms

| Platform | Minimum | Architectures | WebView |
|----------|---------|---------------|---------|
| Windows  | Windows 10 1809+ | x64, arm64 | WebView2 (Evergreen) |
| macOS    | macOS 11 Big Sur+ | universal (x64 + arm64) | WKWebView |
| Linux    | glibc 2.35+, WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+) | x86_64, aarch64 | WebKitGTK |
| Android  | Android 8.0 (API 26)+, target = current API | arm64-v8a, armeabi-v7a, x86_64 | Android System WebView 111+ |

The UI is built for Chromium 111 and newer (`color-mix()`; Svelte's
scoped `:where()` selectors and flex `gap` already need 88+). Android
System WebView updates through the Play Store independently of Android;
when the installed one is older, the app shows a native screen asking
to update it, with a link to its store page, instead of a blank window.

Both X11 and Wayland are supported. Features a platform lacks (tray on
some Wayland desktops, icon badges) are disabled automatically, without
errors.

## 4. User Stories

1. I launch NodeTalk on a new machine or phone and see other NodeTalk
   users on my network within seconds.
2. An unknown peer tries to message me: before any chat or file
   transfer I see a clear "Trust this peer?" prompt with a safety code.
3. All my chat history survives restarts.
4. I search my history, in one chat and across all chats.
5. I send files by drag & drop, clipboard paste, the file picker or,
   on Android, the Share sheet. I see progress and can pause, resume or
   cancel.
6. When Wi-Fi drops in the middle of a 2 GB transfer, it resumes from
   where it stopped.
7. I write to a peer who is offline. The message is queued and goes
   out when the peer appears.
8. I reply to a specific message, fix a typo, delete a message for me
   or for both of us, and add a reaction.
9. I pick a theme, accent color, density and message style (bubbles
   or list), and changes apply immediately.
10. I switch the language en ↔ ru without restarting.
11. I minimize to tray (on Android, to the background) and keep getting
    notifications.
12. After upgrading from 0.1.x I keep my history, peers and trust, and
    colleagues still on the old version can still talk to me.
13. As an administrator, I can block old, insecure clients in Settings.
14. As an operator, I install NodeTalk from GitHub Releases in my OS's
    native format.

## 5. Functional Requirements

### 5.1 Peer Discovery
- FR-D1: UDP broadcast on a configurable port (default `45821`) and UDP
  multicast on `239.255.42.99:45822`, same as 0.1.x.
- FR-D2: `announce` every 5 s and on startup; `bye` on clean exit. The
  bye format is 0.1.x-compatible: `type:"announce"` + `subtype:"bye"`.
- FR-D3: A peer is online while announces arrive and for `peer_timeout`
  (default 20 s) after the last one.
- FR-D4: Offline peers stay in the list, visually distinct.
- FR-D5: The v2 announce is a superset of v1: it adds `proto_max`,
  `pk`, `caps`, `platform` and `app_version` to the v1 fields. 0.1.x
  clients ignore unknown fields.
- FR-D6: Peers can be added manually by IP:port. On Android, entry by a
  QR code with the address is also available (optional, post-1.0).
- FR-D7: On Android, `WifiManager.MulticastLock` is held while
  discovery runs.
- FR-D8: Network interfaces used for discovery are selectable (default:
  all non-loopback IPv4).

### 5.2 Identity and Trust
- FR-I1: Identity = `peer_id` (UUID v4) + an **X25519 static key**
  (v2). The legacy `fingerprint` (32 random bytes, hex) is kept for v1
  peers. When importing from 0.1.x, `peer_id` and `fingerprint` are
  carried over unchanged.
- FR-I2: **Safety code**: 12 groups of 5 digits from BLAKE2b-512(pk)
  (12 big-endian 5-byte chunks, each mod 100 000),
  shown on the peer card and in the trust dialog. For v1 peers, the hex
  fingerprint is shown.
- FR-I3: Chat and files are unavailable until the user explicitly
  trusts a new peer.
- FR-I4: Trust state (`unknown`, `trusted`, `blocked`) is persistent
  and independent of IP.
- FR-I5: A different key (v2) or fingerprint (v1) for a known `peer_id`
  marks the peer untrusted and re-prompts with an explicit warning.
- FR-I6: **v1 → v2 upgrade.** When a trusted v1 peer first shows up
  with a v2 key, the key is bound automatically (TOFU), logged and
  shown as a chat banner. Configurable: auto / ask.
- FR-I7: **Downgrade protection.** If a peer already has a bound v2 key
  and a v1 session arrives, it is rejected unless the user explicitly
  allows it ("Peer downgraded its protocol").
- FR-I8: A peer's display name can be changed locally. A remote nick
  change shows as a hint, but the local name wins.

### 5.3 Chat
- FR-C1: 1-to-1 text messaging only.
- FR-C2: History is stored in SQLite and loaded in pages. The
  virtualized list handles 100 000+ messages per chat.
- FR-C3: Message states: `queued`, `sending`, `sent`, `delivered`,
  `read`, `failed`.
- FR-C4: Debounced typing indicator.
- FR-C5: **Offline queue.** Messages to an offline peer get the
  `queued` state and are sent in order once a session is established.
  Works with v1 peers too. Queue TTL is configurable (default:
  unlimited). A queued message can be cancelled.
- FR-C6: **Replies** with a quote and jump-to-original. To a v1 peer, a
  reply is sent as text with a `> …` quote prefix.
- FR-C7: **Editing** own messages (v2), marked "edited". **Deleting**:
  "for me" (always) and "for everyone" (v2).
- FR-C8: **Reactions**: emoji on a message, configurable quick-reaction
  set (v2).
- FR-C9: **Markdown subset**: bold, italic, strikethrough,
  `inline code`, code blocks, quotes, lists, links (auto-detected). HTML
  is forbidden and remote images are never loaded. Markup can be turned
  off to show raw text.
- FR-C10: Search: in the current chat (inline, with highlighting and
  navigation) and global (FTS5, falling back to `LIKE`).
- FR-C11: Drafts are kept per chat and survive restarts.
- FR-C12: Features the peer lacks (v1, or missing `caps`) are disabled
  in the UI with an explanatory tooltip.
- FR-C13: Message context menu: reply, copy text, copy selection, edit,
  delete, react, show in folder (files), info (time, status, id).
- FR-C14: Read receipts are sent only when the message is actually
  visible in a focused window. Can be turned off (the peer then never
  sees `read`).
- FR-C15: **Copying text.**
  - Message text is selectable, within one message and across
    several. UI chrome (avatars, buttons, status icons) is never
    selected.
  - Ctrl/Cmd+C copies a partial selection inside one message as plain
    text. A selection that spans messages is copied as a clean
    transcript, one line per message: `[HH:MM] Name: text`.
  - Ctrl/Cmd+A inside the timeline selects only the loaded messages of
    the chat, never the whole UI.
  - Context menu: Copy (selection), Copy message text, Copy as Markdown
    (source), Copy link, Copy code; for files: Copy file name, Copy
    path.
- FR-C16: **Emoji picker**: all emoji in group tabs (Recent, Smileys,
  People, Animals, Food, Travel, Activities, Objects, Symbols, Flags)
  with search in the UI language and skin tones; used by the composer
  and reactions.
  - Code blocks have a copy button.
  - Multi-select mode (Shift+click or the context menu item "Select"):
    selected messages can be copied as a transcript.
  - Copied text is the visible text with Markdown markers removed;
    "Copy as Markdown" keeps the source.
  - The clipboard is written via `tauri-plugin-clipboard-manager`; a
    short "Copied" toast confirms it.
  - Android: long-press opens the message action sheet (Copy, Select
    text). "Select text" opens the message in a selectable view with
    system selection handles.

### 5.4 File Transfer
- FR-F1: Directly over the peer session, receiver-driven chunk loop (as
  in v1).
- FR-F2: Any file type; size limited only by free space.
- FR-F3: Sending via window-wide drag & drop (with overlay), clipboard
  paste (images and files), the file picker, or the Android Share
  intent. A pre-send preview lets the user add a caption.
- FR-F4: Queue and `max_parallel_transfers` (default 3) per peer.
- FR-F5: Chunks: 64 KiB for v1; for v2 up to 1 MiB over the record
  layer (default 256 KiB).
- FR-F6: Integrity: SHA-256 of the whole file.
- FR-F7: Resume after disconnects and restarts; partial files are kept.
- FR-F8: The receiver accepts (to the default or a chosen folder) or
  rejects. Optional **auto-accept** from trusted peers up to N MB.
- FR-F9: **Previews**: for images the sender generates a thumbnail
  (≤ 320 px, WebP/JPEG, ≤ 32 KiB) and includes it in `file_offer` (v2).
  Received images are shown inline and open in a built-in viewer (zoom,
  paging).
- FR-F10: File actions in chat: open, show in folder, save as, copy
  path. On Android: open via intent, share.
- FR-F11: The downloads folder is configurable. On Android, files are
  saved to `Download/NodeTalk` via MediaStore or to a SAF-picked folder.
- FR-F12: Files sent to an offline peer are queued as pending offers
  and sent when the peer appears.
- FR-F13: **Camera photo**: the attach menu can take a photo from a
  chosen camera (desktop and Android) and puts it into the pre-send
  preview.

### 5.4.1 Shared Folders (1.2, optional)
Off by default; turned on in Settings → Sharing. Works only over a v2
session with `share` in both sides' `caps`; 0.1.x and 1.1 peers never
see it.
- FR-SH1: A **share** is a folder of this device with a name, a list of
  trusted peers allowed to open it, and rights. "Whole computer" is a
  share of `/` (Linux, macOS) or of every drive (Windows, shown as a
  virtual root of drive letters), configured like any other share.
  Android shares folders picked with the system folder picker (SAF) on
  the device's storage (internal or a memory card, not cloud
  providers); it serves them by path, so it first asks for "all files
  access" (Android 11+; the storage permissions on 8-10). It offers no
  "whole device".
- FR-SH2: **Rights** per share and per peer: list, download, upload
  (create files and folders), overwrite, rename/move, delete. All are
  available; the owner chooses which a share grants. Deletes go to the
  system trash (recycle bin) by default; a per-share setting makes them
  permanent. Android has no trash: deletes there are permanent.
- FR-SH3: Only trusted peers on the share's list see it; others get
  "not found", never "denied". Paths are resolved inside the share's
  root (no `..`, symlinks leaving the root are not followed).
  NodeTalk's data folder (identity key, database, logs, outbox) is never
  served, whatever is shared, and a folder that contains it cannot be
  deleted, moved or replaced.
- FR-SH4: **Files** section in the rail: a two-pane file manager. Each
  pane shows "This device" or a share of an online peer: breadcrumbs,
  list with name, size, date, sort and file icons, or a grid with image
  thumbnails (the download right is needed for a peer's; they can be
  turned off in Settings → Files).
  Copy and move between panes with buttons, keys (F5/F6) and drag and
  drop; new folder, rename, delete where rights allow.
- FR-SH5: Downloads and uploads run in Transfers with progress, pause,
  resume and cancel, reusing the chunk loop, resume and SHA-256 check
  (FR-F1, FR-F6, FR-F7). Folders are copied recursively.
- FR-SH6: **Share to share**: copying between two peers' shares streams
  through this device (download from A, upload to B); A and B need not
  know each other. Nothing is kept on this device afterwards.
- FR-SH7: **Name conflicts** on upload or copy: ask "replace / keep both
  / skip" with "apply to all"; "keep both" names the file `name (1).ext`.
- FR-SH8: **Audit**: every folder a peer opens, and every download,
  upload, new folder, rename, delete and refused request in my shares
  goes to the Event log (peer, share, path; further pages of a listing
  are not logged again). Uploads,
  renames and deletes also show a notification.
- FR-SH9: Turning sharing off, removing a share or a peer from its list
  closes open browsing at once and fails running transfers from it.

### 5.5 UI and UX
- FR-U1: **"Rail + bubbles" layout.**
  - Rail (narrow vertical bar): Chats, Transfers, Event log, Settings,
    own avatar/status.
  - List: peers/chats with search, filters (all / online / unread /
    trust requests), pinned and muted chats.
  - Content: the chat, with header, timeline and composer.
  - Right slide-in panel: peer info, shared files, per-peer transfers.
- FR-U2: **Responsive**: ≥ 1100 px — up to 4 columns; 720–1100 px —
  rail + list + content, right panel overlays; < 720 px (Android and
  narrow windows) — a "list → chat" screen stack with back navigation
  and a bottom bar instead of the rail.
- FR-U3: **Custom titlebar (desktop).** App icon/menu, command
  palette/search trigger, network indicator (peers online count, a
  warning when discovery is down), Do-Not-Disturb toggle, window
  controls. Window dragging, double-click to maximize, window menu on
  right-click. macOS keeps native traffic lights (overlay); Windows and
  Linux get custom buttons.
  The titlebar type is a setting (Settings → Appearance → Titlebar:
  custom / system). It applies live, without a restart. Default:
  custom; on Linux tiling compositors (sway, Hyprland, i3) the default
  is system.
- FR-U4: **Custom components replace browser defaults**:
  - context menus (the WebView default menu is disabled everywhere;
    inputs get our own cut/copy/paste/select all);
  - scrollbars, tooltips (instead of `title`), select/combobox,
    checkbox, radio, switch, slider, number inputs;
  - dialogs instead of `alert/confirm/prompt`, toasts;
  - focus rings, selection and caret colors come from the theme;
  - blocked: Ctrl+wheel/pinch zoom (scale is an app setting), reload
    (F5/Ctrl+R), back/forward navigation, printing, browser find
    (Ctrl+F opens app search), WebView navigation on dropped files,
    overscroll bounce, autofill;
  - DevTools only in debug builds;
  - the window is shown only after first paint, with no white flash;
  - file/folder picking uses native OS dialogs (no `<input type=file>`).
- FR-U5: **Command palette** (Ctrl/Cmd+K): go to peer, run actions,
  open settings.
- FR-U6: **Keyboard shortcuts** are documented; the list opens with
  `Ctrl+/`. Core ones: add peer by IP (Ctrl+N), search (Ctrl+F), global
  search (Ctrl+Shift+F), next/previous chat (Ctrl+Tab / Alt+↑↓),
  settings (Ctrl+,), send with Enter / Ctrl+Enter (configurable).
- FR-U7: **Empty states and onboarding.** First-run wizard: language
  (English preselected; a supported system language is suggested),
  name, theme, update mode and channel, import from 0.1.x (if data is found), firewall hint, and
  on Android, permissions (notifications, battery).
- FR-U8: **Avatars**: colored initials, color derived from `peer_id`.
  Unread badges; online indicator with a tooltip (last seen, IP,
  version, platform, protocol v1/v2 with a lock).
- FR-U9: **Accessibility**: keyboard-only operation, ARIA roles, WCAG AA
  contrast in built-in themes, high-contrast mode,
  `prefers-reduced-motion`.
- FR-U10: Window state (size, position, panel widths, open panels) is
  restored on launch.

### 5.6 Themes
- FR-T1: Modes: system / light / dark. System mode follows OS theme
  changes live.
- FR-T2: Built-in palettes: "Light", "Dark", "Graphite", "Midnight",
  "Sepia", "High contrast".
- FR-T3: Accent color: from a preset list or custom (contrast is
  checked automatically).
- FR-T4: Density: compact / cozy / comfortable. UI scale 80–150 %.
  Font: system or bundled (Inter); monospace size.
- FR-T5: Message style: bubbles / list. Bubble radius; own messages on
  the right or left.
- FR-T6: User theme = a JSON file of design tokens, with import/export
  and schema validation.
- FR-T7: All UI colors are CSS custom properties (design tokens); no
  hard-coded colors in components.

### 5.7 Icons
- FR-IC1: Icons are compiled into the app (offline, tree-shaken) via
  `unplugin-icons` + `@iconify-json/lucide` (primary) and
  `@iconify-json/tabler` (secondary, for icons Lucide lacks).
- FR-IC2: Components use **semantic names** (`<Icon name="send" />`);
  the name → icon mapping lives in one registry. Adding an icon is one
  registry line.
- FR-IC3: Icons inherit `currentColor` and their size from tokens;
  16/20/24 variants.
- FR-IC4: App icon and tray icon (normal, unread, DND) for all
  platforms, including an Android adaptive icon and a macOS template
  image.
- FR-IC5: **New app icon.** The 0.1.x icon (a blue speech bubble with
  dots) is replaced. Brief:
  - the mark combines a speech bubble with a small network of
    connected nodes (peer-to-peer, no center);
  - flat, geometric, readable at 16 px; one accent color plus white;
  - master SVGs live in `assets/icon/`: full-color app icon, monochrome
    glyph (tray, macOS template, Android notification icon), Android
    adaptive foreground and background;
  - every raster size is generated from the masters (`tauri icon` +
    a script for tray variants); no hand-edited PNGs.

### 5.8 Settings
A dedicated screen with sections and settings search. Changes apply
immediately; there is no "Save" button.

- **Profile**: display name, safety code, peer_id (copy), identity
  export/import (encrypted file).
- **Appearance**: theme, palette, accent, density, scale, font, message
  style, titlebar (custom/system), animations.
- **Chat**: send key, Markdown on/off, read receipts, quick reactions,
  offline queue TTL, spellcheck.
- **Files**: downloads folder (open/change), auto-accept (on, MB limit,
  trusted only), parallel transfers, chunk size (v2).
- **Notifications**: on/off, sound, text preview, Do-Not-Disturb,
  suppress when window is active.
- **System** (desktop): start with OS, start minimized, minimize to
  tray, close to tray.
- **Updates**: mode (off / notify / download automatically), channel
  (stable / beta), check now, last check time, skipped version, install
  update from file…, "What's new" for the current version.
- **Android**: background operation (foreground service), battery
  optimization exemption, Wi-Fi only.
- **Network**: discovery port, multicast group, TCP port (0 = auto),
  peer timeout, interfaces, diagnostics (own addresses, socket state,
  discovery test).
- **Peers & trust**: trusted/blocked lists, rename, untrust, block,
  v1→v2 key binding policy.
- **Compatibility**:
  - "Compatibility with NodeTalk 0.x (protocol v1)" — **on** by
    default;
  - "Allow unencrypted sessions" — follows the previous item;
  - "Reject v2 → v1 downgrade" — on;
  - "Import data from NodeTalk 0.x…".
- **Language**: English (default) / Русский / follow system. The list is
  built from the bundled catalogs and shows each language's native
  name.
- **About**: version, licenses, open log folder, export diagnostics.

### 5.9 Tray, Notifications, Event Log
- FR-N1: Desktop tray icon (show/hide, DND, quit) with an unread
  indicator on the icon.
- FR-N2: Minimize/close to tray are configurable. While in the tray,
  discovery and transfers keep running.
- FR-N3: Native notifications for new messages, file offers,
  completed/failed transfers and trust requests. Clicking one opens the
  chat.
- FR-N4: Unread badge: Windows taskbar overlay, macOS Dock badge, Linux
  launcher count (where supported), Android notification badge.
- FR-N5: Event log is a dedicated screen with filters by kind, peer and
  level, plus export. Events: those of 0.1.x plus `proto_upgraded`,
  `downgrade_rejected`, `key_changed`, `queue_flushed`, `import_done`.
- FR-N6: Single instance: launching again focuses the running window.

### 5.10 Compatibility
- FR-X1: **Protocol v1** is implemented byte-compatible with 0.1.9
  (framing and JSON field names as in the 0.1.9 code). Verified by an
  automated test against the legacy build.
- FR-X2: **Version negotiation** happens inside the v1 handshake (see
  §7.3). A 0.1.x client simply sees a v1 peer.
- FR-X3: With compatibility **off**:
  - a v1 `hello` is answered with `bye{reason:"proto_unsupported"}` and
    the connection is closed;
  - outgoing connections only go to peers with `proto_max ≥ 2`;
  - v1 peers are listed with an "outdated version" badge and cannot be
    messaged;
  - their queue is paused.
- FR-X4: **0.1.x data import.** On first run the old DB is searched for
  at:
  - Linux: `~/.local/share/NodeTalk/NodeTalk/nodetalk.sqlite`, also
    `~/.local/share/NodeTalk/nodetalk.sqlite`;
  - Windows: `%LOCALAPPDATA%\NodeTalk\NodeTalk\`, also `%APPDATA%\NodeTalk\`;
  - macOS: `~/Library/Application Support/NodeTalk/NodeTalk/`, also
    without the nested folder.

  The DB is **copied** into the new data dir (the original is left
  untouched) and migrated from `user_version 1 → N`. Identity, peers,
  trust, history, transfers, events and settings are carried over
  (0.1.x keys are compatible). The wizard warns that NodeTalk must not
  run alongside 0.1.x on the same device, because of a `peer_id`
  conflict.
- FR-X5: Import can be re-run from Settings. Re-import is idempotent:
  duplicates by `id` are skipped.
- FR-X6: Schema migrations are forward-only, with a
  `nodetalk.sqlite.bak-<version>` backup taken first.

### 5.11 Internationalization
- FR-L1: **English is the default UI language** and the fallback for
  any missing key. Russian ships in 1.0. "Follow system" is available
  as an option.
- FR-L2: All UI strings come from message catalogs
  (`ui/messages/<locale>.json`) through a small in-house typed layer
  (keys typed from `en.json`, CLDR plurals via `Intl.PluralRules`, locale
  in Svelte `$state`). Paraglide JS was dropped: its locale switch reloads
  the page by default, which conflicts with FR-L5.
  Plurals follow ICU rules. No user-visible string is hard-coded.
- FR-L3: **Adding a language = one catalog file + one registry entry**
  (code, native name, direction). No code changes elsewhere. The
  language list in Settings and onboarding is built from the registry.
- FR-L4: The layout uses CSS logical properties (`margin-inline`,
  `inset-inline-start`…), so a future RTL language needs no layout
  rewrite.
- FR-L5: The language switches at runtime without a restart. Rust-side
  strings (tray menu, notifications, Android service notification) use
  the same catalogs and switch too.
- FR-L6: Dates, times, numbers and sizes are formatted via `Intl` for
  the active locale.
- FR-L7: CI checks catalog completeness (every key present in every
  language, no unused keys, matching placeholders).
- FR-L8: Documentation is in English (primary); Russian translations
  live next to it as `*.ru.md`, and `README.md` links to `README.ru.md`.

### 5.12 Update System
- FR-UP1: **Channels.** `stable` (default) and `beta`. Beta receives
  `-alpha`/`-beta`/`-rc` builds as well as stable ones. Switching from
  beta to stable never downgrades: the app waits until stable is newer
  than the installed version.
- FR-UP2: **Manifests.** Every release publishes signed
  `stable.json` / `beta.json` (Tauri updater format, plus fields
  `min_from`, `critical`, `notes_url`, `android`) on a rolling GitHub
  release `updater`, so the URLs never change:
  `https://github.com/<owner>/node-talk/releases/download/updater/<channel>.json`.
- FR-UP3: **Signatures.** Every artifact is signed with the updater
  ed25519 key (minisign format); the public key is compiled into the
  app. Unsigned or wrongly signed updates are never installed. The
  manifest can announce a successor key signed by the current one (key
  rotation).
- FR-UP4: **Modes**: off / notify only / download automatically and
  offer a restart. The mode and channel are chosen during onboarding
  ("off" for air-gapped sites).
- FR-UP5: **Checks**: on start (with random 0–10 min jitter) and every
  12 hours, plus "Check now". HTTPS only, no user identifiers (NFR-11).
- FR-UP6: **Installation per package type**:
  - self-update: Windows NSIS/MSI, macOS `.app`, Linux AppImage;
  - notify with a download link: Linux `.deb`/`.rpm`, Windows portable
    `.zip`. The package type is detected at runtime.
- FR-UP7: **Android**: the core downloads the universal APK, checks the
  SHA-256 and the updater signature, and the Kotlin plugin starts a
  `PackageInstaller` session (system install dialog,
  `REQUEST_INSTALL_PACKAGES`). The OS also enforces that the APK
  signing certificate matches. Not compatible with Google Play
  distribution, which is not a target.
- FR-UP8: **Safe install**:
  - an install never starts while transfers are active (the app offers
    "install when transfers finish" or "install on quit");
  - the DB is backed up before the first start of a new version;
  - `bye` is sent before the restart.
- FR-UP9: **Offline updates**: "Install update from file…" accepts a
  `.ntupdate` package (zip: manifest + signed platform artifacts) that
  is published with each release. The same signature checks apply.
  This is the base for post-1.0 LAN distribution.
- FR-UP10: **UX**:
  - an unobtrusive "Update available" indicator in the titlebar and in
    Settings;
  - release notes are shown before install;
  - a version can be skipped;
  - "What's new" opens once after an update;
  - `critical` updates show a persistent banner but are never forced.
- FR-UP11: **Upgrading from 0.1.x** is manual (0.1.x has no updater):
  the release notes and README explain installing 1.0 and the data
  import (§5.10).

## 6. Non-Functional Requirements
- NFR-1: Cold start to "ready and discovering" ≤ 1.5 s on desktop,
  ≤ 2.5 s on a mid-range Android device.
- NFR-2: The UI holds 60 fps: scrolling 100 000 messages and 1 GB+
  transfers do not drop frames. Transfer progress reaches the UI at
  most 10 times per second.
- NFR-3: Memory ≤ 150 MB on desktop (excluding the OS WebView process).
- NFR-4: v2 transfer throughput ≥ 80 % of line rate on 1 Gbit/s.
- NFR-5: All disk and network I/O runs in Rust (tokio). The WebView UI
  thread is never blocked.
- NFR-6: Security:
  - strict CSP, no remote content;
  - minimal Tauri capabilities, scoped FS;
  - Markdown rendered without HTML;
  - links opened only via opener, with confirmation for non-http(s)
    schemes;
  - the private key is stored in a 0600 file (OS keychain after 1.0).
- NFR-7: Structured logs (`tracing`) with rotation, configurable
  levels, and diagnostics export without message content.
- NFR-8: Deterministic shutdown: `bye` sent, sockets closed, DB writes
  flushed.
- NFR-9: Desktop installer ≤ 15 MB, APK (arm64) ≤ 20 MB.
- NFR-10: The core (`nodetalk-core`) does not depend on Tauri and is
  tested headless.
- NFR-11: No telemetry. Update checks send no user or device
  identifiers beyond a generic user agent with the app version.
- NFR-12: Test coverage gates in CI: `nodetalk-core` ≥ 85 % lines;
  `ui/src/lib` (stores, utilities, components) ≥ 80 % lines.

## 7. Network Protocol

### 7.1 v1 (frozen)
Described in [docs/PROTOCOL.md](docs/PROTOCOL.md) Part I (corrected in
T-901 against the 0.1.9 code: `fingerprint`, discovery bye as
`subtype:"bye"`, `app_version`; examples are checked by tests). Frame: `u32 BE payload length | u8 type
| payload` (the length does not include the type byte), `0x01` JSON, `0x02` BIN, max 1 MiB. Messages: `hello`,
`hello_ack`, `bye`, `text`, `text_ack`, `typing`, `file_offer`,
`file_accept`, `file_reject`, `file_chunk_req`, `file_chunk_meta` + BIN,
`file_pause`, `file_resume`, `file_complete`.

### 7.2 Announce v2
```json
{
  "type": "announce", "proto": 1, "proto_max": 2,
  "peer_id": "…", "fingerprint": "…legacy hex…",
  "pk": "base64(X25519 static public key)",
  "nick": "alice", "tcp_port": 45823, "ts": 1736900000,
  "app_version": "1.0.0", "platform": "android",
  "caps": ["noise", "reply", "edit", "delete", "react", "thumb", "md", "queue"]
}
```

### 7.3 TCP negotiation and upgrade
1. The initiator sends a v1-compatible `hello` with the extra fields
   `proto_max:2`, `pk`, `upgrade:["noise_xx"]` and `caps`.
2. A v2 responder answers with `hello_ack` carrying `proto:2`,
   `upgrade:"noise_xx"`, `pk` and `caps`. A 0.1.x responder answers
   with a plain v1 `hello_ack`, and the session stays v1.
3. After `upgrade`, both sides run a
   `Noise_XX_25519_ChaChaPoly_BLAKE2s` handshake in frames of type
   `0x03`. The prologue contains the exact `hello` and `hello_ack`
   bytes, so tampering with the plaintext negotiation fails the
   handshake.
4. Checks after the handshake:
   - the remote static key matches `pk` from the hello;
   - the key matches the one bound to `peer_id`, if a binding exists.

   Any mismatch drops the connection and logs a `key_changed` event.
5. From then on, all v1-format frames (`typ + payload`) travel inside
   encrypted records of type `0x04`. A record is ≤ 65 535 bytes; an
   inner frame is ≤ 4 MiB and is split across records when needed.
6. With compatibility off, a 0.1.x peer contacting a v2 node gets
   `bye{reason:"proto_unsupported"}`.
7. A peer with a bound key that arrives without the upgrade gets
   `bye{reason:"downgrade"}` (FR-I7). Full details, diagrams and test
   vectors: [docs/PROTOCOL.md](docs/PROTOCOL.md) Part II.

### 7.4 New v2 messages
- `text { msg_id, ts, body, format: "plain"|"md", reply_to?, queued? }`
- `msg_edit { msg_id, body, edited_ts }`
- `msg_delete { msg_id, scope: "all" }`
- `reaction { msg_id, emoji, op: "add"|"remove" }`
- `read_upto { ts }`: batched read receipt (in addition to `text_ack`)
- `file_offer { …v1 fields…, caption?, thumb?: base64, width?, height? }`
- `profile { nick, avatar_hint? }`: nick change without reconnecting
- `share_*` (cap `share`, FR-SH): `share_list`, `share_ls { share, path }`,
  `share_stat`, `share_get` (a download on the file chunk loop),
  `share_put` (an upload, receiver-driven like `file_offer`),
  `share_mkdir`, `share_rename`, `share_delete`; each request has a
  `req_id` and gets `share_result { req_id, ok | error }`.
- Unknown message types are ignored (forward compatibility). A feature
  is used only when it is in both sides' `caps`.

## 8. Storage (SQLite)

The 0.1.x schema (`user_version = 1`) is in
[docs/legacy/PRD.qt.md](docs/legacy/PRD.qt.md#8-storage-design-sqlite).
Migration to `user_version = 2`:

```sql
ALTER TABLE peers    ADD COLUMN pubkey TEXT;              -- X25519 b64, bound key
ALTER TABLE peers    ADD COLUMN proto_max INTEGER NOT NULL DEFAULT 1;
ALTER TABLE peers    ADD COLUMN caps TEXT;                -- JSON array
ALTER TABLE peers    ADD COLUMN platform TEXT;
ALTER TABLE peers    ADD COLUMN app_version TEXT;
ALTER TABLE peers    ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE peers    ADD COLUMN muted  INTEGER NOT NULL DEFAULT 0;
ALTER TABLE peers    ADD COLUMN allow_downgrade INTEGER NOT NULL DEFAULT 0;

ALTER TABLE messages ADD COLUMN format INTEGER NOT NULL DEFAULT 0;   -- 0 plain, 1 md
ALTER TABLE messages ADD COLUMN reply_to TEXT;
ALTER TABLE messages ADD COLUMN edited_at INTEGER;
ALTER TABLE messages ADD COLUMN deleted_at INTEGER;
-- status: adds 5 = queued

ALTER TABLE transfers ADD COLUMN caption TEXT;
ALTER TABLE transfers ADD COLUMN thumb BLOB;
ALTER TABLE transfers ADD COLUMN width INTEGER;
ALTER TABLE transfers ADD COLUMN height INTEGER;

CREATE TABLE reactions(
  msg_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  author TEXT NOT NULL,          -- peer_id or 'self'
  emoji  TEXT NOT NULL,
  ts     INTEGER NOT NULL,
  PRIMARY KEY (msg_id, author, emoji)
);

CREATE TABLE drafts(
  peer_id TEXT PRIMARY KEY REFERENCES peers(id) ON DELETE CASCADE,
  body TEXT NOT NULL, reply_to TEXT, updated_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE messages_fts USING fts5(body, content='messages', content_rowid='rowid');
-- + sync triggers
-- 1.2 (schema v4, shared folders, PRD §5.4.1)
CREATE TABLE shares(
  id TEXT PRIMARY KEY, name TEXT NOT NULL,
  kind INTEGER NOT NULL DEFAULT 0,      -- 0 folder, 1 whole computer
  root TEXT NOT NULL, trash INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL
);
CREATE TABLE share_peers(
  share_id TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
  peer_id TEXT NOT NULL REFERENCES peers(id) ON DELETE CASCADE,
  rights INTEGER NOT NULL,              -- bit set: list, download, upload,
                                        -- overwrite, rename, delete
  PRIMARY KEY (share_id, peer_id)
);
ALTER TABLE transfers ADD COLUMN share_id TEXT;      -- share transfers
ALTER TABLE transfers ADD COLUMN share_path TEXT;
ALTER TABLE transfers ADD COLUMN share_mine INTEGER NOT NULL DEFAULT 0;
ALTER TABLE transfers ADD COLUMN share_replace INTEGER NOT NULL DEFAULT 0;
```

0.1.x settings keys (`peer_id`, `fingerprint`, `display_name`, `net.*`,
`downloads_dir`, `tray.*`, `notifications.enabled`, `i18n.language`) are
kept. New keys: `ui.*`, `chat.*`, `files.*`, `compat.*`, `android.*`,
`updates.*`, `share.*`. The X25519 secret key goes in a separate `identity.key`
file, not in the DB.

Data dir is Tauri's `app_data_dir()` for identifier `org.nodetalk.app`:
- Linux: `~/.local/share/org.nodetalk.app/`
- Windows: `%APPDATA%\org.nodetalk.app\`
- macOS: `~/Library/Application Support/org.nodetalk.app/`
- Android: app internal storage.

## 9. Trust Model
- The target is still trusted LANs, but v2 provides on-the-wire
  confidentiality and authenticity (Noise XX, mutual authentication with
  static keys).
- v1 sessions are unencrypted. A chat with a v1 peer shows an "open
  connection" marker.
- Trust is bound to `(peer_id, pubkey)` for v2 and to
  `(peer_id, fingerprint)` for v1.
- Blocked peers are rejected at the `hello` stage.
- Adding a peer manually does not bypass trust.

## 10. Packaging and Releases

| OS      | Artifacts |
|---------|-----------|
| Windows | `NodeTalk_<v>_x64-setup.exe` (NSIS), `NodeTalk_<v>_x64_en-US.msi`, arm64 variants, portable `.zip` |
| macOS   | `NodeTalk_<v>_universal.dmg`, `NodeTalk.app.tar.gz` (for updater) |
| Linux   | `NodeTalk_<v>_amd64.AppImage`, `.deb`, `.rpm`, aarch64 variants |
| Android | `NodeTalk_<v>_universal.apk` (signed), per-ABI split APKs, `.aab` |

- Versions 1.0.0 and up; pre-releases are `1.0.0-alpha.N`, `-beta.N`,
  `-rc.N`. The version comes from the git tag and is synced into
  `tauri.conf.json`, `Cargo.toml` and `package.json`.
- `ci.yml`: lint + Rust/TS tests on 3 OSes, Android build on Linux.
- `release.yml`: on `v*` tags — `tauri-action` for desktop, an Android
  job, updater and APK signing (GitHub secrets), release notes,
  SHA-256, and the update manifests and offline packages (§5.12).

## 11. Development Process and Testing

### 11.1 Test-driven development
- Every task follows red → green → refactor: first a failing test
  derived from the task's acceptance criteria, then the minimal code
  that makes it pass, then cleanup with tests green.
- A bug fix starts with a regression test that reproduces the bug.
- Protocol work starts with golden byte fixtures and test vectors;
  storage work starts with migration tests on fixture databases.
- UI work starts with component/store tests against the mock IPC;
  visual snapshots are added once a component is stable.
- A task is done only when its tests are in the repository, CI is
  green and the coverage gates (NFR-12) hold.

### 11.2 Test layers
- **Rust (core)**: unit tests for protocol v1/v2, framing, Noise,
  migrations, repositories, identity. Integration tests run two
  in-process cores (chat, files, disconnect and resume, offline queue,
  v1→v2 upgrade, downgrade rejection, key change).
- **Interop with 0.1.x**: byte fixtures from the real 0.1.9 codec are
  replayed against a full node, and a node in protocol v1 mode (also
  `nodetalk-cli --proto 1`) exchanges messages and files in both
  directions (`tests/interop_v1.rs`).
- **Import**: 0.1.x DB fixtures → migration → data checks.
- **UI**: Vitest + Testing Library for components and stores;
  Playwright for the UI on Vite with mock IPC (visual snapshots of
  themes).
- **E2E**: `tauri-driver` (WebDriver) on Linux and Windows: launch,
  onboarding, settings, language and theme switching.
- **Android**: build + emulator smoke in CI (launch, loopback
  discovery), manual checklist for the foreground service.

## 12. Risks

| Risk | Mitigation |
|------|------------|
| WebView differences (WebKitGTK lags Chromium/WebKit) | Test matrix, only supported CSS/JS features, visual tests on WebKitGTK. |
| Custom titlebar: no Snap Layouts on Windows, resize/drag issues on Linux/Wayland | "System titlebar" option, own resize handles, per-OS workarounds, manual QA. |
| Android background kills, Doze, FGS restrictions (API 34+ requires a type) | `remoteMessaging` FGS, MulticastLock, battery optimization exemption, clear status in the UI. |
| Broadcast/multicast blocked by router or OS | Manual add by IP, diagnostics in Settings, cache of last addresses. |
| v2 → v1 downgrade attack | Key binding, downgrade rejection by default, "v2 only" mode. |
| Identity conflict when 0.1.x and 1.0 run in parallel | Warning in the import wizard; own `peer_id` seen from another address → event and banner. |
| Size of the rewrite | Staged milestones, core written and tested before UI, legacy build kept as reference. |
| Tray on GNOME/Wayland | Feature detection; without a tray, "close to tray" is unavailable. |

## 13. Milestones (overview)
Details in [TASKS.md](TASKS.md) / [TASKS.ru.md](TASKS.ru.md).

| Milestone | Scope |
|-----------|-------|
| M4  | Repo preparation, legacy, monorepo, CI skeleton |
| M5  | Rust core: protocol v1, storage, discovery, transport, files |
| M6  | Tauri shell: IPC, window, titlebar, tray, notifications |
| M7  | UI foundation: tokens, themes, icons, UI kit, browser-default suppression, i18n |
| M8  | Screens: chats, composer, transfers, event log, settings, onboarding |
| M9  | Protocol v2 and new chat features |
| M10 | Compatibility and 0.1.x import |
| M11 | Android |
| M12 | Packaging, update system, release CI |
| M13 | Polish, accessibility, performance → 1.0.0 |
| M15 | Shared folders and the whole computer (1.2, optional) |

## 14. Developer Notes

Practical facts about the toolchain and repository that are easy to trip
over. Commands and scripts: [docs/BUILD.md](docs/BUILD.md); TDD rules:
[docs/TESTING.md](docs/TESTING.md).

- **Node.js 24 is required** (pinned in `.nvmrc`): SvelteKit 3 refuses to
  install on Node < 22.17. Run `nvm use` in the repository root.
- **pnpm comes from corepack.** Node 24 installed via nvm ships without
  pnpm; run `corepack enable pnpm` once. The version is pinned in
  `package.json` (`packageManager`).
- **Rust toolchain is pinned** in `rust-toolchain.toml` (with `rustfmt`,
  `clippy`, `llvm-tools-preview`); rustup installs it on first use.
- **No `just`.** All tasks are root `package.json` scripts: `pnpm dev`,
  `pnpm test`, `pnpm coverage`, `pnpm lint`, `pnpm format`, `pnpm icons`,
  `pnpm version:set` / `version:check`.
- **Imports in the UI use `#lib/...` with the file extension**
  (`import { getAppInfo } from '#lib/ipc/index.ts'`). SvelteKit 3 uses
  Node subpath imports instead of the `$lib` alias.
- **`tauri::generate_context!` needs `ui/build` to exist** at compile time.
  Run `pnpm --filter ui build` (or `pnpm build`) before a bare
  `cargo build`/`cargo clippy` on a fresh checkout.
- **UI component tests run in headless Chromium** (Vitest browser mode).
  Install it once: `pnpm --filter ui exec playwright install chromium`.
- **Vitest gotcha:** `beforeEach(() => mock.mockReset())` returns the mock,
  which Vitest treats as a teardown hook and calls. Use a block body.
- **Icons are generated.** Edit only `assets/icon/*.svg`, then run
  `pnpm icons`; never hand-edit files in `src-tauri/icons/`.
- **The Qt 0.1.x app was removed after 1.0.0** (T-1306); it is in git
  history (tag `v1.0.0`, `legacy/qt`). Protocol v1 is pinned by the
  golden fixtures in `crates/nodetalk-core/tests/fixtures/v1`.
- **`NODETALK_NO_LAN=1`** disables UDP discovery for a local run, so a
  dev build never shows up on colleagues' NodeTalk clients. Combine with
  `XDG_DATA_HOME=/tmp/x` (Linux) to keep test data out of your real
  profile.
- **The main window starts hidden** and is shown by the UI's
  `windowReady()` (a 3 s fallback shows it anyway). Do not wait on
  `requestAnimationFrame` before that call: WebKitGTK does not run rAF for
  hidden windows.
- **IPC bindings are generated.** After changing a Tauri command or a
  type it returns, run `pnpm bindings`; CI fails on stale bindings.
- **i18n keys must appear literally in the source.** `pnpm i18n:check`
  flags keys built with template strings as unused; map them through a
  typed `Record<…, MessageKey>` instead.
- **Vitest browser: `toHaveTextContent(/regex/)` can fail on matching
  text.** Assert on `locator.element().textContent` instead.
- **`:global(...)` class names leak app-wide.** Prefix them with the
  component (e.g. `.cmdk-*`); a global `.palette` once covered the
  titlebar button.
- **Docs language:** English is primary; keep the Russian `*.ru.md`
  translations in sync in the same commit.
