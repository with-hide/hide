# Ownership: work Hide AI, a tool, a Hide Bot thread or a mission keeps

- Code: `hide-core/src/agent_state/axes.rs`, `hide-core/src/agent_state/escalation.rs`, `hide-core/src/runtime/mission_asks.rs`, `hide-core/src/runtime/tests/tool_work.rs`, `hide-core/src/runtime/memory_promotion.rs`, `hide-core/src/coordination/started.rs`, `hide-core/src/agent_state/tally/scope.rs`, `hide-core/src/runtime/desk/parent.rs`
- Index: [status-model.md](../status-model.md)

## Work Hide AI does for a home

A Hide-started agent whose task kind has a home (a Memory card's promotion, `memory_promote`, and a 제안 line's application, `suggestion_apply`, whose home is the Hide AI tool's 제안 tab on the row the task's target names, `m72` for a card and `s12` for a line; PRD hide-ai-suggestions D-02, D-17) is not the operator's work, so it is a third ownership value, `HideAi`, not a flag on an operator row (PRD hide-ai-work-home D-13).
The coordination ledger's record of the spawn is the only source of the fact (`coordination::started`), and the task kind is a closed enum (`coordination::TaskKind`) whose exhaustive `home()` match makes a new kind fail to compile until it names its home.
A kind this build does not know, or a record with no task, loads with the rest of the ledger and reads as no home: that one agent stays an operator row with its mark and a `hide_ai.task_kind_unknown` diagnostic (D-19).
The row stays in the agent data, so ⌘K, tabs, the pane header's owl and `hide agent list` find it as before; what changes is which lists enumerate it.
`agent_state::listed_for_operator` is the one decision: a `HideAi` row is a member of the sidebar's tree roots, the device's tasks, Overview's requests and graph, the phone's list and the checkout counts only while it is in Needs You, or while a repeating automation's run holds a View still to read (the home's `reads_on_look`, in Working or Unread; operator decision 2026-12-03), and no tree draws it even then (the raised groups and the 태스크 list do).
Needs You is the row's group as derived, a raise from below and a person's turn included, so every list that counts Needs You agrees with the raised Needs You and the phone, which read the same group; before 2026-11-14 the decision read the group without them, and a Hide AI agent's `ask-human` stood in the raised Needs You and on the phone but in no 태스크, Sessions, Overview or checkout count.
The row publishes the decision as `unlisted` (absent while it is listed), which the phone reads instead of judging the row again.
Its group is Needs You or Seen, and Working or Done only for that run's View to read, so otherwise it moves no Working or Done badge, rail count or notification.
It is in Needs You when the agent itself asks (a question, approval or block, read like any row's) or when the home has a turn for the operator.
The home's turn is computed by the core from what the home's own tracker already follows (the Memory promotion module for `memory_promote`, `runtime/suggestion_apply.rs` for `suggestion_apply`), the attempt's pull request in the machine's PR catalog, and published on the row as `hide_ai.turn`:

| The attempt's pull request | Turn |
| --- | --- |
| No pull request; the agent committed on its branch and stopped, and the branch waits for the operator's decision (PRD hide-ai-branch-first-apply B3) | `branch_ready`, which stays after the row is read until the branch is merged, discarded or sent on |
| Open, not a draft, checks all passing or none, no change requested | `pr_review`, which stays after the row is read |
| Open, not a draft, checks failed, and the agent is not working | `ci_failed` |
| A draft, checks pending or unknown, a requested change, or failed checks while the agent works | none |
| Merged, closed, or no pull request | none; the attempt leaves the table |

A row has one line; its second line is the agent's ask or its block's cause, then `ci_failed`, then `pr_review` or `branch_ready`.
Entering Needs You notifies once, as for an operator row, and a turn changing inside it does not notify again, because the notification state machine follows the group and not the word.
Only a live agent has a row: an attempt with no agent (a failure with no pull request, an open pull request after the operator closed the pane) shows in the 제안 tab alone (D-15).
The shell words the turn and opens the home from the row (the Hide AI tool's 제안 tab with the target's row open); the phone opens the agent's detail.
Regression owners: `a_hide_started_row_follows_its_attempts_pull_request_into_and_out_of_needs_you` and `a_home_owned_row_is_listed_only_while_the_operator_has_something_to_do` in `hide-core/src/runtime/tests/`, `the_home_turn_follows_the_pull_request_and_the_agent` in `memory_promotion.rs`, and `a_home_owned_row_notifies_once_on_entering_needs_you_and_not_on_a_turn_change` in `hided/src/mobile/push.rs`.

## Work an external tool keeps

A [bot connection](../ARCHITECTURE.md#bots) starts no agent. A direct start is the operator's own work. Earlier work keeps its starter's `tool` mark `{connection, name}`.
The coordination ledger is the only source of that mark: `coordination::started` collects, from the connection's handoff spawns and the registrations whose responsibility parent is already one of them, each registration with its connection's id and name (`HideStarted::tool_work`), ended ones included, and the runtime lays the mark on each live row of them by its pane and the session the registration holds, as it lays Hide AI's.
A disconnect or the connection's `hide bot leave` moves nothing: the work was the operator's already.
No ownership value, scope or cell is a connection's: the tool's cell, its ownership value and its grouping are gone (B35), and a stored Overview place that still names a tool's graph (`GraphScope::tool`) is read and kept, never written.
Regression owners: `a_tools_work_holds_what_its_agent_delegates_however_deep_and_ends_nothing` and `a_tools_spawn_lists_only_the_checkout_it_made` in `coordination/started.rs`, and `a_connections_work_is_the_operators_and_names_the_connection` in `runtime/tests/tool_work.rs`.

## Work a Hide Bot thread keeps

A session a Hide Bot thread starts with `hide agent spawn --parent here` is the thread's child in the coordination ledger, its parent the thread's registration (`hide:thread:<n>`, PRD Hide Bot 2 D-22, D-33), and what that session delegates, however deep, is the thread's work too.
The ledger is the one parent, and the rows split from it on purpose: a thread has no pane, so its session's pane carries no `parent_pane` and the session's row is a lineage root that the thread keeps, as a tool keeps its roots ([Where a parent comes from](marks-and-lineage.md#where-a-parent-comes-from)); a missing `parent_pane` on such a row is the design, not a lost declaration.
The ledger's parent chain determines `HideStarted::bot_work`.
`Runtime::lay_bot_work` matches the registration to both pane and session and publishes its thread and bot in `bot_owner`.
Binding a node to a session changes neither its parent nor who may type into its prompt.
A start whose agent has not shown a session yet is the thread's by its pane while the ledger still owes its registration (`identity_wait`), because an agent can stop at a prompt before its first session, as Claude does at a folder's trust, and that prompt is the thread's, never an operator's row.
Turning Hide Bot off returns the sessions to the operator's rows, and their letters wait in the ledger until it is on again.
A thread deleted or swept past the cap gives its work back to the operator.
Once no line holds the thread, the core ends only that thread's own registration and retries a failed end at the next ledger install (`desk_end_left_threads`, `desk_left_thread_ends_itself`).
A root the thread keeps is the fifth ownership value, `Bot`: it is Seen, its own ask draws `waiting`, it calls no one, not even for a person's turn (`turn.rs::raise_calls`), and `kept_elsewhere` keeps it and its delegated rows off every list, count, badge, notice, the revisit group and the phone, while ⌘K, links and the tab strip still find it (B20).
The one exception is its checkout's sidebar tree: a session in a tab of one of the checkout's bot groups, its thread's tab or one the operator moved it to there, is drawn there under its tab (operator 2026-12-04), which `tally/scope.rs` `tree_rows` decides from the bot groups' tabs (`bot_tab_rows`); every other list, the phone included, still leaves it out.
The thread stands for them instead: while its agent thinks or one of them works, the thread itself is one row of the 태스크 list's and the phone's 작업 중, the notice list's `bot_thread_working`, which its bot's tile reads too, and a press opens it in its bot's room, never a session's pane (operator decision 2026-12-11, [Bots, settings and notices](../ui-behavior/hide-bot/bots-and-notices.md#the-sidebars-bots-and-내-차례)); while Hide Bot is off it has none, its sessions being the operator's own rows again.
The thread answers in the operator's place: its sessions' letters, blocks and prompts reach it and wake it ([delivery.md: A blocked child](../delivery.md#a-blocked-child)), and the operator is called only through the thread's one 내 차례 line, when its agent asks with `hide thread ask`, when the thread cannot move while a session waits, when it rests with a session's question still open (one Hide AI read off the session's turn end leaving once the operator read the thread's reply about it, a native question or an approval staying until answered), and at once for a step only a person takes, a sign-in or a permission (B17-B19, B45; [Hide Bot's threads](../ui-behavior/hide-bot.md#the-sidebar-row-and-내-차례)).
At rest the line stays in 내 차례 while any of its questions are unread or any prompts or requests still need a response.
A question Hide AI read counts as read through the first reply that conveys that specific question to the operator; a silent turn or a reply about another question leaves it unread.
A question Hide read from the words of a session's turn that already reached the thread, by its letter or by Hide's end line, asks the thread nothing (`Runtime::child_told_with_turn`, [A child that ends without a word](../delivery/notices-persistence-watch.md#a-child-that-ends-without-a-word)); a prompt the session shows is its turn asking again and wakes it.
An ask raised to a root from a session it delegated is read as that session's, by its own pane and title, and a person's step there is the operator's at once; a device that is not connected asks nothing until it is again.
A letter is handed to one turn and is the thread's intake once that turn ended done: no later turn reads it while the ledger's confirmation is on its way, a turn that failed leaves it to the next, and a request handed to a turn calls the operator at rest whether its intake was recorded yet or not.
While the thread's own question about a session waits for the operator, that session's prompt wakes the thread no more.

A shortcut, a thread the bot opens or a request the conversation sends to an existing thread owes one result ([delegation commands](../delivery/identities-and-views.md#delegating-from-the-conversation)).
The core waits for the thread and its children to finish, and for no question to the operator: the reply goes back while one stands ([확인할 것](../ui-behavior/hide-bot/waiting.md)).
What follows is told where the operator said it (`Runtime::desk_result_follows`, operator 2026-12-28): an answer given in the main conversation, over its box or in its words, owes that conversation the thread's next finished reply, and once a result went back, anything they say in the thread, an answer to its question too, stays there.
An answer to a guest's question counts for the thread the guest takes part in.
A thread an automation runs in owes the conversation only what its run did, so an answer to it owes nothing new, wherever it was given, and one set to keep its runs in their thread stays quiet ([ADR 0070](../adr/0070-one-thread-per-bot-automation.md)).
An idle conversation allows one second from the change to Done to gather nearby ends.
The conversation saves the letter and a receipt keyed by thread and finished reply together, so an older sending index cannot repeat the letter.
The thread counts as read, unless it still asks, and the next conversation turn takes pending results together, including those received during an earlier answer.
Only a completed conversation turn clears those results.
After failure, interruption or restart the same letters ride the next ordinary turn without waking the bot again on their own.
A refused sign-in leaves the turn waiting for login or a change of agent, even when only a summary waits.
Deleting the thread withdraws its pending result.
Other changes to state or last reply ride an ordinary prompt as context, newest 20 first with a count of any omitted.
On restart the restored state supplies the baseline for these changes.
An automation run, a draft and subsequent work requested inside a thread leave their answers there.

Questions and permissions use the thread's single call for the operator.
A missing, disabled or signed-out agent with waiting work also calls once until the agent returns or the operator chooses a replacement.
A failed turn leaves its notice unread even if it produced no words.
Stopping work cancels its result.
A process exit leaves the result due when work resumes.
Regression owners: `a_bot_threads_session_reaches_none_of_the_operators_lists`, `a_thread_at_work_stands_for_its_sessions_only_while_hide_bot_is_on` in `runtime/desk/threads/parent_rule_tests.rs`, `a_bot_threads_session_in_a_tab_of_its_bot_group_is_drawn_in_the_tree_alone` and `a_bot_sessions_delegated_child_never_reaches_the_operators_lists` in `runtime/tests/tool_work.rs`, the tests of `runtime/desk/parent.rs` (`a_session_that_takes_a_mission_leaves_the_threads_work_with_its_workers`, `a_thread_that_left_keeps_no_work`, `a_letter_a_done_turn_took_is_read_by_no_later_turn_and_calls_the_operator_at_rest`, `a_session_that_reported_its_turn_wakes_its_thread_once_whatever_hide_reads_in_its_words` and `a_report_before_the_core_saw_its_turn_begin_holds_a_question_read_after_it`, `a_silent_turn_reaches_its_thread_once_by_its_end_line_or_its_question` and `a_prompt_a_session_shows_after_its_reported_turn_still_wakes_its_thread` among them), `a_reply_takes_in_the_letter_it_answers` in `delivery/mailbox.rs`, and `a_session_a_desk_thread_started_is_its_child_and_not_hide_ai_work` and `a_threads_start_is_its_work_before_the_agent_shows_a_session` in `coordination/started.rs`.

## A mission a thread started

The thread session that creates a mission conducts it directly.
It starts workers under itself with `--parent here` and follows the same mission record and `hide mission help` as a pane Conductor.
Only the current Conductor represents a mission in the thread's card, 내 차례 line, answer line and turn input.
A recorded mission id keeps its chip and end card after takeover.
A parentless Conductor from an earlier version and its workers remain ordinary pane work with their own questions, delivery and reads.
A thread is present while Hide Bot is on and the thread exists, even with its seat closed.
It rests when no turn runs, including a wait for a seat, sign-in or a pause.
While the thread's own question (`line.open_ask()`) waits for the operator, the safety net holds off as on a pane.
Turning Hide Bot off leaves the queued inputs intact while the mission shows its own no-Conductor line.
Deletion starts the ordinary absence grace.
A thread has no starting parent, so the safety net calls the operator directly.
The thread reads the latest Conductor cell per subject, child letters and operator answers with the next turn.
A failed or stopped turn confirms nothing and keeps those inputs for the next turn opened by an operator post or another event.
A failed wake leaves a visible, unread stopped row even if the agent wrote no words.
The failure alone starts no retry loop.
Completion confirms only the revisions and answer keys that turn took.
A worker's cell stays addressed to that worker.
The local coordinator wakes the thread even with every window closed.
When the delivery ledger becomes available, the coordinator checks again so a mission restored first can wake its thread.
On that pass and after the book, a posted cell or the Hide Bot switch changes, `desk_mission_inputs` scans the mission book for cells and answer keys, and the posted cells once for notices such as a held letter.
A quiet pass checks a single flag.
It builds only cells addressed to live thread Conductors, up to 32 standing Conductor subjects per mission and 1,024 posted notices across the core, with at most 3 KiB of cell text per recipient.
The book has a 7 MiB write budget.
A report follows its current owner and cancelled missions contribute no input.
A reply to a wake during planning or running waits with the mission, as one a session's report woke waits with that session: it is no line to read until that work ends ([A quiet row that waits](quiet-row-and-sources.md#a-quiet-row-that-waits)).
A wake the operator stops waits with it too.
A finished answer to an operator's message is a line to read at once, and stays one through the wakes after it until the operator reads it (`ThreadLine::finished_answer`).
An explicit mark-unread still brings back the last reply or resting question whatever its turn says.
That mark (`ThreadLine::marked`) survives a later wake and a restart on both desktop and phone until the operator reads it.
The transition out of active work marks the thread unread once, including a close into merge wait without a reply.
Regression owners include `only_the_threads_delegated_work_stays_off_the_desktop_and_phone_lists`, `binding_a_worker_does_not_reparent_it_or_grant_the_thread_input` and `thread_conductor_gets_the_latest_own_cell_and_only_confirms_the_revision_it_read`.

## A held Memory card is no status

An agent reporting a Project Memory card stale (`hide memory stale`) changes no agent row, group, badge, notification or snapshot field, and the operator is told nothing (PRD memory-stale-cards D-11, B15).
The hold is the card's, not the agent's: it decides only what the hooks give, and `hide memory show` is where it is seen ([hide-private project-sessions-and-memory.md: A card an agent reports stale](../ARCHITECTURE.md#project-sessions-and-memory)).

## A mission adds no status

A Conductor and its workers are ordinary agents: a Conductor's row, its workers' rows and their delegated tabs read and group as any agent's do, and a mission adds no attention state, group, badge or notification (PRD software-factory-conductor D-14).
An existing mission whose Conductor was started by a former connection stays the operator's and keeps its recorded starter (`Runtime::mission_tool`).
Its view carries `tool`, the rows' `{connection, name}` mark, and it is listed, counted and asks as any of the operator's missions; once the connection is disconnected the mark stays, as where the work came from (D-14, D-15).
The mission's own states (`planning`, `running`, `merge_wait`, `done`, `cancelled`) and each node's live only in the mission record and are drawn only on the map and the row's mission chip ([hide-private tasks-and-pr-list.md: A mission's map](../UI_BEHAVIOR.md#tasks-card-tabs-and-the-pr-list)).
A node carries its worker's life as `hide agent show` gives it (`agent_runtime`, from `coordination::life`), so a node the Conductor still records as working whose worker Hide put to sleep is drawn asleep, never at work, on its card, the head, the pane chip and the summary's `지금`.
Everything a mission asks of the operator stands on the mission's one 내 차례 row, never on its Conductor's or a worker's row as well, so one thing is counted once (mission-126 A1, with-hide/hide-private missions.md, A mission's one 내 차례 row).
The core decides it once, as the mission view's `asks` (`runtime/mission_asks.rs::asks_of`), the first asked first: the open decision the Conductor asked, whether the Conductor works or rests (C1); no Conductor holding a planning or running mission (`takeover`); the safety net; the letters and Hide's notices to the Conductor only the operator can let through (`conductor_letters`); a raise only the operator settles; a node worker's own block or person's turn, the escalation of its row (`worker_blocked`, `human_turn`), left out where it is only its letter the held letters already say; and a ready pull request left to the operator to merge (`merge`).
An open decision asks first: while it waits, no Conductor and the safety net wait behind its answer.
The device's scope names the mission in `mission_asks` and counts it once in its Needs You number while `asks` holds anything (`publish_mission_asks`), unless a Hide Bot thread's line calls for it ([hide-bot-missions.md](../ui-behavior/hide-bot-missions.md#내-차례)), and the sidebar's, the Overview's and the 태스크 list's row, the Missions tool, the map's 내 차례 and the phone all draw that list and work none of it out again: the row leads with the first ask in the Missions list's words (`missionAskText`) and counts the rest with the next named (`외 N건 (<the next ask>)`).
The Conductor's own row stands in Needs You only for its own question, approval, person's turn or unread error, or a delegated child outside the mission: the core lays no mission decision or raise on it, and the escalation of the worker of a node in progress is not lifted onto it, while any other delegated row's still is, a checker's and the worker of a node already done or dropped among them (Where a raise stands below).
A working worker left as its own root when its Conductor's pane is gone is still its mission's work: its row stands out of Needs You as a delegated row does for as long as it is one, a block's grace included (`mission_carried`), and its declared step, or its block once the same 60-second grace is over, is its mission's ask (`escalation::own`, `BlockedChildren::observe`), while the mission already asks to be taken over, so one demand is one row.
A decision answered from the map leaves the row at once while the answer is on its way (the map's banner says it as sent), as it does when the Conductor clears it or the mission ends, and a new one replaces it ([ARCHITECTURE.md: Conductor missions](../ARCHITECTURE.md#conductor-missions)).
A node's gate (PRD mission-human-gate) asks through that same decision: once the Conductor shows its screens (`hide mission gate <node> --show`) or the node's own finish lines (its criteria, the check command, its defects) are met, before its CI and checkers, the core puts the gate's question on the mission (`<what to look at> 확인하고 알려 주세요`, with `계속 진행` and `고칠 점 있음`), so it stands on the mission's row as any decision does and adds no status, mark or colour; a gate not yet reached is in no count, badge, notice or row, a closed or cancelled mission's gate asks nothing, and no gate is ever passed by waiting ([ARCHITECTURE.md: Conductor missions](../ARCHITECTURE.md#conductor-missions)).
What the core tells the Conductor of a pull request change, a raise or a warning is the node's status cell, never a letter ([delivery.md: Hide's notices are status cells](../delivery.md#hides-notices-are-status-cells)).
A node of the mission shows only three states on the map, waiting, in progress and done, and what needs someone to look at is its one attention, never a status of its own; a node in progress also says whether its worker works now, rests while the node waits on something (`waiting_on`, said beside it), sleeps because Hide put it to sleep (`asleep`, which the card says as the worker asleep, never as a wait on it; PRD letters-missions-simplify B23), stopped with nothing to wait on (`stopped`, with why the turn ended when its hook said and since when), or has no worker (`NodeView.work`, from its registration and its agent row, none while Hide cannot see the row); Hide settles the certain cases itself and raises the rest ([hide-private missions.md: What Hide settles in a mission by itself](../delivery.md#missions)).
A worker that looks stuck (its review or verification round at the mission strength's limit failed, or stopped five minutes with nothing to wait on, its program running and its turn ended; never for going without a push) is warned to the Conductor alone, never while its node waits on what its Conductor set (a hold of the node or the mission's delay, one wait, `기다리는 중 · <why> · <until>`): the node's card shows ⚠ and the Conductor's cell for the node says why, and no attention, row question or notification reaches the operator ([hide-private missions.md: What Hide settles in a mission by itself](../delivery.md#missions)).
A node's raise is its Conductor's to settle, whatever its reason, and reaches the operator per node only for the two reasons the operator settles first, `human_gate` and `conductor_failed` (the principle of 2026-11-11, [hide-private missions.md: What Hide settles in a mission by itself](../delivery.md#missions)).
A pull request the plan left to the operator to merge (a node's `operator_merge`, PRD mission-destination D-10, D-22) reaches them once it is ready with nothing owed (`mission_health::readiness`: green or without checks, no conflict, out of draft, and approved only where the branch rule asks for an approval): its node is done, its merge is `due` (`NodeView.merge`), and the mission is its own Needs You item (`publish_mission_asks`, since the node's finish) and has `머지할 차례` in its 내 차례, until GitHub says it merged; before that it is in no count, badge or row, and a mission whose scope is `pr` never has one due, since its operator chose to merge them all after the report, so its ready pull requests ask nothing until it waits on its merges as before (D-35).
What only a Conductor moves and it has not settled, a raise (a waiting node's failed wait among them) or a stopped worker's warning, reaches the operator as the mission's one safety net (`safety_net` on the mission's view), at once while no Conductor holds the mission, and with one only once the Conductor itself rests (its turn ended, asking the operator nothing and waiting on no task of its own; its workers at work are not its move) and the latest of the oldest such fact, its arrival and its rest stood 20 minutes (operator decision 2026-11-23: each stage is told only when the one below it stops moving);
with a Conductor present the registration that started it hears first (mission-144, `runtime/mission_net.rs`): its `--parent` agent, the Hide Bot thread that handed it off, or the pane agent that started it with `--beside` (`coordination::starter`), told by one `report` letter from `hide:safety-net` once per episode (until no node is held, the mission closes or the operator puts its row away, after which only a held fact newer than the put-away begins the next, `Mission::net_parent`), and the view carries no `safety_net` until the net still stands 20 minutes after that letter, when the card names that parent (`SafetyNetView::parent_told`); a Conductor the operator started, or whose starter cannot be addressed, reaches the operator at 20 minutes as above;
a node stopped at its review round limit waits on its Conductor's choice and counts from its warning (`hide mission help review`, Verification strength); a failed CI and changes asked for are the working worker's to answer and stay the Conductor's cells only, reaching the safety net once the worker stops on one (its stopped warning) or ends (a raise), counted from then (operator decision 2026-11-23: the card said a Conductor was stuck while its worker was still pushing the fix); it is no row question, it makes the mission one Needs You item while it stands (`publish_mission_asks`), and the operator is told of it once.
An attention that reached the operator (PRD mission-node-simple D-05, B14) is one of the mission's asks, its reason `human_gate` or `conductor_failed` (a record from before schema 3), whether or not a Conductor holds the mission; the operator is told of it once by a notice.
`human_gate` is raised only while no Conductor holds the mission, for a reached gate, and offers no choice of its own, since the gate's decision answers it; a Conductor coming back takes it off, as its decision then asks.
The mission's row reads `<node> · <why>` for it (`<node> · <what to look at> · <why>` for a gate), and it is lifted when the attention goes, whoever or whatever settled it.
The row's buttons are `확인하기`, led by `지휘 다시 열기` while no Conductor holds the mission and by `Conductor에게 다시 맡기기` for a safety net its Conductor holds (`SafetyNetView::choices`, the `mission_attention` event's `hand_back`, which keeps every raise and starts the net's 20 minutes again); the card's rows offer `다시 진행` and `이 단계 빼기` per held node (`HeldNodeView::choices`), on a raise and on a held cell alike; it opens the mission's map, and a toast or a push alone never stands in for it (PRD mission-node-simple D-19, mission-144 D4, [delivery.md](../delivery.md#missions)).
A mission's ask is not a row question and not one of the six escalation causes of Delegated escalation, and adds no status, mark, colour or group.

## Where a raise stands

A raise stands on exactly one row, so one thing is counted once, whatever its cause (the six escalation causes of Delegated escalation, an observer's warning nobody read within the hour among them).
Three rows can hold it, and the row's own place decides which:

| The raising row | Where its raise stands |
| --- | --- |
| The worker of a node in progress (`NodeStatus::asks_for_its_worker`, read by `Runtime::mission_worker_panes` for `escalation::lift` and by `mission_asks::asks_of`) | the mission's one 내 차례 row, as the mission's ask (`worker_blocked`, `human_turn`); never the Conductor's row |
| Any other delegated row: a checker, the worker of a node that is done, dropped or not begun, a child outside the mission | its lineage root's row, as a raised ask that names it (`escalation::lift`) |
| A row no parent answers for: a root, a row started beside its caller | its own row |

The mission's ask holds a node's worker only while the node is in progress, so a worker of any other node would raise to nothing if it were left out of the lift; one rule sets both, and neither lists the case twice.
A delegated row is only Working or Seen, so a raise never calls from the row that raised it: the line of 내 차례 is the one row the table names, its lineage root's or, for the worker of a node in progress, its mission's, and the notifier reads that one line ([row-presentation.md: One notifier, five rules](row-presentation.md#one-notifier-five-rules)).
Regression owners: `a_workers_block_and_person_turn_gather_on_its_missions_row_first_asked_first` in `runtime/tests/missions.rs` (a worker of a node in progress asks the mission and is held out of the lift, then dropped it is not), `a_mission_workers_raise_is_never_lifted_onto_its_root` (a row held out of the lift, and the same row lifted to its root without being held) and `an_unread_observer_warning_on_a_delegated_row_stands_on_its_lineage_root` in `agent_state/escalation.rs`, `a_node_asks_for_its_worker_only_while_it_works` in `missions.rs`, and `an_unread_observer_warning_raises_a_row_no_parent_answers_for_to_itself` in `agent_state/escalation.rs`.

## A handed plan step adds no status

A child a plan step was handed to (`hide agent spawn --parent here --plan-node <key>`, PRD hide-plan-delegate) is an ordinary delegated child: its row reads Working or Seen like any delegated row, its report or block reaches its parent as a letter and turns the parent unread as a descendant's change does, and its sleep follows the same rule.
Where the step stands, 보고 옴, 막힘 or 닫힘, lives only on the plan's step (`delegation.state`) and is drawn only on the plan's chip and map ([hide-private plans.md: Handing a step to a child](../delivery.md#plans)); it adds no attention state, group, mark or notification.
