# The mark, close protection and where a parent comes from

- Code: `web/src/agentRow.ts`, `hide-core/src/coordination/lineage.rs`, `hide-core/src/agent_state/turn.rs`, `web/src/sidebarTree.ts`, `web/src/components/agent-tree-popover.tsx`, `hide-core/src/runtime/tests/tree_close.rs`
- Index: [status-model.md](../status-model.md)

## The mark

Every row draws one of nine marks, decided once in the core (`RowMark::of` in `agent_state/tally.rs`) and carried on the wire as `mark` (`turn`, `look`, `going`, `waiting`, `done`, `unread`, `quiet`, `unknown`, `asleep`); no surface derives a mark of its own (status-marks D-01, D-12), the dimming of an unknown row included (`rowDimmed` reads `mark`, never `status_code`; sidebar-quiet-mark-indent D-04).
Every mark but the moon is one circle of the same size, filled or a ring, 8 px in the 12 px slot, drawn by `StatusMark` on every surface (operator decision 2026-12-02, after a designer's review asked for dot, colour and motion in place of six shapes beside the agent's logo).
Colour stays for what waits on the operator: the turn is orange and done green, while work is grey, which reads as busy rather than as something to press, and the words that say a thing works take the same grey; blue only lights where work runs, a working card's border or a pane's top line (operator decisions 2026-12-03, after a second designer's review).
`going` and `waiting` are the one in-progress mark (D-25): every count and precedence takes them as one, and only the motion tells them apart.
`turn` and `look` are the operator's turn and draw one shape: every count takes them as one, and the verb (a question, an approval, a block, a View to look at, a step only a person can take) is the line's words, the hover and the accessible name.
Who started a row is drawn where its logo stands, never in the mark: an automation run's row wears the repeat arrow, or the clock for a once automation (`hide_ai.once`), on its logo's corner, and alone in the logo's place while logos are hidden (`AutomationMark`, operator decisions 2026-11-21 and 2026-12-02, mission-104 O-4), as a Hide AI row wears the owl; its automation's own line for a run that ended (`automation_looks`) draws the clock beside the turn mark.
Four say whose move is next, told apart by shape, colour and motion; `unknown` says Hide cannot tell, and `asleep` is an agent Hide stopped that wakes when opened (D-21):

| Mark | Shape | When |
| --- | --- | --- |
| `turn` | A warning dot | The operator's turn: the row is in Needs You or carries an escalation, or it is an own question, approval or block the operator has read (drawn at `--opacity-read-turn`) |
| `look` | The foreground dot of `unread`, never the warning colour | Something to read: a View the agent opened, on an unread row that stopped working with nothing else asked of the operator (A View to look at); its hover and name read `볼 것 · <View>`, and it counts with the rows to read (operator decision 2026-12-03); read, or while the agent still works, the row draws its own mark and the View stays as its chip |
| `going` | A grey dot (`--status-working`) that breathes, fading to `--opacity-working-pulse` and back once every `--motion-working-pulse` seconds (still under a reduced-motion setting) | In progress: the agent works |
| `waiting` | The working grey dot held still, as faint as the resting ring (`--opacity-quiet-mark`): the agent rests while work it started runs | In progress while the agent waits (`wait`) on children, a background task, its pull request's checks or a reply, or a delegated child's own question, approval or block waits on its parent's answer, a blocked one through its parent's grace ([delivery.md: A blocked child](../delivery.md#a-blocked-child)); its hover and name read `진행 중 · 대기`, or the request's word for a delegated child's request (`진행 중 · 막힘`) |
| `done` | A green dot | Unread, and the label read the turn as finished |
| `unread` | A dot in the foreground colour | Unread, with work left (a wait nothing proves is work left), or no verdict |
| `quiet` | A faint hollow ring the dots' size: a 1.3 stroke in the muted foreground at `--opacity-quiet-mark` (sidebar-quiet-mark-indent D-01, D-02; operator decision 2026-12-03) | At rest: read, idle, nothing running |
| `unknown` | Nothing; the slot is kept so titles line up, and the row is dimmed whole | No demand and an activity Hide cannot read (`status_code: unknown`, unless a block, a raise or an escalation makes it `turn`); counted on no badge (sidebar-quiet-mark-indent D-04) |
| `asleep` | A grey moon (`☾`), not dimmed | An agent Hide put to sleep, waking, or one that could not be reopened; counted on no badge |

A grey dot is work in progress, breathing while the agent itself works and held still and faint while it rests on work it started, so it is never taken for a bright filled mark (done, to read); a coloured dot is the operator's to answer or read; the one ring is an agent at rest with nothing running (operator decisions 2026-12-02, 2026-12-03, which took the ring off `waiting` so a ring never means two things).
So on every surface, the ones with no second line (tabs, pane headers, the ⌃Tab switcher, ⌘K, the child tree popover) included, the dot's breath tells work from waiting, and the mark's hover and accessible name say it where motion is reduced (D-25, B36); the working dot's breath is the one motion any status mark holds, and a mission's node in progress draws the same breathing or still dot in the mission blue, which a mission keeps for work in progress (operator decision 2026-12-03), and the faint resting ring while no one moves it (`nodePace`, [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)).
Every mark is the same circle (`MarkCircle`), so a change of mark moves its colour and its fill over `--motion-status-change` seconds rather than swapping one shape for another (operator decision 2026-12-03).
A reduced-motion setting keeps the dot still and the change instant, and changes no shape.
When the agent starts working again its still dot breathes, and when a turn ends with a wait left its dot stops breathing.
A delegated row draws only `going`, `waiting`, `quiet` or `unknown` (B24): its question is its parent's to answer, so it draws `waiting`, the still working dot, while its line keeps the request's warning colour, dimmed, and never the resting ring a parent's children button would show ahead of a working sibling; one of the six escalation causes still makes it `turn`, a blocked child's only once its parent's grace ended.
Colour never carries the distinction alone: the mark's name and the word that leads its line are its hover text and part of the row's accessible name (`markWords` in `web/src/agentRow.ts`), as in `내 차례 · 확인할 것` or `읽을 것 · 일 남음`.

How a stop ended is the label's verdict (`axes.rs::stop_verdict`): finished, or unfinished (work left); a label `waiting` that nothing proves is running is work left too, since nothing will wake the agent (status-marks D-17).
Only a finished verdict draws the green dot and the word Done (`끝남`); work left is `Unfinished` (`일 남음`), so a plain dot means stopped with no confirmation that the work is done; a stop no label judged (summaries off, a failed or pending analysis) is `Stopped` (`멈춤`), said only on hover, in accessible names and in notifications, and its line is empty (D-03, D-04).
Read, a stop with work left keeps its line, subdued, with its word (`line.mode: kept`, B7).

A line leads with the word for how the turn ended or stuck (`막힘 · …`, `끝남 · …`, `일 남음 · …`); a question, an approval or a decision names no verb and says only what is asked, since the row's turn mark and the warning colour already say it is the operator's turn, and the verb stays in its hover text, its accessible name and its notification; an Unread row's line is only ever `끝남 · …` or `일 남음 · …` (B6).
A working row says its sentence alone or has no line; a waiting row's line leads with what it waits for and its sentence, or with none the cause's detail: `백그라운드 기다림`, `자식 기다림 · 자식 N개 작업 중`, `답장 기다림`, `CI 기다림 · PR #N`, and `대기 · ` with a sentence when no cause is proven (B10, B29; needs-you-cleanup B17, B18).
The web splits a line into its lead word, sentence and background tail (`lineParts`), and a narrow row cuts only the sentence, so the lead and the tail always show.
A Needs You line's ask verb says the same word: an Answer reads `확인할 것` (To check) and an Approval `승인` (Approval), followed by ` · ` and what to do.
A line carries no count of the questions to the operator that still wait: the pane head counts them and the turn card lists them, and one reaches the row only once the core lays it as the row's ask, as that ask's sentence ([A question still waiting](questions.md#a-question-still-waiting)).
A row of unknown state, or on an unreachable device, has no mark and is drawn dimmed whole, and its line says why (B16).
A slot with no live agent behind it, an ended session in a record or a link's timeline, a closed feedback recipient, draws no mark either (sidebar-quiet-mark-indent D-05): the ring says an agent is there and resting.
A row on a device that is not connected still carries the last state Hide knew of it, which may be long over; while `status.remote` says the device is not connected, the shell draws that row and a tree popover's child with no mark, dimmed, with the line `<device> 연결 끊김` (`agents.line.disconnected`), and its hover and accessible name say the same instead of the stale mark words.
A sleeping, waking or failed agent's row, and a saved sleeping conversation's row (`SleepingSessionRow`, the phone's sleeping row), draw the grey moon and are not dimmed (B31): a sleeping one has no line, and its hover and accessible name say `재움 · 열면 깨어남`; a waking one says `깨우는 중` and a failed one `재움 · 다시 열지 못함` on its line.
The operator's turn outranks the moon: a sleeping row with a raised ask draws the turn mark. These lines and the moon are the same in the Agents tab, the child tree popover, the pane header's child summary, the close list (where the moon is not dimmed) and the phone (`agentRow.ts::stateLine`, `phone::line`); a sleeping row keeps the place and close-list class its awake mark gives it (`RowMark::awake`).

Regression owners: `precedence_is_the_turn_then_progress_then_a_stop_to_read`, `a_dot_to_read_is_green_only_on_a_finished_verdict`, `a_finished_turn_is_not_hidden_by_the_background_tasks_it_left`, `a_sleeping_row_draws_asleep_and_counts_on_no_badge` and `a_waking_failed_or_unknown_row_keeps_a_state_line_on_the_phone` in `agent_state/turn.rs`, `a_finished_turn_is_not_hidden_by_the_children_still_working` in `sidebar.rs` (the lineage, the read axis and the notice together), `web/src/agentRow.test.ts`, and the render tests that every list draws the same line: `web/src/components/row-line-text.test.tsx` (the sidebar row), `web/src/AgentSessions.lines.test.tsx` (the Agents tab) and `web/src/PaneHeaderBand.test.tsx` (the child tree and the pane header) and `web/src/mobile/list.test.tsx` (the phone list).

## Close protection is separate from read state

`requires_close_confirmation` and `requires_close_status_check` are core-derived values carried by both the sidebar agent row and its pane projection.
The confirmation value is true for Working activity, an unresolved demand, a blocked pane, or an agent starting with the operator's first prompt; a stopped unread completion does not create a work-interruption prompt.
The status-check value is true only for Unknown activity with no demand and no block, on an agent that is not starting.
It prevents a destructive local or remote close from guessing that an unobserved agent is idle, and the caller-visible remedy is to refresh status before closing.
An agent is starting while the engine still holds open the start it made of it (`launch_pending`), from a confirmed agent list, unless it works or the engine saw a turn of it end since the start (`completion_seq`; `agent_state::agent_starting`).
The own engine holds a start open until its program takes input and its screen rests past the 3 s settle, so a row that already reads at rest, as a woken agent's does with the last run's screen and its hook's last report of a finished turn, is still `starting` (`시작 중`) rather than `idle` or `done`, and an agent read `unknown` in that time is `starting` too; it never needs a status check.
Whether the start carried the operator's first prompt is the core's own fact from the start request (`AgentStart::Starting { first_prompt }`): the runtime keeps the pane of a task start whose kept launch has a prompt (`lay_start_prompts`) until the engine reports that agent, the pane is gone or the start definitely failed, so the start's answer and the engine's report may arrive in either order.
A starting agent with a first prompt asks the ordinary Stop-work confirmation before its pane closes, because the agent took that prompt as its argument and a close would drop it without a word; one with no first prompt has been given nothing to do and closes at once.
The record lives in the daemon's memory only, so a daemon restart inside the few seconds of a start closes that pane as one started with no prompt.
A `hide agent spawn` brief is not a first prompt: it is submitted after the agent is ready, and a close before then refuses it back to its sender as `brief_not_submitted`.
A pane the engine restored carries no pending start and may hold running work, so it still needs the status check, as does a starting agent whose list was not confirmed.
A pane whose terminal failed to restore is not unknown: no process runs there, so it is stopped and needs no status check (Where each axis comes from, above).
Regression owners: `an_agent_still_starting_closes_without_a_status_check` and `an_unknown_agent_that_is_not_starting_still_needs_a_status_check` in `hide-core/src/session_sync/tests.rs`, `a_starting_agent_asks_before_closing_only_when_its_start_carried_a_first_prompt` and `an_agent_whose_start_is_pending_reads_starting_though_its_screen_rests` in `hide-core/src/runtime/tests/projects.rs`, and the starting case of `web/src/agentRow.test.ts`.
The shell presents that remedy as the existing read-only `Check status` action and keeps the destructive close confirmation separate from it.
An unknown row still belongs to Seen for sidebar grouping, so close safety never changes the read or ownership axes.

A row with live descendants also carries `close_descendant_pane_ids`: every live descendant's pane in the order a subtree close takes them, deepest first and each pane after every pane below it, siblings in the lineage's own child order.
`apply_lineage` derives it on the same pass as the tree, and `refresh_agent_lineage` drops the panes of a device that is not connected, so a close never lists what it cannot reach; a row with none omits the field.
A pane or tab close asks about the subtree only when some agent that closes lists a pane outside what closes (PRD close-agent-subtree D-16), and the status check above applies to each listed descendant: an unknown one keeps `모두 닫기` disabled, while `이것만 닫기` stays available.
Closing a parent alone does not close its children: they lose their parent on the next projection and become the operator's roots with their own state.
A subtree close is undone by one Reopen closed, as a single agent's close is: the parent and its descendants come back as the same registrations in their new panes, so the lineage tokens name the new parent pane and each child is delegated again under it, its descendants and the children left open included ([ARCHITECTURE.md: Reopening locally closed work](../ARCHITECTURE.md#reopening-locally-closed-work)).
Regression owners: `each_row_lists_its_live_descendants_deepest_first_and_a_leaf_lists_none`, `a_descendant_on_a_disconnected_device_is_never_listed_for_a_close`, and the tree-close tests in `hide-core/src/runtime/tests/tree_close.rs`.

Needs You and Done belong to operator-owned roots.
A delegated row stays Working or Seen; under the eight conditions below `agent_state/escalation.rs` raises its lineage root to Needs You, with the child's ask on the root's line (Delegated escalation below).
A blocked child raises it only once the same block has lasted a minute, the grace its parent, told at once, has to answer it; meanwhile the child draws `waiting` and its root only turns unread through the descendant signal ([delivery.md: A blocked child](../delivery.md#a-blocked-child)).
The raised row keeps its own demand, mark, status word and group; what changes is that it is drawn bright and its root carries the ask.
Done is therefore scoped to the lineage root: a delegated child that finishes leaves a dimmed Seen row, and the completion the operator acts on is the root's.

## Where a parent comes from

Ownership, the tree, the ancestor path and the descendant mark all start from one fact per agent: its responsibility parent.
`hide agent spawn --parent here|<self id>` records delegation; omitting `--parent` hands the agent to the operator as an independent root.
A Hide Bot thread's `--parent here` records the thread's registration as the parent, which has no pane: the session's pane gets no `parent_pane`, so its row is a root the thread keeps, and the ledger alone says whose child it is ([Work a Hide Bot thread keeps](ownership.md#work-a-hide-bot-thread-keeps)); what that session delegates gets its own pane parent as any child does.
The latter has no indentation, from hint, parent line, descendant contribution, ancestor unread propagation, waiting-on-descendants effect or inclusion in the spawner's subtree close.
Its own demand and completion enter Needs You and Done normally, and closing the spawner leaves it running.
The CLI's required `origin` field records the spawner in both modes (null for ordinary roots); a pane agent's origin enters no UI and no ownership calculation, and only a start whose origin is Hide's own identity or an external tool's makes the agent Hide AI's work or the tool's, from the coordination record of the spawn ([Work Hide AI does for a home](ownership.md#work-hide-ai-does-for-a-home), [Work an external tool keeps](ownership.md#work-an-external-tool-keeps)).
PR and issue panels still find the independent session through its own branch records without a delegated-by line.
The engine records no lineage, so hided writes the four pane tokens through the engine (`Engine::report_pane_tokens`) from the registration's parent, which the agent that took a pane over takes from the one before it ([delivery.md](../delivery.md#commands-and-caller-identity)), so a mission worker's successor stays its Conductor's child: `parent_pane` names the parent's pane id, `parent_machine` names its machine when the parent is remote, and `child_session` and `parent_session` are the original session digests.
The value and lifetime contract is unchanged.
A fork made with Fork agent or Fork agent to the side is the operator's own root, not the source's child: its registration has no parent, names the source as its `origin`, and carries the `forked` fact (`AgentRecord::forked`), so `hide agent show` and `hide agent list` print a null `parent` and the source as `origin` (PRD fork-operator-root B1, B19, D-12).
Only the source's own live registration can register a parentless fork with itself as origin; any other caller is refused `parent_authority_required`.
The source is registered when the fork's agent starts, and the fork once the engine shows the fork's own session: Codex started as `codex fork <id>` reports its session only at its first turn, so a Codex fork left at rest has no session, no `forked_from` and no registration until the operator gives it a prompt.
Meanwhile the registration waits in the ledger, the source's consent kept as the wait, so the fork names the source as origin even when the source closed while it rested, and the wait ends with the fork's pane or agent ([delivery.md](../delivery.md#a-registration-that-waits-for-its-agents-session)).
A fork that cannot be recorded keeps running without its mark: when the source's registration or the wait is refused (`identity_waits_full` past 64 waits, `capacity` at the 2048 registrations the ledger holds, `registration_conflict`), the fork's row is an ordinary root of the operator's with no `forked_from`, the source shows nothing of it, and the refusal is logged as `fork` `registration_failed` with both panes.
Nothing reaches the screen, by design principle 13 and because an alert is a PRD decision: the fork works, and no step the operator could take afterwards gives it the mark, since a fork is not asked again once a slot frees, so the log is where a lost mark is looked into.
Its pane names the source under three keys of its own, never `parent_pane`, which would make it a child again: `fork_pane` is the source's pane id, `fork_session` the fork's own session digest and `fork_source_session` the source's (`lineage::FORK_KEYS`).
The lineage writer writes them from the registration as it writes the four above, so a wake that continues the fork in another pane names the source there too, and a hided restart finds them on the pane and in the ledger (B17, B18).
They are read only while the fork's pane still runs `fork_session`, so a pane that hosts another conversation later is not a fork; `wire::fork_declaration` reads them, and `agent_state::apply_fork_sources` names the source while its pane still runs `fork_source_session` and names none once the source closed or moved on (`SidebarAgentSnapshot.forked_from`, `PaneForkSnapshot.forked_from`, B9, B10).
Because none of these is a parent token, the fork has no depth, so the source gets no child, unread, Working, descendant mark, child count or subtree close from it, and the fork's own demand and completion enter Needs You and Done (B12, B13, B14).
A fork of a fork names the fork it was made from, and a fork of a delegated child is still a root (B15, B16).
A fork made before forks were roots keeps its parent and its old `fork` token, which nothing reads any more: it stays a child and wears no mark (D-09).
The session tokens are lowercase hexadecimal SHA-256 digests of each original `agent_session.value`; this keeps even a path-valued session short and two sessions apart.
A same-machine relationship omits `parent_machine`.
A changed child session clears all four tokens, while an absent session proves neither a valid relationship nor a session change.
Ending registration leaves the tokens until the child pane changes or disappears.
A registration ends by itself when the host's authoritative pane topology stops reporting its pane, as a read record is dropped, and never from an incomplete or stale read ([delivery.md](../delivery.md#agent-registration-and-spawning)).
`hide agent list` then reports it `ended` and `disconnected`, and its name is free on that host.
An agent Hide put to sleep is not ended: its registration stays, and `hide agent list`, `hide agent show` and `hide ps` all report it `asleep`, `hide agent list` with `disconnected`, until it wakes and runs again ([delivery.md](../delivery.md#agent-registration-and-spawning)).
An agent whose pane the operator closed through Hide is not ended while its Reopen closed entry is listed: the three report it `closed`, `hide agent list` with `disconnected` and `hide agent show` with its activity stopped, its mission reads it as having no worker, and its reopen continues the registration in the new pane; an entry that leaves the list unreopened ends it ([delivery.md](../delivery.md#agent-registration-and-spawning)).
`hide agent show`'s `state` reads the same row and adds no status: its activity is the row's, its `waiting` cause is the escalation cause, the core-laid question or the agent's own demand the row carries, in that order, and a row the core cannot read now is `unknown`, never stopped ([delivery.md](../delivery.md#agent-registration-and-spawning)).
A relationship is accepted only when both panes still report the recorded session digests; without both digests the child is a root until a complete declaration is written.
A changed parent session cannot adopt the previous session's children, and an absent parent agent retains the existing orphan presentation.
A missing or unknown remote machine identity leaves the child a root until its matching device connects.
The operating-system identity is the platform UUID on macOS and the machine-id on Linux; cloned machines need distinct identities before they can safely resolve different parents.
`hide agent register`, delegated `hide agent spawn` and Hide's fork record the relationship, or for a fork its provenance, in the core's coordination ledger.
A delegated `hide agent spawn --device <device id>` child is a remote child of a local parent: its tokens are written on the device's pane and `parent_machine` names the spawner's machine, the same resolution as any cross-machine relationship above.
The existing one-second agent refresh writes only panes whose tokens differ, with a complete reconciliation on startup or reconnect and an immediate write after spawn.
The same writer writes the read axis's server mark ([Across an engine restart](read-axis.md#across-an-engine-restart)), in the pane's lineage report when it has one.
`engine/tokens.rs` names this contract for every engine; `wire.rs` and `agent_state/axes.rs` remain its readers.
A connected device's immutable machine identity comes from its consented helper's connection greeting, outside the runtime mutex; an unavailable identity leaves the parent unresolved and records a diagnostic.
A declaration whose machine cannot be matched stays a root and records one diagnostic for that pane instead of guessing.

A pane outlives the agent it hosted and the tokens outlive the agent with it, so a declaration is only a claim until the sessions prove it: it holds while the child's pane reports the `child_session` and the parent's pane the `parent_session`.
`wire.rs` checks the child as it turns the tokens into a row, and `agent_state::apply_lineage` checks the parent because that is where both rows are known, on this machine or another.
Old tokens therefore never vouch for an agent that took over a pane, nor make a parent pane's new agent adopt the old children: no line, no descendant mark, and no orphan hint follow from them; each relation holds again only once hided writes the tokens for the new sessions from the registrations, where the successor took its predecessor's parent and children (`coordination::succeed`); a handover asks a session read of every machine whose tokens it moved (the successor's, and each machine a child it took or a fork of it runs on, `coordination::handover_machines`), so each writer sees it at once rather than at that engine's next change; a writer replans when any fact its tokens come from moves (a registration's pane, session, parent or origin), so a handover to an agent already registered in the pane is written too.
A pane the engine reports without a session cannot prove a match, so its relationship does not hold until it reports the recorded session again, and a `parent_pane` without the session tokens is not a relationship at all.
A parent whose pane no longer lists an agent is a different case: the child stays an orphan root with its hint.

An empty token is a cleared declaration, not a parent named by an empty string.
The token is display-only metadata and dies with the pane, so a closed child leaves no edge behind, and a parent that has gone makes the child an orphan root.

Fork regression owners: `a_fork_registers_as_a_root_whose_origin_is_its_source` (`coordination/mod.rs`), `a_fork_names_its_source_under_fork_keys_and_never_as_a_parent` and `a_fork_that_is_woken_in_another_pane_names_its_source_there` (`coordination/lineage.rs`), `a_fork_names_its_source_and_stays_the_operators_own_work` (`runtime/tests/lineage.rs`), `a_fork_whose_session_arrives_late_registers_as_the_operators_root_from_its_source` and `a_fork_whose_pane_closes_or_agent_ends_before_its_session_ends_its_wait` (`runtime/tests/fork_registration.rs`), the decisions in `coordination/identity_wait.rs`, and `web/e2e/agent-fork.spec.ts`.

Regression owners: `a_parent_declared_as_a_pane_token_is_the_lineage`, `a_child_whose_pane_now_hosts_another_session_declares_no_parent` and the `lineage_sessions` tests in `hide-core/src/session_sync/tests.rs`, `a_parent_pane_on_another_machine_reused_by_another_agent_adopts_no_local_child`, `a_sleeping_child_stays_under_its_parent_only_while_its_record_can_prove_it`, and `web/e2e/lineage-session.spec.ts`.

## The descendant mark and the tree popover

`agent_state/escalation.rs::lift` gives each row one `descendant_mark` over its whole subtree (PRD D-40): `raised` with the number of raised descendants if there are any, else `working` with the number of working descendants, else none.
The shell draws only the `raised` kind, as the turn mark and N, and only in the tree popover on a folded branch: a sidebar or 태스크 row draws no count, because its root already stands in Needs You with the raised ask on its line (needs-you-cleanup D-03, B7).
The `working` kind is still computed and draws nowhere: a parent waiting on its children shows its still working dot and the working child's line (PRD session-record-redesign D-04).
Idle, done and unknown descendants add nothing, so a mark never says only that children exist.
`row.state.tree_rank` orders siblings in every tree: asking or raised, itself or below it, first; then waiting on a reply or background work; then working; then finished and unread; then the rest.
A sleeping row (the moon) is the one exception to the waiting rank: it keeps its wait, but it takes the finished-and-unread rank when unread and the last rank otherwise, behind its working siblings, so a parent's children chip leads with a working mark; a sleeping row that asks, carries an escalation or is raised, itself or below it, still ranks first.
The sidebar tree under an opened root is `agent_scope.sidebar_tree.visible_rows` from `agent_state/tally/lineage.rs::sidebar_tree`: children and grandchildren wherever they work, two levels only, with the digit shortcuts on roots alone.
The shell shows five siblings per parent and folds the rest behind `N개 더` (`web/src/sidebarTree.ts`).
A grandchild's own children open in the tree popover instead of a third level.
A delegated row whose checkout differs from its parent's carries `row.state.branch_badge` (`agent_state/axes.rs::apply_lineage`): that checkout's branch, or its label when it has none, the name the sidebar gives the checkout; a device checkout's label is its folder name, so the label alone would name a folder there.
The tree popover (`web/src/components/agent-tree-popover.tsx`) opens from the children button at the left end of the pane's second row (on the head before its tools while the turn row is off), a grandchild's chevron and an ask band's fallback `외 N건` when that button is unavailable.
The children button's face is the mark of the first direct child that has one, in tree order, and the number of direct children when there are several (a child of unknown state draws none), its border in the warning colour while the subtree's operator-raised `descendant_mark.count` is positive; its tooltip and accessible name spell out the live direct child total and every `direct_child_counts` state, and ordinary child requests are named only there, because they are the parent's to answer (status-marks B21).
Each child's own state is the mark beside its name on the same row, the mark its sidebar row draws, followed by its agent's logo in both logo view modes; unknown children are excluded from the resting remainder of the tooltip.
Its head names the parent with its direct child count, and its body draws the same rows two levels deep with five siblings each, the children that finished and were read, with nothing below them raised or working, folded below them behind `끝난 자식 N`; choosing a grandchild that has children re-roots the popover on it.
Arrows move, Right and Left open and fold a branch, Enter opens the agent's pane, and Escape closes it and returns focus to what opened it.
Opened from a pane button with a raised mark, or the fallback ask-band button, it starts with the raised branches open and draws each ask on the row it raised (`raised_pane_id`) with its verb, what to do and Open, which for a draft goes to the parent holding it.
A pending or failed move shows at its footer with the retry rules of the relation, and the last line, `개요에서 보기`, opens the Overview on the agent's device with its task's card selected and the agent's own record beside it.
Disappearing children leave immediately and an empty popover closes.

The one sidebar raises Needs You and Done above its project tree, at most five and three most recent roots respectively, with older rows behind More.
Those rows also remain under their checkouts, and a shortcut belongs to the first visible occurrence in physical sidebar order.
A checkout starts open; `session_collapsed_checkout_ids` remembers only explicit collapses, independently of older disclosure records.
A collapsed checkout still shows its Needs You rows.
Core `session_folds` puts agentless worktrees behind Worktrees with no agents, excluding the primary, front, dirty, unpushed and already inactive checkouts, lists in `child_only` the worktrees (same exclusions) whose unresolved agents are all delegated children, which the sidebar draws nowhere because the parent root's tree reaches them, and collects agent worktrees and missing folders behind Cleanup at the bottom.
`session_open_folds` remembers explicit openings across startup and device reconnects, including an intermediate empty catalog.
A confirmed project unregistration removes its project key; removing a device removes its project keys and Cleanup key.
Resolving a session removes it from sidebar membership without changing its pane, tab or task membership.

Regression owners: `web/e2e/sidebar-status.spec.ts`, `web/e2e/projects-sidebar.spec.ts`, `web/e2e/session-panel.spec.ts`, and `runtime::tests::agent_scopes`.
