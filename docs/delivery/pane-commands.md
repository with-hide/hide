# Pane commands, worktree removal and verification

- Code: `hide-core/src/pane_command.rs`, `hide-core/src/runtime/pane_command.rs`, `hide-core/src/worktree_command.rs`, `hide-core/src/coordination/identity_wait.rs`, `hided/src/pane_cli.rs`
- Index: [delivery.md](../delivery.md)

### A registration that waits for its agent's session

An agent Hide started is registered from the session the engine shows in its pane, and some agents show none until their first turn.
Codex 0.163.0 runs the session hook that Hide's integration reports from only when its first turn starts, for `codex fork <id>` as for a new start; Claude Code runs its hook when it starts, so its spawns and forks register at once.
Instead of failing after a fixed time, such a registration waits in the ledger (`identity_waits`, `coordination::identity_wait`) until the engine shows the session, and the core finishes it then.

`hide agent spawn` still waits up to 5 seconds for the child's session.
The agent runs by then, so an agent list the engine does not answer inside that wait is logged as `identity.read_failed` and read again, never taken as the spawn's failure: a spawn that ended on that read left a running child that no wait and no registration tracked.
A start records its wait before its agent runs, so the start holds its place whatever fails once the agent runs, and with all 64 waits held nothing starts; when no session shows in that time it keeps the wait and answers `native_identity_unavailable`, an error with no agent, whose next action says the agent started and Hide registers it when it reports its session; the pane and the agent stay as they are, and nothing is typed again.
Each such answer is logged as `spawn` / `identity.waits` with the spawn, the pane, the cause and what the core has heard from the agent's hook in that pane (`hook_heard`): `none` when no report from it reached the core, `report` when reports came and none named a session, and `session` when one did; a spawned agent's session comes to the engine only from its hook, so `none` is a hook that is not reaching the core, which no wait outlasts (with-hide/hide#2741).
Until the child is bound, `hide agent list` does not show it, the parent has no watch on it and its pane carries no lineage tokens.
Once the engine shows the session in the spawn's pane under the spawn's agent name, the lineage writer binds the child as the spawn's own answer would: the registration with its parent, or for a handoff its origin, the initial watch of a delegated child, and the lineage tokens on its pane, logged as `identity_wait.bound` with the wait, the agent and the pane.
Running the same command with the same intent then answers that child from the spawn's receipt and types nothing.
Asked again before the session shows, it answers `native_identity_unavailable` and keeps the one wait; asked after the session shows but before the core settled the wait, it binds the child itself, which ends the wait, and the core then finds no wait to settle, so either order leaves one registration and no wait.

Fork agent records the wait once the fork's agent has started: the source is registered then, while it is the execution that was forked, and the fork once the engine shows the fork's own session, as the operator's root whose origin is the source ([status-model.md](../status-model.md#where-a-parent-comes-from)).
The source's consent is the wait, so a fork whose source closed while the fork rested still names it as its origin.

A wait ends without a registration when its pane closes (`pane_closed`), when its agent ends and the engine no longer lists the agent's name in the pane (`agent_ended`), or when another session shows in that pane (`pane_taken`).
A bind the ledger refuses ends the wait with that refusal, such as `parent_unavailable` for a spawn whose parent registration ended, and so does a registration that cannot be made of the agent as the engine shows it, so nothing is asked again for an agent that cannot be registered.
A late session past what a registration keeps ends the wait as `session_too_long`, and the pane a spawn made for it is closed, as the spawn's own answer closes it; a fork's pane is the operator's and stays.
Each end is logged as `identity_wait.ended` with the wait and the reason, and for a spawn's wait the spawn and what became of its brief (`SpawnRecord::brief_phase`: `none`, `not_typed`, `confirmed`, or `sending`, `typed`, `launched`, `queued` or `lost` with `_unconfirmed`, never "undelivered" for a brief that may have arrived); `agent.ended` says the same of a spawn's registered child, and nothing reaches the screen.
A bind of a spawn whose brief is not typed yet registers the child and leaves the spawn open, so the same intent types the brief once and completes it.
An agent's absence is judged only by an agent list read after the wait was recorded, because a list asked before may predate the agent's start.
While a start's run holds the start line its wait is the run's alone: a list read meanwhile judges nothing of it, a settle the writer planned before the run took the line is answered `held`, logged as `identity_wait.held` and asked again, and once the run lets the line go each machine the start waits on reads its session again, the first list after it is left to the next, and that one judges it even when nothing changed.
A start whose agent the engine says ended before it took its brief ends its own wait, so it holds no place from that answer on.
A settle that failed, such as one the store did not take, is logged as `identity_wait.settle_failed` and asked again at the next agent list, as a failed token write is; a settle converges, so a repeat binds or ends the wait once, and a queued settle is never asked twice.
At most 64 waits are held at once: a spawn past that answers `identity_waits_full`, whose next action is to give one of the waiting agents a first prompt or close its pane, and a fork past it is logged as `registration_failed` with that code.
The waits ride on the session reads the engine's changes bring, with no engine read of their own and no work under `Mutex<Runtime>`; a wait left to a later list has its machine's session read once more a second later (`session_sync::coordinator`), so a quiet machine still judges it, and an unchanged list with unchanged waits plans nothing, unless a wait was left to a later list or handed back.
A ledger with no wait writes no `identity_waits` field, and a build from before waits ignores the field.

## Pane commands

`hide pane read <pane> [--lines <n>]`, `hide agent read <agent> [--lines <n>]`, `hide pane send <pane> [<text>] [--key <name>]... [--enter] [--paste]`, `hide pane open --beside [--focus] -- <command>` and `hide checkout purpose <text>` are an agent's reads of and input to the panes of its machine, and its checkout's purpose (PRD engine-bundle-1 D-5, D-13).
A local terminal can read and send input through the running daemon.
Opening beside the caller and changing the checkout purpose require a pane, and a checkout-only credential cannot run pane commands.
The daemon admits the caller's pane and checkout on the core's owner thread (`Runtime::prepare_pane_command`), and the engine calls run on the caller's task, off the runtime lock, through the engine boundary (`hide_core::pane_command`); nothing they do is recorded in the ledger.

- They reach the pane the id names: a bare pane id is a pane of the caller's machine, `remote:<device>:pane:<id>` a pane this core runs on a device, and `core:<device>:pane:<id>` or `core:<device>:agent:<id>` one another machine's own core keeps, which is read by that core and never typed into ([Another machine's agents](ps-and-machines.md#another-machines-agents)); `hide ps` and `hide agent list` print each pane in the form that reaches it, to pass as written; an agent is named as a letter's target is, by its name, registration id or pane, and two agents of one name are `target_ambiguous`.
- A read prints the pane's last 120 lines unwrapped and without styling (`recent_unwrapped`), at most 2,000 (`lines_out_of_range` past it); `--json` prints the answer line `{"ok":true,"value":{"pane","text","truncated","input"}}` instead.
  `hide pane read <pane> --source visible --format ansi [--json]` reads the whole visible screen with its physical rows and styling through the engine's existing `read_screen` operation, without taking over its terminal connection.
  Both options are required together, and this whole-screen form refuses `--lines`; the ordinary read and `hide agent read` keep their defaults.
- A read of a pane Hide observes an agent in also says whose the text in the agent's input box is, so no reader takes the agent's own suggestion for someone's unsent words (Hide Bot did on 2026-12-04, telling the operator a Claude Code suggestion was their draft).
  The answer carries `input: {author, text}`, judged by the agent's composer declaration, the one the doorbell reads ([Reading the composer](bell-and-composer.md#reading-the-composer), `Composer::input`).
  The whole-screen form judges the screen it returns.
  The ordinary read obtains its text and the styled active screen from one terminal state in the pane holder, regardless of where the operator's viewport is scrolled.
  It gives that combined read one second, including a holder still starting and the node link on either machine.
  When the combined read fails or times out, it asks once for the ordinary text and answers with `unknown`.
  A node built before the combined read already supplies the ordinary text, so its answer adds `unknown` without another ask.
  `author` is `empty` (nothing, or only a hint the agent always draws), `suggestion` (only the agent's guess at the next prompt, in the pen its declaration names for one, `Placeholder::suggests`), `typed` (text no declared drawing explains, less any cell in a suggestion's pen, as Grok leaves the rest of its guess after typed letters) or `unknown` (the style cannot identify its author or Hide could not read the input box).
  `text` is what the box shows, or null when empty or unreadable.
  An unreadable box records `pane_command.input_unread` with its reason (`not_found`, `screen_unavailable`, `read_truncated`, `read_failed` or `kind_undeclared`) and no screen text.
  A pane with no agent has no `input`, and neither has the answer of a daemon built before it; the printed read ends with one `[hide: input box: …]` line for every author but `empty`, and the whole-screen form prints the screen alone.
- `hide pane send` types the text, then presses the keys in order, then Enter, and answers `{"pane","text_sent","keys_sent","enter_sent"}`: what the engine took, never what the agent did with it (`enter_sent` is an Enter written, not a prompt taken).
  Keys after text go with it as one submission (`Engine::send_text_then_keys`), as a letter's Enter does: the pane's holder writes the text, waits the prompt's gap (`hide_node_link::prompt::PROMPT_SUBMIT_DELAY`, 300 ms) and then presses the keys, with what a prompt's text carries for its agent (`prompt_text`, an arrow after the text for Codex on Windows), since an agent that reads fast keys as a paste takes keys close behind them as part of it: Codex reads an Enter within 120 ms of a burst's last key as a line break since 0.174.0 (openai/codex#63785).
  A guest's pane on this machine, which no engine of this core holds, takes its text and Enter as the same submission, which the guest's node types from its tap for the agent the guest's core told runs there ([ADR 0043, A guest's panes on the host](../adr/0043-guest-node-on-the-host.md#a-guests-panes-on-the-host)).
  The keys are Hide's own names, `esc`, `enter`, `tab`, `shift-tab`, `up`, `down`, `left`, `right`, `backspace` and `ctrl-c` (`engine::keys::PaneKey`), which the engine turns into the keys the pane's program takes; at most 32 a send (`too_many_keys`).
  Text without `--paste` is one line with no control character (`text_invalid`), since a line break or an Escape would act as a key nobody named; with `--paste` it keeps its line breaks (each sent as a CR, as a terminal pastes) and tabs, never an Escape that could end the paste early, and goes in as one paste, which the engine brackets when the program asked for bracketed paste.
  A paste is taken only by an agent the agent journey's `composer` cell measured taking one whole (`AgentId::takes_one_paste`): every agent but Grok on Windows, and nothing on a pane with no agent or a device whose system Hide does not know; anything else is refused `paste_unsupported` before anything is sent, never typed line by line in its place.
  Keys alone or Enter alone are a send; nothing at all is `nothing_to_send`, and every limit is checked before any write.
  Sends to one pane run one at a time, and a send to the pane of an agent being put to sleep is refused `pane_asleep` (the input gate, [ARCHITECTURE.md](../ARCHITECTURE.md#agent-sleep)).
  Right before its first write the send asks the two rules a held letter waits on: input in the pane since its last submission that no send wrote (`Observation::person_draft`) and text the agent's composer reads now (`composer::forced_clear`, [Forced letters](intake.md#forced-letters)); only both together, a draft a person may still be writing, refuse it with `composer_not_empty`.
  Whose input is whose is counted, not timed: every input noted in a pane raises its `input_generation`, and a send's own write marks the generation it left (`pane_send_generation`), so text a send left in the composer does not hold that agent's next keys, and a key a person types after it, or while the write was on its way, stays theirs (`Runtime::note_pane_send_write`).
  The send reads the generation before its composer read and checks it again right before each write; input that came in between stops it there with `operator_typing`, nothing more written, and so does input during a text sent alone; a person's keys typed during a submission wait at the pane's node and are written after it (PRD engine-bundle-3-core-owns D-13).
  Measured on Codex 0.175.0 on 2026-12-11, Codex alone in a terminal: `/status` with its Enter milliseconds behind it stayed in the composer and with the Enter 300 ms behind it opened; before the submission, the text and its Enter were two writes milliseconds apart, and Codex 0.166 left `/hooks` in the composer the same way (2026-11-01).
  A screen no one typed into since the agent last took input, such as a hooks review, a trust question or a menu, takes it even where the screen reads as text, as Codex 0.166's hooks review does by drawing its list cursor `›` where its composer prompt would be, since that is the screen a send exists to answer; a pane with no agent is not read.
  That is the only refusal for what the pane shows: a send is never refused because the agent asks a question, an approval or a trust, so one agent may answer or approve for another.
  Hide does not certify that consent; the operator decides how much agents approve through each agent's permission choice in Settings > Agents.
  A write whose answer was lost answers `send_unconfirmed`, since it may have landed, and a person's input before a write or during a text sent alone `operator_typing`; each carries `sent`, `{text_sent, keys_sent, enter_sent}`, what is known to have landed (`pane_command::PARTIAL`), in the CLI's `error.sent`. A refused write is `pane_unavailable` with nothing sent. `keys_not_sent`, keys refused after their text landed, comes only from an older Hide's core a send is forwarded to, and stays in the contract for it.
  Every send is logged as `pane_command.sent` with the caller's pane, the target pane, the text's byte count, the number of keys, `enter`, `paste` and the outcome, never the text or a key name.
  Typing into an agent's pane is input, not a letter: it has no reply, retry or record; each write the engine took, or whose answer was lost, is input routed to the pane (`pane_send`), which Hide's draft guard and the quiet period count, and only a send whose every write landed answered the agent's screen (`Observation::answered_at_unix_ms`), the answer after which a brief the agent has not confirmed may be typed again ([Input an agent did not take](input-ladder.md#input-an-agent-did-not-take)); a send that stopped partway or lost an answer answered nothing.
- `hide pane open --beside` splits the caller's pane to its right, unfocused, in the caller's checkout, waits up to 10 s for the new shell to hold its terminal alone, as an agent start does, types the command as one line of at most 1,000 bytes (`command_too_long`, under the shortest terminal line a supported system keeps whole), its Enter after the prompt's gap as a send's keys after text (`Engine::submit_text`), and answers the new pane's id; `--focus` then gives it the keyboard through the core, as a press on it would.
  One word after `--` is the command line as written, so `-- 'npm run dev | tee log'` keeps its shell syntax; several are one argument each, and the CLI quotes every word a shell would expand for its own machine's shell (a POSIX shell, PowerShell on Windows, `install::command_line_for_shell`), so `-- sh -c 'echo a b'` keeps its three arguments.
  On Windows that is PowerShell, the default shell of a pane; with another `default_shell`, such as cmd.exe or Git Bash, pass the command as one word ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
  A split whose answer never came is `pane_open_unconfirmed`, and a shell that did not take the command is `shell_not_ready` with the pane open.
  A split the pane floor refuses ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#the-pane-floor)) opens nothing and is `pane_too_narrow`, or `pane_unmeasured` while the caller's window draws the tab but has not measured it; the split waits its turn in the tab's line, and a tab still busy with eight operations ahead is `pane_tab_busy`.
- `hide checkout purpose` makes the checkout row's Set purpose write (`worktree_control::write_checkout_purpose`): the purpose token on the checkout's engine workspace and its branch description, so a worktree no tab has opened yet takes one too; at most 40 characters on one line (`purpose_too_long`, `purpose_invalid`), and an empty text clears it.
  The checkout is the one the command runs in: the CLI sends the root of the Git checkout around its folder, the nearest one holding a `.git`, and the core takes the checkout of the caller's project at that path, so `cd <worktree> && hide checkout purpose …` from another pane names that worktree, never the caller's own; a folder Hide lists in no checkout of that project is `purpose_checkout_unlisted`, and a folder outside any Git checkout names the caller's own.
  It answers the purpose and the folder of the checkout that shows it.
- Every refusal is one line, `{"ok":false,"error":{"code","message"}}`, whose message is the next step, with a non-zero exit; a limit is checked by the CLI before it asks the daemon and by the daemon again.
- They work the same on macOS, Linux and Windows: each step is an engine call, and the command line is typed into whatever shell the pane runs.

## Removing a worktree: `hide checkout remove`

`hide checkout remove <path> [--delete-branch] [--force]` removes a linked worktree of the caller's machine the way the delete dialog does ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md)): it closes the checkout's panes in the engine first, so the engine's workspace for it closes with them, and then Git removes the folder.
A plain `git worktree remove` deletes the folder and leaves that workspace and its panes open, and after a restart they come back with a directory that is gone; an agent removes a checkout Hide shows with this command instead (`.claude/skills/merge-green/SKILL.md`, step 5), and keeps `git worktree remove` for a temporary worktree Hide never opened, such as `scripts/premerge-check.py`'s.

- It is the dialog's own removal, not a second one: the runtime admits the caller under its lock (`Runtime::worktree_remove_command`), answers the dialog's questions from the command's switches, and starts the same `remove_worktree` path with its deletion gate, the host's recheck, the pane close and Git (`Runtime::start_git_worktree_removal`, [ARCHITECTURE.md](../ARCHITECTURE.md)).
  The daemon then waits on the removal's record until it ends (`hide_core::worktree_command::answer`) and answers `{"removed","repository","branch","branch_result"}`, where `branch_result` is `kept`, `deleted` or `remains` (Git refused to delete it).
- The path is resolved from the working directory and followed through links when the folder exists, so it names the folder Git lists; a folder already gone is named as written, and a row whose folder Git no longer lists, which only its panes keep, is closed the same way, which is how a workspace a raw `git worktree remove` left behind is cleaned up.
- Without `--force`, work the folder would lose (uncommitted or untracked files, a worktree or an ignored repository inside it, a status Git could not read) is refused `worktree_remove_needs_force`, naming what would be lost; `--force` accepts it, as ticking Discard does, and Git removes with `--force`.
- `--delete-branch` takes the local branch with the folder; a branch with commits its base lacks is refused `worktree_remove_branch_unmerged` unless `--force` also accepts that loss (`git branch -D`), and a base or unnamed branch is refused `worktree_remove_branch_kept`.
- An agent still working, starting, waiting, or asking a question or an approval in the worktree is refused `worktree_remove_agent_working` with its name; a finished, idle or stopped agent's pane closes with the worktree, as the dialog closes it.
- The main checkout and a locked worktree are refused `worktree_remove_blocked`, the caller's own checkout `worktree_remove_own_checkout`, and another removal in progress `worktree_remove_busy`; nothing is closed for any refusal, and none of them reaches the operator's screen.
- A removal that stopped partway answers how it ended, as the dialog's notice does: the host's reason (`worktree_remove_stopped`), programs still running in the folder after its panes closed (`worktree_remove_still_running`, with their names and pids), a pane that appeared or a worktree that changed while its panes closed, a close the engine did not confirm, a host that could not be asked, or a result that never came.
- Once Git said it removed the worktree, what is on disk decides: the host lists the worktrees again and looks for the folder, and when that list cannot be read, as on a nearly full disk, the folder alone decides, so a folder that is gone answers removed rather than `worktree_remove_stopped` with a worktree said to remain (with-hide/hide#2296, `hide_host::worktrees::remove_worktree_stopping`).
- Running the same command again converges: a removal of that path still running is waited for rather than started twice, and one that already ended answers its end; the daemon waits at most 280 s (`REMOVE_WAIT`), past the host's own bounds, and a removal that outlasts it answers `worktree_remove_pending` and keeps running.
- On a connected device the path is that device's, its engine closes the panes and its helper rechecks and removes, as the dialog does there; the command needs no open shell and works the same on macOS, Linux and Windows.

## Missions

Moved to a private document: `docs/missions.md` in with-hide/hide-private.
Its section "A merge the plan leaves to the operator" owns per-node merge ownership, the ready-PR turn and the quiet `pr` scope.

## Plans

Moved to a private document: `docs/plans.md` in with-hide/hide-private.

## Verification

Use the worktree-owned entrypoints described in [BUILD.md](../BUILD.md#two-entrypoints).
Focused checks are:

```sh
bash scripts/verify-cargo.sh test-scoped -p hide-core --lib delivery:: -- --nocapture
bash scripts/verify-cargo.sh test-scoped -p hide-session --lib session_activity -- --nocapture
bash scripts/verify-cargo.sh test-scoped -p hided --test it node_session_activity::
```

A filtered run must execute the expected named tests; zero selected tests is a failed check.
The remote mailbox lane (`hided/tests/it/remote_delivery.rs`) waits for the daemon's own doorbell to ring each recipient and hands that pane's prompt hook the line the letter kept, so it crosses the bell's recognition over the node link; its provider panes carry one finished Claude conversation each, because the doorbell rings a Claude Code pane only once its session read says nothing waits.
The helper executable tests use private homes and fixture transcripts, pair JSON-line responses by request ID, and cover activity success/refusal, privacy, kit coexistence, normal exit and abrupt owner loss.
Each fixture launch and capture shares an absolute five-second deadline and a combined 64 KiB output cap; provider sessions and the installed helper are never used.
The full Rust test and lint lanes still apply to the final committed head.
Actual Linux and Windows OS-contract runner results are required for the state-machine, ledger and activity portability claim; declaring a workflow does not prove it passed.
On Windows the `windows check` lane opens the ledger from a real state folder, registers two agents, sends a letter and reads it from the recipient's inbox and back from disk (`runtime::delivery::tests::agents_register_and_a_letter_reaches_the_inbox_through_the_saved_ledger`), and its daemon must have saved its ledger at startup.
Real TUI delivery requires an isolated engine, private HOME/state, precisely identified candidate processes and disposable provider sessions with observed native identity and registered lineage.
Register only an actual parent session and spawn its child through `hide agent spawn`; never seed a capability or coordination ledger.
Exercise idle/done delivery to a Claude pane with a statusline and to a Codex pane, a letter whose first line carries `@`, `$`, `/`, `!`, `#`, backticks, a trailing backslash and more than 60 characters of Korean (its bell is submitted as one prompt and its hook takes the letter), the same line typed by a person before the doorbell rings (an ordinary prompt: the letter stays pending until its own bell), working delay, a pending letter held while a permission, question or plan menu is open and delivered after it is answered, each target's menus read as engine `blocked` or, for Codex's plan approval, held as `awaiting_operator`, hook confirmation/restart, capacity/corruption, watch clocks/reset/exit/reply and helper privacy/fallback.
Label protocol fixtures separately from actual provider runtime observations.
Measure matched baseline/candidate input latency and idle/driven load through [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md); a headless or socket-only check does not prove native presentation.
Own every fixture process with a deadline and teardown, preserve the operator's app/server/panes/hooks, and remove private authentication caches after the owned agents exit.
Run evidence stays under ignored `agents/runs/`; it is never committed with this guide.
