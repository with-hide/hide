# 0005. The platform layer

- Status: Accepted
- Date: 2026-10-02
- Code: `hide-platform/`, `desktop/scripts/app-identity.mjs`

This guide is kept as pieces under [docs/adr/0005-platform-layer/](0005-platform-layer/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0005-platform-layer.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [The platform layer and its local stream](0005-platform-layer/local-stream.md) | `hide-platform/src/lib.rs`, `hide-platform/src/ipc.rs`, `hide-platform/src/sockets.rs`, `hide-platform/src/memory.rs`, `hide-platform/src/power.rs` |
| [Processes](0005-platform-layer/processes.md) | `hide-platform/src/process.rs`, `hide-platform/src/process/`, `hide-platform/src/windows_process.rs` |
| [Files and watching folders](0005-platform-layer/files-and-watching.md) | `hide-platform/src/fs/`, `hide-platform/src/watch.rs`, `hide-host/src/git_watch.rs` |
| [The account, paths and system services](0005-platform-layer/host-paths-and-services.md) | `hide-platform/src/host.rs`, `hide-platform/src/host/`, `hide-platform/src/programs.rs`, `hide-platform/src/listeners.rs`, `hide-platform/src/path.rs`, `hide-platform/src/user_agents/`, `hide-platform/src/firewall.rs`, `hide-platform/src/stdio.rs`, `hide-platform/src/wsl.rs`, `hide-platform/src/privacy.rs` |

## Decision

Moved to [The platform layer and its local stream](0005-platform-layer/local-stream.md#decision).

### The platform layer

Moved to [The platform layer and its local stream](0005-platform-layer/local-stream.md#the-platform-layer).

#### The local stream (ipc)

Moved to [The platform layer and its local stream](0005-platform-layer/local-stream.md#the-local-stream-ipc).

#### Processes (process)

Moved to [Processes](0005-platform-layer/processes.md#processes-process).

#### Files (fs)

Moved to [Files and watching folders](0005-platform-layer/files-and-watching.md#files-fs).

#### Watching folders (watch)

Moved to [Files and watching folders](0005-platform-layer/files-and-watching.md#watching-folders-watch).

#### The account and its programs (host)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#the-account-and-its-programs-host).

#### Paths between machines (path)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#paths-between-machines-path).

#### Login agents (user_agents)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#login-agents-user_agents).

#### Firewall rules (firewall)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#firewall-rules-firewall).

#### Quiet exit on a closed output (stdio)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#quiet-exit-on-a-closed-output-stdio).

#### WSL distributions (wsl)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#wsl-distributions-wsl).

#### Consent on macOS (privacy)

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#consent-on-macos-privacy).

#### Tests

Moved to [The account, paths and system services](0005-platform-layer/host-paths-and-services.md#tests).
