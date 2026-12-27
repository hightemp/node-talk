# QA checklist (T-1305)

The manual pass before a 1.0 release, on top of the automated suites
(`docs/TESTING.md`). Run it on every platform of the matrix with a
release build of the version under test. Record the result in
[Results](#results). An item that is not applicable on a platform is
marked n/a.

Use a separate profile and keep test runs off other people's devices.
On a shared LAN, start the app with `NODETALK_NO_LAN=1`: discovery is
off, but direct connections still work, so peers can be added by IP.

## Matrix

| Platform | Versions |
|----------|----------|
| Windows | 10 22H2, 11 (x64; ARM64 if available) |
| macOS | 12+ on Intel and Apple Silicon |
| Linux | Ubuntu 22.04 and 24.04 (X11 and Wayland), Fedora (GNOME), KDE Plasma |
| Android | 8, 12, 14, 15 |

## Checklist

### Install and start

1. The installer or package installs without warnings beyond the
   expected unsigned-publisher prompt. NSIS: per-user and per-machine.
   Portable: runs from a folder and keeps data next to the executable.
2. The first start shows the onboarding wizard: language, (0.1.x
   import), name, theme, updates, (Windows firewall), (Android
   permissions), done.
3. A second launch focuses the running window (single instance).
4. Windows: the firewall rules from the installer exist (private and
   domain profiles); peers find each other without a firewall prompt.

### Window and titlebar (desktop)

5. The custom titlebar drags the window and double-click maximizes. The
   window buttons work. Windows: snap layouts on the maximize button.
   macOS: traffic lights.
6. Settings → System → Window titlebar: "System" switches to system
   decorations, "NodeTalk" back to the custom bar.
7. Size, position and the list width survive a restart, including on a
   second monitor.

### Tray (desktop)

8. The tray tooltip shows the unread count. The menu has Show / hide,
   Do not disturb and Quit. A click restores the window.
9. "Keep running in the tray when the window is closed" and "Minimize
   to the tray" behave as set. Quit really quits.
10. "Start with the system" starts the app hidden at login. Turned off,
    it no longer starts.

### Notifications

11. An incoming message notifies when the window is not focused, not
    when the chat is open and focused. A click opens the chat.
12. File offers notify. Do not disturb and per-chat mute silence them.
13. Android: reply and "mark read" from the notification. Grouped per
    peer.

### Peers and chat

14. Peers on the LAN appear by themselves, including NodeTalk 0.1.x.
    Adding a peer by IP works across subnets.
15. Trust prompt with the safety code. A changed key shows the warning
    variant. Blocked peers cannot message.
16. Text, Markdown, reply, edit, delete for everyone, reactions. With
    a 0.1.x peer: plain text only and no errors.
17. Offline peer: messages queue and go out when the peer connects.
18. Search (Ctrl/Cmd+K, Ctrl/Cmd+Shift+F) finds peers, commands and
    messages.

### Files

19. Send and receive several files and a folder. Drag and drop onto a
    chat. Images show a preview.
20. Pause, resume (also after a restart of either side), cancel. A 1 GB+
    file completes and its checksum matches.
21. Downloads folder from Settings, and a warning if it is not writable.

### Settings and appearance

22. Every setting survives a restart. Theme, palette, accent, density
    and scale apply live. The language switches live.
23. Keyboard only: Tab through the shell, the palette, dialogs and menus.
    A screen reader (Narrator/NVDA, VoiceOver, TalkBack) reads the
    rail, peer rows with presence, messages and dialogs.

### Updates

24. "Check for updates" finds a newer version on the chosen channel and
    shows the notes. Install in place (NSIS, MSI, AppImage, macOS), via
    the release page (deb/rpm), in-app on Android. Data survives.
25. An offline `.ntupdate` package installs from Settings → Updates.

### Upgrade from 0.1.9

26. With 0.1.9 data present, the first start offers the import. Peers,
    trust, history and settings come over. Peers that trusted the
    device keep trusting it (same identity).
27. The installer of 1.0 over 0.1.9: the old version is removed or left
    side by side as documented, and nothing is lost.

### Android

28. Permissions: notifications, battery optimization exemption,
    background service. Messages arrive with the app in the background.
29. Share from another app (text, one or more files) opens the chat
    picker.
30. Back button and gestures, system bars and the keyboard (insets),
    rotation.
31. An outdated WebView (< 111) shows the update screen instead of a
    broken UI.

### Shared folders (1.2)

32. Off by default; Settings → Sharing turns it on. A shared folder
    with one peer and rights: the peer sees it in Files, others (and
    0.1.x peers) do not. Missing rights disable the buttons and the
    owner refuses the request (Event log).
33. Browse, download and upload files and a folder; a name clash asks
    Replace / Keep both / Skip with "for all". A move deletes the source
    only after the copy arrived. Pause, resume after a reconnect,
    cancel.
34. Share to share: copy and move a file and a folder between two other
    peers' shares; the checksum matches and nothing stays here.
35. "Whole computer" (desktop): confirmation, the drives (Windows) or
    `/`; NodeTalk's data folder is not listed and cannot be deleted.
36. Deletes go to the trash (desktop) or are permanent with the trash
    off and on Android. Writes show a notification on the owner.
37. Turning sharing off, removing the share or the peer closes the
    peer's pane and fails running transfers.
38. Android: "Allow access…" grants all files access; a folder from the
    system picker is shared by its path; cloud folders are refused.
    One pane at a time with the pane switch.

## Results

| Platform | Build | Date | By | Result | Notes |
|----------|-------|------|----|--------|-------|
| Windows 10 22H2 x64 (VM, 1024×768) | 1.0.0-alpha.1 NSIS over 0.1.7 | 2026-11-29 | Claude | partial | Install, wizard (7 steps incl. import and firewall), 0.1.7 import (peers, history, files, events), single instance, keyboard focus in the wizard: OK. Found: 1.0 installed into the 0.1.x folder and left two Apps entries (fixed: the installer removes 0.1.x first); the 1200×780 window did not fit the screen, composer under the taskbar (fixed: fit to the work area); Russian filter chips scrolled sideways (fixed: wrap); default NSIS images (fixed); the NSIS language selector did not show on a Russian system (by design: NSIS LangDLL lists only languages of the system code page, so a Russian system gets the Russian installer without asking); the per-user choice still asks for UAC (Tauri "both" mode). |
| Windows 10 22H2 x64 (VM) | update 1.0.0-alpha.1 → alpha.2 | 2026-11-29 | Claude | pass with findings | Beta channel offered alpha.2, signed download, UAC, in-place install, restart, "Updated to" dialog, data kept. Found: release notes shown as raw Markdown and the dialog buttons overflowed (fixed); the relaunched app does not keep the environment it was started with (QA runs must not rely on env-only NODETALK_NO_LAN). |
| Windows 10 22H2 x64 (VM) | 1.0.0-alpha.2 installer over 1.0 + 0.1.7 | 2026-11-29 | Claude | pass | NodeTalk images in the wizard; the 0.1.7 Apps entry, its uninstaller and Qt files are gone, only nodetalk.exe and uninstall.exe remain; 0.1.x data kept. |
| Windows 10 22H2 x64 (VM) | 1.0.0-alpha.2, UI Automation tree (item 23) | 2026-11-29 | Claude | passed with findings | Rail, titlebar, peer list, settings and the Add by IP dialog read with names and roles. Found: peer rows ran name and status together, the peer list and settings radio groups had no name, the dialog opened on its close button (all fixed). |
| Android 15 (Galaxy A16) | debug build, Rust optimized, start time (NFR-1) | 2026-11-29 | Claude | passed | UI ready 1.1–1.5 s after start (1.7 s on the first launch after install), first frame 0.75–0.94 s; target ≤ 2.5 s. |
| Ubuntu 24.04, GNOME 46 Wayland (headless gnome-shell, throwaway profile) | release build of main (after alpha.2) | 2026-11-29 | Claude | partial | Native Wayland window with the custom titlebar, onboarding renders; Wayland app_id `nodetalk` matches `StartupWMClass` of the deb's `NodeTalk.desktop`. Not covered headless: drag, tray, notifications. |
| Ubuntu 24.04, GNOME 46 Wayland (headless, throwaway profile) | update 1.0.0-alpha.1 → alpha.2 AppImage | 2026-11-29 | Claude | passed with findings | Wizard, beta channel, the update dialog, signed download, in-place replacement of the AppImage file, restart (environment kept, discovery still off), "Updated to" dialog. Found: raw Markdown in the notes (fixed after alpha.2); a dozen addresses overflowed the empty peer list's diagnostics (fixed). |
| Ubuntu 24.04, GNOME 46 Wayland (headless, throwaway profile) | `.ntupdate` alpha.1 → alpha.2 (AppImage, item 25) | 2026-11-29 | Claude | passed | Settings → Updates → Install update from file, GTK file dialog, signature checked, installed in place, restart, "Updated to" dialog. |
| Ubuntu 24.04, KDE X11, NVIDIA RTX 40 (proprietary driver 580; kernel module and libraries out of sync) | 1.0.0 AppImage; release build of main with T-1401 | 2026-12-05 | Claude | passed with findings | 1.0.0 aborts at start: "Could not create GBM EGL display: EGL_NOT_INITIALIZED" (WebKitGTK DMA-BUF renderer). With T-1401 the app restarts itself once (same PID and arguments) with `WEBKIT_DISABLE_DMABUF_RENDERER=1` and runs; with the variable set to `0` by the user it still aborts, as intended. Throwaway profile, discovery and updates off. |
| Android 15 (Galaxy A16) | debug build of main, camera photo (T-1402) | 2026-12-05 | owner | passed with findings | Take photo from the attach menu, Android camera permission prompt, front camera preview, shutter, retake, use, photo in the pre-send preview. Found: the camera list did not open inside the dialog (fixed: native select); the picker showed the wrong camera when the device reported no id (fixed). After the fix: switching to the back camera works and the choice is remembered. |
| Android 15 (Galaxy A16) | debug build of main, emoji picker (T-1403) and chat with a Linux peer | 2026-12-05 | owner | passed with findings | Group tabs, skin tone remembered, recent, any emoji as a reaction, messages both ways with a Linux instance after the snow 0.10.3 update. Found: search only in English with an English UI on a Russian system, and the search field raised the keyboard (both fixed; Russian search and no keyboard confirmed). |
| Android 15 (Galaxy A16), Galaxy Tab S9, Ubuntu AppImage | 1.1.1-beta.1 and debug builds of main (T-1405) | 2026-12-07 | owner, Claude | passed with findings | Camera photo at full size and upright thumbnails, camera dialog without scrolling, portrait photo in the viewer, "Open" in the AppImage (gwenview), sender opens a sent photo. Found and fixed: "Check for updates" closed the app on Android (checked on the Tab S9), sharing from Telegram showed a white screen (checked by the owner on the A16). A VPN app on the tablet captured LAN traffic, so its outgoing connections failed; not a NodeTalk bug. |
| macOS 15.1, Apple M4 (over SSH, throwaway HOME, no LAN) | 1.0.0-alpha.2 universal DMG | 2026-11-29 | Claude | passed with findings | Gatekeeper on a quarantined copy: "Apple could not verify…" (not "damaged"), as for any unsigned app. Wizard (5 steps; 6 with 0.1.8 data), traffic lights, single instance, ⌘Q, size and position kept after restart, tray menu in Russian, left click toggles the window, autostart writes `~/Library/LaunchAgents/NodeTalk.plist` with `--minimized` and removes it, ⌘K palette, add by IP from Linux, trust with safety code, Markdown messages both ways, files both ways through the native open panel (checksums match), import of real 0.1.8 data (4 peers). Start: window ready after 0.58 s. Found: the menu bar was Tauri's English default and the items macOS adds (dictation, AutoFill) stayed English (now built in the UI language, switches live, and the bundle declares en and ru); right-click → Open in the docs no longer works on macOS 15 (docs updated); onboarding step dots read as empty list items, the palette result list was named "Suggestions..." and peers were read twice, an open select list had no name (fixed). Notifications: a message and a file offer with the window hidden showed banners (confirmed at the Mac). |
| macOS 15.1, Apple M4 | update 1.0.0-alpha.1 → alpha.2 (`.app.tar.gz`) and `.ntupdate` | 2026-11-29 | Claude | passed | Beta channel offered alpha.2, signed download, the bundle replaced in place, restart with the same environment (no UDP sockets), "Updated to" dialog, data kept. The updated bundle gets no quarantine, so Gatekeeper does not ask again. `.ntupdate` from Settings → Updates through the native open panel: same result. |
| macOS 15.1, Apple M4 | 1.0.0-alpha.2, accessibility tree (item 23) | 2026-11-29 | Claude | passed with findings | The tree VoiceOver reads (AX API via System Events): landmarks, rail, peer rows with status, trust request with the safety code, chat with the message list and composer, dialogs with their names, settings sections and switches. Same fixes as on Windows apply; see the row above for the macOS-only ones. VoiceOver speech itself not heard. |
| Android 15 emulator (x86_64), Linux host with two `nodetalk-cli` peers | release APK of main (T-1507), CLI `--share-op`/`--share` | 2026-12-27 | Claude | passed with findings | Items 32, 33, 34, 36, 38: all files access and SAF folder to path, browsing, download and upload (SHA-256 match), the phone serving `Documents` (ls, get, put, mkdir, rm) with a notification, share to share for a 3 MB file and a moved folder with a subfolder (source removed after the copy, nothing left on the phone), one pane with the switch. Found and fixed: an auto-accepting owner sent an expected share upload to Downloads. Not covered: item 35 (whole computer, desktop only), item 37 by hand (covered by core tests). |
| Ubuntu 24.04 (Xvfb, throwaway profile) | debug build of main, app E2E (tauri-driver) | 2026-12-27 | Claude | passed | The app shares a folder and the CLI lists, downloads, uploads and deletes in it; Files opens the CLI's share and copies a file into Home. Runs in CI on Linux and Windows. |
| Windows 10 22H2 x64 (VM), Linux host with two `nodetalk-cli` peers | debug build of main from CI (`windows-debug-exe`), discovery off | 2026-12-27 | Claude | passed with findings | Items 32–37: Files lists Home and the drives; share to share between the two CLIs (5 MB file, SHA-256 match; a folder moved with its subfolder), "Keep both" made `big (1).bin`; a folder shared through the native picker that the CLI listed, downloaded from, uploaded to, made a folder in and deleted in (to the Recycle Bin, original path kept); the Event log lists every action and the refused download; turning sharing off answers "no such share". Found and fixed: the drives of "whole computer" answered `invalid` (`:` checked as a file name); after the fix `C:` opens and `%APPDATA%\org.nodetalk.app` is not listed. Found: peers added by IP are not dialled again after a restart (T-B06); a peer that has not trusted us waits 30 s (T-1511). |
