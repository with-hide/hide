# Resident tick inventory

- Code: `hided/src/watch.rs`, `hided/src/login_item.rs`, `hided/src/mobile/mod.rs`, `hided/src/hook_request.rs`, `hide-core/src/fetch.rs`, `hide-host/src/git_watch.rs`, `hide-platform/src/watch.rs`
- Index: [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md)

This guide is kept as pieces under [docs/performance/resident-ticks/](resident-ticks/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/performance/resident-ticks.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Ticks of sessions, agents and the coordinator](resident-ticks/core-sessions.md) | `hide-core/src/session_sync.rs`, `hide-core/src/session_sync/`, `hide-core/src/labels/`, `hided/src/hook_request.rs` |
| [Git, terminals, Project Memory and links](resident-ticks/git-terminals-memory.md) | `hide-core/src/fetch.rs`, `hide-host/src/git_watch.rs`, `hide-platform/src/watch.rs`, `hide-node/src/terminal/`, `hide-core/src/links/` |
| [Daemon, phone, desktop and GitHub](resident-ticks/daemon-phone-desktop.md) | `hided/src/watch.rs`, `hided/src/login_item.rs`, `hided/src/mobile/mod.rs`, `desktop/src/main/host.ts`, `hide-core/src/github_poll.rs` |

## Resident ticks, timers and watchers

Moved to [Ticks of sessions, agents and the coordinator](resident-ticks/core-sessions.md#resident-ticks-timers-and-watchers).

### Sessions, agents and the coordinator

Moved to [Ticks of sessions, agents and the coordinator](resident-ticks/core-sessions.md#sessions-agents-and-the-coordinator).

### Git and fetch

Moved to [Git, terminals, Project Memory and links](resident-ticks/git-terminals-memory.md#git-and-fetch).

### Terminals

Moved to [Git, terminals, Project Memory and links](resident-ticks/git-terminals-memory.md#terminals).

### Project Memory, missions and links

Moved to [Git, terminals, Project Memory and links](resident-ticks/git-terminals-memory.md#project-memory-missions-and-links).

### Daemon watches, node links and login

Moved to [Daemon, phone, desktop and GitHub](resident-ticks/daemon-phone-desktop.md#daemon-watches-node-links-and-login).

### Phone and desktop

Moved to [Daemon, phone, desktop and GitHub](resident-ticks/daemon-phone-desktop.md#phone-and-desktop).

### GitHub and the web clock

Moved to [Daemon, phone, desktop and GitHub](resident-ticks/daemon-phone-desktop.md#github-and-the-web-clock).

### Notes beside the ledger

Moved to [Daemon, phone, desktop and GitHub](resident-ticks/daemon-phone-desktop.md#notes-beside-the-ledger).
