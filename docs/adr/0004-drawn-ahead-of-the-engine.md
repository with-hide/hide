# 0004. Drawn ahead of the engine

- Status: Accepted
- Date: 2026-11-11
- Code: `hide-core/src/runtime/drawn_ahead.rs`, `hide-core/src/runtime/pane_prediction.rs`, `hided/src/pane_sizes.rs`, `hide-node/src/terminal/input.rs`, `web/src/keyTarget.ts`

This guide is kept as pieces under [docs/adr/0004-drawn-ahead-of-the-engine/](0004-drawn-ahead-of-the-engine/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0004-drawn-ahead-of-the-engine.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Layout, grid and input drawn ahead](0004-drawn-ahead-of-the-engine/drawn-ahead.md) | `hide-core/src/runtime/drawn_ahead.rs`, `hide-core/src/runtime/pane_prediction.rs`, `hided/src/pane_sizes.rs`, `hide-node/src/terminal/input.rs`, `web/src/keyTarget.ts` |
| [Agent state and starting an agent](0004-drawn-ahead-of-the-engine/agent-state-and-starts.md) | `hide-core/src/agent_state/`, `hide-core/src/agent_start.rs`, `hide-core/src/checkout_start.rs`, `hide-core/src/runtime/group_starts.rs`, `hide-core/src/runtime/session_state.rs` |
| [Waiting for the shell and removing a worktree](0004-drawn-ahead-of-the-engine/shell-wait-and-worktree-removal.md) | `hide-core/src/engine/own/starts.rs`, `hide-core/src/engine/own/shell_line.rs`, `hide-node/src/terminal/engine_panes.rs`, `hide-core/src/worktrees.rs`, `hide-host/src/worktrees.rs` |

## Decision

Moved to [Layout, grid and input drawn ahead](0004-drawn-ahead-of-the-engine/drawn-ahead.md#decision).

### Drawn ahead of the engine

Moved to [Layout, grid and input drawn ahead](0004-drawn-ahead-of-the-engine/drawn-ahead.md#drawn-ahead-of-the-engine).

#### Ownership and agent state

Moved to [Agent state and starting an agent](0004-drawn-ahead-of-the-engine/agent-state-and-starts.md#ownership-and-agent-state).

#### Starting an agent

Moved to [Agent state and starting an agent](0004-drawn-ahead-of-the-engine/agent-state-and-starts.md#starting-an-agent).

#### Waiting for the shell before a start

Moved to [Waiting for the shell and removing a worktree](0004-drawn-ahead-of-the-engine/shell-wait-and-worktree-removal.md#waiting-for-the-shell-before-a-start).

#### Removing a worktree

Moved to [Waiting for the shell and removing a worktree](0004-drawn-ahead-of-the-engine/shell-wait-and-worktree-removal.md#removing-a-worktree).
