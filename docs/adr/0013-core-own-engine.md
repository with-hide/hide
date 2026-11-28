# 0013. The core's own engine

- Status: Accepted
- Date: 2026-11-01
- Code: `hide-core/src/engine/own/`, `hide-node/src/terminal/engine_panes.rs`, `hide-node-link/src/holders.rs`

This guide is kept as pieces under [docs/adr/0013-core-own-engine/](0013-core-own-engine/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0013-core-own-engine.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [The own engine's topology, saves and lifetime](0013-core-own-engine/own-engine.md) | `hide-core/src/engine/own/`, `hide-node/src/terminal/engine_panes.rs`, `hide-node-link/src/holders.rs` |
| [Devices on the own engine](0013-core-own-engine/devices.md) | `hide-core/src/runtime/own_devices.rs` |
| [Agents on the own engine](0013-core-own-engine/agents.md) | `hide-core/src/engine/own/agents.rs`, `hide-core/src/engine/own/restore.rs` |
| [Importing a session into the core's own engine](0013-core-own-engine/session-import.md) | `hide-core/src/engine/own/herdr_session.rs` |

## Decision

Moved to [The own engine's topology, saves and lifetime](0013-core-own-engine/own-engine.md#decision).

### The core's own engine

Moved to [The own engine's topology, saves and lifetime](0013-core-own-engine/own-engine.md#the-cores-own-engine).

#### A device on the core's own engine

Moved to [Devices on the own engine](0013-core-own-engine/devices.md#a-device-on-the-cores-own-engine).

#### Agents on the core's own engine

Moved to [Agents on the own engine](0013-core-own-engine/agents.md#agents-on-the-cores-own-engine).

#### Importing a Herdr session into the core's own engine

Moved to [Importing a session into the core's own engine](0013-core-own-engine/session-import.md#importing-a-herdr-session-into-the-cores-own-engine).
