# Agent delivery and inactivity watches

Hide's core owns agent registration, spawning and lineage, the single mailbox and inactivity watches for local and connected device agents.
This guide is the public operating contract.
Approved implementation contracts and run state stay in the private local harness.
Human Inbox UI, relay/escalate commands, authority proof and automatic draft clearing remain follow-up work.
Derived UI escalation is separate: the core maps the existing delivery and watch facts to the six causes in [status-model.md](status-model.md#task-identity), without changing delivery clocks, retries, authority or the mailbox protocol.

This guide is kept as pieces under [docs/delivery/](delivery/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/delivery.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Delivery commands, caller identity and the letter contract](delivery/commands.md) | `hided/src/cli_contract.rs`, `hide-core/src/runtime/delivery.rs`, `hide-core/src/runtime/in_background.rs`, `hide-core/src/delivery/mailbox.rs`, `hide-core/src/delivery/answer.rs`, `hide-core/src/runtime/tests/mission_letters.rs`, `hide-shell/src/retired.rs`, `hided/assets/guide.md` |
| [Safe intake and the held letter](delivery/intake.md) | `hide-core/src/runtime/delivery.rs`, `hide-core/src/delivery/doorbell.rs`, `hide-core/src/delivery/composer.rs`, `hide-agent-adapter/src/composer.rs`, `hide-core/src/session_sync/coordinator.rs`, `hide-core/src/runtime/held_letters.rs` |
| [Delivering letters to a working agent](delivery/letters-while-working.md) | `hide-core/src/delivery/doorbell.rs`, `hide-core/src/delivery/worker.rs`, `hide-core/src/delivery/mailbox.rs`, `hide-core/src/delivery/ledger.rs`, `hide-agent-hooks/src/turn_letters.rs`, `hide-agent-hooks/src/owed.rs`, `hide-agent-hooks/src/delivery.rs`, `hide-node/src/terminal/input.rs` |
| [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md) | `hide-session/src/bell_line.rs`, `hide-core/src/delivery/bell.rs`, `hide-core/src/delivery/composer.rs`, `hide-agent-adapter/src/composer.rs`, `hide-core/src/runtime/leftover.rs`, `hide-core/src/operator_input.rs`, `hide-core/src/composer_checks.rs`, `hide-core/src/runtime/held_letters.rs`, `hide-agent-adapter/agents/codex.toml` |
| [The input ladder and input an agent did not take](delivery/input-ladder.md) | `hide-core/src/delivery/ladder.rs`, `hide-core/src/delivery/typed.rs`, `hide-core/src/runtime/typed_input.rs`, `hide-core/src/runtime/blocked_children.rs`, `hide-core/src/agent_state/escalation.rs`, `hide-core/src/coordination/executor.rs` |
| [Notices, persistence and watches](delivery/notices-persistence-watch.md) | `hide-core/src/runtime/status_cells.rs`, `hide-core/src/delivery/store.rs`, `hide-core/src/delivery/ledger.rs`, `hide-core/src/delivery/watch.rs`, `hide-core/src/delivery/worker.rs` |
| [Code-owned identities, View feedback and names](delivery/identities-and-views.md) | `hide-core/src/coordination/human_turn.rs`, `hide-core/src/access.rs`, `hided/src/access.rs`, `hide-core/src/runtime/desk/opens.rs`, `hided/src/pane_auth.rs`, `hided/src/desk_host.rs`, `contracts/delivery-envelope.json` |
| [Registering and spawning an agent](delivery/registration.md) | `hide-core/src/coordination/mod.rs`, `hide-core/src/coordination/executor.rs`, `hide-core/src/coordination/end.rs`, `hide-core/src/runtime/agent_show.rs`, `hide-kit/src/panes/reservation.rs` |
| [When a registration ends, and what continues it](delivery/registration-end.md) | `hide-core/src/coordination/mod.rs`, `hide-core/src/coordination/room.rs`, `hide-core/src/runtime/closed_registrations.rs`, `hide-core/src/runtime/delivery.rs`, `hide-core/src/session_sync/projection.rs` |
| [Whether a spawn's agent has Hide's hook](delivery/start-hook.md) | `hide-core/src/runtime/start_hook.rs`, `hide-core/src/coordination/executor.rs`, `hide-kit/src/lib.rs`, `hide-kit/src/record.rs` |
| [Pane commands, worktree removal and verification](delivery/pane-commands.md) | `hide-core/src/pane_command.rs`, `hide-core/src/runtime/pane_command.rs`, `hide-core/src/worktree_command.rs`, `hide-core/src/coordination/identity_wait.rs`, `hided/src/pane_cli.rs` |
| [What runs now and another machine's agents](delivery/ps-and-machines.md) | `hide-core/src/runtime/ps.rs`, `hide-node-link/src/address.rs`, `hide-core/src/runtime/mission_report.rs`, `hided/src/peer_core.rs`, `hided/tests/it/pairing/core_letters.rs` |

## Commands and caller identity

Moved to [Delivery commands, caller identity and the letter contract](delivery/commands.md#commands-and-caller-identity).

### Who may read a letter

Moved to [Delivery commands, caller identity and the letter contract](delivery/commands.md#who-may-read-a-letter).

### The contract a calling tool checks

Moved to [Delivery commands, caller identity and the letter contract](delivery/commands.md#the-contract-a-calling-tool-checks).

## Safe intake and manual fallback

Moved to [Safe intake and the held letter](delivery/intake.md#safe-intake-and-manual-fallback).

#### A screen that must read as agy's empty prompt

Moved to [Safe intake and the held letter](delivery/intake.md#a-screen-that-must-read-as-agys-empty-prompt).

### Letters while the agent works

Moved to [Delivering letters to a working agent](delivery/letters-while-working.md#letters-while-the-agent-works).

#### A confirmation that missed its hook

Moved to [Delivering letters to a working agent](delivery/letters-while-working.md#a-confirmation-that-missed-its-hook).

#### One bundle per handover

Moved to [Delivering letters to a working agent](delivery/letters-while-working.md#one-bundle-per-handover).

### Forced letters

Moved to [Safe intake and the held letter](delivery/intake.md#forced-letters).

### The bell line

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#the-bell-line).

### Recognizing the bell

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#recognizing-the-bell).

### Reading the composer

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#reading-the-composer).

#### Catching an agent's screen change

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#catching-an-agents-screen-change).

#### Words left in the terminal's input

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#words-left-in-the-terminals-input).

### Delivering a held letter now

Moved to [Safe intake and the held letter](delivery/intake.md#delivering-a-held-letter-now).

### A menu the engine reads as a stop

Moved to [The bell line, the composer and the menu read as a stop](delivery/bell-and-composer.md#a-menu-the-engine-reads-as-a-stop).

### The input ladder

Moved to [The input ladder and input an agent did not take](delivery/input-ladder.md#the-input-ladder).

### Input an agent did not take

Moved to [The input ladder and input an agent did not take](delivery/input-ladder.md#input-an-agent-did-not-take).

### A blocked child

Moved to [The input ladder and input an agent did not take](delivery/input-ladder.md#a-blocked-child).

## Hide's notices are status cells

Moved to [Notices, persistence and watches](delivery/notices-persistence-watch.md#hides-notices-are-status-cells).

## Persistence, clocks and limits

Moved to [Notices, persistence and watches](delivery/notices-persistence-watch.md#persistence-clocks-and-limits).

## Watch activity and completion

Moved to [Notices, persistence and watches](delivery/notices-persistence-watch.md#watch-activity-and-completion).

## Code-owned identities

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#code-owned-identities).

### Desk

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#desk).

### Bots

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#bots).

## The operator's View feedback

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#the-operators-view-feedback).

## Names on the wire and on screen

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#names-on-the-wire-and-on-screen).

## A person's turn

Moved to [Code-owned identities, View feedback and names](delivery/identities-and-views.md#a-persons-turn).

## Agent registration and spawning

Moved to [Registering and spawning an agent](delivery/registration.md#agent-registration-and-spawning).

## The end of a registration

Moved to [When a registration ends, and what continues it](delivery/registration-end.md#the-end-of-a-registration).

### A registration that waits for its agent's session

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#a-registration-that-waits-for-its-agents-session).

## Pane commands

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#pane-commands).

## Removing a worktree: `hide checkout remove`

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#removing-a-worktree-hide-checkout-remove).

## What runs now: `hide ps`

Moved to [What runs now and another machine's agents](delivery/ps-and-machines.md#what-runs-now-hide-ps).

### Another machine's agents

Moved to [What runs now and another machine's agents](delivery/ps-and-machines.md#another-machines-agents).

## Missions

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#missions).

## Plans

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#plans).

## Verification

Moved to [Pane commands, worktree removal and verification](delivery/pane-commands.md#verification).
