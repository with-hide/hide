# Device admission, routing and the server's limits

- Code: `hide-relay-protocol/src/admission.rs`, `hide-relay/src/server.rs`, `hide-relay/src/state.rs`, `hide-relay/src/limits.rs`, `hide-relay/src/event.rs`, `hided/src/mobile/pace.rs`, `hided/src/mobile/look_budget.rs`, `web/src/mobile/acks.ts`, `web/src/mobile/outgoing.ts`
- Index: [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md)

## Device admission and routing

The device has two independent keys: an Ed25519 signing seed for room admission, and a raw X25519 secret scalar for Noise.
Neither key is converted into the other, and neither secret travels to the relay or phone.
`DeviceKey` generates and signs with the former, and `NoiseKeypair` generates the latter through the cryptographic library's operating-system/browser randomness.
The room is base64url without padding of SHA-256 of the raw 32-byte Ed25519 public key.

Text control messages are JSON, capped at 2048 bytes, reject unknown fields and use `admission::{ClientMessage,ServerMessage}` and the matching TypeScript types.
The one exception is a device's `push_request`, which carries ciphertext and has its own 6,144-byte bound (Push relay below).
A device sends `device` with `DeviceHello {version:1, room, device_key, phone_protocol}`; `phone_protocol` is a positive integer and identifies the phone application contract, separately from relay wire version 1.
The relay creates `PendingAdmission::new(hello, monotonic_ms)` for that socket and sends `challenge` with its fresh random 32-byte nonce.
The device answers `proof` with its Ed25519 signature.
The exact signed bytes are ASCII `hide-relay/device-admission/v1` followed by NUL, raw 32-byte nonce, raw 32-byte room hash, raw 32-byte Ed25519 public key, and four-byte big-endian phone protocol.
`PendingAdmission::verify(signature, monotonic_ms)` consumes the challenge on either success or failure and rejects an age of ten seconds or a backwards clock.
The relay must drop the pending value on socket close and on its ten-second socket timer, must not register a room before verification, and must not reuse a challenge.
The stateless `verify_proof` primitive alone does not establish freshness.

`registered {push}` confirms admission; `push` says whether this relay forwards push requests (Push relay below).
After `registered`, a phone sends `phone {version:1, room}` and receives `joined {connection, phone_protocol}`; the device receives `peer_joined {connection}`.
A connection is a nonzero u32, unique for the lifetime of the device's relay socket, and is never recycled within that lifetime.
`close {connection}`, `peer_left {connection}` and `refused {reason}` carry no user content.
The relay owns allocation, authorization to route each connection, room/phone limits, deadlines, frame-rate/traffic limits and teardown.

`hide-relay` implements that owner as a memory-only server: WebSocket `/ws` and `GET /health` (`200`, `ok\n`).
It has no database, state files, phone credentials or Noise session keys.
The device socket owns the room and its phone sockets; its departure closes those phones with `device_offline`.
A phone departure or device `close {connection}` removes just that peer and sends the device `peer_left`.
The device also receives `peer_left` after its own `close`; connection numbers never repeat during that device socket's lifetime.
An unknown or foreign connection number is an `invalid_message` routing violation, so callers must stop sending for a peer they close.

### Which side detects an attack

The relay verifies the device's challenge proof and rejects malformed envelopes and unauthorized routing.
It cannot authenticate the opaque Noise payload: tamper and replay are detected by the receiving endpoint's `Session`, which permanently fails that session.
The device endpoint logs its content-free integrity diagnostic and sends `close {connection}`; a phone endpoint closes its socket.
The relay then releases that peer and records `peer_closed`, without claiming to know why the endpoint closed it.
The server's integration journey sends tampered and replayed ciphertext through real sockets, observes the device endpoint reject it, then checks this close path while another phone continues exchanging encrypted messages.
Knowing a room hash grants no phone credential: the endpoint must still complete Noise and check phone authorization inside the encrypted channel.

### Server budgets and refusals

`hide-relay/src/limits.rs` is the numeric authority; the standalone binary uses its constants, and a library embedding may only lower them.

| Budget | Production cap | `refused.reason` | Log `cap` |
| --- | --- | --- | --- |
| Concurrent admitted WebSockets, pending device proof included | 1,536 | `connection_limit` | `connections` |
| Phones in one room | 4 | `room_limit` | `phones_per_room` |
| New WebSockets per source IP in a fixed 60-second window | 180 | `rate_limit` | `connections_per_ip` |
| Complete binary envelope | Protocol `MAX_FRAME`, 65,536 bytes | `frame_limit` | `frame_size` |
| Control message | Protocol `MAX_CONTROL`, 2,048 bytes | `frame_limit` | `control_size` |
| Forwarded bytes per room, both directions including binary headers and handshakes | 1 GiB in a 24-hour window | `daily_limit` | `bytes_per_room_per_day` |
| Unexpired IP / room accounting entries | 4,096 each | `rate_limit` / `connection_limit` | `ip_records` / `room_records` |
| Data output per socket, including an in-progress write | 8 frames (`hide_relay_protocol::frame::MAX_QUEUED_FRAMES`; the sender keeps within it, [Who paces what](#who-paces-what)) | `connection_limit` | `outbound_queue` |
| Data output of every socket together, including in-progress writes | 256 MiB | `connection_limit` | `queued_bytes` |
| Control output per socket, including reserved phone departures | 16 messages | `connection_limit` | `control_queue` |

A window starts at that IP's first attempt or the room's first admission, using monotonic uptime, and resets on the first operation at or after its end.
Room usage survives the last disconnect for the rest of that window; reconnecting cannot reset it.
At most 32 additional TCP tasks perform HTTP handshakes or deliver refusals, each with an 8 KiB HTTP buffer, 32 headers and a five-second deadline; beyond that task bound the listener applies backpressure before accepting another socket.
The WebSocket limit is enforced before reserving room state, but a valid upgrade receives a `refused` message before close so a browser can read the reason.
Health requests do not use WebSocket admission or IP-rate budget.
A refusal closes its sending socket, leaving unrelated sockets intact; closing the room's owning device necessarily disconnects that room's phones too.
If a phone recipient's data queue is full, that phone is refused and removed; the device receives `peer_left`, and other phones remain live.
If a phone fills the device's data queue, the sending phone is refused; an unauthenticated burst cannot evict the device.
Control messages have sixteen independently reserved slots, so data cannot exhaust lifecycle capacity; library embeddings may lower this through `Limits::queued_controls`.
Each successful join reserves its eventual `peer_left` slot before inserting the phone; new joins are refused when those slots run out.
One bounded FIFO merges data and control while preserving `peer_joined`, data and `peer_left` order; permits remain held through each write.
If the device itself cannot receive data or `peer_left`, it is disconnected so it cannot keep a ghost peer.
Undeliverable data is reported by the peer departure; it is never retained for a replacement connection.
The room budget charges received valid envelopes before delivery, including a full or retired destination, so receiver failure cannot make ingress free.
A device response racing an already closed phone is charged to the room budget and answered with `peer_left`, without closing the device or delivering to a replacement phone.
A retired ID may therefore produce `peer_left` again; clients must treat repeated notifications as idempotent.
Closing that retired peer again is idempotent; zero and never-issued connection IDs remain routing violations.

These caps bound the service's memory and initial free-service budget, not a measured production throughput promise.
A phone attaches to every computer it is paired with while its gathered view is on screen (PRD device-connect-iroh D-69), and every computer with Mobile on holds its own device socket, so a user of three computers holds up to six sockets where one computer held two; the connection and per-address caps are three times what one computer needed, and a phone of sixteen computers can return to the view twelve times a minute.
Queued data is capped for the whole relay at 256 MiB, what eight maximum-size frames across 512 sockets held before, so more sockets add no queued payload: a frame that finds the relay's bytes spent is refused as one that finds its socket's eight frames full is, and a single non-reading socket can hold at most its eight frames of it.
Sixteen protocol-bounded control messages per socket add at most 48 MiB across 1,536 sockets, and each socket's one message being read, up to 64 KiB with its 8 KiB read buffer, at most 108 MiB; with task metadata the service stays near 420 MiB of its 640 MiB `MemoryMax` (`deploy/relay/hide-relay.service`), against about 310 MiB at 512 sockets.
The device relay runs beside it on the same e2-small (2 GiB): Caddy proxies both, holding two descriptors and two copy buffers per WebSocket, so its `LimitNOFILE` is 6,144 (2 × 1,024 device and 2 × 1,536 phone connections, with 1,024 left for listeners and pools) and its `MemoryMax` 320 MiB at about 100 KiB per proxied connection, an estimate from its copy buffers that no load run has measured; the services' `MemoryMax` values add up to 1,472 MiB, leaving the rest of the machine's 2 GiB to the system.
Every binary forward parses one bounded envelope, charges one room counter, and queues it for one recipient; there is no room broadcast or background sweep.
Admission alone prunes the bounded accounting tables; there is no per-frame full-table scan.

### Who paces what

The relay paces nothing: it forwards each envelope as it arrives and refuses a phone whose eight data frames are full (`outbound_queue`), so every sender keeps what it has out within them.
hided hands the relay a phone's messages far faster than a phone's link takes them: its first lists alone are ten messages and a message past about 64 KiB is two to five envelopes, so a burst sent back to back filled a phone's eight in the moment after it authenticated, and the relay refused it.
Every application message hided sends one phone connection therefore passes one ledger of that connection (`hided/src/mobile/pace.rs`), counted in relay envelopes, on the relay and on the direct door alike.

| Phone | What it confirms | What waits in hided |
| --- | --- | --- |
| A bundle whose first frame says `acks: true` | Every message: `{type: "ack", received}`, the count of messages it has received on the session, `paired` and `hello` included, once three envelopes are unconfirmed (`ACK_AT`) | Every message, until at most seven envelopes are out unconfirmed (`pace::WINDOW`) |
| An older bundle, which says nothing | A View's chunks, by `look_ack` | Only a View's frames, at most three (`pace::LOOK_FRAMES`); everything else goes at once, as before |

The window is the relay's eight less one, kept for the `refused` that ends a connection, the one message that leaves without waiting, and the largest message (`FRAME_LIMIT`, five envelopes) fits in it once what is out drains.
While a message waits, the first lists wait in order behind it, an answer to the phone's request waits in order, a list that changes is read only once nothing waits, as its newest value, and the open detail's frames and a View's chunks wait in the connection's bounded frame queue, which holds back the tasks that make them; no timer releases anything.
A View's frames wait on a queue of their own, which the loop reads only when the phone has said nothing, no list changed and no detail frame waits, so a conversation waits behind what the window already holds and never behind the rest of a large View (`a_large_view_lets_every_other_frame_go_first`).
A phone that keeps asking without reading is the one case where nothing can be dropped: past 64 waiting messages hided ends the connection (`phone.behind`) and the phone reconnects to fresh lists.
hided's own queue to the carrier (32 envelopes per relay link or direct socket) waits for room rather than failing, within the ten-second send limit that records `phone.stalled`.

The two sides agree in the first exchange, with no change to `PHONE_PROTOCOL`: a phone asks with `acks: true` in its first frame, and a computer that paces by it says `acks: true` in its `hello`, after which the phone sends `ack` and no longer `look_ack`.
Every socket a phone opens to a computer asks the same way and counts its own messages (`web/src/mobile/acks.ts`): its session, and each computer's list observer while the gathered view is on screen, which is sent the same first lists.
An `ack` is one of the phone's own envelopes, of which the relay and hided hold eight, so it goes only when hided may be waiting for it, by count and never by a timer: with two envelopes unconfirmed the largest message still fits in the window (`pace::UNCONFIRMED`), and since hided has at most seven out, no more than two `ack`s are ever on their way, however long the phone's link stalls and however far apart the messages came (2026-12-30, with-hide/hide#4670; before, one went 50 ms after each).
An older computer ignores the field, says nothing, and the phone keeps sending `look_ack` alone; an older phone never asks, so a computer never waits for an `ack` that will not come.
An older phone is still sent its first lists and list changes back to back and can still be refused over a large burst until its bundle updates; that transition path, and `look_ack` with it, is removed when `PHONE_PROTOCOL` is next raised.
An `ack` past what was sent, or from a phone that did not ask, is refused and recorded as `scope.refused`.
The `refused` that ends a connection is confirmed by the same `ack` whether or not the two agreed on pacing (`Acks.refused`), and the computer closes the connection once it hears that, or after three seconds; an older phone confirms it only on a connection it already paces.
A bot connection from another computer (`hided/src/mobile/bot_relay.rs`) answers one command with one message of at most five envelopes, so it stays within the eight without a ledger.

### What a phone has out

The other six of the eight places are counted by one owner of everything else a socket of the phone sends (`Outgoing` in `web/src/mobile/outgoing.ts`), its session's and each list observer's alike, since a mobile link hands over in one burst all that a stall held back and the ninth envelope ends the connection.

| What | Places | When there is none |
| --- | --- | --- |
| Files and dictated sound (`BULK`) | Four, together | They wait where they are and go on as places come, the sound first |
| A person's press, and a read the page needs | A fifth beside those | It waits in its order, ahead of files and sound; past 32 waiting (`WAITING`) the next is refused and says so as with no link |
| A `ping` | The sixth | One is out already, and its answer says the same |

A place is free again only once hided is known to have read the frame that took it: by its answer to a `ping` or to an upload frame, which it gives as it reads them, in the order they were sent, so all sent before was taken out of both queues (`an_answer_says_that_all_sent_before_was_read`).
Nothing else counts, neither a frame hided sends by itself nor time.
Three frames out behind the last one that will be answered ask for a `ping`, so its answer is there before a press has to wait.
An `ack` never waits here, since the answers may wait for the room it makes in hided's window; that is why the two can never hold each other up.
What waits ends with its socket, and a computer that does not answer a `ping` within ten seconds is given up as before; there is no other timer.
The eight places toward the computer are the room's, shared by all its phones, so two phones whose links stall and come back in the same instant can still pass them; the one that sends the ninth is refused and connects again, and its upload starts over.
That is accepted rather than halving each phone's places, which every phone would pay for (2026-12-30): two phones uploading three photos each, their links stalling together, lost no connection in 10 runs.

### The Views' share

The relay closes a room that passed its 1 GiB a day, conversation included, and what spends it is the content of Views: images, pages, PDFs, documents, kept and sent pictures, changed lines and change lists.
hided therefore gives them 700 MiB of any 24 hours for one computer, all its phones together (`hided/src/mobile/look_budget.rs`), and leaves the relay's own limit as it is.

| Question | Answer |
| --- | --- |
| What is counted | The envelopes a View's content leaves in over the relay, header and encryption included, as the relay charges them; nothing else a phone is sent, and nothing on the direct road |
| Which 24 hours | The last ones, kept by the hour; an hour counts until a day after its end |
| A View that does not fit in what is left | None of it is sent; `look_result` `budget_spent` with `opens_at`, when that View will fit |
| A smaller View then | Goes, since each is judged by its own size |
| Everything else of the connection | Goes on (`a_spent_day_stops_the_views_of_the_relay_and_nothing_else`) |
| Where the count lives | In hided's memory, so a phone that reconnects finds it as it was, and as numbers alone in `mobile-views.json` of the state folder, written each 4 MiB and when Hide stops, so a restart does too; a crash forgets less than 4 MiB |

The day is no window of its own because the relay's starts when the relay chooses and starts over when it restarts: with a fixed one, a share spent just before it ended and again just after would put 1.4 GiB in one of the relay's.
A View is judged once, before its first frame, so none is cut in the middle; phones that start one at the same moment can pass the share by one View each, at most 14 MiB as sent for each of the relay's four phones, inside the 324 MiB left.
The size is read from the content itself, so a View the day has no room for is still read on the computer.
A bundle from before the state shows it as a read that failed.

### Socket lifetime and client recovery

The first routing hello and device proof must complete within ten seconds of WebSocket establishment.
The binary expires admitted sockets after 90 seconds without incoming traffic; a library embedding may lower this idle timeout through `Limits` but cannot raise or disable it; clients keep them alive with a ping or an encrypted application heartbeat well before that deadline.
Each socket write has a five-second deadline, and its registration is released before a final close write is attempted.
A failed or expired write records `write_timeout` and attempts a `timeout` refusal with close code `1008`; it is not a cap event.
An exhausted shutdown deadline records `shutdown_timeout` without a cap field.
Every refusal half-closes TCP and discards at most `MAX_FRAME + 14` unread bytes within that same deadline.
If pipelined input fills that discard budget, the socket stays half-closed until the deadline so the peer can read the refusal before unread input causes a reset; no further input is retained or consumed.
Restart stops acceptance, closes admitted sockets with code `1012` (`restart`), clears every room and counter and drains or aborts all owned tasks within sixteen seconds; a push request still waiting on Apple ends unanswered with its socket.
An HTTP upgrade already in progress may instead see a failed upgrade or `timeout`; it must reconnect too.

| Close code | Meaning | Client action |
| --- | --- | --- |
| 1000 | Peer was closed | Discard its Noise session; reconnect only while the feature still wants it |
| 1008 | Admission, envelope, routing or timeout refusal | Read the preceding `refused.reason`; discard state and correct the cause before a fresh handshake |
| 1012 | Server restarting | Reconnect with jittered backoff and a new admission and Noise session |
| 1013 | A budget was crossed | Read `refused.reason`, show the limit state and retry with jittered backoff |

An EOF or failed upgrade also requires a fresh connection; the server retains no resumable session or queued message.
Clients own reconnect backoff and application intent deduplication; relay restart alone cannot prove an answer is applied once.

### Logs and deployment boundary

The binary writes JSON lines to stderr with only `event`, optional byte `size`, and optional `cap` name, one of the names in the Log `cap` column above (`hide-relay/src/event.rs`, `Cap`).
No line names a computer or a phone: not the room hash, an address, a key or a push token, so a log cannot tell which computer a line belongs to or link two lines to one computer.
The collector's own receive time dates each line, and `size` keeps the byte counts.
`peer_closed` includes the bytes received for forwarding; refusals name their category and cap, never a wire object or underlying exception.
Once an hour `forwarded_bytes` gives in `size` the envelope bytes queued to a recipient since the last such line, every room together and 0 for an idle hour, so the phone relay's traffic reads apart from the machine's total and from the device relay's.
It leaves out control messages, pushes, TLS and WebSocket overhead, and frames for a retired or refused peer.
A restart writes the part of the hour so far; a relay that is killed loses it.
No IP address, key, credential, URL, application payload or close reason supplied by a peer is logged.
A disconnected stderr collector does not panic connection tasks; deployment must monitor its collector too.
The relay itself retains no log files; deployment owns the stderr collector, seven-day retention and alerts on `cap_exceeded`, `server_failed` and missing health responses.
The collector (`deploy/relay/fluent-bit.conf`) sends on only the alert events, its own canary and `forwarded_bytes`, each with `event` alone, plus `cap` when it is one of those names and `size` on `forwarded_bytes`.
Those collection and alert settings are deployment work, not established by running the binary locally.
The public statement of what the relay sees, logs and keeps is `site/public/privacy.html`, section 3; a change to the log fields or the retention edits it in the same pull request.
Installing and operating the production relay, with its collector, retention and alerts, is owned by a private operations document.

TLS terminates at the deployment's reverse proxy.
By default IP budgets use the TCP peer and ignore all forwarding headers.
With `--trusted-proxy <IP>`, only that exact peer must supply one `X-Real-IP` value containing a single valid address; missing, duplicate, malformed or chained addresses are refused.
The proxy must overwrite this header with the real client address and must not append or pass through a caller's value.
IPv4-mapped IPv6 addresses are canonicalized for accounting; native IPv6 addresses share their /64 attempt budget and accounting entry.
Do not put multiple callers behind a proxy without this explicit trust setting: they would share the proxy IP's budget.
