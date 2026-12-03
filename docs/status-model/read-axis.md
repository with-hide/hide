# The read axis, completion and a View to look at

- Code: `hide-core/src/runtime/look.rs`, `hide-core/src/sidebar.rs`, `hided/src/demand.rs`, `web/src/windowScreen.ts`, `web/src/agentRow.ts`, `hide-core/src/runtime/tests/read_on_look.rs`
- Index: [status-model.md](../status-model.md)

## Hide owns the read axis, at pane level

Herdr's seen was tab-scoped: focusing a tab, or targeting it with pane focus or agent focus, marked every pane in that tab seen.
Three finished agents side by side in one tab therefore cleared together on a single click, which is the bug this model exists to fix.
The engine keeps no seen state of its own, so the read axis is the only record of what the operator has looked at.

So Hide keeps its own record instead.
A pane is read when it has held Hide's keyboard focus since its last state change, and on the engine the record was read on, a state change is the engine's `state_change_seq` moving **or** the derived demand and activity pair changing.
The pair matters because the engine's sequence does not move when only the core's own label changes: an analysis that reads a question at the end of a turn arrives after the agent stopped, so the demand appears with the sequence where it was.
An agent a phone has open is looked at the same way: from the moment a phone opens its detail until every phone that has it open closes it or goes away, it is read as the desktop's focus pane is, with the same record and the same ancestor and descendant rules, on the phone and the desktop at once, this machine's agent and a device's alike.
hided tells the core the whole list of agents its phones have open each time it changes (`phone_viewing`, the phones' input in `hide-core/src/runtime/look.rs`, at most 16), so a turn that ends while a phone looks is read, and one that ends after it closed is news again.
A phone's look moves nothing else: not the desktop's focus or tab, not an attach, and it does not wake a sleeping agent.
Regression owners: `hide-core/src/runtime/tests/phone_viewing.rs` and `an_agent_a_phone_opens_is_looked_at_until_every_phone_lets_it_go` in `hided/src/mobile/phone.rs`.

What the operator looks at is one value (`OperatorLook` in `hide-core/src/runtime/agents.rs`), made of six inputs that only `hide-core/src/runtime/look.rs` writes: this machine's focus pane as the operator chose it, which counts while this machine is in front, the device in front, whose own focus counts while it is connected and its window shows the pane's tab, whether a window of this machine shows its own screen, the paired machines whose view of this one shows now, every agent a phone has open, and this machine's panes a paired machine's screen shows in a window of this one.
That last input is this machine's work that runs on a paired machine, opened in that machine's tile on its page of the pane (PRD device-connect-iroh D-55): the paired machine's page says which pane of another machine's work it shows (`RemoteBridge.showing`), the window that shows that screen names its own pane among them in its `window_screen` report (`shown_there`, `web/src/windowScreen.ts`), and hided tells the core every such pane of the windows that show a paired screen (`demand::ScreenDemand`, at most 16); the core reads each as a phone's look is read, and nothing else moves, so the pane is read while that page shows it and its next turn is news once the page shows another or the window leaves the tile.
A device that is not connected keeps its last rows but shows none of its panes, so nothing on it is looked at, even brought forward, until it answers again.
The focus pane and the device in front count only while the screen they were chosen on shows.
A choice made on this machine's own window counts while a window of this machine shows its own screen: while every window that reports shows another computer's screen (a paired machine's own Hide in the rail's tile, [ARCHITECTURE.md](../ARCHITECTURE.md#another-machines-screen)), this machine's focus and the device in front wait, and showing this machine's screen again, its own tile or a device's, starts them again, reading what it then shows.
This machine's focus also counts only while this machine is in front, as a device's own focus counts only while that device is: a device's tile in front shows that device's panes, so the pane chosen on this machine waits there too and is read once this machine comes forward again.
A window shows a screen whether or not it holds the keyboard, so a window behind other apps counts as before; only another computer's screen in it pauses the look.
Each window says which screen it shows (`window_screen`, `web/src/windowScreen.ts`): to each new connection, and after the events of the action that changed it, on the same socket (`actions.showScreen`, the one way a window enters or leaves another computer's screen), so a tile that brings a device forward sends that device first and the device left behind is never read on the way back; a click on a notice of this machine's work shows this machine's screen again the same way.
hided keeps each connection's report (`demand::ScreenDemand`) and tells the core another computer's screen while at least one window reports and none shows this machine's own, and this machine's own the moment one does.
A window's report goes with its connection, and when the last report goes the core keeps what it was last told: a window that closed or is reconnecting shows nothing, so a turn it never showed is not read for it.
A launch starts at this machine's own screen, so a window that never reports (an older app) keeps today's rule, and an app opened again opens on this machine's own screen and says so.
So a machine with no window of its own, such as a Mac mini another computer opens, still counts its own screen as shown, and a pane chosen there is read with nobody looking; changing that is a known follow-up, since pages that never report and the e2e fixtures rely on it ([ADR 0063](../adr/0063-a-paired-view-is-the-operator.md)).
The core logs each change (`look.window_screen`).
Before 2026-11-27 a pane chosen on this Mac stayed looked at after the operator opened the Mac mini's tile or an SSH device's tile, so the agent's next turn on this Mac was read the moment it ended and no notification came.
Another machine's view of this one ([ARCHITECTURE.md](../ARCHITECTURE.md#another-machines-screen)) is the operator as much as a window of this machine is, for this read and for every other feature that asks whether the operator looks ([ADR 0063](../adr/0063-a-paired-view-is-the-operator.md)); only whether someone sits at this machine (`desktop_activity`, the phone's rest) is this machine's windows' alone.
A choice made in such a view counts only while that machine shows the view: leaving its tile, the view's socket closing and its window going all end it on this machine, and showing the tile again starts it again, reading what the view then shows.
hided names which connection chose (`event_class::Client::look_screen`): a window of this machine, a linked node's window it relays included, chooses here, a view chooses in its machine's view, by that machine's key, and a tool chooses nowhere.
A press whose landing comes after its event keeps the screen it was pressed on and lands there (`Runtime::on_screen`): a fork's pane taking the keyboard when the engine answers, a moved pane, and the automation screen's calls, which reach the core apart from the events.
A choice on the device in front (a pane, tab or Workspace there, or a new terminal as a tab or a split, through `remote_control`, decided by what the operator asked for and not by what the engine is asked to do for it, `agents::chooses_on_device`) moves neither the focus nor the front, and records its screen all the same, so a device a view brought forward counts again once this machine's window chooses in it, the pane its keyboard already holds included; a choice on a device behind that does not bring it forward claims nothing of the look in front.
The saved front follows the screen it was last chosen on, saved again whenever that screen changes: it is kept while this machine's window chose it and cleared while a view did, the same device included, so a restart, which starts with no view showing, restores this machine in front rather than a view's choice as this machine's own.
A focus an agent's command moves (`hide pane focus`), a daemon's event and a move Hide makes on its own (a pane that closed, the engine moving the focus off a pane) stay on the screen the operator last chose on, and choosing the same pane again on another screen moves where it is looked at.
The core logs each move of that screen (`look.chosen_on`), so a later report can tell a look chosen in a view from this machine's own.
hided tells the core the whole list of machines whose view is seated each time one is seated or ends (`remote_views`, `hided/src/remote_screen.rs`, at most 32), so a view the page opens again, as a reload does, ends the look for the moment between its two sockets and starts it again.
Before 2026-11-27 a pane chosen in the Mac mini's view stayed the mini core's look after the operator went back to this Mac's tile, so the agent's next turn there was read the moment it ended and no notification came.
A person sitting at that machine who presses nothing does not look at a pane a view chose, so they may get a notification for a turn that machine's window shows; the operator accepted that one extra notification over a missed one.
Regression owners: `hide-core/src/runtime/tests/look_table.rs` (every way of looking against each feature that reads the look), `hide-core/src/runtime/tests/remote_views.rs`, `hide-core/src/runtime/tests/own_screen.rs` (with `this_machine_s_pane_a_paired_screen_shows_is_read_while_it_shows`), `the_core_hears_this_machine_s_panes_a_paired_screen_shows_while_its_window_reports_them` in `hided/src/demand.rs`, `the_host_s_core_hears_which_machines_show_their_view` and `this_machine_s_core_hears_whether_a_window_shows_its_own_screen` in `hided/tests/it/pairing/remote_view.rs`, `the_core_hears_another_computer_until_a_window_shows_its_own_and_keeps_it_when_the_last_goes` in `hided/src/demand.rs`, `this_mac_s_pane_behind_a_device_is_not_read_and_bringing_this_mac_forward_reads_it` in `hide-core/src/runtime/tests/read_on_look.rs`, `a_window_chooses_here_a_view_in_its_machine_s_view_and_a_tool_nowhere` in `hided/src/server/event_class.rs`, the `which machine's screen this window shows` cases in `web/src/actions.test.ts`, and `web/src/agentNotices.test.tsx`.
A selection is whatever moves those inputs together, such as a device brought forward and then a tab chosen there: an event's dispatch, the pass that settles the front Workspace and the tab a device's window shows (`sync_workspace_view`), and each worker step that brings something forward and then chooses in it run as one (`Runtime::change_look`), and a lone change of one input is a selection by itself.
When the outermost selection completes, under the lock it already holds, its look is compared once with the look the rows were last read with, and a look that moved reads every row again, whatever moved it: a pane, tab or checkout chosen here, a device brought forward or left, the tab a device's window shows, a device's own keyboard, this machine's windows going to another computer's screen or back, a view shown or left, a phone.
That read is part of the change the selection announces, whether or not a window reads.
A device's rows read this way take the rest of its tree with them in the same change: each pane's status, each tab's agent, each strip entry's identity and each pane's delegated-work chips.
The session the device last sent is read with the same look, so a catalog refresh derived from it keeps the read, and that session arriving again changes nothing.
A value a selection only passes through is never read: while one is under way, a row read for another reason, such as a session that arrives, is read with the look the last completed selection left, so a new turn on the pane still looked at is read and a pane passed through is not.
Two selections are two reads, in the order they completed, whatever runs between them.
A session is news, not a selection: its rows are read with the look as it stands when it arrives, a device's own keyboard included, and a look it moved is compared as it completes.
The one look a window's pull moves is a device window that follows its device's own keyboard to another tab: that pass runs on an event and on a pull, and until then no window shows the new tab, so its finished row stays in 읽을 것.
An event or a session that leaves the look where it was reads nothing again and announces nothing more; terminal input and a document's keystrokes are no selection and skip the comparison, and terminal output never reaches the core.
A device's own keyboard that already rests on a pane sends nothing new, so a device brought forward, or a device window that came to show that pane's tab, once left its finished row in 읽을 것 until the device's next session (with-hide/hide-private#685).
Regression owner: `hide-core/src/runtime/tests/read_on_look.rs`.
The record is `pane_read_records` in the persisted UI state, keyed by pane id, so it survives a restart.
A record is dropped only when the authoritative pane layout stops reporting that pane, scoped to the namespace that pass owns, so a temporarily incomplete agent list and a local sync can never drop a restored or remote pane's record.
The same pass drops the descendant signals other records keep for that pane and the pane's saved completion.
A corrupt store loads as an empty record, which reads as everything unread, and says so in a diagnostic; it is never silently treated as read.
A record read before that the pass turns unread writes `pane.read_lost` to the diagnostic log with what the row shows that the read did not cover, by ids and kinds alone: the questions laid on it the record never read, the part of the agent's own turn that moved, the new descendant signals, or a checks' end or person's turn not read, so a row that turns unread again with nothing new can be told from one with news.

Nothing reads the engine's `done` versus `idle` split to decide the read axis.
This is enforced by `INV-herdr-unseen-token`.

### Across an engine restart

`state_change_seq` is the engine's own count for one daemon process: it starts again when the daemon starts, and the engine's save keeps a pane's tokens except the server mark (below).
A restored pane reports in steps: first at sequence 0, then `unknown` until its holder has read the agent's screen again, then settled at a sequence of its own, which may land below, at or above the one before.
So a sequence is compared only with one read on the same engine, and no sequence value is taken as a restart signal.
A device's engine goes with its link, so the same holds for every link to a device; the hook's turns ([agent-hooks.md](../agent-hooks.md#the-turn-the-hook-reports)), a watch's activity ([delivery.md](../delivery.md#watch-activity-and-completion)) and the label worker's reads, with the stop and the notice each owed for a state, follow this rule too: a worker that starts lays nothing it read for an earlier engine's state, and takes its first sequence without reading the difference as a state that moved (`PaneRecord::forget_engine_state`).
The label worker also keeps when the agent last changed state, which dates a question's wait in 내 차례, through those steps, and moves it only when the pane settles in a state other than the one before the restart (`PaneRecord::status_before_engine`; `labels::tests::a_restart_keeps_when_the_agent_last_changed_unless_its_state_moved`); before, every restart dated every wait anew (operator report 2026-11-14).

Each record names the engine it was read on (`PaneReadRecord::server`).
Every connection Hide makes to an engine, this machine's or a device's, starts with a fresh mark, and once a saved record or completion names that mark the lineage writer writes it on the pane as the `hide_server` token (`engine::tokens::SERVER_MARK_TOKEN`).
A pane that carries a mark is on the engine that mark names; a pane that carries none is on the engine Hide is connected to now.
The agents' sequences start again with the daemon, so the engine keeps every token of a pane it saved except this mark, and a restored pane is judged as a pane on another engine is (`own/topology.rs`, `Topology::from_saved`).

A record saved on another engine is carried over instead of compared.
Each record holds its verdict (`PaneReadRecord::unread`), saved whenever it flips, and until the pane settles on the new engine the row keeps that verdict.
The first time the pane settles on the connection, a read record takes the new engine's mark and sequence and keeps everything else the operator read, and from then on it is judged like any record read on that engine: the row is unread while it shows something the record does not cover (another known agent session, a demand it did not have, a change between working and stopped), and read again if that goes away at the same sequence.
Nothing is decided from that first settled state alone, because it can still be on its way.
On 2026-11-09 a started daemon laid label summaries before its first usage read told it Hide AI was paused, so three read panes whose labels ended on a question showed that question for a moment, and a verdict taken once from that moment kept them unread until the operator read them again, on every restart.
A completion the restored engine reports again is the one the record held, so a restored agent that reports `done` again stays read.
An unread record stays unread through the restore and is decided again only when the operator reads the pane.
Running the same pass twice changes nothing, and a second restart starts from the records the first one left.
A record saved while its pane was still being restored (the operator looked during those steps) holds no state to compare, so it takes what the pane settles on as read.
Records written before this rule name no engine, so Hide cannot tell which one they were read on; each is judged by sequence as before the first time its pane settles and then names that engine.
Reading such a record as read on a guess would lose news, so an upgrade whose first connection reaches a restored pane with such a record can show a read row unread once.

Regression owners: `a_read_pane_stays_read_through_a_restored_servers_steps`, `a_restored_pane_is_read_by_what_it_rests_on_not_its_first_settled_state`, `a_restored_pane_reporting_done_again_stays_read`, `a_pane_unread_before_a_restart_stays_unread`, `a_restored_pane_showing_something_new_is_unread`, `a_hide_restart_on_the_same_server_shows_work_done_while_away`, `a_childs_signal_through_a_restore_lights_its_parent_only_when_new` and `a_record_saved_before_servers_were_named_is_judged_by_sequence_once` in `sidebar.rs`, `a_device_pane_read_before_its_server_restarts_stays_read` for a device, `a_server_mark_is_written_once_and_rides_with_lineage_keys` for the writer, and `web/e2e/read-across-restart.spec.ts` against a real restart of hided.

## Completion is separate from stopped

An agent can be stopped because it has completed a turn or because a newly opened pane is ready for its first instruction.
A completion is a turn that ended done ([ADR 0064](../adr/0064-one-turn-per-agent.md)): a turn the agent's session says was interrupted or never ran is none, whatever the screen shows.
For a turn the core did not see run, the screen shows it: `agent_status: done`, or `idle` with a `completion_seq`: the engine keeps `done` and its `completion_seq` until the agent works again, and the core also reads `idle` with a `completion_seq` as a completion, a shape the own engine does not produce.
An `idle` lifecycle with no `completion_seq` reports a ready stopped pane and does not put it in Done, even though a missing read record still makes its read axis unread.
The engine has no seen state, so an unread finished pane stays Done until the operator reads it in Hide.
The completion fact is part of the pane read fingerprint, so a ready-to-completed transition becomes unread even when the engine's process-local sequence does not move.
The engine's done/idle distinction supplies completion evidence only; Hide's own pane record remains the sole read authority.

A completion is news only when it appears.
A record that holds a completion the row no longer shows still covers the row: a completion goes away only when the agent works again, which its own change already says, or when a restarted engine no longer reports it.
A demand is the same: one the row no longer shows is a question answered, whose work moves the sequence, or a label summary withheld while summaries are off, and neither is anything to look at; a demand that appears, or turns into another, is news.
Hide AI's usage-limit pause withholds no label, so it moves no demand: a label made before the pause stays laid through it and its end ([AI_PROVIDERS.md: The usage limit](../AI_PROVIDERS.md#the-usage-limit)); regression owner `a_usage_pause_keeps_every_label_shown_and_asks_nothing_until_it_ends` in `labels/tests.rs`.
Known limitation: the operator turning summaries off or on still withholds or lays a label, so a read row whose label's block lies over a question laid on it turns from one demand into the other and reads unread once; the operator moved it themselves.
A session the row cannot name yet is no other session: another session is news only when the record and the row both name one.
Any other change to the fingerprint (the agent working again, a state change between two looks, another session in the pane) still turns the row unread.
Regression owners: `a_read_demand_stays_read_when_the_engine_marks_its_tab_seen_after_focus_left` and `a_read_demand_turns_unread_again_only_for_news` in `sidebar.rs`, and `web/e2e/blocked-state.spec.ts`, which finishes a blocked and an unfinished turn after the operator moved on.

A restarted engine reports neither `done` nor a `completion_seq` for a pane whose completion it lost; a restored Claude pane comes back `idle`.
So Hide keeps the completions it saw (`pane_completions` in the persisted UI state, keyed by pane), each with the agent session, engine mark and sequence it was last seen at.
A saved completion keeps showing while the same session has not changed since: on its own engine while the pane's sequence is the one it was saved at, and on a restarted engine when the pane first settles stopped.
It is kept before the lineage is built, so an ancestor sees the same descendant completion it saw before the restart.

## A descendant's change turns its ancestors unread

The fingerprint carries one more element: the outstanding demands and reported completions of the row's live descendants, each keyed by the descendant's pane (`PaneReadRecord::descendant_signals`).
A descendant entering a question, approval or error, moving between those three, or finishing a turn adds a signal the record does not hold, and every ancestor row becomes unread through the same comparison its own state change would use; there is no second store, timer or event.
A signal that goes away does not turn anything on: a question being answered, a finished child starting new work, or a child pane closing is trimmed from the record on the next projection, so the same descendant is news again the next time it asks or finishes.
A signal is trimmed only when the descendant is settled and no longer sends it: while a restored engine has not settled the descendant, or has not got its lineage tokens back, the record keeps it.
Reading the ancestor records the signals it shows at that moment and nothing more.
A descendant on a device counts the same as one on this machine: every pass that decides this machine's read axis, an engine update and an operator's focus move alike, reads the one lineage across machines (`Runtime::lineage_across_machines`), and trims by what the devices' agents send as well as this machine's.
Two passes that each built the tree their own way once read a parent with a device child as unread and read again in turn, so the row flashed into 읽을 것 on every focus move.
An agent on a device cannot start one on another machine, so a device row's own read axis needs no other machine's rows.

A descendant's signal never puts an ancestor in Needs You: a child's question leaves a working root in Working.
That is the boundary: a child is asked for its status through its parent, and a parent that has heard from a child is drawn bright until the operator looks at it.
The one way a descendant moves its root between groups is the waiting state below, and it moves the root into Working, never into an attention group.

Regression owners: `a_descendants_demand_or_completion_turns_every_ancestor_unread_and_nothing_else_does`, `an_ancestors_group_comes_from_its_own_axes_and_a_child_never_makes_it_needs_you`, `a_parent_read_with_its_device_child_stays_read_on_every_pass_until_the_child_finishes_again`.

## A View to look at

An agent that opens a View with `hide file open`, `hide diff open` or `hide browser open` opens it to show the operator, so the View is unseen until the operator looks at it (PRD unseen-agent-views D-05, D-06).
A View the operator opened, from the Explorer, ⌘P, a new tab's address field or a path or address clicked in a terminal, is never unseen, even where the click makes it that pane's (PRD lane-desk-pair-view D-54), and an agent's `hide browser snapshot`, `click` or other command on a page leaves the View as it was.
A new target a page opens on its own (a link to a new tab) is the page's, not a new open.
The record is the View's own (`Display::unseen` in `view_layout.rs`, `Unseen` in `view_feedback.rs`): when the open happened, as a generation that moves on each open, and whether an ancestor has read it; it is stored with the checkout's View layout, so it survives a restart, and it goes with the View, so there are never more records than open Views (D-09, D-12).
A stored record that does not read leaves the View unseen and the load's repair says so in the diagnostic log; a View stored before the record existed reads as seen (D-27, B18, B33).

A View is seen when, on one screen that shows this machine, all of these hold (D-07): the screen holds the keyboard on the Workspace screen, the View's checkout is in front, the lane shows the desk, the View is the selected tab of the active View area, and the Files strip of the session in front shows it.
A screen is this machine's own windows or a paired machine's view of this one, by the same rule ([ADR 0063](../adr/0063-a-paired-view-is-the-operator.md)): each page says which screen its keyboard draws (the shell's `window_focus` naming the `workspace` or the `desk` screen, or none, from `keyboardScreen` in `web/src/windowFocus.ts`), hided sums this machine's windows into the one that took the keyboard last and lets go with a connection (`demand::FocusDemand`), and holds a view's on that view's seat, which it ends with (`remote_screen::Seat::hold_keyboard`, told with the views in `remote_views`); a view's keyboard is its tile's on the computer that shows it, that window focused and the keys going to the tile's own view or a page it placed, never the whole window (`tileHasKeyboard` in `desktop/src/main/browser.ts`), and a new tile or document holds none until told; a window showing another computer's screen names none, this machine's windows count only while they show its own screen (`window_screen`, as the read above takes it), and a view only while it is seated.
The tab in front of Desk's desk is seen the same way while a screen holding the keyboard draws that desk.
Every screen draws the core's one front Workspace and one Desk's desk, so two screens with the keyboard at once see the View in front of each.
The core decides it on every snapshot (`settle_unseen_views` in `runtime/unseen_views.rs`), from the operator's look (`keyboard_draws` in `runtime/look.rs`) and state it already holds; a page sends only its keyboard, and only when it changes.
Before 2026-11-29 only this machine's own windows' keyboard counted, and the core kept it apart from the look, so on the Mac mini, which has no window, a View the operator looked at in its tile on the MacBook with the keyboard there was never seen while the row of its pane was read.
An open of a View that is already looked at in the same event is never unseen, so nothing flickers (B5, B14), and an open again of a seen View is news again (D-11).

The View's last opener's row carries it (D-19): an operator-owned row with an unseen View is in Needs You while the row is unread, whatever its own axes say, and draws the `look` mark (The mark); once the operator reads the row, it stands where its own axes put it with its own mark and keeps the View's chip wherever it is listed, since the View is still unseen (operator decision 2026-11-23); a root an external tool keeps draws the same mark in the tool's cell but is in no Needs You, since a View to look at calls no one (PRD hide-external-control D-38, D-55, [Work an external tool keeps](ownership.md#work-an-external-tool-keeps)).
Seeing the View does not read the pane, and reading the pane does not see the View (D-20); when the last unseen View is seen or closed the row goes back to the group its own axes give it (B4, B13).
The row carries `look` on the wire: the newest unseen View's id and name, how many there are, the checkout it sits in and the group the row would be in with nothing to look at.
A list that draws a line under the row draws the newest View as a chip under it instead, its name and ` 외 N개` for the rest, and the line is the agent's own (operator decision 2026-11-23, replacing D-14's line in those lists); a list with no room for a chip, such as the Overview's graph or a project tree's one-line row, keeps `볼 것 · <newest View>` and ` · 외 N` (`sidebarLine` in `web/src/agentRow.ts`); a question, approval, block or native question or plan on the same row takes the mark and the line (D-14, D-18).
Pressing the row goes to its pane only, and the View stays unseen; pressing the chip, or a `볼 것` notice, opens the View in focus mode in one event (`pair_view` with `display_id` and `bring_forward`), which sees it once it is in front (operator decision 2026-11-23). The pane head's own 볼 것 mark still focuses the pane and brings the newest unseen View forward in the same event (`focus_pane` with `reveal_unseen`); a device's pane is focused on the device and the View through the checkout's focus.
A pane's `N views` list marks each View the operator has not looked at with the same mark (B10).
A View to look at on an unread row is counted with the operator's turns on every badge and in the rail, and notifies on the desktop as the row's other Needs You entries do, under the same switch (operator decision 2026-11-08, replacing D-13 and B12); the phone does not hear it, since it asks no answer (operator decision 2026-11-11, Phone notices below).
The notification ledger (`agent_state/turn.rs::push`) gives such a row its own state, `Look`, read from `look.group`, the row's group without the View: a row whose own group is Needs You (a question, approval, block or raised ask) keeps that state and its own notice, so the notice follows the row's mark.
Entering `Look` is one notice with the status `look` and the newest View's name as its sentence (`볼 것 · report.html · <project>`); a second open while the row is still unseen, the row's own turn moving under it, and an answered question that leaves the View to look at send nothing, and a View seen or closed, or the row read, takes the notice back.
A turn that finishes with a View to look at is that one notice and no Done beside it, and once the View is seen the row goes to Done with nothing new announced; an open again of a View already seen enters `Look` again, so it is news again.
The existing rules hold: the first projection only seeds, an agent back within ten minutes keeps its state, and the desktop host shows nothing while a Hide window has the keyboard.
A click on the desktop notification opens the View as the row's chip does, in focus mode beside the agent's pane (operator decision 2026-11-23).

A delegated child's unseen View never puts a row in Needs You (D-10): the child stays in Working or Seen, and the View is a descendant signal (`view:<id>@<generation>`) that turns every ancestor unread, as A descendant's change turns its ancestors unread above.
An ancestor that reads the View through its own pane, with `hide view show <view-id>` or a `hide browser snapshot`, `screenshot`, `eval`, `console` or `network` on it, turns that signal off for every ancestor, and the View stays unseen in the child's `N views` (D-22, D-23); the child itself, an unrelated agent, the operator's shell and `hide view list` do not.
An ancestor that opens the View again from its own pane becomes its opener, so its own row has it to look at (D-21, B24).
`hide view list` says which Views the operator has not looked at (`unseen`), and a report letter lists the Views its sender opened and whether each was seen.

Regression owners: `hide-core/src/runtime/tests/unseen_views.rs`, `hide-core/src/runtime/tests/look_table.rs`, `a_view_with_the_keyboard_sees_what_is_in_front_of_it_and_nothing_once_it_lets_go` in `hided/tests/it/pairing/remote_view.rs`, `a_seen_record_that_does_not_read_is_unseen_and_a_missing_one_is_seen` in `view_layout.rs`, the look line in `web/src/agentRow.test.ts`, and `a_view_to_look_at_is_one_notice_per_news_and_yields_to_the_rows_own_ask` in `hided/src/mobile/push.rs`.
