# Mobile relay wire contract

`hide-relay-protocol` owns the routing messages, bounded binary envelope, Noise sessions and QR v2 format.
The Rust library and its WebAssembly build execute the same implementation.
It starts no sockets, timers, workers or persistence and makes no phone admission decision.
The mobile transport and phone loader integrate this library separately.
hided carries each session on one of two roads: the relay, or its direct door over Tailscale (`hided/src/mobile/direct.rs`), which speaks the phone half of the routing messages below, so the phone's Noise session and everything in it are the same on both ([0059, The direct road](adr/0059-mobile-companion/transport-and-app.md#the-direct-road)).

This guide is kept as pieces under [docs/relay-protocol/](relay-protocol/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/RELAY_PROTOCOL.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Device admission, routing and the server's limits](relay-protocol/routing.md) | `hide-relay-protocol/src/admission.rs`, `hide-relay/src/server.rs`, `hide-relay/src/state.rs`, `hide-relay/src/limits.rs`, `hide-relay/src/event.rs`, `hided/src/mobile/pace.rs`, `hided/src/mobile/look_budget.rs`, `web/src/mobile/acks.ts` |
| [The push relay](relay-protocol/push.md) | `hide-relay/src/apns.rs`, `hide-relay/src/fcm.rs`, `hide-relay/src/limits.rs` |
| [Encrypted sessions, files and the pairing QR](relay-protocol/sessions.md) | `hide-relay-protocol/src/noise.rs`, `hide-relay-protocol/src/frame.rs`, `hide-relay-protocol/src/qr.rs`, `hided/src/mobile/phone.rs` |
| [Bot connections from another computer](relay-protocol/bot-connections.md) | `hide-relay-protocol/src/bot.rs`, `hided/src/mobile/bot_relay.rs`, `hided/src/bot_relay_cli.rs`, `hided/src/access_cli.rs`, `hided/src/desk_talk.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs` |
| [Building the protocol and proving it](relay-protocol/build-and-evidence.md) | `hide-relay-protocol/`, `scripts/check-relay-protocol.sh`, `.github/workflows/relay-protocol.yml` |

## Device admission and routing

Moved to [Device admission, routing and the server's limits](relay-protocol/routing.md#device-admission-and-routing).

### Which side detects an attack

Moved to [Device admission, routing and the server's limits](relay-protocol/routing.md#which-side-detects-an-attack).

### Server budgets and refusals

Moved to [Device admission, routing and the server's limits](relay-protocol/routing.md#server-budgets-and-refusals).

### Socket lifetime and client recovery

Moved to [Device admission, routing and the server's limits](relay-protocol/routing.md#socket-lifetime-and-client-recovery).

### Logs and deployment boundary

Moved to [Device admission, routing and the server's limits](relay-protocol/routing.md#logs-and-deployment-boundary).

## Push relay

Moved to [The push relay](relay-protocol/push.md#push-relay).

### Messages

Moved to [The push relay](relay-protocol/push.md#messages).

### Budgets

Moved to [The push relay](relay-protocol/push.md#budgets).

### Apple's answers

Moved to [The push relay](relay-protocol/push.md#apples-answers).

### Google's answers

Moved to [The push relay](relay-protocol/push.md#googles-answers).

### The notification body

Moved to [The push relay](relay-protocol/push.md#the-notification-body).

### Registration on the phone protocol

Moved to [The push relay](relay-protocol/push.md#registration-on-the-phone-protocol).

### Notification taps and older reply clients

Moved to [The push relay](relay-protocol/push.md#notification-taps-and-older-reply-clients).

### Compatibility and deploy order

Moved to [The push relay](relay-protocol/push.md#compatibility-and-deploy-order).

### The keys on the relay host

Moved to [The push relay](relay-protocol/push.md#the-keys-on-the-relay-host).

## Files a phone attaches

Moved to [Encrypted sessions, files and the pairing QR](relay-protocol/sessions.md#files-a-phone-attaches).

## Encrypted frames and messages

Moved to [Encrypted sessions, files and the pairing QR](relay-protocol/sessions.md#encrypted-frames-and-messages).

## QR v2

Moved to [Encrypted sessions, files and the pairing QR](relay-protocol/sessions.md#qr-v2).

## Bot connections

Moved to [Bot connections from another computer](relay-protocol/bot-connections.md#bot-connections).

### Bot invite code

Moved to [Bot connections from another computer](relay-protocol/bot-connections.md#bot-invite-code).

### Application messages inside Noise

Moved to [Bot connections from another computer](relay-protocol/bot-connections.md#application-messages-inside-noise).

## Build and evidence

Moved to [Building the protocol and proving it](relay-protocol/build-and-evidence.md#build-and-evidence).
