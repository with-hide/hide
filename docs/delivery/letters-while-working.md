# Delivering letters to a working agent

- Code: `hide-core/src/delivery/doorbell.rs`, `hide-core/src/delivery/worker.rs`, `hide-core/src/delivery/mailbox.rs`, `hide-core/src/delivery/ledger.rs`, `hide-agent-hooks/src/owed.rs`, `hide-agent-hooks/src/delivery.rs`, `hide-node/src/terminal/input.rs`
- Index: [delivery.md](../delivery.md)

## Letters while the agent works

A letter to an agent that is working no longer waits for its turn to end (PRD letters-to-busy-agents).
The bell reads the turn the row shows: `Working` holds it for the mid-turn wait, `Resting` and `Waiting` (the turn rests while its background task or child runs) ring it as at rest, and `Asking` holds it, unless the letter is from the agent the recipient's own question waits on ([A letter from the agent it waits on](#a-letter-from-the-agent-it-waits-on)).
It waits five minutes of unbroken work (`doorbell::MID_TURN_WAIT_MS`), counted from the later of its arrival and the start of the turn the row shows (`AgentTurnSnapshot::started_at_unix_ms`, ADR 0064), so an agent that just started a long turn is not interrupted at once and a letter that arrives late in a turn is not handed over on the next tool; a letter sent with `hide letter send --now` (`Letter.immediate`) skips the wait and goes at the recipient's next safe gap.
Every letter and reply an agent sends to an open mission's Conductor is sent that way, since every worker and checker of the mission waits on it (operator decision 2026-11-14): the sender passes no flag, and a `--force` letter keeps its own path; a `progress` letter among them still rings no bell ([Commands and caller identity](commands.md#commands-and-caller-identity)) and rides the next handover, unless the Conductor waits on its writer's answer ([A letter from the agent it waits on](#a-letter-from-the-agent-it-waits-on)); what Hide itself tells a Conductor is a status cell, not a letter ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)).
How it reaches the agent follows the kind, and one letter takes one path and is never both belled and handed over at a tool (D-10); the adapter contract holds `bell` and `tool_letters` to be each other's exception:

- Claude Code and Codex, the bell targets, take the line the doorbell submits through the engine's prompt operation while they work: both read a line submitted during a turn after the current tool call, and the line's prompt hook takes the letters as it does at rest.
  A turn its hook reported ended while the engine still reads the screen as working is at rest for the bell as on the row; the draft and quiet gates, read from the turn's and Hide's own clocks, still hold it, and a turn the agent runs without a prompt hook (a background task's wake) takes the line after its current tool call as any mid-turn line.
  Every other guard of a bell holds as it does at rest: a draft typed since the work began, a key or a status change in the last 30 seconds, a menu, a session not read, and a `working` state the engine has not yet confirmed (`state_change_seq`), so the composer is never typed over the operator's own words (D-09).
  A pane belled while working is not belled again for a later letter until the letter it rang for has left `pending`: submitting a bell to a working pane moves nothing Hide can see, so the second ring would otherwise follow at once (`doorbell::Rung`).
- Pi and omp take them at a tool result: Hide's extension (`tool_result`) asks the helper's `letters` operation, which asks for them with the letter pull (`LetterPull`) at the `tool` point, and appends the bodies to the tool's output inside `<system-reminder>`, so the model reads them before its next step; they are confirmed as a prompt's letters are, once the host finished the result with Hide's text still in its content and the reply after it has ended (a `message_end` handler may still replace the result itself); a result finished without the text never reached the model, and its letters stay pending in Hide until their [handover is checked](#a-handover-is-checked).
  While letters a script handed over wait for their receipt, the host's write and then Hide's confirmation, the script asks nothing, so a letter is never written twice; a write that never comes is forgotten after ten minutes.
- Grok and Cursor take them through their own `PreToolUse` and `preToolUse` hook: a call that runs is answered with the letters as the hook's added context (`hookSpecificOutput.additionalContext`, which Grok's guide says reaches the model with the batch's tool results; `additional_context` beside `"permission": "allow"` for Cursor), and confirmed once that answer is printed.
  Every tool call reaches the hook, since neither entry carries a matcher (Grok `hide-guidance@7`, Cursor `hide-guidance@6`; an omitted matcher matches everything in Grok's guide, and Cursor's is optional), so a `--now` letter goes at the next call whatever its tool; a refused call carries none.
- Antigravity takes them through its `PreInvocation` hook, which agy runs before every model call of a turn: a call after the prompt's first is the gap after a tool, and Hide answers it with the letters due as an injected system message (`injectSteps`, as the prompt's letters go), confirmed once printed; at rest its bell opens a turn whose prompt hook takes them ([A screen that must read as agy's empty prompt](intake.md#a-screen-that-must-read-as-agys-empty-prompt)).

A Hide Bot seat's agent takes none of these: its thread's letters come with the thread's next turn, which the core hands it, so no hook, plugin or extension of a seat asks for one (`delivery::pull_answer`), and hided refuses a pull or a confirmation from a seat's capability (`letters_with_thread_turn`, [ADR 0068](../adr/0068-hide-bot-seat-hooks.md#one-path-for-letters-and-questions)).
The ask (`Command::Pull { point: Tool }`, node protocol 47) names the pane's own native session and is refused with `session_mismatch` for any other, since it hands letters over; it submits nothing, so a draft in the composer stays a draft (D-09).
Grok also asks at its root session's `Stop`, with the letter pull at the `turn_end` point.
A nonempty answer becomes `{"decision":"block","reason":<letters>}`, followed by confirmation after stdout flush; Grok feeds the reason to the model and continues the turn.
Since that continues the turn, a turn end hands letters over only when one of them rings (`Ledger::rings`), the others riding with it, so a `progress` letter alone, `--now` or not, from a writer the agent waits on no answer of, starts no turn there and waits for a tool call, another letter or `hide inbox` (`mailbox::gap_pull`); a tool call starts no turn and takes it as any letter.
A second Stop with `stopHookActive: true` makes no letter pull and ends normally even if confirmation of the first handover failed.
Tool and turn-end intake share the prompt's bundle and 8 KiB cap ([One bundle per handover](#one-bundle-per-handover)).
Parallel tool hooks in one batch never pull the same letter: the worker serializes pulls, and the first marks what it hands over (`Letter.handed`).
An operator turn's new letter still waits five minutes unless sent with `--now`; ending that turn does not skip the wait, and its rest bell brings the letter instead.
The core answers from the caller's own observation: the letters whose wait is over for an agent whose turn works, as the core decides it for the engine's current state, as one bundle under the prompt pull's 8 KiB cap, and nothing for a resting agent without a bell-turn claim, a letter still waiting or a kind whose adapter declares no `tool_letters`; a letter it hands over is confirmed by the script, not received, so one lost in the host stays pending ([A handover is checked](#a-handover-is-checked)).
That turn is the one the sync pass laid in the step that made the observation ([Safe intake and manual fallback](intake.md#safe-intake-and-manual-fallback)), so an ask that lands while a pass runs, as a `Stop` hook does the moment the agent stops on screen, which is when the engine's state change starts the next pass, reads the last pass's turn or the new one and never none.
The plugin and the extension ask at every tool result of the pane's root session, so a `--now` letter goes at the next result (B6), and skip only the results that come while letters they handed over wait for their receipt; Grok's and Cursor's hook runs per tool call and adds one CLI call there, and agy's per model call after the first.
`Letter.tool_handovers` counts the handovers at a tool or a turn end, as a record of how the letter travelled; it decides nothing.
[PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md#letters-at-a-tool-event) owns the cost per tool call and how it is measured, and [agent-hooks.md](../agent-hooks.md) each script's and hook's part.
The pending retry, the oldest-first order with the count of letters waiting, the three bell attempts and the check of each handover are the whole of it; a letter a working agent never reaches a gap for is belled or handed over once it rests, as before.
A letter has no delivery deadline (PRD letters-missions-simplify D-04): it waits for its agent until the agent takes it, or ends with no agent after it ([Commands and caller identity](commands.md#commands-and-caller-identity)).
The verdict's reasons are `working`, `blocked`, `awaiting_operator`, `session_unread`, `draft`, `quiet_period`, `kind_not_belled`, `session_changed`, `pane_unavailable`, `status_not_at_rest`, `not_ready` (the engine's blocked prompt under a turn that shows none), `turn_unprojected` (a pane whose pass laid no turn for it, as a pane move draws it) and `announced` (a bell already typed in this turn names the letter: at rest it named every waiting letter, and mid-turn the next bell waits until the agent has taken the one it was typed for).
Between the verdict and the input the doorbell asks the engine again and checks its own memory last, and each refusal there has its own reason: `launch_pending` and `not_ready` (the engine's readiness), `identity_changed` (the engine's agent in the pane has another name, kind or native session), `sequence_moved` (the engine's status or state sequence moved), `input_after_verdict` (hide routed input to the pane: its `input_generation` moved, the count a `hide pane send` fences its writes with too) and `letter_changed` (the letter was confirmed, cancelled, superseded, ended or reserved meanwhile).
A letter refused there is tried again in the same pane episode after 5 seconds, then 10, 20, 40 and 80, then every two minutes, because readiness and the letter are facts the pane episode does not carry; a change of the pane's turn, sequence, input or session tries it at once.
A pane episode is the core's turn and when it last moved, the engine's state sequence, the input hide routed and the session (`doorbell::Episode`), so a turn the hook alone starts or ends is a new episode while the engine's status stays the same.
A bell that failed before the engine was asked to type it (a failed read of the agent, or a reservation the delivery store refused or did not answer within 5 seconds) typed nothing, and is tried again on the same schedule; each try spends one of the letter's three bells once its reservation is saved, and `doorbell.reservation_failed` records the store's own code (`delivery_timeout`, `capacity`, `delivery_unavailable` or its refusal).
A resting agent's pane has no reason to move, so a letter that waited for one after such a failure stayed pending with no bell (with-hide/hide-private#307).
A refusal from the engine typed nothing, whoever refused: the agent's prompt operation, or a device's node for a pane it has no session for (`pane_input_unavailable`) or input it could not hold (`pane_input_limit`, `pane_input_cancelled`, `node_busy`), so it is tried again on the same schedule ([The input ladder](input-ladder.md#the-input-ladder)).
A bell whose answer was lost (it never came, or could not be read) may already have been typed, so it is not typed again on that schedule; `doorbell.failed` says which of the two it was (`maybe_typed`), and the letter keeps the failure (`Letter.bell_failure`: its code, whether it may have been typed, and when).
A later failure that typed nothing, such as a refused Enter, keeps that `maybe_typed` and its time, since the line it may have typed is still where it was.
The agent's own record takes such a bell within the record wait it gives any typed input (`typed::RECORD_WAIT_MS`, 15 s), so the next try comes then and reads the agent's composer first (`composer::shows`, logged `doorbell.composer_after_lost`).
The bell's line and nothing else there gets its Enter and is not typed again (`doorbell.entered`); an empty composer is rung as any letter; anything else, the operator's words among it, is never typed into or submitted and holds as a `draft`; a screen that cannot be read holds as `composer_unconfirmed`.
The Enter spends a bell as a typing does, so a resting agent that never moves never gets the line twice (with-hide/hide#2180).
If the pane or its device's link goes away after a failed bell (`pane_unavailable`), the wait ends: a bell that started a turn would have moved the pane, so a pane that comes back idle at the same state sequence is tried again rather than waiting for a move that never comes.
After a hided restart, an app update or a device's return, a pane starts with a 30 second grace and no draft assumed, except one the last run held as a draft.
The draft is on the screen and nowhere else, so the one fact that cannot be read back is written down: `composer-marks.json` in the state directory (`hide_kit::layout::composer_marks`, written by `composer_store.rs` on a thread of its own, never under the runtime lock) names each pane, by device, pane id and native session, whose composer held an unsent draft in a pane the doorbell rings.
A mark is written when the draft begins and removed when it ends, a prompt hook of the pane's own session, the pane entering `working`, a composer read empty or Deliver now, so the file moves once a prompt and not once a key.
A pane first seen again with its mark starts as a draft, input newer than its submit, and stays held by it until the same events end it; a pane that is `working` when it comes back drops the mark, since a turn started while the daemon was away took the draft.
A mark of a pane that is not observed is kept for seven days, at most 256 marks are kept, and a missing, damaged or other-version file is ignored with a `composer_marks.discarded` diagnostic.
A pane with no mark is not held beyond the grace, so a restart never silences an idle pane for good.
The residual is the window the daemon is down: a prompt submitted then runs a hook that reaches nobody, and the mark stays until the pane's next prompt or turn clears it.
Two records trace what moved the pane's input clock, both without content and at most one a second per pane: `terminal.input` from the node for the keys it saw (`path`, `keys`, `bytes`, `submitted`; `path` is `write_key`, or `write_key_attachment_hold` and `write_key_asleep` when the key was held for a paste or a sleeping pane), and `delivery.input` from the core for the input it noted itself (`path` is `find`, `attachment`, `phone` or `phone_reply`).
The adapter never copies, clears or restores a draft.
Each letter has at most three durable doorbell reservations, including successful input and attempts interrupted before confirmation.
The reservation is persisted before input, and the adapter repeats the native inspection (`Engine::delivery_agent`: readiness, kind, session, status, sequence) after the persistence wait.
A refusal before the reservation spends none, so a letter the engine keeps refusing is never charged an attempt.
A crash or changed pane after reservation may consume an attempt while leaving the letter pending.
The post-reservation check takes its verdict under the runtime lock and releases that lock before recording a refusal through the delivery writer, so input arriving during persistence cannot block the mailbox behind its own receipt.
Legacy records with a successful bell but no total count conservatively have no automatic attempts left; manual and prompt-hook intake remain available.

The `UserPromptSubmit` hook of a bell target reads the submitted prompt from its input payload and sends the core the SHA-256 of its canonical text (the letter pull's `prompt_digest`), never the text itself.
The core alone knows which line its doorbell typed, so it alone decides whether the prompt was the bell ([Recognizing the bell](bell-and-composer.md#recognizing-the-bell)).
When it was, the pull takes the pending letters as one bundle ([One bundle per handover](#one-bundle-per-handover)), each sender's pending letters before the letters an earlier build acknowledged without a receipt (`hook_confirmed: false`), which stop awaiting intake once their agent ends, so such a backlog never displaces the letter the bell rang for; it emits their context, flushes stdout, then confirms those IDs.
Every pull that hands letters over marks them handed, saved before it answers, and each handover is then checked ([A handover is checked](#a-handover-is-checked)).
The confirmation is a second hook request inside the hook's last 400 ms (`CONFIRM_RESERVE`), which a loaded machine can miss: on 2026-11-01 one such miss had the doorbell type the same letter three times (letter-19680, load 110 to 140), so what a hook printed is kept on its machine until it is confirmed.
The hook starts no `hide` to confirm, on any system: on Windows a `hide` start took one second warm and 18 to 25 seconds the first time a new copy ran, inside a call no deadline ends, and Codex dropped the hook's whole answer at its eight-second limit (with-hide/hide-private#663).
The confirmation is taken only from the letters' recipient, its own pane and session, as every confirmation (`LetterConfirm`) is (`mailbox::recipient_of_all`); a bundle whose ids do not fit one hook request is confirmed in as many as they take, each whole.
While its handover is checked, a letter rides the next bell's batch for the same recipient and `hide inbox`; it is not counted in the waiting line below and its sender is not told it was not taken ([Input an agent did not take](input-ladder.md#input-an-agent-did-not-take)).
A hook with no context to print (Grok's claim below) hands nothing over at the prompt, and a session file that records the bell line shows only that the line was submitted.
When its agent ends with no agent after it, a letter no confirmation took in ends `no_recipient`, handed over or not, and its sender gets it back; a confirmation that comes later still records the receipt.
An adapter whose prompt hook cannot add context, today Grok, instead records the pending batch under the native session and the saved bell digest, returning no context or count.
The first tool or turn-end pull in that session can hand this batch over immediately, without the five-minute wait.
Every own-session prompt replaces that claim, so a later operator prompt cannot inherit the previous bell's letters and a letter arriving after the bell submission cannot join its batch.
A prompt hook that can add context, on any other prompt including the operator's own, adds at most one line, `Hide letters waiting: N, delivered after this turn. Read them with hide inbox.`, in English since only the agent reads it, counting the letters a bell will still bring, never a `progress` letter no bell brings, and confirms nothing; the line names `hide inbox`, which lists the letters now with their ids, since an agent given only a count guessed ids and read `letter_unavailable` (with-hide/hide#3443); the prompt text is never changed and no letter body reaches an operator's turn.
A letter whose three bells are spent with none taken stays pending (B6): a bell the agent did not take is no end of the letter, which the next bell of another letter, a prompt or tool hook, a turn-end gap or `hide inbox` still brings, and its sender is told once, by the unconfirmed-input notice of the last bell ([Input an agent did not take](input-ladder.md#input-an-agent-did-not-take)).
Hide wakes a live agent that takes none of it again a round later (`BELL_ROUND_MS`, half an hour), with its pane, turn and session as they were: a bell it did not take is announced to its pane for a round only, and a letter whose three bells are spent, none on its way, gets three more (`Effect::BellRound`, counted from the last bell typed, failed or cut short), each rung through every guard a bell has, and its sender is not told again.
Its bells come back once its agent runs anew in another pane, woken, moved or reopened, since the spent ones went to a run that did not take it (`Letter::renew_bells`).
A bell left on its way, by a core that stopped or crashed or by a result the store did not take, is ended at the start of the doorbell's next pass, before it rings anything (`doorbell.interrupted`), and that pass rings nothing for its letter: it is recorded as a bell that may have been typed (`bell_interrupted`), so the next pass reads the composer for its line before any bell.
A payload that is truncated, unreadable or still not there after the hook's 0.5 second wait ([hook-report.md](../agent-hooks/hook-report.md)) counts as an operator prompt.
When that prompt was Hide's own bell, the count line is what the agent reads on the bell's turn, and the letter waits for the next bell: in the mini's daily journey of 2026-11-30 two bells in a row went that way and one letter took three, and holding the hook's input back 0.8 seconds on two bells gave the same run again.
The hook records a prompt whose input it did not read under the cause `deadline`, and the core logs `prompt.unidentified`, with the pane, the agent and how many rung letters waited, for a prompt with no digest that came while a bell of the caller's waited for its turn.
Answering such a prompt with nothing was tried in the same held-back run and was no better: Codex asked for the token on the first bell and read the letter with `hide inbox` on the second, and a third bell still came, since a letter read that way stays pending until its `hide inbox ack`.
The pulls carry the payload's `session_id` (`sessionId` for Grok); the core takes the pull as proof the pane's composer was sent only when that session is the pane's own native session, so a stray letter pull from another tool in the pane clears no draft.
The session id is not a secret, so this guards against accidents and not against a hostile process in the pane (external input, D-18).
A hook that runs while the engine already reports the pane `working` is a queued prompt being taken up and clears nothing, and a session longer than 4096 bytes (`SESSION_LIMIT`; Pi and omp name a session by its file path), starting with `-` or holding a control character is refused before it is hashed.
A device kit of an earlier build sends a `bell` flag and no digest: the core drops the flag (`Command::from_wire`), so that kit's bell turn gets only the count line and the letter stays pending until the kit is updated, while its Pi or omp pane still takes its letters on the next prompt; keep the kit and the app on the same build.
A foreign hook, including Claude Code's hook loaded inside Grok, receives nothing and confirms nothing.
Claude Code's hook run inside OpenCode, through an operator plugin that bridges `~/.claude/settings.json`, still ends silently as a whole, so an OpenCode session, which Hide no longer supports ([adr/0065](../adr/0065-opencode-support-dropped.md)), takes no letter meant for a Claude Code session.

An agent with a prompt hook that no bell rings for, today Pi and omp through Hide's extension, takes its letters on its next prompt, whoever typed it, since no turn of Hide's own will ever bring them (`mailbox::next_prompt_letters`).
Its pull (`LetterPull` with its session) hands over the letter bodies as a bell pull does and confirms nothing: the extension returns them in the prompt's message, and only once the host has written that message and the reply after it does it have the helper confirm them ([Pi and omp: Hide's extension](../agent-hooks/pi-omp.md)).
A subagent's prompt pulls nothing.
The plugin forgets a pull it never saw stored after 10 minutes and keeps at most 16 waiting, so a stored part reported late can still confirm; past that the letter stays pending and comes again.
Pi's and omp's extension attaches them as a hidden custom message (`display: false`) that `before_agent_start` returns for the pane's own session, and has the helper confirm them, by its own hook request, once the host has written that message and then the reply after it; omp prepares a submission more than once, so each attempt's message carries its own id and only the written one confirms, once.
A turn that ends before its reply leaves the letters pending, and an omp subagent's prompt pulls nothing.
An agent with no prompt hook reads letters with `hide inbox`, which shows the same bundle and one `ack_command` for the whole of it, and that acknowledgement, or `hide letter ack` for one letter, is its receipt, as it is for an agent with one: it records `hook_confirmed` and ends a matching report watch, as the flushed hook confirmation does.
Transport arrival and the doorbell alone do not confirm intake.
Interruption before confirmation can repeat the same letter ID; confirmed letters do not appear again in hook context.
The hook emits one bundle of at most 8 KiB of context, with a remaining-count line and `hide inbox` guidance when letters are left out.
A large letter is truncated at a UTF-8 boundary and includes its ID and `hide letter show` command for the complete body.

### A letter from the agent it waits on

A recipient waits on a sender's answer in two ways, and while it does, a letter of any kind from that sender (`progress`, `report`, `reply`, `request` or `block`) rings, wakes and answers as one (`Ledger::awaited`, operator decision 2026-12-09):

- it is the sender's delegated child, the registration whose `parent` is the sender's, and the core reads its own turn as asking: a question or a plan approval of its own waits (`TurnProjection::operator_wait`, on the turn laid on its pane's observation, `Runtime::turn_asks`); or
- its own `request` or `block` to the sender still waits on an answer (`Letter::waiting_answer`).

The wait is read whenever a bell, a hold or a wake is judged, never only at the send, so a letter sent before its recipient began to wait rings as soon as it waits.
In the incident behind this rule (mission-142, 2026-12-09) a Codex CLI verifier's turn made a question call (`request_user_input_async`, in its session record) and ended with a report, and the core read the turn as asking; its Conductor's `progress` came 8 seconds later and rode the next handover, and the Conductor's later `request` was held `awaiting_operator`: no letter could reach a child that waited on its parent, and its question stood raised on the Conductor's row in the operator's 내 차례.

While the recipient waits:

- A bell rings for the letter, a `progress` letter too (`Ledger::rings`), and the letter holds its recipient awake until a bell names it (`Ledger::unannounced`); at a turn end it continues the turn, as a letter that rings does (`mailbox::gap_pull`).
- The recipient's own question or plan approval does not hold it, whether a question call or the session's record says it waits: the letter is what it waits for, so the bell goes at rest as for an agent that asks nothing, and while the agent works as any letter does (`doorbell::answered_turn`).
  What would take the typed keys still holds it: a prompt on the screen (`blocked`), the engine's own blocked prompt, and a menu over the composer, which the composer read right before the bell finds (`composer_unreadable`), as Codex CLI's plan menu is.
- Asleep, the recipient is woken by it as by a `request` (`Ledger::wakes`), and before it sleeps the letter drops the sleep its report asked for (`note_reports`).
- It is taken as the answer, recorded when the wait and the letter first meet (`mailbox::link_answers`): after every send, whichever of the two came second, and once when the store opens a ledger an earlier build wrote, before anything rings or wakes from it.
  An open `request` or `block` takes as its answer the newest letter its asked agent sent the asker that still waits for the asker's intake and answers nothing yet, a reply to that very request before any other; so a letter sent while the request waits answers it, and so does one that was still waiting for the asker when it asked, while one the asker had already taken in answers nothing it asks after.
  The answer names the letter it answers in its own `answers`, so it keeps ringing and waking as that answer, and so does a newer version of it under the same intent; a reply answers its own original only while that waited, so a reply to a report or a progress letter with no request open between them answers nothing, though it still rings and wakes as every reply does (`Letter::wakes_a_sleeper`, [Commands: a letter to a sleeping agent](commands.md)).
  The answered letter's `waiting_answer` turns `false`: one its recipient took in finishes, and so does one a reply names, since a reply is proof its letter was read; any other, handed over or not, stays pending and still reaches it, as the 24-hour deadline leaves it.
  For a child that asks, the bell's record says it rang as the answer (`labels::input::Letter::answer`), so the child's session closes the questions asked before it as a parent's reply does ([questions.md: A question still waiting](../status-model/questions.md#a-question-still-waiting)), and its question's raise on the parent's row ends once its turn takes the letter, since the question is answered then ([A blocked child](input-ladder.md#a-blocked-child)).

Nothing else changes: a `progress` letter to an agent that waits on no answer of its sender rings no bell, rides the next handover and wakes no one; a `request`, a `block`, a reply and the operator's Done wake a sleeper whether or not the sleeper waits; a child's `progress` to a parent that waits on no answer of it stays news; and no instruction to agents changed.
A mission's round ask to a checker is Hide's status cell, not a letter, so a checker whose own question waits holds it `awaiting_operator` as before.
Regression owners: `hide-core/src/runtime/tests/awaited_letters.rs`, `a_letter_of_any_kind_from_the_asked_agent_answers_its_waiting_request` and `a_letter_answers_the_wait_of_its_recipient_on_its_sender_whenever_it_waits` in `delivery/mailbox.rs`, `an_answer_is_belled_over_the_agents_own_wait_but_never_into_a_prompt` and `an_answer_over_a_menu_is_held_by_the_composer_read_and_typed_once_the_composer_shows` in `delivery/doorbell.rs`, and `a_parents_reply_or_request_bell_answers_its_child_whatever_name_the_line_shows` in `labels/tests.rs`.

### A confirmation that missed its hook

A letter is received only by its recipient's own confirmation: its hook's or extension's, the one that hook kept on the pane's machine when it could not send it, or the agent's acknowledgement.
A handover is no receipt, only something to check.

#### A handover is checked

Every handover, at a prompt, a tool or a turn end, by a hook or by an extension, marks its letters handed (`Letter::handed`, `Letter::handed_at_unix_ms`; `mailbox::hand_over`).
Half a minute later the doorbell asks the node of the pane's machine what the pane's hooks printed and did not see confirmed (`Call::OwedConfirmations`, `Doorbell::settle_owed`), whether the agent works, rests or sleeps by then.
Until that answer the letter is being checked (`Letter::being_checked`, the one judgment of it): no bell is typed for it, no tool or turn end is handed it, it wakes no one and its sender is told nothing.

| What is known | What follows |
| --- | --- |
| A confirmation came, from the hook, the extension or the agent | the letter is `delivered` with its receipt |
| The machine's records name the letter | the same: it was printed |
| The machine's records do not name it | the letter is again as one never handed over: bells, tools and prompts bring it within the bells it has left, and one whose kind wakes a sleeper wakes it |
| No answer: the link is down, or the store did not take the answer | neither; the ask is made again after the bell's retry delay (5 s doubling to 2 minutes) |

Half a minute (`INPUT_QUIET_MS`, the bell's quiet period) is far longer than any hook lives after its handover, so its record is there by then; what each agent does in that time:

| Agent | What prints the letter | When it is on record |
| --- | --- | --- |
| Claude Code, Codex | the prompt hook, ended at 1.85 s | as it prints |
| Antigravity | the prompt's and each later model call's hook, 1.65 s | as it prints |
| Grok | the tool hook and the `Stop` hook, 2.5 s | as it prints |
| Pi, omp | the extension, which writes the letter with the prompt or the tool's result | when the reply after it ended, which can take longer than the half minute |

So a Pi or omp letter can be released while the model still reads it, and that hands it over no second time by itself: no bell rings for these agents, and the extension asks for no letters at a tool while one it wrote waits for its reply; the confirmation that follows the reply is then the letter's receipt as any is.
Only a prompt submitted before that reply ended carries the letter again, as it did before there was a check.

The answer ends only the handovers that were asked about, each by its letter and its time (`mailbox::settle_owed`), so a letter handed over again since, and one whose confirmation came first, are left as they are; a confirmation that comes after the letter was released is still its receipt.
The node only reads its records, so an answer that is lost, to the store or to a restart, is asked for again.
The node is asked off the runtime's lock on the doorbell's thread, never on the session-sync thread, and the same path serves this machine and every device, on every system.

A hook's pull can time out while the store still answers it: the letter is handed, the hook prints nothing and records nothing, and before this check the letter was never rung for again (found in the review of with-hide/hide#4257).

#### What a hook keeps

A hook that printed letters keeps a record of them on its machine before it asks the core to confirm them, and drops the record once the core did (`delivery::confirm_printed`, `hide_agent_hooks::owed`).
Why a confirmation failed does not matter, nor whether the hook lived to see it: refused, unanswered, or cut off by the hook's own end, the record stays, and the core takes its letters in when it asks.
So a letter with no record was not printed, with these exceptions, in which the letter reaches its agent again with each bell it has left (three in a round, a round every half hour, as any letter), under the same id, until one of its handovers is confirmed or recorded:

- the hook is ended between its output and the record, a few milliseconds of one small file's write;
- the record cannot be written (cause `owed_record`: a full or refusing disk, or a bundle past 64 KiB of ids), or 256 newer ones pushed it out;
- the pane's agent moves to another pane within the half minute, which has no record of what the first one printed.

Each handover has a file of its own under the hooks' own records (`hide_kit::layout::owed_confirmations`, `owed-confirmations/` in the records folder of the daemon the hook asks, [agent-hooks.md](../agent-hooks.md#where-the-hooks-keep-their-records), or an installation's own folder in it; a node resolves the records folder of the state folder and installation it serves and names only what sits below it, `hide_kit::layout::owed_confirmations_in`), named by its pane, session and letters, so two hooks of one pane never write or drop each other's.
The node answers with the letters of the newest session among the pane's records, at most one bundle; the core confirms them only for a recipient of that session.
A handover drops every file an hour old (`OWED_KEPT_MS`) and, past 256 (`OWED_RECORDS`), the oldest.
A record a build cannot read, written by the one an update or a rollback put in its place, names no letter to it and holds up none; it goes by its age.
The write skips the full disk barrier a file that must outlive a power loss needs, since every pane ends then, and costs what the other small records a prompt hook writes cost.

### One bundle per handover

Every path that hands an agent its waiting letters gives them as one bundle, whatever their senders: the prompt hook, the tool-result and pre-tool handovers, the turn-end handover and `hide inbox` (`mailbox::bundle`, the one place it is decided, so every agent kind and system gets the same bundle).
It exists because one chatty sender used to fill every handover: on 2026-11-03 a mission's Conductor received 505 letters in about 13 hours, 143 of them progress letters from one worker, and read each stale checkpoint in full, five at a time, while 109 of them were still unread when that worker's next one arrived.

- The letters are grouped by sender, each sender's group where its first letter comes, the letters a bell rings for first.
- A `request` or `block` is always shown in full and never folded: a folded question would go unanswered and its sender would stay stuck.
- Of every other kind (`progress`, `report`, `reply` and the letters of Hide's own roles), each sender's newest three (`SHOWN_PER_SENDER`) are shown in full, and its older ones are folded into one line before them: the sender, how many in the interface language's words for the bell line's waiting count ([The bell line](bell-and-composer.md#the-bell-line): `외 N통`, `and N more`, `另有 N 封`, `ほか N 通`), and `hide letter show <id>` with the newest eight folded ids.
- A sender with three or fewer such letters is shown exactly as before: all in full, no fold line.
- A folded letter is neither deleted nor rewritten; it stays in the ledger, opens with `hide letter show <id>`, and `hide inbox` lists every folded id under `folded`.

Taking the bundle takes every letter in it, folded ones included, with one confirmation: a hook's flushed confirmation as before (a confirmation takes at most 1024 ids, `BUNDLE_LETTERS`, which the open-letter limit keeps a bundle under), and for an agent with no prompt hook the one `ack_command` `hide inbox` prints, `hide inbox ack <bundle>`.
The bundle token is the newest listed letter's id, `~`, and the first 12 hex digits of the SHA-256 of every pending letter the answer listed, shown or folded, in the ledger's order (`mailbox::bundle_token`), so it takes exactly the letters that answer carried: a letter that came after it stays pending, and a set below its newest that is not the one listed, such as one taken meanwhile by a hook, is refused `bundle_changed` with nothing taken, and `hide inbox` again prints the bundle as it is now.
A folded `report` still ends its parent's watch.
`hide inbox` gives the caller's own letters that came back apart, under `returned` (those that ended `no_recipient`, and those that ended `expired` at the update to this build, until acknowledged), so a letter coming back never reads as one received: each names the recipient that did not get it, and `bell_failure` why its last bell failed when one did.
The sender clears a returned letter with `hide letter ack <id>`, which stamps `return_acknowledged_at_unix_ms` and takes it off `returned` (and legacy `hide inbox`) while keeping its returned `state`; an older build drops that optional field at its next save.
The 8 KiB cap still holds: each sender's fold line goes before its letters, and a sender whose fold line no longer fits, or a letter the cap leaves out, is neither shown nor taken; it waits for the next handover with the remaining-count line, so a folded letter is never shown in full later because its newer letters were taken first.
When the questions and blocks alone pass the cap, the line and `hide inbox` guidance are what is left, as before.
A connected device whose kit is older than this build is not held up by bundles: its `hide` sends no `bundle` on a pull or `hide inbox` (`Command::Pull`, `Command::Inbox`, `HookCommand::LetterPull`), and the core answers it as before bundles (`mailbox::Bundling::Legacy`): oldest first, nothing folded, at most five letters a handover, which is all its hook confirms, and `hide inbox` with an acknowledgement per letter, since that `hide` has no `--ack`.
Such a kit also predates `hide letter`, so each letter's `Full letter:` line and `ack_command` name the command in the spelling that `hide` runs, the retired `request` topic word (`mailbox::LEGACY_LETTER_TOPIC`), which every later build still reads.
So the operator can update the app before a device, and the device's letters keep flowing five at a time until its kit follows; the path goes once no kit older than this build can run.
A kit of 1.2.12 or 1.2.13 sends `bundle` but predates `hide letter` too, and is told `hide letter …` like a current one: its `hide` refuses that spelling with `unknown command` and lists the `request` commands in its `--help`, so its agent loses no letter, and the gap closes when the kit follows ([INSTALL.md: What each system supports](../INSTALL.md#what-each-system-supports)).
The installed prompt hook supervises one guarded internal operation with a 1.85-second deadline inside the two-second caller budget, including Memory, filesystem, output and diagnostic work.
The internal operation requires positive owner proof and inherits the runtime payload and output streams; it confirms only after its output is successfully flushed.
Failure leaves actual intake unconfirmed and attempts a rate-limited private diagnostic inside that same budget, under the cause of the step that failed ([agent-hooks.md](../agent-hooks.md#what-a-hook-records-when-it-fails)).
A blocked diagnostic store or output stream can prevent the diagnostic from finishing; the outer timeout performs no filesystem or output tail that could hold submission open.
CLI output collection uses the canonical platform capture, with a 64 KiB bound and no reader thread or blocking join after timeout.
Cleanup uncertainty is a separate private diagnostic field and never authorizes confirmation.
Manual `hide inbox` and `hide letter show` remain available when the hook is missing or fails.
Pi's and omp's extension holds the same 1.85-second prompt budget around its helper call, which itself stops at 1.65 seconds so the process start fits; past the budget the prompt goes on unchanged and the cause lands in the same private diagnostic (cause `plugin` for helper calls the extension skipped or gave up on).

The engine has no atomic composer guard.
Hide checks the occupant before and after the durable reservation and checks its memory state immediately before the off-lock pane write, but external input to the pane (another terminal attached to it, for one) can race that final write.
That residual limit is the approved D-18 boundary; external input is not represented as a Hide key event.
In Grok another terminal's or another tool's keys can open `/model`, `/resume` or history without Hide knowing: a bell there can be swallowed as a model name or search.
The same picker opened through Hide leaves an unsent draft and holds the bell.
A background workflow approval card on Grok's daemon route is not yet verified: the measured 1.0.62 session used the shell route, where `await_user` produced an idle, paused workflow rather than that card.
Until a native `blocked` status or a session wait is measured for that card, do not treat it as a proven bell hold; this remains a native-route coverage gap.
A swallowed bell moves no observed state, so `Rung` prevents another ring in that episode; at most three later episodes ring before the letter waits for `hide inbox`.
