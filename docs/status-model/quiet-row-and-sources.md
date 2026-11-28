# A quiet row, where each axis comes from and the four groups

- Code: `hide-core/src/agent_state/turn.rs`, `hide-core/src/agent_state/sessions.rs`, `hide-core/src/runtime/checks_wait.rs`, `hide-session/src/turns.rs`, `hide-session/src/turns/wake.rs`, `hide-core/src/agent_state/tally/lineage.rs`
- Index: [status-model.md](../status-model.md)

## A quiet row that waits

A row with no demand of its own, not blocked and stopped (idle or done) waits when something in progress will wake it: work that is still running, or an answer someone is still making for it.
It has not finished, so it sits in Working, draws the in-progress ring, has `status_code: waiting`, and is not emphasized.
In every list, the project tree included, its line leads with what it waits for and how many, `자식 2개 기다림`, `서브에이전트 3개 기다림`, `백그라운드 1개 기다림`, `답장 1개 기다림` (`agents.waitCount.*`, the count the row carries as `wait_count`) or `CI 기다림` (`agents.wait.*`), a root waiting on its children while its own subagents run too saying both, `자식 1개 · 서브에이전트 2개 기다림`, and goes on with the label's sentence or, with none, the cause's detail; a row with no proven cause leads with `대기 · ` (Waiting), so a ring whose line is missing or does not start with one of these is an agent at work (status-marks D-18, B29; needs-you-cleanup D-05, D-14).
Why it waits is one additive wire value, `wait`, beside `group: working`; absent means the row waits for nothing.
No new group value reaches the wire, so a decoder that does not know the field draws an ordinary Working row.
`apply_lineage` decides it on the same pass that sums `descendant_counts`, by this precedence (`axes.rs::own_wait` and the children check), except whether a root waits on its children or a row on its own subagents: that also turns on whether the operator read the root's own turn, which the read pass after the lineage decides, so the lineage keeps its two inputs and `axes.rs::settle_wait` decides it first thing each time `derive_from_axes` derives the row:

| `wait` | The row waits for | Proven by |
| --- | --- | --- |
| `children` | A live descendant that is working, or stopped on a background task its session proves or on its pull request's running checks, unless the root's own finished turn is not read yet (below). Only a lineage root waits this way. | The lineage, the descendants' own axes and the root's own read |
| `subagents` | Subagents its own session runs inside itself, by its hook's count (`SidebarAgentSnapshot.subagents`), unless its own finished turn is not read yet (below); any row, at any depth | The hook's count for the pane's session ([UI_BEHAVIOR.md, Subagents](../UI_BEHAVIOR.md#subagents)) |
| `background` | A background command, monitor or task its own agent started and that is still running in the process that started it, on a turn the label did not read as finished | The session's own records, read for the engine state the label worker asked under (below) |
| `checks` | The running checks of a pull request the row is responsible for, or the GitHub read a turn that just printed a pull request's address set off (A row waiting on its checks, below) | GitHub's answer for the pull request, read by `gh`, and the turn's own sighting |
| `reply` | A Hide `request` or `block` letter the row's session sent whose answer is still awaited and still being made: the recipient has not taken the letter in yet, or it is working, or it or a descendant of it is on a proven background task or running checks, or a descendant of it works | The delivery ledger (`Ledger::awaited_answers`) for the letter and whether it was taken in, and the recipient's row for the rest |

A turn the label read as finished (`done`) is not hidden by the background tasks it left (status-marks D-16, B27): the row is Unread with the green dot, carries the count as `background_left`, and its line ends with `· 백그라운드 N` (`agents.line.backgroundLeft`), its hover and accessible name with `백그라운드 N개 남음`; the narrow row cuts the sentence and keeps that tail.
The Done notification goes out as for any finished turn, and opening the row reads it; a task that wakes the agent starts a new turn, which decides the mark again.
A root's turn that completed and that the label read as finished is not hidden by the children still working under it either, while the operator has not read that turn (B28, changed by the operator on 2026-11-09): the row is Unread with the green dot, carries how many work as `children_left` (the same count as `자식 N개 작업 중`), and its line ends with `· 자식 N개 작업 중` (`agents.line.children`), its hover and accessible name with the same words; the narrow row keeps that tail as it keeps the background one.
The Done notification goes out as for any finished turn.
Once the operator reads it, the root waits on its children again (`wait: children`, 작업 중 · 자식 기다림) until they end, and the Done notification is taken back; the label judging the same turn again as work left also puts the row back to waiting, but is no read and keeps the notification.
Unread here is the root's own turn: `own_unread` compares only the turn's own fields of the read record, its state, session, demand and completion (`axes.rs::record_covers_turn`), so a child finishing, a check ending or a person's turn turns a read root unread and leaves it waiting, never bringing the old result back; a record that cannot be compared (saved on another engine run, or a stale list) never lifts the wait.
Shown Done, the root still has work in progress (`has_work_in_progress` reads the lineage's `children_moving`), so Sleep, Reopen and Resolve stay refused while its children work.
A turn read as finished is not hidden by the subagents its own session still runs either, at any depth, and in the same way (operator decision 2026-11-14): Unread with the green dot, the count carried as `subagents_left`, its line ending `· 서브 N개 남음` (`agents.line.subagentsLeft`), its hover and accessible name `서브에이전트 N개 남음`; once read it waits on them again (`wait: subagents`) until the last one ends, and Sleep, Reopen and Resolve stay refused meanwhile, since ending the process would end them.
A Claude Code subagent still running at rest is one its turn launched in the background, so its session proves it as a background task too; it is counted once, as a subagent, and `background` and `background_left` count only the tasks beyond the hook's count (`axes.rs::background_left`).
A `waiting` or `unfinished` verdict, or none (Hide AI off included), keeps the row in progress on its background tasks and its children, and a reply being made or running checks keep it in progress whatever the verdict (B28).
A merely ready or finished descendant is quiet, and one whose activity the engine reports as unknown does not make its root wait, because a waiting state the projection cannot vouch for is not drawn.
A descendant holding a question, approval or error waits on its parent, not the other way round, so it does not make the root wait: it turns the root unread through the descendant signals above, and moves the root to Needs You only once one of the six escalation causes raises it (Delegated escalation).
A delegated row that waits on its own (`background`, `checks` or `reply`) is Working, like a delegated row that is running, and its ancestors' counts take it as working; its root waits on it only while it waits on a background task or its pull request's running checks, because those move its work on while a reply is made by the agent that answers, not by the row that asked; an ordinary delegated row that waits for nothing keeps Seen.

A reply wait ends when nothing is making the answer, even while the letter is still open in the ledger.
Once the recipient took the letter in and stopped, having answered with a report letter or finished without answering, the sender shows its own state: a dot to read until it is read (green only when its label read the turn as finished), then quiet.
The recipient's own reply wait is not counted as making the answer, so two agents that wait on each other's answer never both draw a wait: a child that asked its parent by letter waits while the parent has not taken the letter in or works, and the parent never waits on that child.
The 24-hour answer deadline stays the outer bound, and a turn the sender's session began after the letter went out still ends that letter's wait.
A recipient the projection cannot vouch for holds no wait, taken in or not: a code-owned recipient, which has no row whose progress Hide can see, an agent on a device that is not connected, whose last state may no longer hold, an agent asleep, whose letters wait for its wake, and a pane that now runs another session than the one the letter went to.
The runtime lays each awaited letter on its sender's row (`lay_awaited_replies`, leaving those recipients out), and the lineage pass decides from the recipients' rows, so a recipient's step reaches the sender on the same projection; publishing the ledger rebuilds the lineage when a letter's sender, recipient or intake changes and not for its other delivery steps.

Mark precedence on a row is the operator's turn, then progress, then a stop to read, then quiet (`RowMark::of`, The mark below).
The `wait` value is only ever set on a row with no demand of its own that is not working, so the precedence is the order of the checks in `agent_group_for` and `RowMark::of`, not a second rule.
Only a lineage root waits on its children: an ordinary delegated middle row keeps its own mark and Working or Seen group, and the grandchild is drawn under it in the tree.
An active escalation uses the six-cause exception below.

### A row waiting on its checks

A quiet row also waits while a pull request it is responsible for has checks running (status-marks D-07): the row is in progress, not a stop to read, until the checks end.
`runtime/checks_wait.rs::lay_checks` lays the input before the lineage, from the pull requests `agent_state/work.rs::linked_pull_requests` links to the row and only the ones `assign_duty` gives it, so one pull request holds one row, the one nearest its root.
A pull request counts while it is open and its checks rollup is pending with at least one check actually running (`GhCheck::is_running`): a required check that has never reported (`EXPECTED`) may never run, so a pull request whose only pending checks are expected holds nothing.
A project whose GitHub status is stale, unavailable or unreadable holds nothing either, because its last answer may be long over.
Each exclusion writes one `checks_wait.excluded` diagnostic per pane, pull request and reason (`stale` or `expected_only`), so the log says why a row did not wait.
A device's rows never wait on checks: `lay_checks` places only this machine's panes, so a pull request a node reads for its own project reaches that node's rows through the link record and its PR card (`links.rs::link_projects`, `open_links`), never as a wait, and a device this core does not read links none.
The wait is `wait: checks` with `checks_wait`, the pull request's number, on the row (`own_wait` takes it after a background task and before a reply), and its line, with no sentence, says `CI 기다림 · PR #N`.

A turn that ends having just printed a pull request's address is not a stop until GitHub has answered for it (D-09): the sighting sets off a GitHub read (`projects.rs`, `Sighted.owed`), and until that read lands or fails the row waits on that pull request the same way, so a turn that opened a pull request with checks about to start is never announced finished first.
The hold has no timer of its own: the read landing, a failed read and the agent working again each end it.

While any row waits on running checks, its project is read again once a minute whatever the window shows (`request_view.rs::reread_pending_checks`), and GitHub's answer re-lays the checks and rebuilds the lineage and the read axis (`refresh_checks_waits`).
When the checks a row waited on end, in the same agent state, the row records how (`checks_ended`: the number and whether they passed), and the end is news (D-08): the read fingerprint carries it (`PaneReadRecord::checks_ended`), so the row turns unread, lands in Unread with a plain dot, and its line says `CI 통과 · PR #N` or, in the warning colour, `CI 실패 · PR #N`.
An end the operator has read is not news again, and the end is forgotten when the agent's state moves.

Regression owners: `a_checks_wait_is_in_progress_and_its_end_is_news` in `agent_state/turn.rs` and the runtime checks-wait tests.

**Background work is proven only by the session's own records, and only Claude Code's can do it.**
`hide-session/src/turns/wake.rs` reads, from each Claude Code record: the start text a tool returned, only when the tool's message opens with it (`Command running in background with ID: X`, `Command did not complete within its Ns timeout and was moved to the background (ID: X)`, `Monitor started (task X, expires in Nm ...)`, `Async agent launched successfully ... agentId: X`); the end (a `<task-notification>` naming the task with status `completed`, `failed`, `killed` or `stopped`, in the `queue-operation` enqueue record and in the `queued_command` attachment, or a `TaskStop` call whose result succeeded); and the process boundary (the `SessionStart:startup` or `SessionStart:resume` hook record; `clear` and `compact` keep the process).
`TurnTracker` folds them under their own offset, so a record is never folded twice, and keeps at most 32 devices (`WAKE_DEVICE_LIMIT`).
A device never outlives the process that started it, so a new process start clears them, and a session whose file shows no process start proves none (fail closed).
A monitor that announced its expiry stops counting at it.
A `TaskStop` call stops nothing by itself: the tracker keeps the call by its `tool_use_id` and ends the device only when the result of that call arrives without `is_error`.
The tracker keeps, in the same table, the calls to the tools that can start work (`Bash`, `Monitor`, `Agent`, and `Task`, the name an older Claude Code gave `Agent`) until their result arrives, at most 32 open calls and devices together; the table is what tells a result too large to read apart from a screenshot (below).
A refused stop (`Task … is not running`, `No task found`), a call with no result yet and a result of another process leave the device running until its notification or a successful stop.
A device is lost for one of two causes, and the first one since the process started is kept (`WakeLoss`): `capacity` when more than 32 devices, or calls waiting for their result, were open at once, and `lost` when a record that may have started, ended or stopped a device could not be followed.
Either proves none until the next process start, and neither fails the read the turn and label depend on.
The record the reader could not follow is one with more marks than the bound or an id too long to keep, or one over the 256 KiB line cap that is discarded without its text.
A discarded record is told by its structure and never by its words, because a text that is matched is wrong the day it is spelled differently: the bounded scan of the discarded record (`conversation_cursor.rs::LargeRecord`) keeps the record's `type`, the `name` and `id` of its `tool_use` blocks and the `tool_use_id` of its `tool_result` blocks, and `wake::Record` names the four kinds `wake.rs` takes marks from, so the large-record reader must decide each of them.
A kind that carries no mark changes nothing.
An `attachment` or `queue-operation` (a notification, a hook) is `lost`, and so is any record whose scan cannot certify its structure (a truncated line, an id that is not plain, no `type`).
An assistant record leaves the `Call` mark of each call it makes to a tool that can start work, so its result is still paired, and is `lost` when it holds a `TaskStop` (its task is in a field the scan does not keep) or such a call with no id it can keep.
A user record answers each call its tool results name without saying how (`Answered` with `Unreadable`), and the tracker reads that by the call: the answer to an open call to one of those tools, whose output may have been a task's start, is `lost`, the answer to a stop whose result was discarded is `lost` rather than taken as stopped, and the answer to any other call (a screenshot a file read returned, nearly every record that large in real sessions) changes nothing.
A result with no id the scan can keep is `lost`, because nothing says which call it answers.
The worker writes one diagnostic when a session first loses its devices, `wake_devices.capacity` (with the limit) or `wake_devices.lost`, so the log says whether to raise the limit or look at the record.
The count is laid as `RowFacts.wake_devices` by `LabelOverlay::apply`, only for the `state_change_seq` the read was made under, so a row never waits on a task a stale read proved.
When a process start finds devices that were proven alive, the tracker keeps `wake_vanished` until a turn or a device begins; a stopped row with a label then draws a plain dot to read with the word Stopped and its second line says, in the operator's language, that the work it waited for is gone (`line.mode: vanished`, text empty in the core; the web draws it, and only the sidebar row draws it).
Hide or the daemon restarting is not a process boundary: the tracker is stored with the label record and continues.
The declaration is `SessionFormat::reports_wake_devices` in `hide-agent-adapter`, true for Claude Code alone.
Codex writes no record when a session's command ends, and Grok, Pi, omp, Cursor and OpenCode keep no process boundary, so for them nothing proves a task is running and a label `waiting` with no device is a stop (below).
A turn that just ended is not a stop until its session read lands.
The wake read is bound to the engine state it was asked under, so from the moment the engine reports the stop until that read lands nothing says whether a task will wake the agent.
The label worker owes that read (`PaneRecord::turn_end_owed`, not saved) and the overlay lays it as `RowFacts.turn_end_unread` for that state; the activity axis (`agent_activity`) keeps such a row Working, so no group, mark or phone notification is decided from a stop that may be taken back.
It is owed only to an agent whose read reports background tasks, when its status goes from working to idle or done (or changes between them while still owed), and only while the read can run: a daemon that restarts and finds its record read, and every other agent owe nothing.
The hold ends on every path of the read and has no timer of its own: the read landing releases it, a read that fails (`ReadFailure`, itself bounded by `DEVICE_READ_TIMEOUT`) releases it with a `turn_end.unread` diagnostic, and the agent working again or a state with no session to read ends it.
A session no read has proved yet carries no facts, so its first turn end is not held.
A read that lands before the agent wrote the turn's answer releases the hold too, and the turn has no verdict yet, so a row with a proven task waits on it (`wait: background`) and one without draws a plain dot, and a question the turn ended on is not the operator's turn until a later read finds the answer: the worker reads the session again 3 s after the stop and then on its retry backoff until it does ([ARCHITECTURE.md](../ARCHITECTURE.md), `turn_end.unwritten`).
The wait before the label's own verdict (`stopped_unfinished`) is not this gap: that verdict comes from an AI request that takes seconds, and holding the row for it would delay every Done.

Regression owners: `a_turn_end_is_not_a_stop_until_its_session_read_lands`, `a_read_that_finds_no_task_releases_the_turn_end_and_publishes_it`, `a_read_that_fails_releases_the_turn_end_and_says_so`, `a_stop_that_is_not_a_turn_just_ended_is_not_held`, `a_stop_read_before_the_answer_is_written_reads_again_and_judges_the_end`, `a_refusal_written_after_the_stops_read_is_read_again_with_summaries_off` (the read again is owed whatever the agent-summary switch says, since the approval a refused call held ends on it), `a_stop_whose_answer_never_lands_stops_reading_at_the_cap`, `another_session_in_the_pane_gets_its_own_answer_reads`, `a_stop_s_read_ends_when_the_stop_does`, `a_turn_ending_with_a_background_task_is_never_announced_done` and `a_turn_read_as_done_is_announced_done_past_the_background_task_it_left`, then `a_quiet_row_waits_on_children_then_a_proven_device_then_a_reply`, `a_resting_row_waits_on_its_subagents_until_they_end`, `a_child_resting_on_its_subagents_keeps_its_root_waiting`, `a_root_waits_on_a_child_whose_pull_request_checks_run`, `a_quiet_root_waits_in_working_while_a_descendant_works_and_not_on_one_that_asks`, `a_root_with_finished_children_draws_its_own_state_past_a_request_a_stopped_child_took_in`, `a_child_asking_its_stopped_parent_by_letter_leaves_neither_row_waiting`, `a_letter_to_a_disconnected_device_holds_no_reply_wait`, `a_proven_background_task_keeps_a_stopped_claude_row_waiting`, `a_reply_is_awaited_until_answered_overdue_or_from_another_session`, the adapter contract `adapters::wake_devices` in `hide-session/tests/it` (the stop pairing, the discarded record that may carry a device, the one that cannot and the call too large to keep), the two `wake_devices.*` diagnostics in `hide-core/src/labels/tests.rs`, and the web `agentRow.test.ts`.

## Where each axis comes from

Activity, completion and approval are judged in one order: the agent's hook first, then its session file, then the engine (PRD engine-bundle-1 D-9).

1. The turn the hook of the pane's own session last reported (`working`, `done`, `waiting` or `idle`; [agent-hooks.md](../agent-hooks.md#the-turn-the-hook-reports)), which the core keeps per pane and session (`agent_hooks::facts`) and lays on the agent as `SessionAgentPayload.hook`, never on the wire.
   `working` is Working; `done` is stopped with a completion; `waiting` is stopped with an approval demand; `idle` is stopped with no completion, the turn an interrupt ended.
   A `done` the provider's refusal ended (Claude Code's `StopFailure`) carries why on the row (`refused`, never on the wire), so it reads stopped even while the agent waits on its screen for a usage limit's reset and the engine reads working; a mission reads it as its stopped worker's cause.
   It stands until the same session's next hook event, so the engine's reading of the screen never overrides it: a turn waiting on a background command that the screen rules read as finished (#348) stays Working.
   The one exception is a wait's permission dialog: the engine read the agent `blocked` on it and then read it go on, which is the operator's answer, and no hook event comes until the call it allowed ends ([agent-hooks.md](../agent-hooks.md#the-turn-the-hook-reports)).
   No timer ends it (design principle 13); a turn no hook reports the end of is ended by the signal the agent does give, or by the session file: a read under a later engine state than the one the turn was first laid under, with the engine reading the agent at rest, that finds the turn interrupted (Claude Code's Esc, which sends no `Stop`) or completed ends it as resting or done ([agent-hooks.md](../agent-hooks.md#the-turn-the-hook-reports)).
   The facts go when the engine lists no agent in the pane or the pane closes; an agent started again in its pane is followed by its new session's hook even while the engine still names the session that ended ([agent-hooks.md](../agent-hooks.md#which-session-is-the-panes)).
2. The session file, for the waits no hook reports: a plan waiting for approval (below), with the hook's `working` standing in for the engine's `working` when the session has a hook turn.
3. The engine's `agent_status` and `completion_seq`, only for a session whose hook has reported no turn: `working` is Working, `idle` and `done` are stopped, `done` or `idle` with a `completion_seq` reports a completion, and any other value reads as unknown rather than idle.

These ranks are decided once, in `agent_state::turn_projection` (activity, an approval prompt, a question or plan approval of the agent's own), and every consumer reads that answer: the row's axes, the letter doorbell and the tool-letter handover ([delivery.md](../delivery.md#safe-intake-and-manual-fallback)), the confirmation of a brief or letter Hide sent, typed or through the agent's own way in, and the retype of a typed one ([delivery.md](../delivery.md#input-an-agent-did-not-take)), and agent sleep through the row.
A row the turn shows at rest is not by that a pane safe to type into: the engine's blocked prompt and readiness, Hide's input clocks and the composer read stay the doorbell's own gate, which a typed input's composer read shares (`doorbell::unheld_turn`, `doorbell::takes_keys`).
Regression owners: `runtime::tests::turn_authority`, which crosses the hook, the engine and the session read and asserts both the row and the letter's hold, and `runtime::typed_input::tests::a_child_whose_hook_says_it_works_owes_no_record_while_the_engine_reads_it_idle` with its reverse, which assert the typed input's notice and retype.

An agent-list transport failure makes the retained telemetry unconfirmed while the topology stream remains connected.
Until a successful agent list or bootstrap snapshot confirms it again, the agent keeps its identity and task title but has Unknown activity, no completion or current demand, and requires a status check before closing.
An identical successful list restores the confirmed state; a topology event alone does not confirm the entire agent list.
A pane whose terminal failed to start or restore (the engine's `restore_error`, the pane's `failed_terminal_id`, as when its folder was removed before a restart) runs no process, and the engine reports its agent `unknown` for good.
Its agent is read as stopped, with no completion, demand, block or start, whatever its hook, session read or label last said (`axes.rs::reports_nothing`): the row is `idle` with the `quiet` mark, needs neither a close confirmation nor a status check, and folds under `끝난 자식` in a parent's close sheet and tree popover like any finished child, while the pane header's `restore_failed` notice says what happened.
`sidebar::project_agents` lays that fact on each agent from its pane (`SessionAgentPayload::terminal_failed`) before any axis is read, so the row mark, the popovers, the close sheet and every local and remote close guard read one answer; none of them looks at the pane's failed terminal again.
Regression owner: `runtime::tests::tree_close::a_child_whose_terminal_failed_to_restore_rests_and_never_blocks_its_parents_close`.
No pane token is read for any of these.
Regression owners: `sidebar::tests::a_hook_turn_decides_the_axes_ahead_of_the_engine_s_state`, `agent_hooks::facts::tests`, `runtime::tests::labels::a_hook_turn_ends_when_the_session_file_reads_an_interruption_after_it`, `runtime::tests::labels::a_hook_turn_whose_prompt_the_session_file_shows_unanswered_ends_at_rest`, `runtime::tests::labels::an_approval_ends_when_the_session_file_reads_the_refused_calls_result`, `runtime::tests::agent_connection::an_open_approval_outlives_the_main_turns_end_and_closes_with_its_call`, `runtime::tests::agent_connection::an_agent_started_again_in_its_pane_follows_its_hook_over_the_engine_s_earlier_session`.
Demand has these sources:

- A question is the core's label verdict on the agent's last message (`label.question`, see Task identity below).
  It exists only while the label is proven for the pane's current session, and it ends when the agent starts working again or a turn ran between two looks at a stopped agent, so a question never outlives the turn that asked it.
- A native unanswered Claude `AskUserQuestion`, Codex `request_user_input` or `request_user_input_async`, Grok `ask_user_question`, omp `ask` or OpenCode `question` is a question even with summaries off.
  A Grok session whose `plan_mode.json` is `Active` and awaiting plan approval is a plan approval, with `plan.md` as its bounded content, until that file says otherwise.
  The current-session/current-state read carries the optional `user_turn` row fact, with `kind: question|plan_approval` and optional `content: {text, choices, truncated}`.
  Text is capped at 8 KiB, choices at eight and each choice at 256 UTF-8 bytes; cuts preserve character boundaries and set `truncated`.
  A correlated native result, a later human turn or an abort clears the pending question.
  Codex 0.162.1 asks with `request_user_input_async`, whose tool returns `{"accepted":true}` at once while Codex keeps working, so that result answers nothing: the question stays open, as an unread Question in Needs You even while the engine says the agent works (the demand axis does not read the activity), until a reply names it.
  The reply is a user message `<send_user_message_question_reply>` carrying `questionItemId`, a JSON array `[tool, call, question number]`; each question of the call waits for its own reply, and the match is on that id, never on the question or answer text.
  That message is scaffolding like the other injected prefixes, so it is not a human turn and feeds no label as a request; a person's own message still ends the wait, and a turn that starts without one does not (the question outlives the turn that asked it).
  A reply whose id cannot be placed, or an async call whose arguments cannot be read, leaves the wait unknown rather than nothing.
  Missing content remains absent, and a failed, incomplete or older-state read publishes no structured fact; the independent letter hold stays unknown rather than assuming an answer.
  Native calls are bounded to eight per turn with 256-byte identities; exceeding the bound fails the read instead of dropping a pending question.
- Approval is the hook's `waiting` turn: Claude Code's and Codex's `PermissionRequest`, Claude Code's `permission_prompt` and `elicitation_dialog` notifications, and an OpenCode permission ([agent-hooks.md](../agent-hooks.md#the-turn-the-hook-reports)), whether or not the operator has read it.
  It ends when the operator answers the dialog on the screen, not when the call they allowed ends: once the engine read the agent `blocked` on it, its next read of the agent going on closes the approval while the call runs, and a dialog read on the screen again holds the row again.
  For a session whose hook has reported no turn, it is the engine's `blocked` lifecycle; a hook that has reported the turn has said whether it waits, so the engine's `blocked` no longer decides that session.
  Claude Code opens its `AskUserQuestion` dialog with the same `PermissionRequest`, so a wait whose open calls are all that tool's is a question, not an approval (`hide_session::calls::asks_question`, `SessionAgentPayload::hook_question`): it still holds the pane, and while no session read worded it for the engine's current state it is a native question without content (`agent_state::native_user_turn`).
  Answering moves the engine's state before that state's session read and the call's end reach the core (Claude Code 2.1.323 on one Mac, 2026-11-13: the call's end came 1.7 s after the answer), and the row stays the question it was instead of turning into an approval (`runtime::tests::agent_connection::a_wait_on_the_question_dialog_stays_a_question_until_its_call_ends`).
  Once the engine has read the dialog on the screen and then the agent going on past it, the answer closes the wait like an approval's (below), and the row goes on with the turn.
- Approval is also a plan waiting for the operator's approval that the engine reads as an ordinary stop, Codex's "Implement this plan?" (PRD codex-plan-approval-hold).
  The core reads it from the session file, not the screen: the label worker's session read folds the agent's turn records into a turn tracker (`hide-session/src/turns.rs`), and a plan-mode turn that proposed a plan and finished, with no later turn or person's message, waits.
  The answer holds only for the engine's `state_change_seq` the read was asked under and the session it proved, it is laid on the row's facts (`RowFacts.awaiting_operator`, never on the wire) and resolved by `agent_state::agent_blocked`, and it is not shown while the engine says the agent works, except for an agent kind whose adapter declares `waits_while_working` (`SessionFormat`).
  The engine reads Grok `working` while it waits for a plan approval or an answer, and Grok's waits are read from the session as it is now (`plan_mode.json`, a question call with no result yet) rather than inferred from how the last turn ended, so for Grok the wait holds the row, and raises a delegated child as `ChildBlocked` once its parent's grace ends ([delivery.md: A blocked child](../delivery.md#a-blocked-child)), whatever the engine says; it clears on the next poll after the operator answers.
  A wait no read has settled for the current state is not shown: the row shows what the engine says, and the letter doorbell holds instead (`docs/delivery.md`, A menu the engine reads as a stop).
  It needs no Hide AI: agent summaries off, the read still runs.
  "No, stay in Plan mode" writes nothing to the session, so after that answer the row stays in Needs You until Codex's next turn starts.
  The row's `blocked` value carries it, so it is held exactly like the engine's `blocked` below, including close confirmation and agent sleep, and the Enter that approves it still counts as the operator's submit, since Codex writes the next turn's message from it.

- A block is the label's verdict that the turn stopped on a cause it can name in one line (`label.blocked`, see Task identity below): a disk with no room, a CI run that failed, a permission or login the agent cannot get, a tool that will not run.
  It is the Blocked state, carried on the existing `error` demand value (`demand`, `status_code` and the mark counts keep the wire name `error`; the word is Blocked), because a block is a demand on the operator's attention and no new value is needed.
  Like a question it exists only while the label is proven for the pane's current session, and it ends when the agent starts working again.
  The engine's own `blocked` lifecycle is the approval above, not this.

A question outranks an approval, and a block outranks both for the mark.
Whether the operator has read a demand is Hide's own record, never a tab-scoped seen state.

## The four groups

The sections are named for whose move is next: Needs You (`내 차례`) and Unread (`읽을 것`) are the two the operator acts on; Working and Seen keep their names (status-marks D-11).

| Group | Membership |
| --- | --- |
| Needs You | An unread demand - question, approval or block, a question the core laid on the row (a plan review, a mission decision, an open question) included - or a pane the engine reports as blocked, or whose native question or plan waits for the operator, right now, or an unread operator-owned row with a View to look at |
| Done (Unread) | No demand, stopped, completion reported, and unread |
| Working | Running, or a quiet row waiting on a working descendant, a proven background task or a reply still being made |
| Seen | Everything else: ready idle, read demands, read completions, unknown |

A blocked pane, or one whose native question or plan waits for the operator, stays in Needs You whether or not it has been read, and so does a person's turn ([A person's turn an agent declares](questions.md#a-persons-turn-an-agent-declares)).
So does a mission's own Needs You item, one no Conductor's or worker's row carries (a merge due, a safety net, a raise the mission holds itself, `runtime/missions.rs::publish_mission_asks`): opening the mission reads nothing, and it leaves only when resolved or put away (operator decision 2026-11-23).
So do an automation's own lines: one stopped for a person (`automation_asks`), until it is turned on again, and a once automation whose run ended (`automation_looks`, mission-104 O-4), whatever its result, until the run is opened in the automation screen or the line is opened on the phone; a repeating automation's run reaches Needs You only on its row, when its agent asks, is blocked or opened a View, and a once automation's run's row does not for a View, since its end does.
The prompt is still waiting, so it leaves the group when answered rather than when looked at.
A View to look at holds the row there only while the row is unread; read, the row stands where its own axes put it and keeps the View's chip (A View to look at).

A delegated row sits only in Working or Seen, and a Hide AI row for a home only in Needs You or Seen.
Each of the four groups above is then a group of the rows the operator's lists enumerate; a home's row is counted in none of them until it is in Needs You (see Work Hide AI does for a home).

Done is deliberately separate from Needs You: a stop to read is "look when you have a moment", an unread demand is "act now".

A read, unanswered question, approval or block is Seen in this group, a question the core laid included (needs-you-cleanup D-09, D-10).
Every list and number of the operator's turns follows the group, so they say one number: the app icon badge, the 프로젝트 tab, the 태스크 list's 내 차례 in 상태별 and in each project's band, the project chip `내 차례 N`, the Overview map's My turn filter, its project rows and its `나를 기다리는 것` list, the phone's 내 차례, and desktop and phone notifications (operator decision 2026-11-23, replacing the read-list exception of 2026-11-14; the map followed the marks until 2026-11-25).
The number itself is drawn in three places, the device rail's badge, a project's chip (the map's project rows and folded project nodes included) and the 태스크 list's 내 차례 band, so the sidebar's Overview and Missions rows, the map's My turn chip and the tool rail carry none in the warning colour; the Overview toolbar button keeps its warning dot, which is no number, and the phone's Missions tab keeps its badge until the phone is changed (operator decision 2026-11-25).
The 태스크 list keeps a read ask where the operator finds it again, in 쉬는 중 by the time of its ask, drawn read ([A question still waiting](questions.md#a-question-still-waiting)).

An archived session (PRD session-archive) is in no group and draws no mark: nothing of it runs, so it has no turn, no progress and nothing to read, and it is counted on no badge.
A resolved row rests in every list, so its mark is counted on no checkout badge either (`sync_checkout_agent_summaries`), as the 태스크 list's Needs You, the raised lists and the phone's list already leave it out.
The one list that still draws it is the sidebar's 프로젝트 tree: a resolved root with a live pane stays under its tab, dimmed whole with `해결됨 · ` leading its hover, and numbered by the digit shortcuts, while `shown`, `more`, `needs_you` and `turn_kind` of the tree are computed from the unresolved roots alone (`sidebar_tree` in `hide-core/src/agent_state/tally/lineage.rs`; PRD sidebar-every-tab-line).
It stands only in the 태스크 list's `보관됨` fold and its record, with its archive state (archiving, resuming, could not resume, deleting, unknown) as words; a member that came back is an ordinary row again, and a member still archived while its root is live is listed in that root's record, not as a row.
While a member is archived, its delivery registration and the watches on it are held as a sleeping session's are (`docs/delivery.md`), so its pane's absence does not end its work's ownership; resuming continues them.
