# 0064. One turn per agent

- Status: Accepted
- Date: 2026-11-30
- Code: `hide-core/src/agent_state/agent_turn.rs`, `hide-core/src/agent_state/axes.rs`, `hide-core/src/runtime/account_reports.rs`, `hide-core/src/runtime/input_queue.rs`

## Context

A turn is one round of an agent's work: it gets a message, works, may ask or wait, and rests.
Three materials say where a turn stands: the agent's hook (prompt received, asking, done, subagent counts), the engine's reading of its screen (working, blocked, idle; the only material for an agent with no hook), and its session record (requests, answers, an interrupted end, background work left).
On main, 23 places read those materials and decide a turn on their own (mission-115 survey, `agents/runs/mission-115/turn-owner/sites.md`, local).
They disagree in ways the operator sees:

- ■ said there was nothing to stop while the conversation showed the agent working: the conversation followed the hook first, ■ followed the screen only.
- `답하는 중 · 7분` stayed after the terminal showed the turn over: the conversation counted a row waiting on a background shell or its children as working, since a turn had no phase between working and resting.
- Right after a message was sent, the working line read the last turn's time (`13분`): the line was shown by one clock and timed by another, and the core has seven clocks for when a turn began.

The same survey counts eight places that read the screen alone where the hook speaks first, three ways of deciding that a turn was interrupted, and five of deciding that it ended.
`agent_state::turn_projection` already answers activity, prompt and interrupted for the row's axes and the letter doorbell, and `agent_state::turn_start` (ADR 0021, Time) dates a turn in the same pass that shows it working; neither is the one place yet.

## Decision

### A turn is made in one place

One module, `agent_state::agent_turn`, makes every agent's turn, and it is the only code that reads the hook's turn, the engine's screen status and the session record to decide one.
It grew from the two answers that existed: `turn_projection`, with the inputs it read in `axes.rs` (`agent_activity`, `approval_prompt`, `native_question`, `session_wait`, `turn_interrupted`, `turn_end_read_owed`), moved into `turn_start.rs`, renamed `agent_turn.rs`; no third module was added, and `axes.rs` re-exports what the unmoved readers still call.
The module makes the turn in two steps, both its own:

1. In the pass that lays the hook facts (`Runtime::lay_hook_facts`, the local path and a device's `observe_device_session` alike), after the labels, it makes each agent's own turn from its three materials and the turn it kept for that pane, and lays it on the agent (`SessionAgentPayload::turn`).
2. Where the rows have their lineage (`agent_state::tally`), it adds the turns of the agent's working descendants to the turn's phase and its work left, so waiting on children is the descendants' turns, read once.

### The turn's shape

```rust
/// One agent's turn as the core makes it (`model.rs`): the snapshot every
/// screen reads, carried on each agent row as `turn`.
pub struct AgentTurnSnapshot {
    pub phase: TurnPhase,
    /// What the agent asks while the phase is `Asking`.
    pub asks: Option<TurnAsk>,
    /// What the turn waits on while the phase is `Waiting`.
    pub waits_on: Option<TurnWait>,
    /// When this turn began, in epoch ms: the pass where the phase left
    /// `Resting` for `Working`; for a turn the core did not see begin, the
    /// session's own request. `None` while resting.
    pub started_at_unix_ms: Option<u64>,
    /// How the last turn ended, while `Resting`.
    pub ended: Option<TurnEnd>,
    /// The words a box sent that began the last turn, given back because
    /// Hide's stop ended it before the agent did anything.
    pub given_back: Option<GivenBack>,
    pub left: WorkLeft,
}

pub struct GivenBack { pub words: String, pub at_unix_ms: u64 }

pub enum TurnPhase {
    Working,
    /// The agent asks the operator: a permission or dialog, or its own
    /// question or plan. Asking then working is the same turn.
    Asking,
    /// The agent itself rests but its turn is not over for the operator.
    /// Waiting is not working: nothing of it can be stopped.
    Waiting,
    Resting,
    /// No material can be read now (stale telemetry, an unnamed state).
    Unknown,
}

pub enum TurnAsk { Permission, Question }
pub enum TurnWait { Background, Children, Subagents, Reply }

pub enum TurnEnd {
    Done,
    /// A key in the terminal or Hide's ■ stopped it, as the hook's idle turn
    /// or the session's interrupted end says.
    Interrupted,
    /// The agent was given the turn and did nothing of it: Claude Code
    /// records nothing after the prompt, Codex records the turn aborted
    /// with nothing of the agent's in it.
    NeverRan,
}

pub struct WorkLeft { pub background: u32, pub children: u32, pub subagents: u32 }

/// What the module lays on each agent (`agent_turn.rs`): the snapshot, and
/// the projection delivery reads under the engine state it was made for.
pub(crate) struct AgentTurn { pub shown: AgentTurnSnapshot, pub projection: TurnProjection }
```

Whose turn it is (the pane, the agent kind and the native session's value) is the key the module keeps a pane's turn under: a change of any part is a new turn, never this one's, except a session named where none was, which is this turn's own (a fresh Codex names its session only once its first turn is under way).
The snapshot carries the turn on each agent row (`SidebarAgentSnapshot::turn`), and the phone's row the same turn beside its `working` value made from it; both are additive, so `PHONE_PROTOCOL` stays as it is and an older phone ignores them.
A screen given a row with no turn, from a core that predates it, reads that row's own working value and time as before.

### How the turn moves

- The materials rank as `turn_projection` ranks them today: the hook's turn first, then the session record, then the engine's screen; what differs between agents (whether a hook reports waits, whether an agent asks while working, the keys that interrupt) is read from the agent definition files only, never a branch on an agent's name.
- A turn starts when the phase leaves `Resting` for `Working`, in that pass; `Asking` or `Waiting` back to `Working` is the same turn.
  Whether a pane waits is settled on its row, after the turn is laid, so the next pass reads it from the rows last published, this machine's and each device's: a rest shown as a wait keeps the start of the turn that rested.
  The operator's words begin a new turn even then, at 0 s: words Hide typed for them that no turn has taken yet (`Turns::typing`), or a request of theirs the session's read records after the turn rested (`RowFacts::operator_request`), which starts the new turn at the request's own time when the read lands after the turn went on.
  A wake the agent's runtime makes (a background task's notice, a subagent's hand-back) is no request in the read (`hide_session::INJECTED_PREFIXES`), and a child's letter rings as another's request, so both go on with the turn that waited.
- A turn the core did not see begin has no start of the core's, and its start is the session's own request: one running when this core, or a device's next engine after its link ended, first shows the pane; one a new agent or session in the pane brought; one first seen asking or unreadable right after rest, since it may have begun and asked within one pass.
- A turn ends at `Resting`, and so does an engine turn end whose session is not read yet, which the row still shows working (#902), so a prompt that lands first starts its own turn.
- A device's link ending forgets its panes' turns at the same place its hook facts are told (`retire_own_device_engine`); engine state counts of two engines are never compared.
- The turns are memory only and capped by the panes the last pass listed; a restart starts with none, so every running turn takes the session's request as its start.
- The row's time is the turn's answer too (`agent_turn::row_time`): the running turn's start, else at rest the session's request; the phone's header and list rows read that one start while the turn works.
- A stop's end is the agent's own record.
  Hide's stop asks for the pane's session to be read when its keys land (`interrupt_answered`), and a read that finds the turn's end not written yet reads again when the session file is next written, not on a clock: Claude Code writes `[Request interrupted by user]` about 90 ms after its screen rests.
  The node that holds the file watches it, this machine's and a device's alike (`Call::SessionWatch`, asked by `labels::session_watch` only while a stop waits for its record, at most `SESSION_WATCH_LIMIT` files per node); a node too old to know the call is read again after `FOLLOW_UP_READ`.
- What the session record says (how the turn ended, the operator's question, the calls answered, the background tasks left) holds until a newer read replaces it, tagged with the engine state it was read under (`RowFacts::record_seq`), never only for that state: a key, a resize or a tab switched to moves the state without writing the session.
  A read made under the state the turn began in, or before, says nothing of how that turn ended (`forget_end_read_before`).

### The screen is the last look, not a source

The screen's status stays where keys are typed: before ■, Esc or a letter types into an agent, the engine looks once more and refuses to type into an agent at rest or asking (D-24).
That look decides nothing about the turn; its refusal is a fact the turn takes at the next pass (`Turns::screen_refused`: the screen read rest, or a prompt), so a turn the screen refused ends or asks instead of staying stuck as working.
The engine looked at its own state then, the one the core held or a later one, and its answer names none, so the refusal holds over the state the core held and every later state that still reads what the screen saw; the first that reads otherwise (working again, a prompt come or gone) drops it.
Every ■ path, the phone's included, hands the core the write as it came back (`InterruptStep::Answered { written }`), so the core alone decides both whether the keys may have landed and whether the screen refused.

### Words given back

Words a conversation box sent (beside Desk, in a pane's conversation, or a phone's reply) are kept by the turn they begin (`Turns::typing`, called before the write; `untyped` when it typed nothing).
When Hide's stop (■, or Esc in the box) ends that turn and the turn ends `NeverRan`, the words are owed back once (`Turns::owed`), and a stop record that lands first makes the turn `Interrupted`, which owes nothing.
An agent whose definition file does not say it puts cancelled words back in its own input (`[interrupt] returns_words`, Codex) has them given back at once.
One that does (Claude Code) holds them in its input too: the doorbell's thread reads its composer as it reads a letter's draft (`delivery::composer::give_back`), and only an input that shows exactly those words, not dim, is cleared with the definition's key (Ctrl+U, once per line and once per line break), looking last that they are still owed; anything else in the input is left there with the words, so nothing is held twice.
The turn then carries them (`given_back`), and each box of the pane fills with them once, only when it is empty; a stop in the terminal leaves Claude Code's words in its terminal input, where the operator stopped it.

### Readers moved in this change

- The conversation's working line and its time, beside Desk and in a pane's conversation: shown while the phase is `Working`, timed from `started_at_unix_ms` alone, whatever call runs.
- The sidebar and Task rows' time: `last_prompt_at_unix_ms` is `agent_turn::row_time` (ADR 0021, Time).
- ■, Esc and the core's stop permission (`runtime/input_queue.rs` `queue_agent` and `interrupt_still`, `operator_input.rs`): allowed while the phase is `Working`, refused while `Asking`, `Waiting` or `Resting`; the engine's word is read only for a state no turn was laid for.
- The phone's working line and its time (`agent_state::tally`: `PhoneAgent::turn`, and `working` from its phase).
- The pane header's waiting counts (`agent_state/header.rs`: `waiting_on_children`, `waiting_on_subagents` and the new `waiting_on_background`), read from what the turn waits on and `left`.
- The turn's end that stop-sync found (node stop-sync, `origin/m115-stop-sync`): a session read that finds no file for a session whose file no read ever found is `TurnEnd::NeverRan`, whatever the hook's turn says but its own finished turn; a file read once and gone since is refused as any read is, its retries too (`PaneRecord::found_reference`, which a refusal does not forget, and which a record an earlier build saved takes from its `read_reference` when loaded).
- Delivery's projection: `runtime/delivery.rs` reads the laid turn (`delivery_turns`) instead of making one, and keeps its phase beside it (`ProjectedTurn::phase`).

### Readers left for node `turn-readers`

- Letter delivery and the input line's "may keys be typed now": the doorbell (`delivery/doorbell.rs`), `delivery/typed.rs`, `runtime/typed_input.rs`, `delivery/worker.rs`, the mailbox's `BellTurn`.
- The label worker's engine-only turn reads (`labels/worker.rs` `ran`, `turn_end_owed`, `notice_owed`) and the overlay's working check (`labels/overlay.rs`).
- The finished notice gate (`agent_state/turn.rs`), mission health (`runtime/mission_health.rs`), the working descendant counts (`agent_state/escalation.rs`, `agent_state/tally/lineage.rs`, `agent_state/tally/tasks.rs`), the operator's turn (`coordination/human_turn.rs`) and the link ledger's turn judgments (`links/ledger.rs`, `links/ledger_store.rs`).
- The engine-only rests (`agent_sleep_engine.rs`, `fork/worker.rs`, `recent_closed/capture.rs`, `runtime/delivery.rs`) and the other start clocks (`runtime/delivery.rs` `entered_working_at` and `changed_at`, `request_view.rs`, `labels/worker.rs`, `links/ledger_store.rs`).
- The two other ways of deciding an interrupt (`agent_hooks/facts.rs` `end_by_session_read`, `labels/analysis.rs`).
- Last, the materials become private to the turn's module, so no new feature can decide a turn of its own.

### Earlier decisions this edits

- ADR 0021, Time: the row's time while a turn runs is this turn's start; the session's request stays the time at rest and for a turn the core did not see begin.
- `docs/status-model/quiet-row-and-sources.md`, Where each axis comes from: the ranks are decided once, in the turn's module, and the axes read the turn.
- `docs/delivery/input-ladder.md` and `docs/delivery/intake.md` name the turn instead of `turn_projection`; what delivery reads moves with `turn-readers`.
- No earlier decision is reversed: the row's group (`agent_state/turn.rs` `row_state`, which draws a row waiting on its children among the working ones) stays a way of drawing the row, not the turn.

## Consequences

The three bugs that started this end together: ■ and the conversation read one phase, waiting is not working, and the line and its time come from one start.
A feature that needs to know whether an agent works asks the turn, and after `turn-readers` it cannot ask anything else.
Each pass does one map lookup and a few comparisons per agent under the runtime lock, with no I/O; the kept turns are bounded by the panes listed.
The snapshot and the phone row gain an additive `turn`, which the web reads for the moved readers while the fields the unmoved readers use stay until `turn-readers`.
