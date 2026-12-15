# Building the protocol and proving it

- Code: `hide-relay-protocol/`, `scripts/check-relay-protocol.sh`, `.github/workflows/relay-protocol.yml`
- Index: [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md)

## Build and evidence

[BUILD.md](../BUILD.md#the-hosted-phone-release) owns the hosted phone release: main CI uploads the matching `/p/<phone_protocol>/` before desktop release preparation, keeps every older protocol bundle and stops the release on upload or production-check failure.
The relay's `phone_protocol` is only a routing hint for selecting that bundle; it grants no credential and does not bypass the Noise handshake or hided's phone admission.
The hosted app loads no external scripts or analytics, and its production CSP permits connections only to its own origin, the relay and a computer's direct door (`wss://*.ts.net:47443`), which only the current bundle's policy names, a retained older one keeping the policy it was built with.
The relay forwards encrypted content without reading it; the phone-site build and its host remain trusted endpoints because the browser executes that site's code.

[BUILD.md](../BUILD.md#mobile-relay-webassembly) owns the reproducible source build and browser import.
`bash scripts/check-relay-protocol.sh` runs the official cacophony NK vector through native Rust and WASM, the same malformed/replay/limit/QR tests on both targets, and a TypeScript-driven native-to-WASM exchange in both directions, including a 256 KiB message.
`tests/fixtures/README.md` pins the upstream vector source and checksum; the fixture's public deterministic secrets must never be used in production.
The vector's nonempty handshake payload/prologue belongs only to the direct conformance test, while application sessions enforce the fixed prologue and empty handshake above.
The `relay-protocol` CI lane runs the native and WASM contract on Linux, Windows and macOS according to the repository's macOS lane selection policy.
