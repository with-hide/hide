# Bot connections from another computer

- Code: `hide-core/src/access.rs`, `hide-core/src/runtime/access.rs`, `hided/src/mobile/mod.rs`, `hide-relay-protocol/src/bot.rs`, `hided/src/mobile/bot_relay.rs`, `hided/src/bot_relay_cli.rs`, `hided/src/access_cli.rs`, `hided/src/desk_talk.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs`
- Index: [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md)

## Bot connections

An outside `hide` command talks to one Hide Bot bot over the same memory-only relay and `Noise_NK_25519_ChaChaPoly_BLAKE2b` session a phone uses; the relay server does not change.
The outside command joins the room as a phone-shaped peer (`phone {version: 1, room}`), completes the empty-payload Noise NK handshake against the Mac's static X25519 key, and sends one encrypted application message whose `client_kind` is `"bot"`.
`hide-relay-protocol::bot` owns the invite code, message types, field bounds and validation.
Nothing in a bot session reaches the phone command set (`client_kind: "phone"`), and nothing in a phone session reaches these calls; hided accepts `"client_kind": "bot"` only on the relay road, never on the Tailscale direct door.

The core publishes `BotRelayDemand` through `bot_relay_demand`; `is_live` covers the standing connections that joined by the relay and unexpired invites, and `keeps_running` adds the ones that joined on this computer.
In `hided/src/mobile/mod.rs`, `phone_roads_needed` decides the phones' demand and `phone_roads_wanted` adds networking.
`relay_socket_needed` combines phone demand, bot demand and a revoked phone that has not heard so (`Phones::owes_goodbye`) for key preparation, and `relay_socket_wanted` adds networking for the socket, including its release.

### Bot invite code

A copyable invite code is `hb1-<base64url JSON>`, using unpadded base64url (RFC 4648 section 5) and capped at 512 bytes (`bot::MAX_INVITE_LEN`).
The JSON is `{v: 1, device_key, noise_key, room, code}` with unknown fields rejected:

- `v`: `1` (`bot::INVITE_VERSION`; any other version returns `unsupported_version`).
- `device_key`: raw 32-byte Ed25519 public key in base64url, validated as a `VerifyingKey`.
- `noise_key`: raw 32-byte X25519 static public key in base64url, nonzero.
- `room`: base64url of SHA-256 of the raw `device_key`; the decoder checks `room == room_id(device_key)` as QR v2 does.
- `code`: 16 random bytes encoded in unpadded base64url (22 characters, matching QR v2), valid for ten minutes in the Mac's memory only and spent on first join.

`hide bot join` accepts only this whole `hb1-…` invite, on loopback as well as over the relay.
A bare 12-character code, its spaced or hyphenated form, and the inner 22-character code alone return `access_code_invalid` and ask the caller to copy the code again from the bot overview.
The core and the relay message read only the canonical base64url inner code.

The invite carries no secret other than the single-use `code`; neither the code nor the invite reaches the relay's control messages, logs or error strings.

### Application messages inside Noise

Each outside command uses one WebSocket and one fresh Noise session: one encrypted client message (`BotClientMessage`, capped at 128 KiB, `bot::MAX_REQUEST`), one encrypted server answer (`BotServerMessage`, capped at `noise::MAX_MESSAGE`, 256 KiB), then close.
Unknown fields are rejected at every level (`deny_unknown_fields`).
The first encrypted message authenticates the caller; nothing is answered before authentication succeeds.

| Message | Shape | Bounds and rules |
| --- | --- | --- |
| Join | `{"client_kind":"bot","v":1,"code":"<22 base64url>","key":"<64 hex>"}` | Redeems the one-time 16-byte `code` and binds a fresh 32-byte lowercase-hex `key` (whose SHA-256 alone the Mac stores). Retrying with the same `key` over the relay after a lost answer returns the existing connection. Must not carry `call`. |
| Call | `{"client_kind":"bot","v":1,"key":"<64 hex>","call":{...}}` | Authenticates with the standing `key` and runs one command below. Must not carry `code`. |
| `list` | `{"type":"list","bot":"<id\|name>","limit":<1..=100>}` | Both `bot` and `limit` optional; `limit` requires `bot` (`bot` absent lists this connection's bot; `bot` present lists its threads). `bot` nonblank, at most 256 bytes, no control characters. |
| `send` | `{"type":"send","bot":"<id\|name>","body":"<text>","intent":"<key>"}` | Text only (no `files` or `from` field). `body` nonblank, at most 64 KiB; `intent` nonblank, at most 256 bytes, no leading `-`, no control characters. |
| `read` | `{"type":"read","thread":<u64>,"after":<u64>,"before":<u64>,"wait":<bool>}` | `thread > 0`; `after` and `before` are mutually exclusive and optional; `wait` defaults to `false` and is bounded on the Mac to 30 seconds (`bot::RELAY_WAIT_MAX_MS`). |
| `reply` | `{"type":"reply","thread":<u64>,"body":"<text>","intent":"<key>"}` | Text only. `thread > 0`; `body` and `intent` follow `send`. |
| `status` | `{"type":"status"}` | Returns this connection's standing (`state`, `id`, `name`, `mode`). Never lists other connections. |
| `leave` | `{"type":"leave"}` | Ends this connection on the Mac (`{"state":"left",...}`). |

The Mac answers with one `BotServerMessage`; the outside command closes its socket as soon as it has read it, and the Mac ends the session when the relay reports that peer gone.
The Mac does not send the routing close first, because the relay drops frames a peer has not read yet when it gets one; it waits for the peer to leave for at most 3 seconds after an answer or 1 second after a refusal, so a peer that never leaves cannot hold a seat.
The answers:

| Answer | Shape | Meaning |
| --- | --- | --- |
| `answer` | `{"type":"answer","value":{...}}` | Command succeeded; `value` is a JSON object. `list <bot>` and `read` answer the rows and the page a phone is sent (`PhoneThreadList`, `PhoneThreadPage`), the rest what the local `hide bot` command returns. |
| `error` | `{"type":"error","code":"<snake_case>","message":"<text>"}` | Authenticated command failed (`access_bot_off`, `access_bot_talk_only`, `access_in_flight`, `thread_not_found`, etc.). `code` is 1–64 lowercase ASCII/digit/underscore characters; `message` is 1–1,024 bytes without control characters. |
| `refused` | `{"type":"refused","reason":"unauthorized"\|"busy"\|"invalid_request"}` | Refused before running a command. A wrong, used or expired `code` and an unknown, revoked, deleted-bot or legacy non-bot `key`, or one that joined on the Mac itself, all answer `unauthorized` identically, without revealing which failed. |

What of a thread leaves the Mac has one owner, `hide-core/src/agent_state/tally/phone/bot_thread.rs`, for the phone and an outside tool alike: the words of the posts and replies and the names of sent files go, and the paths of files, projects and checkouts, tool calls, letter bodies and session records stay.
A project named in words (`@project(<path> <name>)`) keeps its name in its path's place.
Other words go as they were written, the command an approval waits on among them, so a path the operator or the bot typed goes with them.
A page is cut to one frame: the oldest items are left out first and `more` says so, so a long thread is read further with `--before` and a wait never loses what it waited for.

One connection runs one relay command at a time and all connections together two (`MAX_CONNECTION_SESSIONS` and `MAX_SESSIONS` in `hided/src/mobile/bot_relay.rs`); past either the answer is `refused {reason: "busy"}`.
The first is below the second so no one key takes every bot seat, and the second leaves two of the room's four seats to phones.
A command counts until its work on the Mac ends, whether or not its peer is still there.
A code is judged by the core whatever was refused before it: a 128-bit code that lives ten minutes needs no guess limit, and one would let anyone holding an old invite lock out a live code.
The door writes at most 30 diagnostic lines a minute for refused codes and keys and only counts the rest; the core still notes each wrong code in its own rotating log.
Revoking a connection (`끊기`), deleting its bot or running `leave` immediately closes its open relay sessions.

A connection that joined by the relay, or an invite while its code lives, keeps the relay link up and Hide running, as a paired phone does ([ADR 0023](../adr/0023-bots.md)).
One that joined on this computer keeps Hide running and opens no relay link, since its key works only here.
The outside command says what to do about a failure with its code:

| Code | When |
| --- | --- |
| `hide_offline` | The Mac is not registered in the room (`refused {reason: "device_offline"}` from the relay), or it left while the command ran. |
| `relay_unreachable` | The relay could not be reached, or the socket closed before the request went; nothing ran on the Mac. |
| `relay_certificate_untrusted` | The relay answered with a certificate neither Hide nor this computer trusts, as it does behind a proxy that inspects TLS ([ADR 0075](../adr/0075-outbound-tls-trust.md)); nothing ran on the Mac. |
| `relay_answer_lost` | The request went and its answer did not arrive; the same command, with the same `--intent`, is safe to run again. |
| `relay_busy` | Either cap above, a full room, or the relay's own limits. |
| `bot_invite_stale` | The Mac does not answer to the Noise key the invite named, so the connection needs a new code. |
| `relay_version_mismatch` | The two ends do not read each other's messages. |

A key works only by the road it joined by.
The core keeps that road with the key (`KeyRoad` in `hide-core/src/access.rs`), each door names its own with every call, and `Access::standing` looks the key up on that road alone, whether it stands or ended.
So a key joined on the Mac itself answers through the relay exactly what an unknown key answers, and one joined through the relay is an unknown key on the Mac's own door; a join, a status or a `leave` by the other road changes nothing of it.
Keys kept before the core recorded roads (store schema 4 and earlier) are the Mac's own, so one joined through the relay by an unreleased build of then needs a new code.

One limit is the relay's, which this connection does not change.
Anyone who ever saw an invite knows the room, and can keep its four seats taken in ten-second turns before any key is checked, which keeps phones and tools out while it lasts; the room has no rotation.
An agent in a pane is never a tool, but the command line is what refuses it: one that hides its pane and this computer's Hide from `hide bot join`, and holds a live code, joins over the relay and gains that one bot's talk.

`hide-relay-protocol/tests/fixtures/bot-relay.json` pins the copyable invite and every client and server message byte for byte, checked by `hide-relay-protocol/tests/it/bot.rs` on native Rust and WASM.
