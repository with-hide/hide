# Mobile relay protocol gate

- Code: `hide-relay-protocol/`, `hide-relay/`, `scripts/check-relay-protocol.sh`
- Index: [TESTING.md](../TESTING.md)

## Mobile relay protocol

`bash scripts/check-relay-protocol.sh` is the native/WASM interoperability gate, described in [RELAY_PROTOCOL.md](../RELAY_PROTOCOL.md#build-and-evidence).
Its single Rust integration binary and one private malformed-chunk unit test run under native cargo and `wasm-bindgen-test-runner`, including the pinned official cacophony NK vector and fatal-error/fragment-only QR cases.
The TypeScript test uses the production WASM bindings against a native Rust stdio peer, verifies both directions through a 256 KiB serialized message and owns the peer through success, failure and worker exit.
The peer accepts at most eight bounded lines, starts no children and exits on stdin EOF; a 30-second guard detects a hang, never schedules expected ordering.
The `relay-protocol` lane runs on Linux and Windows and includes macOS when the PR plan requests macOS coverage; main's full plan includes it.
Crate changes and its build/check scripts select this lane, while general build definitions and lockfiles retain full coverage.
Each job restores the workspace dependency set through the shared Rust cache action without saving; WASM and binding-tool build outputs are outside that native dependency cache.
Its three platform jobs account for the increase in the maximum job count above.

The same lane runs `hide-relay`'s one integration binary through nextest on all three systems for a server change, then checks its Clippy targets.
The server journeys use real loopback HTTP/WebSocket connections, real challenge proofs and real endpoint Noise sessions; no relay handler or owned collaborator is mocked.
They cover multiple phones and both directions, all five required caps, bounded accounting records, rejected signatures and expired/replayed admission, invalid routing, endpoint-detected ciphertext tamper/replay, log allowlisting and full server restart.
A monotonic test clock moves rate and daily windows to their exact boundaries without sleeps; limits may be lowered through the service's embedding API, never raised above production.
The service's caller owns its listener, task and shutdown signal; test guards abort that task on failure, and its task set owns every accepted socket.

The relay's opt-in `production_capacity_keeps_384_rooms_live_and_refuses_only_socket_1537` load case fills all 1,536 production slots with 384 devices and 1,152 real Noise sessions, exchanges 72 MiB in one burst and checks that every socket receives restart.
Run `bash scripts/verify-cargo.sh test-scoped -p hide-relay --test it production_capacity -- --ignored` on a host with at least 3,200 available file descriptors for the client and server ends.
It is excluded from ordinary CI because the test host's descriptor budget includes both ends; the regular caller tests exercise each cap with lowered service limits on all three systems.
Record the host, elapsed time and outcome outside the repository; this finite loopback workload is not an internet throughput or latency guarantee.
