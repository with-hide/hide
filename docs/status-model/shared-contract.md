# The shared status contract and uninstrumented agents

- Code: `web/src/components/status-mark.tsx`, `hide-core/src/agent_sleep.rs`, `hide-core/src/agent_sleep/dormant.rs`, `hide-core/src/pane_reopen.rs`, `web/src/paneConnectionRules.ts`, `web/src/errorNotice.ts`
- Index: [status-model.md](../status-model.md)

## Shared agent and Workspace status contract

The sidebar hierarchy is Project > Workspace > Agents.
A Workspace is one checkout path, including a plain folder; internal `WorkspaceSnapshot` names the project and `CheckoutSnapshot` names this Workspace.
A branch is the Workspace title when available; otherwise its real folder name is the title.
`primary`, `detached`, `missing`, temporary state, and uncommitted changes describe the checkout, not an agent lifecycle.
They remain separate badges or Git indicators and never select the agent status color.

### One meaning across surfaces

Agent rows, focused-agent tab marks, pane headers, the tree popover, the ⌃Tab switcher, the close sheet, ⌘K results, the Sessions tool, the Overview and its task cards, the pull request lens, the View comment menu, the Hide AI home row and the phone draw the same mark and the same words for the same row (status-marks B20), from the core's `mark` and `status_code` (`web/src/components/status-mark.tsx` draws the six shapes in one box of one size, and an empty box for `unknown` and for a slot with no live agent).
Working uses a fixed grey status token (`--status-working`) for an agent's mark and for every word, chip and count that says an agent works, independent of the user's accent color, while inside a mission (its cells, chips, words and node marks) work in progress keeps the mission blue (`--mission-working`; operator decision 2026-12-03, grey reading as rest there), and a fixed blue (`--agent-working`) only to light the place where work runs over an area, a working card's border, the lines work flows along (operator decision 2026-12-03), and never a pane, whose head's grey mark says it alone (operator decision 2026-12-24); the finished dot uses green, so running and completed work remain distinct.

A read question, approval or block keeps the turn mark at `--opacity-read-turn` and its request line at `--opacity-read-status`, so an unread one stands apart from one already looked at; the mark is the fainter of the two, since a filled warning dot outweighs a line of words and at the line's opacity a read turn still looked like one to answer (operator decision 2026-12-03); in the 태스크 list's 쉬는 중 it draws the same dimmed turn mark, and its line in a resting row's grey (operator decisions 2026-11-23, 2026-11-24); every surface that draws a read turn dims it the same way (`StatusMark`'s `read`, `markTone`).
A blocked approval stays in Needs You and keeps full emphasis until it is answered.
Reading is acknowledgment, not evidence that a demand was resolved.
A read, non-blocked demand belongs to Seen unless the core places its running activity in Working; the mark still says it is the operator's turn.
Disconnected presentation overrides the retained mark and text on every affected surface without modifying demand, activity, read records, or the last known group: the row draws no mark, is dimmed, and its line names the device (`<기기> 연결 끊김`).
Unavailable-server tooltips describe the connection problem rather than presenting retained counts as current work.

A sleeping agent of a kind that sleeps in its pane (Claude Code, Codex, Antigravity) keeps its row, name, place, lineage and badge while the engine no longer lists it: the core draws the row from its own sleep record (`hide-core/src/agent_sleep.rs`), because the engine lists an agent only while its program runs in the pane.
It also keeps the turn it slept with, so a sleep is never news: a row the operator had read stays read and keeps its place, with no notice (`a_read_agent_stays_read_when_its_end_reads_a_later_sequence`; [ARCHITECTURE.md: Agent sleep](../ARCHITECTURE.md#agent-sleep)).
Only a stopped agent of a kind that sleeps, on any machine (the core's, a node that dials it, or a device it dials; a kind that closes its pane on the core's machine only), with no demand and a reported conversation can sleep; the hours rule (12 hours unless the operator chose other hours or Off in Settings) also wants it seen and off screen, a finished mission node's agents, a delegated child that sent its parent its `report`, the longest-idle agent of a machine short of memory (idle half an hour at least, and seen) and `hide agent sleep` want it off screen, every sleep but the pane menu's and `hide agent sleep` also wants no letter yet to reach it (no bell named it, still pending), and the pane menu wants neither screen nor time ([ARCHITECTURE.md: Agent sleep](../ARCHITECTURE.md#agent-sleep)); a delegated child sleeps by the same rule as its parent and keeps its place under it.
A `request` or `block` letter, or a reply to a letter the agent sent, wakes a sleeping agent exactly as Wake agent does, and its row passes from the moon through waking back to its own mark.
Each such letter wakes it once: one that already rang or already woke it does not wake it again after a later sleep, and stays pending until the agent looks, since an agent's letter has no deadline.
A new agent in the pane, whether a wake, the operator or a restore started it, is awake: its `state_change_seq` differs from the one the record kept, and the record is dropped.

A provider with an implemented close-pane sleep dialect instead retains a dormant conversation keyed by `SleepId`, separate from the live agent projection.
Its core-owned group is Seen, and it contributes no active pane, lineage, unread state, doorbell target or executable input address.
Saving and closing do not duplicate the existing live row; confirmed closure publishes the separate sleeping row, and an uncertain operation publishes its explicit status action.
Wake resumes the saved native conversation in its own intent-marked tab, and current reader identity must confirm that conversation before the archived row is removed.
A delegated child that held a registration wakes into the same registration, so its row returns under its parent and its parent's watch and letters still reach it ([delivery.md](../delivery.md#agent-registration-and-spawning)); the sleeping row itself never carries lineage.
A Cursor wake needs no session hook from Cursor: the core reports the resumed session to the engine itself, so the row returns under its parent like any other kind's ([ARCHITECTURE.md: Agent sleep](../ARCHITECTURE.md#agent-sleep)).
The Wake action is available only when this build declares the provider's resume capability.
A record an older build saved names no checkout owner ([ARCHITECTURE.md: Agent sleep](../ARCHITECTURE.md#agent-sleep)), so its Wake is offered only while the project list shows its checkout; until then the row has no Wake and its reason says to open Hide on that computer and add the project if it is missing, and the Wake returns once the checkout is listed.
A record this build saved wakes from the owner it kept, whatever the list shows.
Regression owners: `a_sleep_keeps_its_checkouts_owner_for_the_wake`, `a_sleeping_worktree_session_is_opened_from_its_repository_while_no_list_shows_it`, `a_sleeping_session_wakes_in_its_checkout_while_no_list_shows_it`, `a_sleeping_session_an_older_build_saved_offers_wake_only_while_its_checkout_is_listed` and `a_sleeping_session_offers_wake_only_over_a_connection` in `hide-core/src/runtime/tests/agent_sleep.rs`, and `a_kept_owner_names_its_repository_by_an_absolute_path` in `hide-core/src/agent_sleep/dormant.rs`.
A retained unsupported sleeping record stays visible without a Wake action or a loading spinner; only an active transition or status check spins.
Unknown work survives restart without replaying external effects; an intent saved before close admission can be released without touching a pane.
`agent_sleep/dormant.rs` owns the bounded archive and row values, while `runtime/agent_sleep/dormant.rs` owns its transitions and exact save/connection/execution fences.

### Workspace aggregation

`agent_state/tally.rs` owns Workspace aggregation from the canonical agent projection after pane-level read state is applied.
Each Workspace counts unique agent pane IDs physically owned by its tabs, independent of sidebar visibility, raised rows, parent collapse, or Workspace collapse.
The existing status synchronization indexes pane ownership once and visits each canonical agent once; it adds no timer, I/O, or per-frame work and publishes only changed summaries.
A descendant running in another checkout contributes to that checkout, even if its lineage row appears beneath a parent elsewhere.
An agent repeated in a raised section and the project tree counts once.
Plain terminal panes without agents do not create an Idle agent status.
A Workspace with no known agents draws no summary chip.
A populated Workspace places its representative status in a trailing chip, followed by `+N` for the remaining agents (omitted for a single agent).
The chip uses the canonical physical agent count, even when agents are also raised above the tree.
An agent whose lineage starts in another checkout also appears as a local root in the Workspace that physically owns it, so that Workspace can reveal the agents its chip counts.
Rendering and shortcut numbering share this ownership-aware tree projection.

The representative follows the same group order as the sidebar: Needs You > Done > Working > Seen.
Within a group, Blocked precedes Approval, then Question; otherwise Unknown precedes ordinary Idle within Seen, so missing information is not hidden by an idle sibling.
Equivalent candidates keep canonical agent order.
A read block in Seen cannot outrank an unread question in Needs You.
The Workspace draws the representative agent's exact mark, color, and emphasis through the shared presentation.

The web shell draws no representative chip; it draws a status badge in its place.
The same pass counts each agent under the mark its own row draws (`RowMark`): `turn` (a `look` row counted here too), `going` (a `waiting` row counted here too, D-25), `done` and `unread`.
A quiet row is counted in none of them, so the badge claims nothing but whose move is next.
The counts ride the summary as `marks`; the web sidebar draws them on a checkout's row only, and a project or folder row draws none.
The badge draws one mark and count per mark, in the order whose move is next (turn, in progress, finished to read, to read), zero ones left out, in the shapes and colors the rows use, so it says what opening the rows would show (B19).
A checkout's badge stands for its folded agent rows and leaves while they are open (docs/UI_BEHAVIOR.md, Sidebar hierarchy).
It is the only count badge: a folded parent row, in the 프로젝트 tree or the 태스크 list, counts no children; a hidden descendant that asks the operator puts the root in 내 차례 with its question, and the `! N` descendant mark is drawn only in the tree popover (needs-you-cleanup B7).
Regression owners: `workspace_summary_uses_physical_ownership_priority_and_unique_panes` for the counts, and `projects-sidebar.spec.ts` for where the badges are drawn.

The tooltip lists positive counts in group order: Needs You, Done, Working, Seen.
Unknown is reported as a subset of Seen, never added again to the total.
When the owning server disconnects, a Workspace with retained agents displays Disconnected and suppresses the stale activity breakdown.
Connection recovery resumes the current canonical projection; it does not mark agents read.

### Disclosure and selection

The disclosure chevron sits at the right edge of a Workspace row.
The left edge holds the checkout-kind icon, title, and checkout badges.
The representative status moves into the trailing agent summary chip immediately before the chevron.
A root agent status mark aligns with the Workspace branch icon; compact agent rows use a 4pt gap between status and title and draw no provider logo unless the operator's agent logo view mode shows it or an ⌥ hold peeks at it (the pane header always does; PRD agent-mark-quiet, PRD agent-logo-view-mode).
A Workspace with nested agent rows uses the entire row, including its name and empty space, as the disclosure hit area.
Its right-edge chevron is a non-interactive indicator within that same button, not a second small control.
A Workspace without nested agent rows shows no chevron and clicking its row opens the Workspace.
Select an agent to focus its pane; expanding or collapsing a populated Workspace only changes the tree.
Collapsing does not change the selected pane, tab, agent read state, running processes, or aggregated status.
`collapsed_checkout_ids` persists across launches.
The web shell starts every checkout open and keeps explicit collapses in `session_collapsed_checkout_ids`, changed by `checkout_agents_toggle` and the admitted `focus_checkout` event.
The older `expanded_checkout_ids` and `collapsed_checkout_ids` records do not determine web checkout disclosure.
Inside an open checkout, actual tabs group complete root subtrees as segments of one list: every root stands on one status axis, a guide per tab marks the boundary, and the tab line at a segment's head appears only when the tab has a sidebar root and holds no recognized agent pane, and is not the checkout's only tab, unnamed by the operator, which the checkout's row stands for.
The glyph's count describes physical agents in that tab, independently of root ownership or child disclosure; raised groups and sleeping sessions retain their existing positions.
Tab names use the core's explicit manual-name and stable-number metadata rather than an automatic task label, and no tab fold is saved.
Raised Needs You and Done rows remain available, while number shortcuts skip hidden tree rows.
In the web shell the fold controls of a project, a checkout and a parent agent all sit on the right of their row in slots kept at rest; a folded control is always shown and an unfolded one appears under the pointer, with focus inside the row, while the row's menu is open, or on an input with no hover.
The body of each row navigates (a project to its most recent usable checkout, or to its panel on the Overview's Projects when it has none (PRD sidebar-task-lens B41), a checkout to its Workspace, an agent to its pane); a project or checkout row also unfolds its children, or folds them when its scope is already in front and unfolded, and a fold control never navigates: folding from a chevron changes no screen, pane, tab, read state, group or process.

### Verification ownership

Core status tests own the Done mark, representative priority, unique-pane counts, cross-checkout ownership, and unchanged read semantics.
Core close tests own the separation between work confirmation and unknown-status blocking, including local and remote close refusal.
Manual acceptance in the desktop app covers fixed semantic colors and the shared disconnected override, mixed states, Done-to-Idle acknowledgment, right-side disclosure, unchanged terminal selection on collapse, empty and missing workspaces, and disconnect/recovery.
Run evidence belongs under `agents/runs/`, never in `docs/`.

## Uninstrumented is not an unknown activity

A pane whose agent Hide cannot see into is a different answer from a pane whose activity the engine reports as `unknown`, and the two are kept apart on purpose.

- Activity `unknown` is the engine saying it does not know what the process is doing. It is one of the three activity values and it groups like any other.
- Uninstrumented is Hide saying it cannot tell what that session has spawned. It is not an activity, it never changes a group, and it is projected as its own field beside the agent.

The reason is resolved once, by `hide_agent_hooks::diagnosis::instrumentation`, in a fixed order: config unreadable, remote host, hooks not installed, session predates install, hook outdated, unknown.
The first match wins and nothing falls through to an empty value or an invented cause.
Every projection carries the reason's stable code alongside its sentence, so no surface has to recognise its own operator-facing text.

The projection is made only for panes where an agent was detected, and no screen draws it as a mark: it would say Hide cannot tell how many subagents the session runs, which the operator can do nothing about, so a count Hide cannot read is drawn exactly as none, on every surface that draws the subagents (operator decisions on issue #810 and of 2026-11-14, design principle 13; [UI_BEHAVIOR.md, Subagents](../UI_BEHAVIOR.md#subagents)).
The core still projects it (`PaneChildren.instrumented`, the reason and its code), because the connection below is judged from the code.
A count Hide cannot read is reported as unknown and never as zero in the projection, because a zero is a claim that the agent is working alone; the row's own count (`SidebarAgentSnapshot.subagents`), which the wait below reads, is the running count when it can be read and 0 otherwise, since neither waits nor draws.
An agent whose adapter declares no subagent count (`subagent_counts: None`: Pi and Cursor) has nothing to read, and the core projects it with the reason `unknown` and no count.

### Not connected, and what fixes it

A Claude Code or Codex pane whose session Hide does not hear also carries a connection (`PaneChildrenSnapshot.connection`), read from the same observation as the projection above (PRD settings-cleanup D-09, D-11, B26 to B31).
It is judged by `sidebar::pane_connection` from `uninstrumented_code` for an awake agent whose native session the engine has recorded.
A process detected before its native session is not a failed integration and carries no connection judgement yet, without a timer or an assumption that it connected.
A sleeping agent has ended its process, so no hook can speak from its pane, and it carries no connection until it wakes.
Settings counts sessions and never these connections, so a pane that needs a Reopen says so only in its own header.

| Instrumentation | Connection |
| --- | --- |
| instrumented | `connected: true` |
| any of these, for an agent that is on whose machine's copy is refused as too old (`KitAgentSnapshot.update`) | `update_agent`, carrying that update (versions, path, command) |
| `session_predates_install`, for any agent, in a session that wore the `update_agent` badge on this machine | `started_before_hide` (restart it; Reopen only for Claude Code and Codex) |
| `session_predates_install`, a Codex and the machine's shared server on, or its daemon still answering | `codex_shared_server` |
| `session_predates_install`, any other | `started_before_hide` |
| `hooks_not_installed`, `config_unreadable`, `hook_outdated` | `setup_needed` (fix it in the agent's row in Settings; Reopen would change nothing) |
| `hooks_switched_off`, `unknown`, an agent with no hook, or an agent asleep | no connection, so no chip |
| any of the above, for an agent whose read reports turns and whose session Hide's read refuses for a reason reading again cannot clear ([delivery.md](../delivery.md#letters-while-the-agent-works)) | `session_unreadable` (letters and mission answers wait; no Reopen, which resumes the same session) |
| any pane with an awake agent, judged first, whose session's read found the conversation moved to the agent's own background session ([An agent in its background](../delivery/commands.md#an-agent-in-its-background)), the pane's process reporting a session or not | `in_background` (no letter reaches it; no Reopen, which would resume the session the conversation left while its background session runs on) |

A restart of the engine does not move a connected pane to `started_before_hide`: the hook reports to the core, which keeps what it reported in its own `hook-facts.json`, so nothing the instrumented judgement reads goes with the engine's session, for a pane on a device as for this Mac's ([agent-hooks.md](../agent-hooks.md#what-the-hook-returns-and-reports-back)).
`can_reopen` is false for `setup_needed`, `update_agent`, an agent other than Claude Code and Codex, and a pane on another device, because a Reopen restarts a Claude Code or Codex session through this Mac's engine and changes no agent's version.
The `update_agent` reason is read from the machine's last kit report and the pane's agent kind on the projection pass that already judges the pane, so it adds no per-tick work; the sessions that wore it are remembered per machine (`Runtime::update_badges`) until they connect or end, so a session started on the old copy reads "restart to connect" once the update has put the piece in, and a session that never wore it keeps the rows below ([agent-hooks.md](../agent-hooks.md#updating-an-agent-that-is-too-old)).
The shared server is the machine's last kit read (`KitSnapshot::shares_codex_server`): a read that says the setting is on, or that a daemon still answers with the setting off, is what turns a Codex pane's reason into the shared server, and a later read that says neither turns it back into `started_before_hide` at once (PRD codex-daemon-apply D-07, B9).
After a turn-off that answered `stop_failed`, only a read that says no daemon answers ends the shared server, so a daemon answer Hide could not read keeps the retry on offer (B7).
A kit read happens at launch and on each device connection, on a Reinstall, when a Settings tab showing the kit opens and on this Mac every 5 seconds while it stays open, and in the answer to a turn-off request.
Nothing else polls for a daemon, so one that another app starts later reaches the pane's reason at the next of those reads, not live.

Reopen is one event, `pane_reopen { pane_id }`, and reuses the session-sleep path rather than a second one: the agent is ended the way sleep ends it and started again in the same pane with its own resume arguments, a Codex with `--no-daemon` first (`hide-core/src/pane_reopen.rs`).
Everything knowable before the agent is touched is refused before it is touched, so a refusal known at that point leaves the pane as it was: an agent that is working or waiting (`agent_busy`), a session no id was ever reported for or one with no resume arguments (`session_gone`), a Codex whose capability was never read (`codex_unread`), and a folder that is gone (`start_refused`).
The agent is read again just before it is signalled, because the list the decision used can be a second old: one that has started working or is waiting since is `agent_busy` too, with nothing signalled.
Between the two the core puts the sleep's own record of the agent on disk (`Runtime::note_reopen`, [0020](../adr/0020-agent-sleep.md)), so its row stays through the reopen, its pane takes no keys, and a daemon that dies before the new agent runs draws the row asleep at its next start; a record the disk refuses ends nothing.
Any other end the engine or the agent refuses, and that unsaved record, is `end_refused`, and a start the engine refuses after the end is `start_refused`.
The engine refuses a `start_agent` under a name another agent still holds as `agent_name_taken`, and an ended agent can hold its name for a moment; a Reopen, and a wake after a sleep, send the same start again on exactly that refusal for at most ten seconds (`agent_start::start_at_shell_reusing_name`), never before the end has been confirmed, and a name that is still held then is `start_refused`.
Every other start takes that refusal as the engine's answer, because its name is someone else's.
The core keeps one entry per pane, so a second press while one runs starts nothing; the pane's `connection.reopen` is `{"state":"pending"}` while it runs and `{"state":"failed","reason":<code>}` after a refusal, and the entry goes with the need for it: when the pane connects, when it leaves, or when it shows no chip.
A start that lands publishes nothing more by itself: the session's own hook reaching Hide is what turns the chip off.
A start refused after the end leaves the agent's row asleep, from which a visit or Wake agent resumes it, and a sleeping row does not say why it sleeps: the snapshot's `last_error` says once, as `pane_reopen.not_restarted`, that the agent was ended and could not be started again and that its conversation is kept; the engine's words stay in the diagnostic, and the shell raises the failure as a notice that outlives `last_error` (`web/src/errorNotice.ts`, [UI_BEHAVIOR.md](../UI_BEHAVIOR.md) on Reopen).
It is not started a second time, because the wait for the ended agent's name above is the one retry a start has, and a second identical start would learn nothing.
The engine's words for a refusal go to the diagnostic log (`pane_reopen.answered`), never to the screen.

The Codex shared server is turned off by one more event, `codex_daemon_disable { device_id }` (`local` for this Mac), and only by it: no install pass ever does.
The operator confirms it first, because it also stops the daemon that is running, which disconnects every Codex attached to it (PRD codex-daemon-apply D-04, D-11).
It rides the machine's kit queue as `Scope::codex_daemon_off`, and the pass that carries it runs `codex features disable daemon_auto_start`, reads the setting back, stops the running daemon with `codex app-server daemon stop`, and answers in its report.
`KitSnapshot.codex_daemon_off` is `{"state":"pending"}` from the request until that report, then `{"state":"done"}` or `{"state":"failed","reason":<code>}` with `codex_missing`, `codex_refused`, `timed_out`, `unreachable` or `stop_failed`.
A failure before the setting went off leaves it as it was and stops nothing, while `stop_failed` says the setting is off but the daemon still answers, did not stop, or answered in a way Hide cannot read; the same request again then only stops it.
A plain read of the kit says nothing about the request and keeps the last answer, and a machine whose setting is off with no daemon answering, or whose Codex has no such setting, has nothing to turn off.
A Codex that Hide started runs with `--no-daemon`, is not attached to the daemon, and keeps running.

Regression owners: `runtime::tests::agent_connection` (the connection per reason, Reopen coalescing and refusals, the request's lifecycle), `pane_reopen::tests` (the order of end and start against `FakeEngine`), `runtime::tests::device_kit` (a device's turn-off over the confirmed connection only, its numbered runs), `hide-kit`'s `the_operators_request_turns_the_shared_daemon_off_once_and_says_so` and the stop tests beside it, and `hide_agent_hooks::codex_daemon::tests` (the stop through the account's own `CODEX_HOME`).
