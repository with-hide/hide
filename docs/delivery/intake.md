# Safe intake and the held letter

- Code: `hide-core/src/runtime/delivery.rs`, `hide-core/src/delivery/doorbell.rs`, `hide-core/src/delivery/composer.rs`, `hide-agent-adapter/src/composer.rs`, `hide-core/src/session_sync/coordinator.rs`, `hide-core/src/runtime/held_letters.rs`
- Index: [delivery.md](../delivery.md)

## Safe intake and manual fallback

A doorbell types one line that says what arrived ([The bell line](bell-and-composer.md#the-bell-line)).
It is typed when every one of these hide-owned facts holds, and the verdict reads no terminal screen, so a redrawn footer or a user's statusline cannot change it (the one screen read, of a composer held as a draft, happens before the verdict and can only release that draft, [Reading the composer](bell-and-composer.md#reading-the-composer)).

Whether the agent is at rest, works or waits for the operator is the core's one turn, the same answer its row is drawn from ([status-model.md](../status-model.md#where-each-axis-comes-from)): the hook's turn first, then the session read, then the engine (`agent_state::agent_turn`).
The runtime lays it on the pane's delivery observation where it lays the hook's and the session read's facts, and it stands only for the pass that last observed the pane and the engine state it was laid under (`Observation::projected_turn`).
A sync pass observes the engine's list for delivery and lays that pass's turn in one step under the lock: for this machine the session ingest observes the payload before it lays the pane moves, the label overlay and the hook's facts on it (`ingest_observed_session`), and for a device its coordinator's first step does the same before the session is projected outside the lock (`observe_device_session`).
No ask and no bell therefore meets an observation without its turn, and a turn laid by an earlier pass is never read with a newer observation: each observation carries its pass's number (`observed_generation`), so a question the session read finds while the engine's state and sequence stay the same never rings on the turn before it.
Only that step lays a turn (`ObservedPass`): every other ingest, such as an editor's close status read with the overlay the runtime held before, observes nothing and lays nothing.
A letter holds as `turn_unprojected` only while a pane move this machine runs draws the moved pane as it was before the move (`overlay_pane_moves`), which the screen draws too, until the move's barrier is released.
Whether the pane takes input now is apart from the turn, and a row shown at rest is never read as safe to type into: the gates below on the engine's own state, Hide's input clocks and the composer decide that.

- The turn has no approval prompt and no question or plan approval of the agent's own waiting.
- The turn is at rest; or it works, the adapter declares no tool-letter intake and the letter's wait is over, counted from when the turn began to work ([Letters while the agent works](letters-while-working.md#letters-while-the-agent-works)).
- The engine knows the agent's state (`idle`, `done`, `working` or `blocked`, with a state sequence), and does not hold it at its blocked prompt, where its prompt operation refuses (`agent_blocked`): a pane the engine reads `blocked` under a turn whose hook reports it working, with no prompt, is held `not_ready`; under a turn its hook reported ended, that `blocked` is the turn's approval and holds the letter as `blocked`, unless the operator's own keys since the agent came to rest opened it, as `/model`, which is held `not_ready` as under a working turn ([status-model.md](../status-model.md#where-each-axis-comes-from)).
  A kind that takes letters at its tools is not rung while the engine reads it `working`, whatever the turn says, since the engine reads Grok's plan review as work.
- Neither the engine's state nor the turn changed in the last 30 seconds.
- Hide has routed no key to the pane for 30 seconds.
- No input hide routed is newer than the later of the pane's last submission and the last time the agent took input and set to work (the turn's `took_input_at`, `agent_state::agent_turn`).
  Typed keys, a pasted attachment, a phone key and the keys of an agent's own find box all count as input, and none of them, Enter included, counts as a submission.
  A submission is a prompt hook that ran with the pane's own native session id, which the hook passes with its letter pull (`LetterPull`), or a phone reply.
  The agent takes input when its turn begins and when it goes on after the operator answered its ask or after its wait, which is how an answered menu or a custom slash command that starts a turn clears the hold; a pass the engine could not read (`unknown`) between two working ones takes nothing, so a refused screen never clears a real draft's hold.
  A key after both is an unsent draft, an Esc-restored prompt or a recalled input; a pane held by one stays held until the next real prompt, or until its composer is read empty ([Reading the composer](bell-and-composer.md#reading-the-composer)).
- The pane still hosts the native session the letter was written for, and the agent kind is one the bell targets.
- For Claude Code, Codex, Grok, Pi, omp, Antigravity, Hermes, OpenCode and Gajae-Code, whose session readers report turns (`SessionFormat::reports_turns`) on a node that advertises that reader (`agent_turn::record_reports_turns`), a read made for the engine's current state says no native question or plan approval waits for the operator (see [A menu the engine reads as a stop](bell-and-composer.md#a-menu-the-engine-reads-as-a-stop)).
- The engine does not report the agent as starting or not ready.
  It reports readiness for every agent it lists: launching (`launch_pending`) while a start it typed settles or is blocked, not ready while the program takes no input (it has not shown, its holder could not say what holds the terminal, the terminal is editing lines, or the 3 s since it took the keys or had its question answered have not passed), and ready otherwise (`PaneAgent::readiness`, `PaneAgent::takes_input`).
  An agent the operator started by typing its program in a shell, the usual way a lead is started, has no start of its own, so only whether its program takes input decides it.
  Only a launching or a not ready report holds the letter.
  The engine ends a pending start itself, at its settle (3 s after the start, once the program takes input and its screen rests) or at its 120 s deadline, and the coordinator reads the session again at that moment, so the core reads the start settled and the letter is judged again ([ARCHITECTURE.md](../ARCHITECTURE.md#agents-on-the-cores-own-engine)).
  A start whose screen asks a question (a trust or login prompt at launch) stays pending past the deadline until the question is answered, and its letter waits until then; answered past the deadline, the start ends at once and the agent reads not ready for the 3 s its next screen takes to draw.

The operator's own waiting words go at the same rest, before any letter ([ARCHITECTURE.md: The operator's waiting line](../ARCHITECTURE.md#the-operators-waiting-line); PRD desk-queue D-02, D-13).
Each pass sends the pane's next waiting line on this verdict, unless it is a task start's first prompt, which goes when the engine takes input as the start's own typing does ([The input ladder](input-ladder.md)), without the kind a bell targets, the wait over a working turn and the 30-second quiet (`doorbell::judge_operator`), since the words are the operator's and every agent with a session input takes them, and while a line waits there and the pane rests by that verdict, a letter's verdict is `operator_line_first` (`Hold::Queued`), so its bell rings at the rest after the turn the line opened; a bell the doorbell lets into a working turn (five minutes, `--now`) rings as before.
A letter's own verdict, its working-turn bell and a `--now` letter are otherwise as they were, and `hide pane send` and `hide letter send --force` never enter the line.

The engine's `blocked` status holds every permission or selection menu it reports that way.
For a menu it reports as idle or done, a bell target also needs Hide's draft record or a native session wait to hold the bell.
Claude Code and Codex can be rung at rest and while working; Grok can be rung only at rest, with Hide's draft guard and the native-session wait guard below; Antigravity, Pi, omp, Hermes, OpenCode and Gajae-Code can be rung only at rest, and only when the composer read right before the bell shows their empty prompt (below).
Enabling another target needs its menus measured on the pinned CLI, with the unsafe and unknown cells named in its pull request.
Every screen a bell can meet is a scene each agent declares, with the door the journey opens it through and the finding a survey recorded ([VERIFICATION.md](../VERIFICATION.md#agent-scenes)); every finding is unknown until a survey closes it, and `bell` is still declared by hand, so no declaration changes until a finding does.
The adapter declaration is a reviewed product decision, never changed by a measurement.
The shared agent adapter declares bell eligibility separately from prompt intake, spawn refusal and session format; its contract requires a submission hook and either prompt context or a turn-end intake hook for every bell, and adding prompt intake alone never widens the bell targets.
Claude Code's plan approval reads `blocked`; Codex's does not, and the session read guards it instead (next section).
Cursor is not a target: its menus have not been observed, and the agent checks leave Cursor out by the operator's decision of 2026-10-17.
Grok is a target at rest: a kind with tool letters never receives a working bell, so its plan review, which the engine reads as `working`, is held.
Its bell uses the same engine prompt submission (`prompt_agent`) as every bell target; its prompt hook records the submission and recognizes the saved line, but prints and confirms nothing.
The bell turn takes its pending batch at the first `PreToolUse`, or at `Stop` if it calls no tool.
The following observations were made on 2026-10-18 with Grok 1.0.52 and 1.0.62 under isolated Herdr 0.9.5 (Grok detection manifest 2026.10.05.1), answered by a scripted stand-in model.
The picker observations below used the then-current `pane.send_input` and Enter path; they are not evidence for `agent.prompt`.
Grok's three hooks did the same on both versions:

- `UserPromptSubmit` runs with the prompt and the session id, but nothing it prints reaches the model (Grok's hooks guide: "stdout of an allowing hook is discarded").
- A `PreToolUse` hook's `additionalContext` reaches the model after the tool's result, which is how Grok's letters are handed over while it works.
- A `Stop` hook's block reason reaches the model as "Stop hook feedback", and the turn goes on.

| Scene | Herdr 0.9.5 read | What the line did | Seen on |
|---|---|---|---|
| At rest, over the welcome panel or a suggested next line | `idle` | Submitted as one prompt | 1.0.52, 1.0.62 |
| A turn running | `working` | Waited in Grok's own queue and ran as a turn of its own after the current one | 1.0.52 |
| Shell and file permission menus | `blocked` | Typed into the shell menu, chose nothing | 1.0.52 |
| A question (`ask_user_question`) | `blocked` | Chose the first option with the line's `1` | 1.0.52 |
| Plan review (the terminal title says `Running: Plan: Exit`) | `working` while it waits | Opened a comment on the plan and was lost; the same text typed as keys approved the plan with its `a` (1.0.52) | 1.0.52, 1.0.62 |
| `/model` picker | `idle` | Taken as a model name: "Unknown model" | 1.0.52 |
| `/resume` picker | `idle` | Taken as a search; the picker stayed open | 1.0.52 |
| Folder-trust question at start, before Grok has a session | `idle`, ready | Its Enter trusted the folder; the missing native session holds the bell today (`session_changed`) | 1.0.52, 1.0.62 |

Cursor's letters at rest are read through `hide inbox`; Grok's rest bell opens a turn that takes them at a tool call or turn end, and while they work their own tool hook hands due letters over ([Letters while the agent works](letters-while-working.md#letters-while-the-agent-works)).

#### A screen that must read as agy's empty prompt

Antigravity is a target at rest (with-hide/hide#2580, the operator's decision of 2026-11-19), and the bell types into it only when the screen read right before the bell ([Reading the composer](bell-and-composer.md#reading-the-composer)) shows agy's empty prompt: the `>` line between its two rules with nothing typed, at most its mode hint in palette grey, and under the bottom rule its status line beginning `? for shortcuts` and no other row.
Every bell already reads the composer of a kind that declares one right before it types (`clear_to_type`), so this guard is the composer declaration's, not a second check: a screen that is not that prompt holds the letter as `composer_unconfirmed` (or `draft` for text) until the prompt is back, and, as for every bell target, a prompt the operator submits meanwhile is told only how many letters wait, never given them.
A kind with tool letters is never rung while it works, so a letter due during a turn goes at its next model call through `PreInvocation`.
agy's prompt hook names the prompt it runs for by the digest of the event's `lastUserInput` (agy 1.4.8 and later send it; the transcript's last prompt for one that does not), so the core hands the bell's turn its letters ([Recognizing the bell](bell-and-composer.md#recognizing-the-bell)); before the bell, the hook sent no digest and every prompt took the letters.
What each screen agy shows does with the line, measured in an isolated Hide with the installed agy and the journey's fake model:

| Scene | Engine read | What the composer read says | What the line did | Seen on |
|---|---|---|---|---|
| At rest, no mode | `idle` | empty | Submitted as one prompt; its hook took the letter | 1.5.11 |
| At rest with a mode hint (`Accept-edits mode: …`, `Plan mode: …`) | `idle` | empty: the hint is palette grey, typed text is the default colour | Submitted as one prompt | 1.5.11 |
| Text in the composer | `idle` | `not_empty` | Held as a draft | 1.5.6, 1.5.11 |
| A turn running | `working` | not read | Held; the turn's next model call takes the letter | 1.5.6, 1.5.11 |
| Interrupted with Esc | `working` until the next prompt | not read | Held; the engine reads no rest after an Esc, and a doorbell test pins it. The screen is agy's ordinary prompt under `What should Antigravity CLI do instead?`, which the composer reads empty, so a rest read there would type the line as at any empty prompt | 1.5.6, 1.5.11 |
| `/` command list, `?` shortcuts | `idle` | `not_found` (`open_under`) | Held | 1.5.6, 1.5.11 |
| `/resume` session picker, `/model` picker | `idle` | `not_found` (`open_under`) | Held; 1.5.6, before the declaration read what lies under the composer, typed the line into the picker's search | 1.5.11 |
| Permission question (`Requesting permission for: …`), ask question | `working` on 1.5.11; `blocked`, or `idle` for some questions, on 1.5.6 | `not_found` (`open_under`) | Held, nothing typed: a kind with tool letters is not rung while the engine reads it working, and the composer read refuses it too | 1.5.6, 1.5.11 |
| Folder-trust question at start | `idle` with its start still pending on 1.5.11 (`not_ready`), `blocked` on 1.5.6 | `not_found` (`no_rule`) | Held, nothing typed in 75 s | 1.5.6, 1.5.11 |
| First start (theme choice) | unknown | `not_found` (`no_rule`) | Held | 1.5.6 |
| Feedback survey (`How's the CLI experience so far? Help us improve:` over `[1] Good  [2] Fine  [3] Bad  [0] Skip`), which agy opens on its own after a turn whose prompt read as unhappy, in place of its composer | `blocked` (`feedback_survey`) | `not_found` (`open_under`) | Held, nothing typed; the agent reads as asking the operator, and the letter rings once a key closes the survey: a paste there is dropped and its Enter closes the survey, so the line would be lost | 1.5.26 |
| A pane 50 or 40 columns wide | `idle` | empty: agy cuts its hint with `...` and drops the model, and its status line stays one row beginning `? for shortcuts` | Submitted as at any width | 1.5.11 |

Before with-hide/hide#3760 no rule read the feedback survey, so the engine read the agent at rest while the composer read held its letters with no end and nothing on any screen; agy's screen rules now read it as the agent's own question, as Codex's rate-limit offer is read ([Reading the composer](bell-and-composer.md#reading-the-composer)), so the hold shows where the operator acts on it.
agy's auto mode, whose hint `Auto mode: edits & safe commands auto-approved (shift+tab to cycle)` the report showed, is offered only to an account that has it, so the fake-model journey could not show it; agy draws every mode's hint on the same line in the same grey, and the declaration reads any grey text there as a hint.
A plan waiting for approval and the update notice could not be shown with the fake model, and are held all the same: an empty prompt reads empty only above agy's status line read by its words, `? for shortcuts`, so a question, a picker, a notice or a dialog drawn under the composer, even one row in place of that line, or drawn in place of its rules, is not agy's empty prompt whatever its words.
A composer holding text may lose those words (agy drops them once something is typed), so reading Hide's own line there only bounds the rows under it.
Rows above the top rule are the conversation's and are not read, so a notice agy drew there rather than under its composer would not hold the letter; no capture has shown one there.
Pi and omp are targets at rest, on the same read of the prompt right before the bell ([below](#what-pis-and-omps-screens-do-with-the-line)).
While they work their extension hands due letters over at a tool result ([Letters while the agent works](letters-while-working.md#letters-while-the-agent-works)).
Measured under Herdr 0.9.1, a built-in slash picker such as `/model` or `/resume` read as `done`, not `blocked`, for both targets, and a bell typed into an open picker was accepted by it.
Hide therefore does not take the Enter that opens a picker for a submission: the pane holds as a draft, and stays held after `/clear`, `/model` or `/help` until the next real prompt runs its hook.
The same holds after an Esc or Ctrl-C that interrupts a turn, since no prompt hook runs for it.
On Grok 1.0.62 a completed background command fires `UserPromptSubmit` with the root session id and a `<system-reminder>` describing the completed task; its digest is not the saved bell line (measured against a local fake model).
Two residuals remain: a turn the operator did not start (a scheduled wake or a finished subagent, including Grok's auto-wake turns) moves the pane to `working` and clears a half-typed draft, a prompt queued while the pane works leaves it held after its turn until the next prompt submitted from rest (its hook runs while `working` and clears nothing).
A letter that cannot be belled waits, and the reason is logged as `doorbell.held` once per change with the letter and pane ids, never with its body and never on screen; the one hold that does not end on its own, a possible draft, is shown on the pane once it has rested ([Delivering a held letter now](#delivering-a-held-letter-now)).

#### What Pi's and omp's screens do with the line

Pi and omp are targets at rest, and omo, a program built on Pi, with them (operator's mission 187, 2026-12-26); before, on 2026-10-07, a bell's Enter had opened another session from Pi's resume picker, and their letters waited for the next prompt.
The read right before the bell is what changed that: a picker, a question or a dialog stands in the composer's place, so Pi's rules hold text there and omp's `╰─` line is gone.
What each of the [fourteen scenes](../verifying/journey.md#agent-scenes) does with the line, on Pi 1.0.4 and 1.9.1, omo 5.1.193 and omp 18.7.0 and 19.4.11, or why one was not opened, stands in one place, the scene declarations (`hide-agent-adapter/src/scene_declarations.rs`, `PI` and `OMP`), beside the screens (`hide-agent-adapter/tests/fixtures/composer/scenes/`) that `tests/it/composer.rs` judges.
These are the screens a bell can meet there beyond the fourteen:

| Screen | What the row says | What the composer read says | What the line does |
|---|---|---|---|
| A question, an input, an editor or a panel in the prompt's place that an extension opens, from a command or by itself after a turn | asking in Pi and omo, stopped in omp | Pi `not_empty` or `not_found`, omp `not_found` | Held |
| A panel an extension draws over the screen (`ctx.ui.custom` with `overlay`) in Pi and omo | asking: the extension tells it ([Pi and omp](../agent-hooks/pi-omp.md)) | empty, since the prompt stays on show under it | Held, and it goes in once the panel closes |
| The same in omp since 19.2.0 | stopped | `not_found`: the panel takes the prompt away | Held |
| The same in an omp before 19.2.0 | stopped | empty | No bell rings there (below) |
| An external editor (Ctrl+G) in the terminal, or in a window of its own | stopped | `not_found` in the terminal; empty under a window | Held: the program reads no keys (`not_ready`), so nothing is typed |

**Rung only where the hook tells what covers the prompt.**
A panel over a prompt that stays on show cannot be read off the screen, so an agent declared that way (`Bell::covered_unseen`, Pi and omp) is rung only in a pane whose own hook said it tells when something covers its prompt (`HookStatusReport::tells_cover`, `doorbell::rings`, held as `cover_untold`).
The word names no agent, so another agent's plugin can say it too; an agent whose screen shows what covers it (Claude Code, Codex, Grok, Antigravity) is asked for none.
Pi's extension says it always, and omp's from omp 19.2.0, the version it reads from omp itself.
It is not said on a device whose kit is from before the word, nor by an omp that names no version.
In such a pane letters ride whatever prompt comes next, whoever typed it, as those of an agent with no bell do.
An agent kept open through an update of Hide still runs the extension it loaded, whose letters go on by the same rule: one from before the word is not rung ([An agent kept open through an update](../agent-hooks/pi-omp.md#an-agent-kept-open-through-an-update)).
The word is kept in memory only: after Hide restarts or a device's link is lost, a resting Pi, omo or omp is not rung until its next turn, since a panel that opened meanwhile could not be told.

A prediction omp 19 draws in its empty prompt is typed over while nobody touched the pane ([Reading the composer](bell-and-composer.md#reading-the-composer)).
omp drawn in another of its composer shapes (`composer.shape`), and Pi with an editor an extension put in its place, may show no prompt this read knows: the letter then waits as `composer_unreadable`, shown on the pane, until `hide inbox` or a prompt the read knows.

### Forced letters

`hide letter send … --force` puts a letter into the recipient's input now, even while it works (PRD engine-bundle-1 D-5, D-14, B4); there is no separate prompt command, and the letter is recorded, answered and retried like any other.
It is how an agent hands another agent input, and the letter's record keeps the relationship between the two.

1. Before anything is recorded, the daemon reads the recipient's visible screen off the runtime lock and judges it by the agent's composer declaration ([Reading the composer](bell-and-composer.md#reading-the-composer)), for any version of the agent (`delivery/composer.rs`, `forced_clear`).
   Text there refuses the send with `composer_not_empty`, and a screen that cannot be read empty (no declaration for the kind, no composer where it is declared, as under a menu or a dialog, or a failed or cut read) with `composer_unconfirmed`; nothing is recorded or typed, each refusal is logged as `delivery.forced_refused` with the pane and the code, and its `next_action` says to send again without `--force`.
   Text in the composer of any agent with a declaration is the agent's own, and refuses nothing, while nothing reached the pane since a prompt hook of the agent's own session took the composer: no key, no `hide pane send`, no phone reply and no typing of Hide's (`Observation::untouched_since_submission`, `composer::unless_agents_own`), as `hide pane send` takes text no person can have typed for the agent's ([pane commands](pane-commands.md)).
   That covers what a screen cannot tell from typed text (omp 19's prediction, `Composer::unmarked_suggestion`) and a guess drawn in a pen its declaration does not name (with-hide/hide#4054), and every agent's own drawing there goes once a letter is typed or pasted over it, so the letter is never joined to it ([Reading the composer](bell-and-composer.md#reading-the-composer)).
   What reached the pane is read in the order the core saw each fact, never by the time a screen's or a device's clock stamped it, so a key reported after the hook holds even when a clock that runs behind stamped it before (`Observation::submitted`, `Inputs`); a hook that arrives after the core saw the turn take input counts only while nothing reached the pane since then (`Observation::at_work`); and a `hide pane send` counts from before its write is asked of the engine until its input is noted, also when the write ends without an answer (`Runtime::begin_pane_send_write`).
   A pane no such hook has run in since the core started, as after a restart, is not known untouched, so its text refuses the send; each text taken is logged as `composer.agents_own` with the pane, never its words (operator decisions 2026-12-15, with-hide/hide#3967, and 2026-12-16, with-hide/hide#4054).
   A recipient Hide put to sleep has no input to read and is refused `force_target_asleep`, and so are a Hide Bot thread, asleep or at work, and an agent of another machine's Hide, neither of which has a pane here; an ordinary letter of any kind but `progress` wakes the first two.
2. The letter is then recorded as one sent with `--now` and marked `forced` (`Letter.forced`), and the doorbell's next pass, within 250 ms, judges it without the kind's bell declaration, the mid-turn wait, an unsettled session read, Hide's draft record and the quiet period (`doorbell::judge`); it still waits while the engine reads the agent `blocked`, while the agent's own question or plan approval waits for the operator, and, for a kind that takes letters at its tools, while it works, since its next tool call hands the letter over.
3. Right before it types the bell line, the doorbell reads the composer again, inside its eight engine calls a pass, because someone can start typing between the send and the bell.
   Text there, unless step 1's rule makes it the agent's own by the core's input record read once the screen is, or a screen not read empty, types nothing: the letter loses its `forced` mark and stays pending as a `--now` letter behind every ordinary guard, and `delivery.forced_deferred` is logged with the letter, the pane and the reason, never the screen's text.
   Until the next pass the letter is held as `draft` for text and `composer_unconfirmed` for an unread screen.

A retry of a letter ([The letter contract](commands.md#commands-and-caller-identity)) never makes a second one, and `--force` on it is not dropped (with-hide/hide#3760).
While the letter is still pending (unconfirmed), forced already or not, the retry runs step 1 as a new forced send does and then either marks that letter `forced`, which steps 2 and 3 treat as any other (logged as `delivery.forced_on_retry`), or is refused with step 1's code, leaving the letter pending as it was.
A letter the retry forces whose three bells are spent gets its next three, and one just held on an ordinary bell's backoff is tried at the next pass.
A letter forced already is read again too, so no retry forces one the doorbell has deferred meanwhile without reading its composer, and a bell line still unsubmitted in the input reads as text there; read empty, it is answered as it stands and gets no further bell.
A retry of a letter no longer pending, and a retry without `--force`, answer the letter as it stands.

The bell line names `hide inbox` for a kind the doorbell does not ring on its own, whose prompt hook then takes the letter as it takes any prompt's.
The residual is the [external-input race](#safe-intake-and-manual-fallback) every bell has: a key that lands between the second read and the bell's submission.
On the core's own engine that race is closed from the submission on: the bell is typed as a letter (`PaneHolders::letter`), and the operator's keys typed into the pane from the line until its Enter was handed over are held, 64 KiB and 3 s at most, and written after the Enter in the order typed, so none lands inside the line and none is lost (PRD engine-bundle-3-core-owns D-13, B31); text already in the composer still refuses or defers the letter on both engines as above, and Hide never clears it.
On either engine a typed letter counts as taken only once the agent's own record shows it, and one the agent did not take is handled as [Input an agent did not take](input-ladder.md#input-an-agent-did-not-take) says, never shown as delivered.

### Delivering a held letter now

A draft is the one hold that does not end on its own: an idle pane whose composer may hold the operator's half-written prompt keeps its letters until its next real prompt, unless its composer is read empty first ([Reading the composer](bell-and-composer.md#reading-the-composer)).
So the core shows it, and a composer no read finds, which does not end on its own either until the pane changes; no other hold reaches a pane.
A running mission's Conductor is the one recipient whose other holds reach the screen too, because every worker and checker of the mission waits on it: the holds only the operator can lift, an approval the Conductor waits for, a draft in its input and an input too narrow or covered to read, for a letter two minutes old or more and for Hide's notice to it two minutes after its ring first waited (`held::Holds`, one reading of letters and notices), are counted on the mission's map, in its list and in its 내 차례 on the desktop and the phone with what to do (`delivery::held`, read from the holds the doorbell publishes, never a verdict of its own; with-hide/hide-private#678; PRD letters-missions-simplify D-05, B14).
A pane or device Hide cannot reach, another conversation in the pane and bells the agent did not take are Hide's to settle, not the operator's: a wake or a later turn takes the letters, and an agent that ends hands them to the agent after it or ends them `no_recipient` ([Commands and caller identity](commands.md#commands-and-caller-identity)), so none of them is counted there.
A pane's letters and Hide's notices ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)) are shown waiting when the doorbell's last reason for a pending letter or a due status ring there is `draft` and the pane still holds that draft, or is `composer_unreadable` ([Reading the composer](bell-and-composer.md#reading-the-composer)), and the pane has rested for two minutes: no input hide routed and no change of the engine's status since (`doorbell::letters_waiting`, `WAITING_MARK_REST_MS`).
The agent row carries the counts (`letters_waiting`, `notices_waiting`) and why (`letters_reason`: `draft`, or `unreadable`), and a mission's 내 차례 counts letters to its Conductor held `composer_unreadable` as it counts a draft's, with the reason that the Conductor's pane is too narrow, or covered, to read its input (`HeldFor::Unreadable`).
Only the operator can clear that, by widening the pane or closing what covers its composer, so the mark reaches the operator; a raised child's row does not take it either, since the pane's own mark already says it.
A letter held `draft` or `composer_unreadable` for those same two minutes is not silent on the sender's side either: its sender is given the letter's status cell, which says the recipient's input box holds text someone may have typed, or cannot be seen, that the letter still waits and that only the operator moves it; and when the agent it is addressed to works or checks a node of an open mission, so is that mission's Conductor, unless it sent the letter (`runtime/held_letters.rs`, with-hide/hide#4054).
The cell stands while the letter is held so and goes once it is not, and a receiver no longer responsible for it (a Conductor that handed its mission on, a node or mission that closed, a sender gone) loses its own; a new reason reaches a receiver that read the last one as an update of its cell, with the reason in its revision's low bits (`status_cells::reason_revision`), so the same reason judged again after a restart is no news and a new one is; a letter waiting behind one whose bell the screen held is held for the same and told the same (`Doorbell::screen_held`).
Deliver now cannot let such letters or notices through, since no press makes a screen show its composer: the mark offers no press, and a `deliver_letters_now` for that pane is refused as `composer_unreadable`.
Every other hold (working, the quiet period, a launch, a menu) ends on its own and shows nothing.
The one exception to that is the operator's own answer to a mission's decision, which waits for the same holds with the operator looking at it: the banner says what it waits for (`AnswerView.hold`: `working`, `typing` for a draft or a composer not read empty, `recent` for the quiet period after the Conductor's work or the last input, `approval` for a menu the Conductor itself waits at, or the plain wait for every other hold) and, for all but `approval` and the plain wait, offers `지금 보내기`.
The press is a `mission_answer` with `now: true` for the question's key; it is accepted only while the doorbell holds that answer and once (`mission.answer_now`, a refusal is `mission.answer_now_refused` in the log), and the doorbell then judges the answer as a forced letter ([Forced letters](#forced-letters)): past the Conductor's work, the quiet period and Hide's draft record, with the composer read empty right before the typing, never over text on its screen that someone may have typed (text there is the Conductor's own while nothing reached its pane since its last prompt, as for any letter).
When the composer is not read empty the press is dropped (`AnswerHold::Forced` goes back to the earlier reason) and the answer waits as before, so the screen is not read again every few seconds.
The press lives in memory like the hold does (`Missions::answers_forced`, kept only for an answer still waiting).
The counts are every letter and notice held there, which the bell turn brings together; a pane whose held letters have all spent their three bells shows nothing, since pressing could ring none, unless a notice is held there too, whose ring has no such limit: the mark then shows and counts both, and the press rings the notice.
The core decides on each doorbell pass, under the short lock the pass already takes to publish its holds, and keeps the answer on the pane's agent row (`letters_waiting`), so the mark costs one publish when it appears and one when it goes, never one per pass.
A pass compares its letters' holds and its notices' holds with its last copy in place, outside the lock and bounded by the open letters and the rings due, and hands the runtime each only when that part moved; an unchanged pass hands over neither map, so under the lock it skips the mission-hold digest (`Holds::operator_digest`); the pane marks are read only while a hold the operator would see exists.
A take (a prompt pull or `hide inbox`) drops from the runtime's notices the cells it gave, at once and for the taker only, and leaves a sibling it did not take held; notices a pass hands over keep only the cells a ring is still due for (the same cell and episode stand, neither seen nor rung), so a pass that read its rings before a take never brings a taken cell back, a one-shot news cell forgotten at the take included.
A held notice that reaches its two-minute mark on an idle Missions screen is announced once by the coordinator tick that already runs (`tick_mission_views`), with no thread of its own; each change logs `letter_mark.shown` with the pane and the letter and notice counts, or `letter_mark.cleared`.
A key typed into the pane restarts the two minutes, so the mark leaves while the operator works there.

Deliver now is one event, `deliver_letters_now {pane_id}`.
The press is the operator saying the composer holds nothing of theirs: the pane's observation records the input it releases (`released_input_at_unix_ms`), so input up to it is no draft, the pane's composer mark is removed, and the mark leaves at once.
The doorbell's next eligible pass then rings with every guard it always applies (the engine's readiness, the actual composer, the reservation, the last memory check) and types the same line ([The bell line](bell-and-composer.md#the-bell-line)); the prompt hook takes the letters as it does for any bell turn, and a held notice's ring goes the same way, its composer read right before typing (`ring_status`).
The press releases the recorded draft hold only: actual text, a menu or an unreadable composer still holds the letter until the composer reads empty.
Nothing clears or submits the operator's draft.
Input after the press is a draft again and holds the letter as before.
A press the mark no longer stands for changes nothing and logs `deliver_now.refused` with `no_letter_waiting` (the doorbell has not shown it, or it left), `pane_unavailable`, or `pane_not_at_rest` (a key reached the pane or its status changed since the last pass); an accepted press logs `deliver_now.released` with the pane and the letter and notice counts.
Neither reaches the screen, and nothing changes on the sender's side.
[UI_BEHAVIOR.md](../UI_BEHAVIOR.md#agent-panes-and-the-agents-explorer) owns the pane header pill and the sidebar row's envelope that draw it.
