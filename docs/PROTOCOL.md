# Wire protocol

NodeTalk talks to peers on the local network with two protocols:

* **Discovery** over UDP (broadcast and multicast);
* **Sessions** over TCP, one connection per peer, carrying chat and file
  transfer.

There are two protocol versions:

* **v1** is the protocol of NodeTalk 0.1.x. It is **frozen**: NodeTalk 1.0
  speaks it byte for byte like 0.1.9, so old and new versions talk to
  each other (PRD FR-X1). Sections 1–7.
* **v2** is an upgrade negotiated inside the v1 handshake: the session
  is encrypted with Noise and new message types become available
  (PRD §7.2–7.4). A 0.1.x peer never sees v2 traffic. Sections 8–14.

Conventions:

* Payloads are UTF-8 JSON objects unless marked binary.
* Multi-byte integers in headers are big-endian.
* JSON is written compact with keys sorted (like Qt's
  `QJsonDocument::Compact`); readers must not depend on key order or
  whitespace.
* Readers ignore unknown fields. Unknown message `type`s are ignored
  (they are not errors).
* Times (`ts`, `edited_ts`) are Unix seconds.
* Numbers may arrive as integral doubles (`1.7369e9`): 0.1.9 writes some
  integers through `double`. Readers accept them.

The JSON examples in this document are checked by
`crates/nodetalk-core/tests/protocol_doc.rs`: every `v1` example must
decode with the v1 codec and re-encode to the same bytes, and every `v2`
example must be tolerated by it.

---

# Part I — v1 (NodeTalk 0.1.x, frozen)

## 1. Discovery (UDP)

Every node sends an announcement every 5 s to two places:

| Socket | Address |
| --- | --- |
| broadcast | `255.255.255.255:45821` (and each interface's broadcast address) |
| multicast | group `239.255.42.99`, port `45822` |

Ports and group are settings (`net.discovery_port`, `net.multicast_port`,
`net.multicast_group`). A datagram is one raw JSON object, no framing.

```json v1-datagram
{"app_version":"0.1.9","fingerprint":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff","nick":"alice@laptop","peer_id":"550e8400-e29b-41d4-a716-446655440000","proto":1,"tcp_port":45823,"ts":1736900000,"type":"announce"}
```

| Field | Type | Notes |
| --- | --- | --- |
| `type` | string | always `"announce"` |
| `proto` | int | `1` |
| `peer_id` | string | UUID v4 of the node; required, non-empty |
| `fingerprint` | string | 64 lowercase hex chars (random, made once per install); required |
| `nick` | string | display name |
| `tcp_port` | int | port of the TCP listener; required, 1–65535 |
| `ts` | int | send time |
| `app_version` | string | optional; sent by 0.1.9 and later |

On shutdown a node sends a goodbye. It is an `announce` with
`"subtype":"bye"` and only the peer id:

```json v1-datagram
{"peer_id":"550e8400-e29b-41d4-a716-446655440000","subtype":"bye","type":"announce"}
```

Receivers drop datagrams whose `peer_id` is their own, announces without
a fingerprint or with a zero/invalid `tcp_port`, and anything whose
`type` is not `announce`. A peer not heard from for `net.peer_timeout`
seconds (default 20) is offline.

## 2. TCP framing

```
+-------------------------+---------+------------------+
| u32 BE payload length L | u8 kind | payload (L bytes) |
+-------------------------+---------+------------------+
```

**`L` counts the payload only, not the kind byte** (as 0.1.9's
`Protocol.cpp` does). `L` must not exceed 1 MiB (1 048 576); a larger
header is a protocol error and closes the connection.

| Kind | Meaning |
| --- | --- |
| `0x01` | JSON control message |
| `0x02` | binary file chunk (follows `file_chunk_meta`) |
| other | ignored by 0.1.9; v2 uses `0x03` and `0x04` after negotiation |

Example: `typing` on the wire (hex):

```
00 00 00 1f 01 7b 22 61 63 74 69 76 65 22 3a 74   .....{"active":t
72 75 65 2c 22 74 79 70 65 22 3a 22 74 79 70 69   rue,"type":"typi
6e 67 22 7d                                       ng"}
```

## 3. Handshake

1. The initiator opens TCP and sends `hello`.
2. The responder reads it and answers `hello_ack`, or `bye` with a
   reason and closes.
3. After both, the session is ready. Timeouts in NodeTalk 1.0: connect
   5 s, handshake 10 s. v1 has no ping; TCP keepalive (30 s) detects dead
   links.

```json v1-frame
{"app_version":"0.1.9","fingerprint":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff","nick":"alice@laptop","peer_id":"550e8400-e29b-41d4-a716-446655440000","proto":1,"type":"hello"}
```

`hello_ack` has the same fields with `"type":"hello_ack"`. `peer_id` is
required; `fingerprint`, `nick` and `app_version` are optional.

Trust (PRD §5.2) is decided by the application, not the protocol: a
blocked peer gets `bye{"reason":"blocked"}`; an unknown peer, or one whose
fingerprint changed, gets a session, but chat and files stay locked until
the user decides.

## 4. Chat

```json v1-frame
{"body":"hi","msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","ts":1736900000,"type":"text"}
```

`msg_id` is a UUID chosen by the sender. Receivers store a message once
per `msg_id`, so resending (the offline queue does) is safe. The
receiver confirms delivery, and later reading:

```json v1-frame
{"msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","status":"delivered","type":"text_ack"}
```

```json v1-frame
{"msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","status":"read","type":"text_ack"}
```

Other `status` strings are ignored. A typing indicator (debounced by the
sender):

```json v1-frame
{"active":true,"type":"typing"}
```

## 5. File transfer

The transfer is **receiver-driven**: the sender never sends a chunk that
was not requested, which makes pause, resume and retry simple.

### 5.1 Offer

```json v1-frame
{"chunk_size":65536,"chunks":74,"mime":"application/pdf","name":"report.pdf","sha256":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","size":4823917,"type":"file_offer","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

`sha256` is the hex digest of the whole file. `chunks` is
`ceil(size / chunk_size)` (`0` for an empty file). `chunk_size` defaults
to 65 536 when missing.

### 5.2 Accept / reject

```json v1-frame
{"resume_offset":0,"type":"file_accept","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

```json v1-frame
{"reason":"rejected","type":"file_reject","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

`resume_offset` (bytes) lets a receiver continue a partial file; it
requests chunks from `resume_offset / chunk_size` on. `reason` is free
text (`rejected`, `cancelled`, `read error`, …).

### 5.3 Chunk loop

The receiver requests one chunk at a time:

```json v1-frame
{"index":12,"type":"file_chunk_req","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

The sender answers with `file_chunk_meta` **immediately followed** by a
`0x02` frame with `size` bytes of chunk `index`; nothing is interleaved
between the two.

```json v1-frame
{"index":12,"size":5,"type":"file_chunk_meta","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

### 5.4 Pause, resume, complete

```json v1-frame
{"type":"file_pause","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

```json v1-frame
{"type":"file_resume","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

```json v1-frame
{"ok":true,"sha256_ok":true,"type":"file_complete","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

A paused receiver simply stops requesting; `file_resume` restarts the
loop. When the last chunk is written the receiver checks SHA-256 and
sends `file_complete` (`ok` and `sha256_ok` false on a mismatch).
Cancelling is a `file_reject` from either side.

## 6. Bye

```json v1-frame
{"type":"bye"}
```

`reason` is optional: `shutdown`, `blocked`, `proto_unsupported` (v2
node with compatibility off, §13), `downgrade` (§12). Either side may
close right after sending or receiving it.

## 7. Limits (v1)

| What | Limit |
| --- | --- |
| frame payload | 1 MiB |
| chunk size | 64 KiB default; must fit a frame |
| parallel transfers per peer | setting, default 3 |

---

# Part II — v2

v2 adds, on top of v1:

* encryption and mutual authentication (Noise XX, static X25519 keys);
* capabilities, so each feature is used only when both sides have it;
* new messages: formatted text, replies, edits, deletes, reactions,
  batched read receipts, profile updates, richer file offers.

A v2 node still speaks v1 to 0.1.x peers (unless compatibility is
turned off, §13).

## 8. Keys and safety codes

Each install has a static X25519 key pair (`identity.key`, never in the
database). On the wire the public key is `pk`: standard base64 with
padding of the 32 raw bytes. The database stores bound keys as 64 hex
chars.

The **safety code** of a public key, shown to users for comparison
(PRD FR-I2): BLAKE2b-512 of the 32 key bytes, the first 60 bytes split
into 12 big-endian 5-byte numbers, each taken mod 100 000 and printed as
5 digits, separated by spaces. Each side shows the other's code; users
compare it with the code the other device shows as its own.

Test vector — the all-zero key:

```
pk           AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
safety code  53623 22598 57258 74557 61581 11100 45476 32187 77565 67624 15856 00817
```

## 9. Discovery v2

The announcement keeps `proto:1`, so it stays a valid v1 announce (0.1.9
ignores the field, but it is what v1 defines), and adds:

| Field | Type | Notes |
| --- | --- | --- |
| `proto_max` | int | highest version spoken: `2` |
| `pk` | string | static public key (§8) |
| `platform` | string | `linux`, `windows`, `macos`, `android`, `ios` |
| `caps` | string[] | capabilities (§11) |

```json v2-datagram
{"app_version":"1.0.0","caps":["delete","edit","md","noise","queue","react","read_upto","reply","thumb"],"fingerprint":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff","nick":"alice","peer_id":"550e8400-e29b-41d4-a716-446655440000","pk":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=","platform":"android","proto":1,"proto_max":2,"tcp_port":45823,"ts":1736900000,"type":"announce"}
```

`pk` in an announce is a hint (it is unauthenticated); only the Noise
handshake proves a key.

## 10. TCP negotiation and the encrypted channel

### 10.1 Negotiation inside the v1 handshake

The initiator sends a v1-compatible `hello` with extra fields:

```json v2-frame
{"app_version":"1.0.0","caps":["delete","edit","md","noise","queue","react","read_upto","reply","thumb"],"fingerprint":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff","nick":"alice","peer_id":"550e8400-e29b-41d4-a716-446655440000","pk":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=","platform":"linux","proto":1,"proto_max":2,"type":"hello","upgrade":["noise_xx"]}
```

* A **0.1.x responder** ignores the extra fields and answers a plain v1
  `hello_ack`. The session stays v1.
* A **v2 responder** that accepts the upgrade answers:

```json v2-frame
{"app_version":"1.0.0","caps":["delete","edit","md","noise","react","reply"],"fingerprint":"ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100","nick":"bob","peer_id":"0e1d2c3b-4a59-4687-9a5b-6c7d8e9f0a1b","pk":"AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=","platform":"windows","proto":2,"type":"hello_ack","upgrade":"noise_xx"}
```

* A v2 responder that **receives a hello without `upgrade`** (a 0.1.x
  initiator) answers plain v1, unless compatibility is off (§13) or the
  peer has a bound key (§12).

`proto:2` in `hello_ack` together with `upgrade:"noise_xx"` commits both
sides to the upgrade. Only `noise_xx` is defined; a responder that
supports none of the offered upgrades answers plain v1.

```
initiator (v2)                                  responder (v2)
   | --- 0x01 hello {proto:1, proto_max:2, pk, upgrade:[noise_xx]} --> |
   | <-- 0x01 hello_ack {proto:2, pk, upgrade:"noise_xx"} ----------- |
   | --- 0x03  -> e ------------------------------------------------> |
   | <-- 0x03  <- e, ee, s, es -------------------------------------- |
   | --- 0x03  -> s, se --------------------------------------------> |
   |            key checks (10.3) on both sides                        |
   | <=========== 0x04 encrypted records, both ways =================> |

initiator (v2)                                  responder (0.1.x)
   | --- 0x01 hello {proto:1, proto_max:2, pk, upgrade:[noise_xx]} --> |
   | <-- 0x01 hello_ack {proto:1} ------------------------------------ |
   | <=========== plain v1 frames, "open connection" marker ==========> |
```

### 10.2 Noise handshake

* Protocol name: `Noise_XX_25519_ChaChaPoly_BLAKE2s`.
* The TCP initiator is the Noise initiator; static keys are the §8 keys.
* **Prologue** binds the plaintext negotiation, so a tampered hello
  fails the handshake:

  ```
  prologue = "NodeTalk v2" || u32BE(len(H)) || H || u32BE(len(A)) || A
  ```

  where `H` and `A` are the exact JSON payload bytes of the `hello` and
  `hello_ack` frames as sent (without frame headers).
* Each handshake message travels in one frame of kind `0x03`, header as
  in §2 (`L` = message length, ≤ 65 535). Handshake payloads are empty.
* After the third message both sides split into two cipher states
  (initiator→responder and responder→initiator) and the handshake frames
  stop. Any frame of another kind during the handshake is an error.

### 10.3 Key checks

After the handshake each side checks the remote static key:

1. It must equal `pk` from the peer's `hello` / `hello_ack`.
2. If a key is already **bound** to that `peer_id` (PRD FR-I5), it must
   equal the bound key.

If check 1 fails the connection is closed without `bye`. Because XX
ends with the initiator's message, an initiator that lied about its key
only notices when the responder drops the connection.

If check 2 fails the session is kept but locked: the peer becomes
untrusted, `key_changed` is logged and the user is asked again with a
warning. The new key replaces the binding, so trusting the peer again
trusts the new key.

A peer seen with a key for the first time gets it bound and
`proto_upgraded` is logged. A trusted v1 peer stays trusted (trust on
first use, FR-I6) unless the setting `trust.v1_upgrade` is `ask`: then it
becomes untrusted and the user confirms the safety code first.

### 10.4 Encrypted records

From then on every frame has kind `0x04` and carries one Noise transport
message:

```
+-------------------------+------+---------------------------------+
| u32 BE length L ≤ 65535 | 0x04 | ciphertext: plaintext + 16 B tag |
+-------------------------+------+---------------------------------+
```

The plaintexts of consecutive records in one direction form a byte
stream. That stream carries **inner frames** in exactly the §2 format
(`u32 BE L | u8 kind | payload`), kinds `0x01` (JSON) and `0x02`
(binary). An inner frame may be up to 4 MiB and is split across as many
records as needed; a record may hold the end of one inner frame and the
start of the next. Senders should fill records (up to 65 519 plaintext
bytes) rather than send one per inner frame.

Nonces are the Noise per-direction counters (implicit, starting at 0).
A record that fails to decrypt, an inner frame over 4 MiB, or any frame
kind other than `0x04` after the handshake closes the connection without
`bye` (there is no way to send one safely).

Test vector — the inner stream for `{"type":"bye"}` is the §6 frame
bytes, unchanged:

```
00 00 00 0e 01 7b 22 74 79 70 65 22 3a 22 62 79 65 22 7d
```

Handshake and record vectors with fixed static and ephemeral keys are in
`crates/nodetalk-core/tests/fixtures/v2/noise_xx.txt` (hello and
hello_ack bytes, prologue, the three XX messages, the first record in
each direction), checked by `tests/noise_vectors.rs`.

## 11. Capabilities

`caps` in the announce and the hello lists features a node implements.
A feature is used on a session only when **both** sides list it; the
rest of the time the v1 behaviour (or nothing) is used.

| Cap | Feature | Fallback when missing |
| --- | --- | --- |
| `noise` | encrypted session (§10) | plain v1 |
| `reply` | `text.reply_to` | quote line `> Name: text` before the body |
| `edit` | `msg_edit` | not offered |
| `delete` | `msg_delete` | "delete for everyone" not offered |
| `react` | `reaction` | not offered |
| `md` | `text.format:"md"` | body sent as is (markup visible) |
| `thumb` | `file_offer.thumb/width/height` | no preview |
| `caption` | `file_offer.caption` | caption sent as a separate `text` |
| `queue` | `text.queued` | flag omitted |
| `read_upto` | `read_upto` | one `text_ack{read}` per message |
| `profile` | `profile` | nick changes seen on reconnect |
| `share` | `share_*` (§14.8) | shared folders not offered |
| `share_thumb` | `share_thumb` (§14.8) | icons instead of thumbnails |
| `trusted` | `trusted` (§14.9) | what an untrusting peer dropped stays lost |

Readers ignore unknown caps, so new ones can be added freely.

## 12. Downgrade protection

When a peer has a bound key, a session without the upgrade (a plain v1
`hello`, or a v1 `hello_ack` to our upgrade) is refused: we send
`bye{"reason":"downgrade"}`, close, and log `downgrade_rejected` (once
until a good session). The node waits with the usual reconnect backoff
before dialling that peer again, and the UI says why the peer is not
connected. The
user can allow it per peer (`peers.allow_downgrade`, PRD FR-I7), for
example after the peer went back to 0.1.x. The setting
`compat.reject_downgrade` (default on) controls the rule globally.

## 13. Compatibility switch

With `compat.v1_enabled` off (PRD FR-X3):

* a `hello` without `upgrade` is answered with
  `bye{"reason":"proto_unsupported"}` and the connection closes;
* we never answer or keep a v1 session and never connect to peers that
  announce no `proto_max ≥ 2`.

## 14. New v2 messages

These travel only inside encrypted sessions, as inner `0x01` frames.
Every one is tolerated (ignored) by the v1 codec.

### 14.1 `text` (extended)

```json v2-frame
{"body":"see **this**","format":"md","msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","queued":true,"reply_to":"1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d","ts":1736900000,"type":"text"}
```

| Field | Type | Notes |
| --- | --- | --- |
| `format` | `"plain"` \| `"md"` | default `plain`; `md` needs the `md` cap |
| `reply_to` | string | `msg_id` of the quoted message (`reply` cap) |
| `queued` | bool | sent from the offline queue; `ts` is the original time |

`body` is at most 16 000 characters.

### 14.2 `msg_edit`

```json v2-frame
{"body":"fixed text","edited_ts":1736900060,"msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","type":"msg_edit"}
```

Only the author edits: the receiver applies it only to a message that
this peer sent. A later `edited_ts` wins; equal or older edits are
ignored.

### 14.3 `msg_delete`

```json v2-frame
{"msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","scope":"all","type":"msg_delete"}
```

"Delete for everyone": the receiver replaces a message this peer sent
with a "message deleted" placeholder. `scope` is always `"all"`;
"delete for me" never goes on the wire.

NodeTalk 1.0 sends edits and deletes only over a live session (they are
not queued); a message that is still in the offline queue is changed or
removed locally instead. Receivers ignore both on plain v1 sessions.

### 14.4 `reaction`

```json v2-frame
{"emoji":"👍","msg_id":"6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f","op":"add","type":"reaction"}
```

`op` is `add` or `remove`. A peer may have several different reactions
(at most 20) on one message, its own or the other side's; adding an
existing one or removing a missing one does nothing. `emoji` is at most
64 bytes (the longest RGI emoji is 35; 1.0.0 accepted 32 and ignores
longer ones), not blank, no control characters. Like edits, reactions are
sent only over a live session and ignored on plain v1 sessions.

### 14.5 `read_upto`

```json v2-frame
{"ts":1736900000,"type":"read_upto"}
```

Every message the receiver sent to this peer with `ts ≤` the given time
is read. Sent instead of per-message `text_ack{read}` when both sides
have `read_upto`; `text_ack{delivered}` is still sent per message. NodeTalk 1.0 collects reads for 250 ms
and sends one `read_upto` with the newest time. Ignored on plain v1
sessions.

### 14.6 `file_offer` (extended)

```json v2-frame
{"caption":"From the weekend","chunk_size":262144,"chunks":2,"height":480,"mime":"image/jpeg","name":"cat.jpg","sha256":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","size":300000,"thumb":"/9j/4AAQSkZJRg==","type":"file_offer","width":640,"xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

| Field | Notes |
| --- | --- |
| `caption` | at most 1 024 characters (`caption` cap) |
| `thumb` | base64 JPEG or WebP, ≤ 320 px on the long side, ≤ 32 KiB decoded (`thumb` cap) |
| `width`, `height` | pixel size of the original image |
| `chunk_size` | up to 1 MiB inside v2 sessions (inner frames allow it); NodeTalk 1.0 offers its setting (default 256 KiB) to v2 peers and at most 64 KiB to v1 peers, chosen when the offer is sent |

### 14.7 `profile`

```json v2-frame
{"nick":"alice (laptop)","type":"profile"}
```

The sender's display name changed; no reconnect needed. `avatar_hint`
(optional string) is reserved. Receivers accept 1–64 characters without control
characters, only on encrypted sessions; a local display name set by the
user still wins (PRD FR-I8).

### 14.8 Shared folders (`share_*`)

NodeTalk 1.2 lets a node share folders, or the whole computer, with
chosen trusted peers (PRD §5.4.1). The owner keeps a list of shares;
each names the peers that may open it and what each may do. A share is
addressed by its `id`, a path inside it by `/`-separated names relative
to its root (`""` is the root). On Windows "whole computer" is a
virtual root whose entries are the drives (`C:`, `D:` …).

Every request carries a `req_id` (a UUID chosen by the asker) and gets
exactly one `share_result` with the same `req_id`:

```json v2-frame
{"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","type":"share_list"}
```

```json v2-frame
{"ok":true,"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","shares":[{"id":"3f2e1d0c-9b8a-4765-a432-10fedcba9876","name":"Photos","rights":["list","download","upload"]}],"type":"share_result"}
```

Only shares that list the asking peer are returned; for any other share
every request answers `not_found`, so a peer cannot tell it exists.
`rights` are the asker's rights there: `list`, `download`, `upload`
(new files and folders), `overwrite`, `rename` (also move), `delete`.
Readers ignore rights they do not know.

| Request | Fields | Right | Answer |
| --- | --- | --- | --- |
| `share_list` | — | — | `shares` |
| `share_ls` | `share`, `path`, `offset?`, `limit?` (≤ 500) | `list` | `entries` (sorted by name), `more` |
| `share_stat` | `share`, `path` | `list` | `entry` |
| `share_mkdir` | `share`, `path` | `upload` | — |
| `share_rename` | `share`, `path`, `to`, `overwrite?` | `rename` (+ `overwrite` to replace) | — |
| `share_delete` | `share`, `path` | `delete` | — |
| `share_get` | `share`, `path`, `xfer_id` | `download` | then a `file_offer` |
| `share_put` | `share`, `path`, `xfer_id`, `size`, `conflict` | `upload` (+ `overwrite` for `replace`) | `path` |

```json v2-frame
{"limit":200,"offset":0,"path":"photos/2026","req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","share":"3f2e1d0c-9b8a-4765-a432-10fedcba9876","type":"share_ls"}
```

```json v2-frame
{"entries":[{"kind":"dir","mtime":1736900000,"name":"2026","size":0},{"kind":"file","mtime":1736900060,"name":"cat.jpg","size":300000}],"more":false,"ok":true,"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","type":"share_result"}
```

An entry has `name`, `kind` (`file`, `dir`; readers treat anything else
as an unknown kind), `size` in bytes (0 for folders) and `mtime` in Unix
seconds.

**Downloads** reuse the file chunk loop (§5): the asker picks an
`xfer_id` and sends `share_get`; after an `ok` result the owner sends a
`file_offer` with that `xfer_id`, which the asker accepts (with a
`resume_offset` when it has part of the file). Share transfers create
no chat item on either side; an offer with an `xfer_id` nobody asked
for is an ordinary chat file. Folders are downloaded
file by file after listing them.

```json v2-frame
{"path":"photos/cat.jpg","req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","share":"3f2e1d0c-9b8a-4765-a432-10fedcba9876","type":"share_get","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

**Uploads** go the other way: `share_put` names the target, the size
and what to do when the name exists (`conflict`: `fail`, `replace`,
`keep_both`; an unknown value means `fail`). The `ok` result gives the
path the file will have (`keep_both` stores `name (1).ext`); the asker
then sends a `file_offer` with the `xfer_id`, and the owner accepts it
into that path. The owner refuses (`file_reject`) an offer whose `size`
differs from the one in `share_put`. Asking the user "replace / keep both / skip" is the
asker's job: it sends `fail` first and asks on `exists`.

```json v2-frame
{"conflict":"keep_both","path":"inbox/report.pdf","req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","share":"3f2e1d0c-9b8a-4765-a432-10fedcba9876","size":48213,"type":"share_put","xfer_id":"0b7e1c2a-3d4f-4a5b-9c6d-7e8f9a0b1c2d"}
```

```json v2-frame
{"ok":true,"path":"inbox/report (1).pdf","req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","type":"share_result"}
```

**Thumbnails** (cap `share_thumb`, NodeTalk 1.2): `share_thumb` asks
for a picture's thumbnail and needs the `download` right, since it shows
the picture. The owner answers with `thumb` (a base64 JPEG of at most
320 px and 32 KiB) and the original `width` and `height`; a file that
is not a picture it can read is `invalid`. Thumbnails are not written
to the owner's event log (opening the folder already is).

```json v2-frame
{"path":"photos/cat.jpg","req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","share":"3f2e1d0c-9b8a-4765-a432-10fedcba9876","type":"share_thumb"}
```

```json v2-frame
{"height":3024,"ok":true,"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","thumb":"/9j/4AAQSkZJRg==","type":"share_result","width":4032}
```

**Copying between two peers' shares** needs nothing new on the wire.
The node in the middle sends `share_put` to the target and `share_get`
to the source, offers the target a `file_offer` with the source's size,
`chunk_size` and `sha256`, and relays chunks: for each `file_chunk_req`
from the target it asks the source for the same index and forwards the
`file_chunk_meta` and bytes. The target checks the SHA-256 as usual; its
`file_complete` is passed back to the source. The two owners never
connect to each other.

A failed request answers `ok:false` with `error`:

```json v2-frame
{"error":"not_found","ok":false,"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","type":"share_result"}
```

| `error` | Meaning |
| --- | --- |
| `not_found` | no such share for this peer, or no such path |
| `denied` | the share lacks the right |
| `exists` | the target exists (`share_mkdir`, `share_put` with `fail`, `share_rename` without `overwrite`) |
| `invalid` | malformed path or request |
| `io` | the file system refused |

Readers treat unknown codes as a failure. Paths never leave the share:
`.`, `..`, empty names and backslashes are `invalid`; symlinks that lead
outside the root, and the owner's NodeTalk data folder, are
`not_found`. A folder that contains NodeTalk's data can be listed but
not deleted, moved or replaced. Deletes go to the system trash unless
the share turns that off. `share_*` messages are honoured only from
trusted peers in encrypted sessions, and only while sharing is on.

A peer we do not trust (yet) is still answered, so it does not wait for
its request to time out, but the answer reveals nothing: `share_list`
gets an empty list and every other request `not_found`:

```json v2-frame
{"ok":true,"req_id":"7d0a3c1e-2b4f-4c5d-8e6f-1a2b3c4d5e6f","shares":[],"type":"share_result"}
```

**Changes.** `share_changed` (no fields, no answer) tells a peer that
the shares it may open, or its rights in them, may have changed: the
owner sends it when the session with a trusted peer comes up (this is
how a peer that was waiting for our trust learns of it) and after the
user edits shares or turns sharing on or off. The peer lists the shares
again if it shows them. It carries no detail and needs only the
`share` cap.

```json v2-frame
{"type":"share_changed"}
```

### 14.9 `trusted`

```json v2-frame
{"type":"trusted"}
```

The sender trusts us now (cap `trusted`, NodeTalk 1.2.1). A node drops
every message from a peer it does not trust yet, so texts and file
offers sent before then are lost. The node that starts trusting sends
`trusted` once the session is up for chat; the other side then sends
again, oldest first, its texts to it that have no `text_ack` yet and its
file offers it never answered. Receivers already ignore a `text` or a
`file_offer` whose id they have (and ack the text), so a repeat is
harmless. Only on encrypted sessions; no fields.

## 15. Limits (v2)

| What | Limit |
| --- | --- |
| handshake message / record | 65 535 bytes |
| inner frame | 4 MiB |
| chunk size | up to 1 MiB |
| text body | 16 000 characters |
| caption | 1 024 characters |
| thumbnail | 32 KiB decoded |
| emoji | 64 bytes |
| `share_ls` page | 500 entries |
| share path | 4 096 bytes, names ≤ 255 bytes |
