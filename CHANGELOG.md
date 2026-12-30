# Changelog

All notable changes to NodeTalk are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.2.1] - 2026-12-30

Fixes found walking through every feature of 1.2.0.

### Fixed
- Messages sent to a peer that had not trusted you yet were lost; they
  now arrive once it does (with file offers). Needs 1.2.1 on both sides.
- A sent message could stay at "Sent" although it was delivered.
- Settings → Sharing: the edit button did nothing after Save or Cancel,
  and a share could not be saved after a peer on it lost your trust.
- Files: uploading a folder with "keep both" could fail all its files;
  "keep both" on a folder now makes "name (1)" instead of merging; a
  failed copy now says so; peers' errors are in words and name the item;
  the panes stay where they were when you come back.
- "Last seen" counts from when the peer left, not when it came.
- A copy on this device no longer touches a file of yours named
  "<name>.part".
- "Your address" hides Docker, libvirt and VM adapters behind "more".
- Adding a peer by IP: a port out of range and an unreachable peer are
  explained in your language.
- A deleted message no longer says "edited"; the empty chat view stays
  centred after removing its peer; the event log says why a sent file
  failed and names removed peers.
- Notifications no longer read the database on every transfer update.

### Security
- zbus 5.19.2 / 6.11.1 and zvariant 5.15.2 (RUSTSEC-2026-0740, -0741).

## [1.2.0] - 2026-12-29

Shared folders: open chosen folders, or the whole computer, to trusted
peers and work in theirs from a new two-pane Files section. Off by
default. Peers added by IP now come back after a restart.

### Added
- Shared folders (Settings → Sharing, off by default): share a folder or
  the whole computer with chosen trusted peers, each with its own rights
  (list, download, upload, overwrite, rename, delete). NodeTalk's own data
  is never exposed; deletes go to the trash unless the share turns that
  off. Every access is in the event log, and writes notify the owner.
  Turning sharing off, removing a share or a peer stops open browsing and
  running transfers at once.
- Files section (Ctrl/⌘+4): a two-pane file manager over this device and
  the shares of online trusted peers. Copy (F5), move (F6), new folder
  (F7), rename (F2) and delete, drag and drop between panes, "replace /
  keep both / skip" on name clashes. Copies between two peers' shares
  stream through this device. A move deletes the source only after the
  copy arrived.
- Copy and move between two folders of this device in Files, with
  progress and cancel in Transfers ("On this device"). An unfinished copy
  never takes the final name.
- Grid view with picture thumbnails in Files (Settings → Files → "Show
  thumbnails in Files"); peers' thumbnails need the download right.
- Android: shared folders and Files with "All files access", internal
  storage and memory cards, one pane at a time with a switch.
- A peer that has not trusted you yet answers at once ("shares nothing
  with you yet"), and its shares appear by themselves once it does.
- `nodetalk-cli --share NAME=DIR` and `--share-op` for testing shares.
- User guide: [docs/SHARING.md](docs/SHARING.md).

### Changed
- Protocol v2 gains `share_*` messages, the `share` and `share_thumb`
  caps and `share_changed` (docs/PROTOCOL.md §14.8). Protocol v1 is
  unchanged; peers without the caps see no shares.

### Fixed
- Peers added by IP (LAN discovery off or blocked) are dialled again at
  their last address after either side restarts, with backoff.
- Two peers dialling each other at once keep one session; a manual
  connect no longer opens a second session to a peer being dialled.
- A peer that restarted on a new port is dialled at once instead of
  after the backoff from its old address.

## [1.1.1] - 2026-12-07

Fixes found while testing 1.1.0 on phones, a tablet and the Linux
AppImage.

### Fixed
- Camera photos are taken at the largest size the camera offers to the
  app, not 640×480.
- Thumbnails of phone photos are upright (EXIF orientation is applied).
- The camera dialog fits a phone screen; the shutter no longer needs
  scrolling.
- The image viewer fits portrait photos instead of showing them off the
  bottom of the screen.
- AppImage: "Open" on a received file and links no longer start the
  viewer or browser with the AppImage's libraries, which made some
  (gwenview) exit at once.
- Android: the sender can open a sent camera photo or pasted file again
  ("Open" failed for files kept in the app's outbox).
- Android: "Check for updates" no longer closes the app. The update
  client trusts Mozilla's bundled CA roots there; the default platform
  verifier needs set-up the app did not do (since 1.0.0).
- Android: sharing a picture from Telegram (and other apps whose share
  sheet asks for a new window) opened a white screen. The share now goes
  to the open NodeTalk window.

## [1.1.1-beta.1] - 2026-12-05

Fixes found while testing 1.1.0 on a phone and the Linux AppImage.

### Fixed
- Camera photos are taken at the largest size the camera offers to the
  app, not 640×480.
- Thumbnails of phone photos are upright (EXIF orientation is applied).
- The camera dialog fits a phone screen; the shutter no longer needs
  scrolling.
- The image viewer fits portrait photos instead of showing them off the
  bottom of the screen.
- AppImage: "Open" on a received file and links no longer start the
  viewer or browser with the AppImage's libraries, which made some
  (gwenview) exit at once.
- Android: the sender can open a sent camera photo or pasted file again
  ("Open" failed for files kept in the app's outbox).

## [1.1.0] - 2026-12-05

Photo attachments from the camera, a full emoji picker, a security update
of the encryption library and two Linux window fixes.

### Added
- Take a photo for an attachment: the attach button offers "Take photo"
  when a camera is present, with a camera picker, retake and use; the
  photo goes to the pre-send preview. The OS asks for camera access the
  first time (macOS, Android, Windows privacy settings).
- Full emoji picker: every emoji up to Unicode 15.1 in group tabs (recent,
  smileys, people, animals, food, travel, activities, objects, symbols,
  flags), search by name and keywords in the UI language, the system
  language and English (an English UI on a Russian phone finds «кот»), a
  remembered skin tone. On touch screens it opens without the keyboard. It replaces the 40 quick emoji in the composer and
  opens below the quick reactions, so any emoji can be a reaction.

### Changed
- Reactions may be up to 64 bytes (was 32), so long emoji sequences such
  as couples with skin tones work. 1.0.0 ignores those.

### Security
- The Noise library (`snow`) is updated to 0.10.3 for RUSTSEC-2026-0626: a
  tampered, unauthenticated handshake message could break the handshake
  state. NodeTalk drops the connection on any handshake error and never
  retries it, so the key-disclosure part did not apply; the update closes
  the issue anyway. The crypto stack moves to curve25519-dalek 5.

### Fixed
- Linux: the window no longer opens stretched over the whole monitor at
  480 px high. A hidden window on X11 reported its position as its size,
  and the fit-to-screen step took it at its word.
- Linux: the app no longer aborts at start on NVIDIA GPUs with
  "Could not create GBM EGL display: EGL_NOT_INITIALIZED". It turns off
  WebKitGTK's DMA-BUF renderer (`WEBKIT_DISABLE_DMABUF_RENDERER=1`)
  unless you set that variable yourself; on 1.0.0, start it as
  `WEBKIT_DISABLE_DMABUF_RENDERER=1 ./NodeTalk_1.0.0_amd64.AppImage`.

## [1.0.0] - 2026-11-29

NodeTalk 1.0: the LAN messenger rewritten on Rust, Tauri 2 and Svelte 5,
for Windows, macOS, Linux and Android. It still talks to NodeTalk 0.1.x.

### Added
- Windows, macOS, Linux and **Android 8+** from one code base.
- **Encrypted protocol v2** (Noise XX): keys as identities, safety codes,
  protection against unencrypted downgrades; protocol v1 with NodeTalk
  0.1.x.
- Chat: replies, edits, deletes for everyone, reactions, Markdown with
  code highlighting, search in a chat and across chats, offline queue,
  drafts, multi-select copy.
- Files: drag and drop, paste, parallel resumable transfers with
  integrity checks, image previews and viewer, "Save as".
- Themes (light, dark, sepia and more, accent colors, density, scale),
  a custom titlebar, a responsive layout from phone to wide screens,
  command palette and keyboard shortcuts.
- Tray, start with the OS, single instance, desktop notifications.
- Android: background service, notifications with inline reply and "Mark
  read", "Share to NodeTalk", files in Download/NodeTalk, mobile layout.
- Network diagnostics, identity conflict warning, event log with export.
- Signed updates per channel (stable, beta): in place for NSIS, MSI,
  macOS and AppImage, through the system installer on Android, a
  download link for deb, rpm and the portable zip; offline `.ntupdate`
  packages.
- English and Russian, switched at runtime; first-run wizard with import
  from 0.1.x.
- Screen reader support: checked with the Windows UI Automation tree
  (Narrator) and the macOS accessibility tree (VoiceOver).

### Changed since 1.0.0-alpha.2
- The macOS menu bar follows the app language.
- Release notes in the update dialog are rendered, not raw Markdown.

### Fixed since 1.0.0-alpha.2
- Screen readers: peer rows read name, flags, status and unread count
  separately; the peer list, settings radio groups, select lists and
  palette results are named; onboarding steps are read; form dialogs
  open in their first field.
- Network diagnostics overflowed a narrow peer panel with many
  addresses.
- Update dialog buttons did not fit a small window.

### Migrating from 0.1.x
- Windows: the installer removes 0.1.x first; your data stays and the
  first start imports it. Other platforms: install 1.0 next to 0.1.x; the
  first start offers to import the identity, peers and history (later:
  Settings → Data). Then stop running 0.1.x on that device.
- 0.1.x has no updater: install 1.0 by hand once; later versions update
  themselves.

### Known limitations
- Builds are not signed with an Apple or Microsoft certificate. macOS
  blocks the first start once: on macOS 15+ allow it in System Settings →
  Privacy & Security → Open Anyway (older: right-click → Open). Windows
  SmartScreen may ask once.
- Tested on Windows 10, macOS 15 (Apple silicon), Ubuntu 24.04 (X11 and
  Wayland) and Android 15; other versions in the matrix were not tried.
- MSI installers are built for stable versions only.

## [1.0.0-alpha.2] - 2026-11-29

Second preview. Mostly fixes found in testing; it is also the first
update that alpha.1 can install through the built-in updater.

### Changed
- Pre-release builds follow the **beta** update channel until you pick
  one, so an alpha is offered the next alpha.
- The Windows installer removes NodeTalk 0.1.x first (your data stays
  and is imported) instead of installing into the same folder.
- The window fits the screen at start (it could be larger than a
  1024×768 display, hiding the message field under the taskbar).

### Fixed
- Older history stopped loading after a fast scroll to the top.
- On phones a trust request covered the chat header.
- Filter chips in the peer list scrolled sideways with long labels.
- Accessibility: page title and headings, contrast of the search box,
  code colors and accent text, unread count read by screen readers,
  keyboard focus order in the peer list, focusable wide code blocks.
- Faster scrolling in long chats and event logs.

## [1.0.0-alpha.1] - 2026-11-28

The first preview of NodeTalk 1.0, rewritten on Rust, Tauri 2 and
Svelte 5. A test version: please report problems on GitHub.

### Added
- Windows, macOS, Linux and **Android 8+** from one code base.
- **Encrypted protocol v2** (Noise XX): keys as identities, safety codes,
  protection against unencrypted downgrades; still talks protocol v1 to
  NodeTalk 0.1.x.
- Chat: replies, edits, deletes for everyone, reactions, Markdown with
  code highlighting, search in a chat and across chats, offline queue,
  drafts, multi-select copy.
- Files: drag and drop, paste, parallel resumable transfers with
  integrity checks, image previews and viewer, "Save as".
- Themes (light, dark, sepia and more, accent colors, density, scale),
  a custom titlebar, a responsive layout from phone to wide screens,
  command palette and keyboard shortcuts.
- Tray, start with the OS, single instance, desktop notifications.
- Android: background service, notifications with inline reply and "Mark
  read", "Share to NodeTalk", files in Download/NodeTalk, mobile layout.
- Network diagnostics, identity conflict warning, event log with export.
- Signed updates per channel (stable, beta): in place for NSIS, MSI,
  macOS and AppImage, through the system installer on Android, a
  download link for deb, rpm and the portable zip; offline `.ntupdate`
  packages.
- English and Russian, switched at runtime; first-run wizard.

### Migrating from 0.1.x
- Install 1.0 next to 0.1.x. On first start it offers to import the 0.1.x
  identity, peers and history (later: Settings → Data). Then stop running
  0.1.x on that device.
- 0.1.x has no updater: install 1.0 by hand once; later versions update
  themselves.

### Known limitations
- macOS builds are not notarized (right-click → Open the first time).
- The in-app Android update and offline `.ntupdate` installs are new and
  have not been tried on every platform yet.
- MSI installers are built for stable versions only.
