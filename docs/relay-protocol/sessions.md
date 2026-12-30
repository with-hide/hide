# Encrypted sessions, files and the pairing QR

- Code: `hide-relay-protocol/src/noise.rs`, `hide-relay-protocol/src/frame.rs`, `hide-relay-protocol/src/qr.rs`, `hided/src/mobile/phone.rs`, `hided/src/mobile/uploads.rs`, `hided/src/mobile/dictation.rs`
- Index: [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md)

## Files a phone attaches

A reply's files, a start's and a bot post's travel in the phone's own application messages, inside the same Noise session and the same relay budgets as every other phone frame; the relay sees only envelopes and has no message of its own for them.
`hided/src/mobile/uploads.rs` owns the frames and their numbers, and `web/src/mobile/uploads.ts` mirrors them.
A phone offers files only to a computer whose `hello` carries `attachments: true`; an older computer never sees these frames, and an older phone bundle ignores the field, so `PHONE_PROTOCOL` stays 5.

| Frame | Fields | Answer |
| --- | --- | --- |
| `attach_begin` | `stage`, a UUID the phone makes; `name`; `size`, at most 10 MiB (`FILE_BYTES`) | `attach_ack {stage, begun: true}` |
| `attach_chunk` | `stage`; `seq`, counted from 0; `data`, the base64 of at most 12,000 bytes (`CHUNK`) | `attach_ack {stage, seq}` once the bytes are on disk |
| `attach_end` | `stage` | `attach_ack {stage, done: true}` once the stage's bytes match its `size` |
| `attach_cancel` | `stage` | `attach_ack {stage, cancelled: true}` once the stage and its file are dropped |

Every upload frame is answered exactly once; a refusal is `attach_ack {stage, failed}` with the store's reason (`too_large`, `too_many_files`, `batch_too_large`, `staging_full`, `size_mismatch`, `invalid_request` and the store's others); a frame that names no stage of the phone's shape is refused as a request is, with no `attach_ack`.
The stages a reply attaches go in its `input` as `stages`, at most eight and each once, beside its `text` (which may be empty), and a Hide Bot post's in its `bot_thread` `send` the same way to a computer whose `hello` carries `sent_files: true`, and a start's in its `start_agent` to a target whose `start_catalog` row says `files: true`; hided commits them from the store when the reply is written or the start leaves for the core, and answers `attachment_lost` for a stage the store no longer holds, which the phone uploads again under a new stage before it sends again.

Pacing keeps every hop inside its cap without a new limit:

- A chunk frame is at most 16,128 bytes of JSON (12,000 bytes as 16,000 of base64 and 128 for the rest), under the 16 KiB phone message hided reads (`phone::MAX_FRAME`), and so one envelope.
- The phone keeps at most four upload frames (`WINDOW`) out that hided has not answered, of every kind and whichever file they name, half the eight frames hided takes from one phone before it reads them (`relay::INBOUND_QUEUE`), so a ping, a request and the phone's `ack`s, sent one for a burst ([Who paces what](routing.md#who-paces-what)), fit beside them (with a dictation's two frames beside an upload they may not); a cancel waits for a place like any other frame, and the next file begins only once there is one, so a cancel never opens a second window beside the frames still out.
- Four frames are about 64 KiB in the phone's socket, far under the 1 MiB the phone's relay socket buffers before it refuses a send (`send_limit`, `web/src/mobile/relaySocket.ts`).
- Every chunk is charged to the room's 1 GiB a day as any frame is; when it is spent the relay closes the phone with `daily_limit`, the phone marks every file not yet in as failed with one line that says the day's budget is used up, and it does not retry.

One file uploads at a time, in the order it was picked.
A lost connection releases the stages still on their way, as a desktop window's are released (`Attachments::release`), so after the phone is back it uploads those again under new stages, those of a message that waits for the link too.
A stage the phone had finished stays on the computer for ten minutes from the loss (`LEFT_KEPT`), within the staging caps, where what a phone left goes before any file that is held: the phone names it again with the same `attach_begin`, and hided answers `attach_ack {stage, done: true}` when it holds that stage from that phone with that name and size, so no byte of it crosses again (`Attachments::begin_phone`).
The phone sends no chunk of such a stage until the answer: `begun` (a computer that no longer holds it, or one before this) uploads it as a new file, and `failed` uploads it under a new stage.
Three links lost in a row under an upload, with no file up whole in between, stop the uploads (`MAX_CUTS` in `web/src/mobile/uploads.ts`), so a link that cannot carry a file does not spend the room's day on it; a file whose upload stopped or failed waits for a press on it.

## The sound a phone dictates

A phone's dictation travels the same way ([voice-input.md, Who writes the words](../ui-behavior/voice-input.md#who-writes-the-words)): 16 kHz mono 16-bit samples inside the Noise session, which the relay cannot read.
`hided/src/mobile/dictation.rs` owns the frames and their numbers, and `web/src/mobile/computerVoice.ts` mirrors them.
A phone sends them only to a computer whose `hello` carries `dictation: true`, so `PHONE_PROTOCOL` stays 5.

| Frame | Fields | Answer |
| --- | --- | --- |
| `voice_model_warm` | none | none; a downloaded model is loaded |
| `voice_start` | `session`, an id the phone makes | `voice_started {session}`, or `voice_error {session, reason}` (`busy`, `model_missing`, `cpu_unsupported`, `model_failed`) |
| `voice_audio` | `session`; `seq`, counted from 0; `data`, the base64 of at most 12,000 bytes (`CHUNK`) | `voice_taken {session, seq}` once the engine has it |
| `voice_stop` | `session` | the phrases left, then `voice_final {session, text, capped}` |
| `voice_cancel` | `session` | none |

`voice_phrase {session, index, text, start_ms, end_ms}` comes after each pause, and a failure on the way ends the session with `voice_error`.
The phone keeps at most two `voice_audio` frames (`WINDOW`) unanswered, beside an upload's four still under the eight hided takes from one phone; what a stalled link held goes on joined into full frames.
Speech is about 32 KB a second, 43 KB as sent, so an hour of it takes about 150 MB of the room's 1 GiB a day.

## Encrypted frames and messages

Every binary WebSocket message is exactly one envelope: wire version u8 (1), kind u8 (1 handshake, 2 transport), connection u32 big-endian, then Noise bytes.
The total envelope limit is 65536 bytes, including its six-byte header.
Noise's own limits are 65535 ciphertext bytes and 65519 plaintext bytes, but the relay envelope makes this contract's usable limits 65530 and 65514 respectively.
The parser rejects unknown versions/kinds, zero connections, short payloads and oversized frames before decryption.

The protocol is exactly `Noise_NK_25519_ChaChaPoly_BLAKE2b` using locked `snow` 0.10.0 on native and WASM targets.
The prologue is ASCII `hide-mobile-relay/v1` followed by NUL and the connection's four-byte big-endian number.
The phone initiates with the QR's raw X25519 public key and hided responds with a matching `NoiseKeypair`, generated fresh or restored explicitly with `NoiseKeypair::from_secret`.
Its fields are private and `Session::responder` cannot accept an Ed25519 seed directly.
Each handshake message has exactly 48 Noise bytes, with an empty application payload: no credential, pairing code or user data travels in a handshake.
Only the responder is authenticated by NK; hided must check the existing phone credential or one-time pairing code in the first decrypted application message before accepting requests.
Ephemeral keys are random on every new session; deterministic ephemerals exist only inside the published-vector test.

`Session::send_message(bytes)` returns ordered envelopes, and `recv_message(frame, monotonic_ms)` returns a complete message or `None` while it is incomplete.
The maximum serialized application message is `noise::MAX_MESSAGE`, 256 KiB.
Inside each encrypted plaintext is an eight-byte chunk header: total message length u32 big-endian and byte offset u32 big-endian.
All but the final chunk fill the remaining 65506 bytes; an empty message is one header-only chunk.
Send all returned envelopes in order and never interleave messages in one direction.
The relay holds eight envelopes for a phone and refuses it at the ninth, so each sender paces its own direction: hided sends a phone only as far as the phone's `ack` makes room, or for an older phone a View's chunks only as far as its `look_ack` does ([Who paces what](routing.md#who-paces-what)), and a phone sends its upload frames only as far as hided's `attach_ack` does (Files a phone attaches, above).
Only one incomplete receive message exists per session, capped at 256 KiB, and its ten-second deadline starts with its first chunk and never moves on progress.
The socket owner calls `check_timeout(monotonic_ms)` from its timer even when no further frames arrive, using the same monotonic clock as `recv_message` (WASM takes bigint milliseconds).
A missing middle frame fails Noise's next ordered nonce; a missing final frame fails the timer.
Oversize, wrong connection/kind, malformed chunk, backwards clock, timeout, replay, out-of-order data or authentication failure permanently closes the session; callers close the associated socket and discard the object.
Never retry an operation on that session or reset its nonce.
Raw frame encryption is crate-private; callers have only the application-message path.

Work is linear in bytes, with one encryption/decryption per frame and at most five frames for a maximum message.
There is no fan-out, background task or retained send queue in the library.
Raw private-key buffers and incomplete plaintext buffers use zeroizing storage; this is not a claim that all internal library or JavaScript engine copies are erased.
The browser ABI exposes only the initiator, empty handshake, application-message send/receive/timeout/close, QR decoding, control-message validation and connection routing ID.
The implementation has conformance tests, not an independent cryptographic audit.

## QR v2

The only accepted URL is `https://app.withhide.dev/#pair=<base64url JSON>` with no query string or alternative origin/path.
The JSON is `{v:2, name, device_key, noise_key, room, code}`: both public keys are raw 32-byte base64url values, and the one-time code is 16 random bytes in the same encoding.
The display name, Ed25519 public key, X25519 public key, room and code all appear after `#`, so an HTTP request contains none of them.
`name` is nonblank UTF-8 plain text of at most 128 bytes, with control characters rejected; the phone renders it through an escaped text binding or `textContent`, never `innerHTML`, before connecting.
The decoder caps the URL at 1024 bytes, validates lengths/version/room derivation and rejects a zero Noise public key.
Pairing-code generation, expiry and single consumption remain hided's phone-admission responsibility.
The phone loader must clear the fragment after parsing and must never log or persist the full URL or decoded code.
The relay never receives the QR, code or encrypted phone credential in a routing control message.
The iOS app takes the same URL in two ways and both go through the same decoder: its own camera scan (`HideScanner`), and a universal link, since `app.withhide.dev` is an associated domain of the app (the `apple-app-site-association` file the hosted phone site serves matches `/` with the fragment `pair=*`).
The Android app takes it the same two ways: Google's code scanner, and an App Link, since its intent filter claims `https://app.withhide.dev/` with `autoVerify` and the `assetlinks.json` file the hosted phone site serves names the package and the certificate Google Play signs it with.
`hide-relay-protocol/tests/fixtures/pairing-qr.json` is the URL a computer draws for the longest name it puts in one, made from this section without Hide's code: the encoder makes it byte for byte (`tests/it/qr.rs`), the iOS scanner gives it back whole (`QRScannerTests`), and either app's scan, a link that opened the app and the browser's camera all reach the same pairing from it (`web/src/mobile/scanInApp.test.ts`).
A code either scanner reads that is not this URL closes the scanner and never reaches the page: native code rejects it with only which kind it is, `old_hide_qr` for the v1 QR an older Mac showed on Tailscale (`https://<host>/m/#pair=<base64url>`) and `not_hide_qr` for anything else (`PairLink.refusal`), and the page says so; the browser's own camera tells them apart by the same rule (`readScanned`).
Each app registers no custom URL scheme, so no other app can hand it a pairing link; a link it is given is held in memory for one minute, handed to the page once, and shown to the person, who presses Connect, so it never pairs a phone without a tap.
Whether iOS passes the fragment of a universal link to the app is a platform behavior to confirm on a device with the deployed association file; the simulator run in this repository cannot show it.
