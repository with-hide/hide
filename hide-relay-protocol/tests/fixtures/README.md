# Noise vector provenance

`cacophony-nk.json` is the `Noise_NK_25519_ChaChaPoly_BLAKE2b` entry from [snow's cacophony vectors](https://github.com/mcginty/snow/blob/2fcd3e2dbe3f4a455df5614538aa589c5854062b/tests/vectors/cacophony.txt).
The file SHA-256 is `d5280968f1e4eafb3ece893e678c987f2c9aa6d3e146ffe0fdf6dde2e4bdad75`.
These are public test secrets, not credentials.
The test sends the vector's nonempty handshake payloads through snow directly; the product session API deliberately permits only empty handshake payloads and fixes its own prologue.
The suite checks both handshakes, the handshake hash and four alternating transport messages on native Rust and WASM.

# Pairing QR

`pairing-qr.json` is the QR a computer draws for a 128-byte name with a quote and a backslash, the longest name it puts in one: the device key from the seed of 32 bytes `0x07`, the Noise key of 32 bytes `0x09`, the code of 16 bytes `0x11`, encoded as [RELAY_PROTOCOL.md](../../../docs/RELAY_PROTOCOL.md) says (compact JSON in field order, base64url without padding) by a script that uses no Hide code.
These are public test values, not credentials.
`tests/it/qr.rs` checks that the computer's encoder makes this link byte for byte, and `web/src/mobile/scanInApp.test.ts` gives the same link to the phone's scanners and its link path.

# Bot relay

`bot-relay.json` pins the copyable bot invite (`hb1-<base64url JSON>`) and every bot Noise application message (`join`, `list`, `send`, `read`, `reply`, `status`, `leave` and the `answer`, `error` and `refused` responses) from [RELAY_PROTOCOL.md](../../../docs/RELAY_PROTOCOL.md), Bot connections, using the same public test keys and 16-byte code (`0x11` repeated 16 times) as `pairing-qr.json` and the public test key `a1` repeated 32 times.
These are public test values, not credentials.
`tests/it/bot.rs` checks that the encoder and decoder match every entry byte for byte.
