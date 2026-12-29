# Shared folders

NodeTalk 1.2 can open folders of this device to chosen trusted peers and
browse, download from and upload to their folders (PRD §5.4.1). It is
**off by default**. The wire format is in
[PROTOCOL.md §14.8](PROTOCOL.md#148-shared-folders-share_).
[Русская версия](SHARING.ru.md).

## Share a folder

1. Settings → **Sharing** → turn on **Share folders with trusted
   peers**. While it is off nothing is shared, whatever the list says.
2. **Share a folder…** picks a folder. Give the share a name (peers see
   the name, not the path).
3. Under **Who has access** tick **Access for …** for each trusted
   peer that may open it, and choose what that peer may do:

   | Right | Lets the peer |
   | --- | --- |
   | See files | open folders and see names, sizes and dates |
   | Download | copy files and folders to their device |
   | Upload | add new files and create folders |
   | Replace files | overwrite a file that already exists |
   | Rename and move | rename, or move inside the share |
   | Delete | delete files and folders |

   A new peer starts with **See files** and **Download**.
4. **Deleted files go to the trash** (on by default) sends deletes to
   the system trash or recycle bin. Turned off, deletes are permanent.

Only peers you trust and that are on a share's list see it; to anyone
else it does not exist. Peers need NodeTalk 1.2 or newer; older
versions never see shares.

### The whole computer (desktop)

**Share the whole computer…** shares `/` on Linux and macOS, and every
drive on Windows (shown to peers as a list of drives). It asks for a
confirmation first. Give such a share to as few peers, and as few
rights, as you can.

### Android

Android shares folders on the device's storage: internal storage or a
memory card, not cloud folders such as Google Drive. NodeTalk reads them
by path, so the first time it asks for **access to all files**: the
**Allow access…** button opens the system screen (Android 11+; on
Android 8–10 it asks for the storage permissions). Android has no
trash: deletes there are permanent, and the trash option is not shown.
There is no "whole device".

## Browse other peers: the Files section

**Files** in the rail (Ctrl/⌘+4) is a two-pane file manager. Each pane
shows this device (Home, the file system or drives; internal storage and
memory cards on Android) or the shares of an online trusted peer. Pick
the place in the list at the top of a pane, then open folders with a
double click or Enter; Backspace goes up.

A peer you trust but that has not trusted you yet shows nothing: the
pane says it shares nothing with you yet. The list fills in by itself
once the peer trusts you or changes its shares; no need to refresh.

- **Copy** (F5) and **Move** (F6) put the selection into the other pane:
  a download, an upload, or, between two peers' shares, a copy that
  streams through this device (the two peers need not know each other,
  and nothing stays here). Between two folders of this device it is a
  local copy or move, listed under **On this device** in Transfers with
  progress and cancel; nothing half-copied keeps the final name, and a
  move on the same drive is an instant rename. Drag and drop between
  panes copies.
- **New folder** (F7), **Rename** (F2) and **Delete** (Del) work where
  the share's rights allow; buttons you cannot use are disabled.
- When a name is taken you are asked **Replace**, **Keep both** (the
  copy is named `name (1).ext`) or **Skip**, with **Do this for all
  clashes** for the rest of the selection.
- A move deletes the source only after every file arrived complete.
- Copies run in **Transfers** with progress, pause, resume and cancel;
  they resume after a reconnect and are checked with SHA-256.

- The **List / Grid** switch at the top of each pane (remembered per
  pane): the grid shows thumbnails of pictures, yours and, with the
  **Download** right, those in a peer's share (made by the owner; peers
  older than 1.2 show icons). Settings → Files → **Show thumbnails in
  Files** turns them off; then nothing is asked from peers.

On phones the panes are shown one at a time: switch with **Left pane** /
**Right pane** above them.

## What a share exposes

- **Exactly the folder, nothing around it.** Paths cannot leave the
  share (`..` is refused) and symbolic links that point outside it are
  not followed.
- **Never NodeTalk's own data** (identity key, database, logs, outbox),
  even inside a shared folder or the whole computer. A folder that
  contains it can be listed but not deleted, moved or replaced.
- **Only to trusted peers over an encrypted session.** Unencrypted
  (0.1.x) sessions, untrusted and blocked peers get nothing (an
untrusted peer is told, at once, that there are no shares). A changed
  key makes the peer untrusted until you trust it again.
- **Only what you allowed.** Requests that need a right the peer lacks
  are refused and logged.
- **It stops at once.** Turning sharing off, removing a share, or taking
  a peer off its list closes open browsing and fails running transfers
  from it.

What a peer with rights *can* do is real: with **Download** it can copy
everything in the share; with **Replace files** or **Delete** it can
destroy files (on Android and with the trash turned off, for good).
Share folders, not your home, unless you mean it.

### Audit

Every folder a peer opens, every download, upload, new folder, rename,
delete and refused request goes to the **Event log** with the peer, the
share and the path. Uploads, renames and deletes also show a
notification, so changes to your files never go unnoticed.
