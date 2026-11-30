# 0064. One turn per agent

- Status: Accepted
- Date: 2026-11-30
- Code: `hide-core/src/agent_state/agent_turn.rs`, `hide-core/src/agent_state/axes.rs`, `hide-core/src/runtime/account_reports.rs`, `hide-core/src/runtime/input_queue.rs`, `hide-core/src/runtime/delivery.rs`, `hide-core/src/delivery/doorbell.rs`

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
    /// session's own request; kept while the turn waits on work it
    /// started, so a stop that leaves it waiting counts on. `None` while
    /// resting.
    pub started_at_unix_ms: Option<u64>,
    /// How the last turn ended, while `Resting`.
    pub ended: Option<TurnEnd>,
    pub left: WorkLeft,
}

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
  New words begin a new turn even then, at 0 s: words Hide typed for the operator that no turn has taken yet (`Turns::typing`), or a request the session's read records after the turn rested, the operator's or a letter's (`RowFacts::operator_request`, `other_request`), which starts the new turn at the request's own time when the read lands after the turn went on; a request the read records after the agent rested that finds it resting again is a turn that ran wholly between two passes.
  A wake the agent's runtime makes (a background task's notice, a subagent's hand-back) is no request in the read (`hide_session::INJECTED_PREFIXES`), so it goes on with the turn that waited; a parent a child's letter wakes begins a new turn.
- Each turn has a number (`AgentTurnSnapshot::number`, made by the core whose pane it is and carried on its rows, so a machine showing a device's rows announces by it; no screen draws it): the core's clock when the turn began, moved only by a new turn and past every number the pane had, so no two turns share one, in this core's life or another's.
- A turn the core did not see begin has no start of the core's, and its start is the session's own request: one running when this core, or a device's next engine after its link ended, first shows the pane; one a new agent or session in the pane brought; one first seen asking or unreadable right after rest, since it may have begun and asked within one pass.
- A turn ends at `Resting`, and so does an engine turn end whose session is not read yet, which the row still shows working (#902), so a prompt that lands first starts its own turn.
- A device's link ending forgets its panes' turns at the same place its hook facts are told (`retire_own_device_engine`); engine state counts of two engines are never compared.
- The turns are memory only and capped by the panes the last pass listed; a restart starts with none, so every running turn takes the session's request as its start.
- The turn keeps three times, and each reader reads one:
  - The start (`started_at_unix_ms`, at rest `rested_start_unix_ms`), the one clock every screen shows (`agent_turn::row_time`): the running turn's start the core saw; at rest the session's request that began the last turn, else, while no read made after the core saw it begin has landed, the start the core saw, so a row that rests before its read lands never shows the turn before's request; a turn the core did not see begin, the session's request.
    The phone's header and list rows read the same two fields of the turn.
  - When the agent last took input and set to work (`AgentTurn::took_input_at_unix_ms`): a turn's start, or the turn going on after its ask was answered or after its wait; a pass the engine could not read between two working ones takes nothing. Only the letter doorbell's draft clock reads it (`Observation::unsent_draft`), and no screen shows it.
  - When the turn rested (`AgentTurn::rested_at_unix_ms`), for delivery's quiet period.
- A stop's end is the agent's own record.
  Hide's stop asks for the pane's session to be read when its keys land (`interrupt_answered`), and a read that finds the turn's end not written yet reads again when the session file is next written, not on a clock: Claude Code writes `[Request interrupted by user]` about 90 ms after its screen rests.
  The node that holds the file watches it, this machine's and a device's alike (`Call::SessionWatch`, asked by `labels::session_watch` only while a stop waits for its record, at most `SESSION_WATCH_LIMIT` files per node); a node too old to know the call, a file past the limit, and a file the node says it cannot watch (`session_watch.unwatched`, such as a folder past the system's watch capacity) are read again on the clock, `FOLLOW_UP_READ` and then `READ_RETRY_BACKOFF`.
- What the session record says (how the turn ended, the operator's question, the calls answered, the background tasks left) stands with the read it came from, tagged with the engine state it was read under (`agent_turn::Record`), never only for that state: a newer read replaces it, a read that fails or is refused takes it away, and a key, a resize or a tab switched to moves the state without writing the session.
  A read made under the state the turn began in, or before, says nothing of how that turn ended (`forget_end_read_before`).

### The screen is the last look, not a source

The screen's status stays where keys are typed: before ■, Esc or a letter types into an agent, the engine looks once more and refuses to type into an agent at rest or asking (D-24).
That look decides nothing about the turn; its refusal is a fact the turn takes at the next pass (`Turns::screen_refused`: the screen read rest, or a prompt), so a turn the screen refused ends or asks instead of staying stuck as working.
The engine looked at its own state then, the one the core held or a later one, and its answer names none, so the refusal holds over the state the core held and every later state that still reads what the screen saw; the first that reads otherwise (working again, a prompt come or gone) drops it.
Every ■ path, the phone's included, hands the core the write as it came back (`InterruptStep::Answered { written }`), so the core alone decides both whether the keys may have landed and whether the screen refused.

### Readers moved in this change

- The conversation's working line and its time, beside Desk and in a pane's conversation: shown while the phase is `Working`, timed from `started_at_unix_ms` alone, whatever call runs.
- The sidebar and Task rows' time: `last_prompt_at_unix_ms` is `agent_turn::row_time` (ADR 0021, Time).
- ■, Esc and the core's stop permission (`runtime/input_queue.rs` `queue_agent` and `interrupt_still`, `operator_input.rs`): allowed while the phase is `Working`, refused while `Asking`, `Waiting` or `Resting`; the engine's word is read only for a state no turn was laid for.
- The phone's working line and its time (`agent_state::tally`: `PhoneAgent::turn`, and `working` from its phase).
- The pane header's waiting counts (`agent_state/header.rs`: `waiting_on_children`, `waiting_on_subagents` and the new `waiting_on_background`), read from what the turn waits on and `left`.
- The turn's end that stop-sync found (node stop-sync, `origin/m115-stop-sync`): a session read that finds no file for a session whose file no read ever found is `TurnEnd::NeverRan`, whatever the hook's turn says but its own finished turn; a file read once and gone since is refused as any read is, its retries too (`PaneRecord::found_reference`, which a refusal does not forget, and which a record an earlier build saved takes from its `read_reference` when loaded).
- Delivery's projection: `runtime/delivery.rs` reads the laid turn (`delivery_turns`) instead of making one, and keeps its phase beside it (`ProjectedTurn::phase`).

### Readers moved by node `turn-readers`

- Letter delivery and the input line's "may keys be typed now" (`delivery/doorbell.rs`, `delivery/typed.rs`, `runtime/typed_input.rs`, `delivery/worker.rs`, `runtime/session_thread.rs`): a letter rings at `Resting` or `Waiting`, waits at `Working` until its mid-turn wait has passed since the turn's start, and holds at `Asking` or `Unknown`; the screen is read only as the last look before keys (`agent_turn::screen_unsettled`, `keys_refused`).
- The watch's quiet and its moved state (`delivery/watch.rs`) and mission health (`runtime/mission_health.rs`): a worker stopped is a turn `Resting` with nothing left, and a Conductor at rest is one `Resting` or `Waiting`; a turn that waits on its own shell or child is not a stop.
- The request view's time (`request_view.rs`): a working row counts from its turn's start, the time its row shows.
- The escalation's working child (`agent_state/escalation.rs`): a child working is its turn's phase; a child that took up a later request is one whose session recorded a request after the letter, never a turn a runtime's wake or a screen's flap began.
- One start clock: delivery's own `entered_working_at` and the projection's `changed_at` are gone; delivery reads the turn's start (`agent_turn::row_time`) for a letter's mid-turn wait, the time the agent last took input for its draft clock (`ProjectedTurn::took_input_at_unix_ms`), and the time it rested (`ProjectedTurn::rested_at_unix_ms`).
- Whether a pane's turn waits for a session read (`agent_turn::record_reports_turns`): its format reports turns and its node advertises that reader, so a pane on a node of an older build is read on the screen's word and never held for a read its node cannot make.
- One interrupt decision: the hook facts' end by a session read (`agent_hooks/facts.rs` `end_by_session_read`) asks the module how the read ends the hook's turn (`agent_turn::read_ends_hook_turn`), and the label worker spends no summary on a turn the session record ends interrupted (`labels/worker.rs`), instead of scanning its events for one; Pi's read reports its turns for that, its stopped turn read as interrupted like the others' (`hide_session` `turns::native::omp`, the format Pi and omp share).
  A stop the agent's own hook reports (Claude Code's `Stop`, Codex's `Interrupt`) comes before the session read of it, and until a read of this turn reads it the turn still works (`agent_turn::stop_read_owed`), as an engine-read end does under #902.
  Whether a read of this turn is still to come is the order of two things, never the engine's state number nor what an earlier read found: the core takes a place in the order of session reads (`read_order`) when it records a stop of a pane of this machine and asks the label worker to read the session (`read_again`); the worker takes a place when each read starts, and when the read has answered, by landing, by failing or by being refused, keeps that place with the pane (`PaneRecord::read_answered`).
  A stop is read once a read that started after it has answered (`Record::read_answered` against `Hook::stopped_at`): the engine's state often moves only after the hook's stop, and a short turn often stops before any read of its own lands, so the read that stands is the last turn's, made at rest, and says nothing of this one.
  A worker that will not read answers the ask at once, as a failed read does (a pane it does not follow, one with no session to read, a worker that reads nothing), and a device's pane is read on its own machine on its state changes alone, so its stop holds nothing.
  A read that landed on the session while the turn still ran, with the engine not yet reading the agent at rest, leaves the stop unread too (`PaneRecord::turn_unsettled`); a read of this turn that finds the end, or that was made at rest, settles it, and a session never read never holds it.
  The hold ends on every path of the read, never on a clock: the answer is kept whether the read landed or failed, and what the read saw is a fact of the read like the others, so a read that fails or is refused takes that away and the row rests as the hook says.
  That read says what the turn still waits on, so a turn that goes on to wait on its background shell or its children is never first said finished, and a parent keeps counting it; and it says whether the turn ran at all, a turn stopped before any output of the agent's being never run (`TurnEnd::NeverRan`, which outranks the hook's interrupt), so one stop is never said twice, first interrupted, then never ran.
- The row's time at rest: the start of the last turn (`AgentTurnSnapshot::rested_start_unix_ms`, else the session's latest request), on the wire, so the phone's rows count from the same start as the desktop's, for every agent.
- The finished notice (`sidebar.rs` `completed`, `agent_state/turn.rs` `push`): a row is finished only when its turn ended `Done`, so a turn cancelled or never run is no finished notice; a turn ends `Done` only where the materials show it finished (`agent_turn::completion_shown`: the hook's finished turn, else the screen's `done` or its kept completion), and a stop they show no completion of has no end. A Done row stands for that turn by its number (`done:<number>` in `RowState::ask_keys`), never empty on a row this build makes; the number rides the row to a machine that shows a device's rows, and a row from a device of an older build, which numbers no turn, is announced on its move as that build did. So each turn is announced once however often the row comes back to Done, a turn a letter began after the last one finished is announced again, and a turn that rests waiting on its own work is not finished until it rests for good.
  A restart seeds the notices from the first look and a device's row coming back keeps its last state, so neither announces a turn again, and the next turn's number is past the old ones.
- Every count of a row's unfinished descendants (`agent_state/escalation.rs` `lift`, `agent_state/tally/lineage.rs` badges, `agent_state/axes.rs` `descendant_state`): a descendant counts while its turn is `Working` or `Waiting`, or its pull request's checks still run (`agent_turn::unfinished`); the lineage pass, which counts before a row's wait is settled, counts the waits that settle it: its own background tasks, its checks, a reply or its subagents.

### The materials are private to the module

The screen status (`agent_turn::Screen`), the hook's turn (`agent_turn::Hook`) and the session record's turn facts (`agent_turn::Record`, on `RowFacts::record`) are types whose values only `agent_turn` reads: every other module carries them, writes them, or compares two for a move, and asks the module what they mean, so a feature that decides a turn of its own does not build.
A `Screen` written to the ledger reads back as written, `unknown` and an absent state being one state.
No other module makes a `Screen` from a word: the engine's answer enters the core as one (`Screen::reported`, the engine's `agent_state`, `delivery_agent` and `pane_agent_status`), and the questions a fresh look asks before keys or before a process ends are the module's (`screen_at_rest`, `screen_holds_prompt`, `close_allows`).
One exception is named in the module: the label worker produces the session record rather than reading a turn, so it reads the screen, not the turn, whose end waits for that very read (#902); it takes a closed reading of it (`agent_turn::ScreenRead`, through `screen_for_record_reader`, which takes a `labels::worker::RecordReader` that only that module can make) to decide when to read the session again, to date what it read and to word its summary, never to make a turn's phase or end, and the engine's own word only for the link ledger's native state (`screen_word_for_ledger`).
The overlay's mask of a judged end the agent has worked past asks the module too (`agent_turn::label_end_past`).

### Readers left

- The operator's turn (`coordination/human_turn.rs`) and the link ledger's turn judgments (`links/ledger.rs`, `links/ledger_store.rs`): the ledger keeps the session's history, its requests and its analysed ends, and judges no live turn.

### Earlier decisions this edits

- ADR 0021, Time: the row's time while a turn runs is this turn's start, and at rest the start of the turn it rested from; the session's request stays the time for a turn the core did not see begin.
- `docs/status-model/quiet-row-and-sources.md`, Where each axis comes from: the ranks are decided once, in the turn's module, and the axes read the turn.
- `docs/delivery/input-ladder.md` and `docs/delivery/intake.md` name the turn instead of `turn_projection`; what delivery reads moves with `turn-readers`.
- No earlier decision is reversed: the row's group (`agent_state/turn.rs` `row_state`, which draws a row waiting on its children among the working ones) stays a way of drawing the row, not the turn.

## Consequences

The three bugs that started this end together: ■ and the conversation read one phase, waiting is not working, and the line and its time come from one start.
A feature that needs to know whether an agent works asks the turn, and it cannot read the materials to ask anything else.
Each pass does one map lookup and a few comparisons per agent under the runtime lock, with no I/O; the kept turns are bounded by the panes listed.
The snapshot and the phone row gain an additive `turn`, which the web reads for the moved readers while the fields the unmoved readers use stay until `turn-readers`.
