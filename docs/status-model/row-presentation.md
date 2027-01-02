# How rows are drawn and what reaches the phone

- Code: `hide-core/src/agent_state/notice_table.rs`, `hide-core/src/agent_state/notices.rs`, `web/src/notices.ts`, `hide-core/src/runtime/tests/notice_table.rs`, `web/src/noticeSurfaces.test.ts`, `hided/src/notifier.rs`, `hided/src/desktop_notices.rs`, `hided/src/mobile/push.rs`, `hided/src/mobile/mod.rs`, `hide-core/src/agent_state/push.rs`, `hide-core/src/agent_state/turn.rs`
- Index: [status-model.md](../status-model.md)

## The notice table

Where each kind of item shows is written once, in the notice table (`hide-core/src/agent_state/notice_table.rs`, written to `contracts/notice-surfaces.json`, [contracts/README.md](../../contracts/README.md#notice-surfaces)): every kind of item the operator can be shown against every surface, the sidebar's 내 차례 and 읽을 것, the task list's groups with 쉬는 중, a row's mark, a bot's tile, the automation line's number, the Missions screen with the phone's Missions list, the phone's list and its 에이전트 tab's number, a notice, the app's number, the device tile, the lists of a computer that opens this one and the desktop's screen mini, which shows only Hide's own question for using the screen, its own kind (`bot_thread_screen_asks`) that stands everywhere a Hide Bot thread's question does ([ask-window.md](../ui-behavior/ask-window.md#using-the-screen-when-a-step-needs-a-real-mouse)).
The core lays every item it shows the operator in one notice list on the snapshot (`navigator.notices`, `hide-core/src/agent_state/notices.rs`, mission-135): each item's kind, the place it belongs to (a pane, a mission, an automation's run, a Hide Bot thread or a paired computer's failed update, on its device), its group (내 차례, 읽을 것, 일하는 중 or 쉬는 중) and how it alerts (a dot, a count, a push), with what each device's tile counts.
The desktop's screens read where an item stands from it (`web/src/notices.ts`) and their words from the section that holds them; they never work out again from the raw sections whether an item asks, rests or works, and the phone reads the same list in its `notices` frame (mission-135).
What this machine tells a computer that may open it is read off the same list: every kind the device tile counts, in its group, but the kinds the table names with why they stay (`KEPT_HERE`), so a kind added later is told or says why not ([Whose work is whose between machines](../adr/0044-whose-work-between-machines.md#whose-work-is-whose-between-machines), mission-181).
The list is built from what the core already counted at each publish and sent only when it changed.
`runtime::tests::notice_table` holds the core's lists to the table and `web/src/noticeSurfaces.test.ts` the screens' drawing of them, so a new kind of item, or a new place one shows, is a new row or column there in the same change.
The cells a surface does not keep yet are its known gaps, each with its number on the notice map of 2026-12-05 and the reason; they close as the screens move onto one core list, and none is added but where the operator moves a row ahead of a surface that does not read its list yet; none stands now, the last, gap 4, closed when a paired machine began telling its own lines (mission-135 peer).

## Row presentation and phone notifications

`agent_state/turn.rs::row_state` supplies each row’s attention, title emphasis, line mode, semantic tones, priority, search tone, close state and request timing.
The shell maps semantic tones to its existing tokens and translates status words; a tab carries only the mark tone it needs.
A waiting root intentionally keeps its still dot in the working tone, and a subdued chip and search result.
`row_tests::read_question_keeps_its_request_line_and_hue_without_operator_attention` and `row_tests::waiting_root_keeps_distinct_row_and_chip_decisions` pin these surface differences.

`agent_state/tally.rs::phone` projects the phone’s groups, roots, places and safe row values from the published snapshot.
`agent_state/push.rs` turns the projection and this machine's own lines (missions, Hide Bot questions, automations) into 내 차례, the one list every notice reads (`TurnList`), read in full before any screen or channel caps it: the missions and automations come from the core's own sections (`OwnAsks`), not from the phone's frames, which keep at most 24 open missions and 64 automations; hided's one notifier (`hided/src/notifier.rs`) judges what rings and what is withdrawn, and keeps pairing, push encryption, transport and where each notice goes.
The phone reads the core's `holds_notification` value, and `emphasized` controls its compact title.
When a new turn's read finishes before that pane's previous analysis, the label worker keeps one entry in its existing analysis queue and reconsiders the current turn after the old result lands.
The old result cannot release the new turn's notice, and the new turn needs no further read to receive its judgment (`labels::notification_tests::a_late_analysis_cannot_release_the_next_turns_notice`).
A Hide AI row for a home is on the phone's list, and in 내 차례, only while it is in Needs You (or, for a repeating automation's run, while its View waits to be read; [Ownership](ownership.md)), so the notification follows the group: one notice when it enters, none when the home's turn changes inside it, and none for its progress (PRD hide-ai-work-home B2, B10); the phone opens the agent's detail from it.

### One notifier, five rules

Every desktop, other-computer and phone notice of this machine's work leaves from the one notifier, and only for a line of 내 차례 (operator decision 2026-12-03, mission-126): a root agent in Needs You and unread, a mission that asks, a Hide Bot question, an automation stopped for a person, and an observer's warning nobody read within the hour on any row, delegated or not, which stands in 내 차례 on the row the warning's raise stands on: the watched row itself, for a delegated one its lineage root's as a raised ask naming it, and for the worker of a node in progress its mission's row as the mission's ask, never the Conductor's ([ownership.md: Where a raise stands](ownership.md#where-a-raise-stands), `agent_state::escalation`).
A finished turn, a View to look at alone, and anything Working, Seen or resting is never a notice, and there is no Done switch; a `core-state.json` that has one still loads, and the field is dropped.
The one exception is the notice that a new phone was paired, which is no line of 내 차례 and shows whatever the switch says (PRD device-connect-iroh D-70).
The notifier keeps five rules for every kind of line:

1. A line that enters the list rings once, after the settle window (`notifier::SETTLE`, 3 s from the first line of the window), for the first place that can take it ([Where a notice goes](#where-a-notice-goes)).
   While there is none, no phone paired and no computer in use that shows notices, the lines that enter wait together, and once a place comes they ring as one notice after one more window.
   An ask waits for as long as this list takes anything that went for gone for a moment, ten minutes (`notifier::VANISHED_TTL`), starts of Hide and the computer's sleep in between counted; past that it is old news, kept rung and never said (`notice.too_late`).
2. Right before it rings, the line is read again from the list as it is then; one that left, or whose asks were all rung meanwhile, rings nothing (`notice.not_listed`).
3. When the last line of a notice leaves the list, the host here closes it and the notifier drops it from the standing set for each remote device that received it.
   An agent line whose root left the projection (a device that dropped) keeps its notice for the ten-minute grace (`notifier::VANISHED_TTL`) and is the same line when it comes back.
   The grace's end is the notifier's own deadline (`Notifier::next_due`), so the follower wakes for it with nothing else changed.
   Each line belongs to the newest notice that rang for it, so the standing notices are bounded by listed lines and lines in their grace.
4. A line never rings again for an ask already rung, across a restart too.
   The rung asks and standing notices, with their lines and the modern recipients where they stand, and the asks that wait for a place, each with until when, are kept in `notices-rung.json` in the state folder (`hide_kit::layout::notices_rung`), written off every lock.
   The file keeps at most 4,096 asks and as many notices (`notifier::RUNG_CAP`): to make room the oldest ask no line asks any more is dropped first (an ask a listed line asks, or one a line in its grace had, kept in the file too, is not; an answered ask of a pane that asks anew is), and when every ask kept is still asked a line that would add one is refused and rings nothing (`notice.rung_full`, once until there is room), since dropping a standing ask would ring it again; a file past the cap is read to its newest.
5. Every send and every withdrawal is one structured diagnostic, `notice.sent` (channel, line kind, an opaque `line_id`, the line's age and the batch's size) or `notice.withdrawn`, with no text of the line.

The core names every ask a line stands for, by keys that stay the same across a restart (`TurnRow::asks`).
An agent's are `RowState::ask_keys`: each question the core laid on the row by the id it laid it under (`laid:decision:<mission>#<key>`, a plan review, a question still waiting), a person's turn by its declaration, each raised descendant's ask by that descendant, its verb and since when, a question the turn ended on by the id the session record gives it, so it is one ask from the end that asked it to the pass that lays it over a later turn, an open to-do's agent by when it handed the to-do back for a look or else by its rest, and any other demand of the row's own by the moment its turn came to ask (`changed_at_unix_ms`, which the label store keeps across a restart).
A rest and what Hide AI reads in the end it is of are one ask under several names (`RowState::rest_keys`, `push::Rest`): once it rang under one, or the operator read a to-do's rest, the notifier keeps them all as rung, so it does not ring again when the question is read, nor when the to-do leaves its agent or comes back to it.
A question read before the record gave it an id, by an earlier version, keeps the name it rang under.
A mission's are each thing it asks by kind, nodes and since when; a Hide Bot question's is its ask id, new for each question; an automation's is when it stopped.
So a mission decision rings once however often its Conductor's row turns unread again (the operator's report of 2026-11-25: one decision rang nine times in eight minutes), a root back in 내 차례 with only asks already rung rings nothing, and a new ask on a line rings it once more, worded by the new person's turn when the row still leads with one already rung.
The first pass after no one could be told anything seeds: what stands then never rings, and every ask it stands for is kept rung.
No one can be told where no phone is paired, no window here has notifications on and no computer that may open this machine is connected; whoever was there and left is waited for ten minutes, a restart included, before that is so (`Mobile::follower_active`).
The first pass after a restart seeds too, but for what no Hide before it can have rung: an ask that waited for a place and may still, and one that began after the start.
After a restart, a notice kept in the file stands for its lines, including a line in its grace that the first read does not list yet.
A reconnect sends each modern device its current standing tags, with nothing rung again.
Older ledger files still load and obsolete fields are ignored.

Lines that enter within one settle window go as one notice: "내 차례 N건" as the title and "<first line> 외 N-1건" as the body (`LineKind::List`, tag `hide:list|<id>`), whose tap opens 내 차례 and which is withdrawn once none of its lines stands.
A single line keeps its own words and tap target.

### Where a notice goes

Each ring goes to one place, and waits while there is none (rule 1) (`hide_core::notice_place`; `docs/ARCHITECTURE.md`, Whose work is whose between machines): this machine's windows while someone uses this computer and a window has notifications on, else the computer in use that may open this machine, which says whether it showed it, else the phones.
A computer that does not take it within `notice_place::TAKEN_WITHIN` is at no seat until it tells its seat again, and the notice goes to its next place (B71), only if its line still stands: each pass withdraws what left the list before it places again what was not taken, so a line answered as the computer times out goes nowhere; one no computer could be handed while one is in use (the hand-over cap) is the phones' though they rest.
With no phone paired, a notice that the computer in use said it did not show, could not be written or is too old to read has gone nowhere, and its asks wait again for the rest of their time.
One that computer said nothing of may have shown, so it counts as rung.
No desktop notice shows while a Hide window is in front (the desktop host's rule), and the phones rest while a computer is the place, with the phone's rest switch on; with it off (`PushMode::Always`) the phones are rung beside the computer.
A ring is placed when it rings: a line the computer was rung for never reaches the phones when the operator steps away, and only lines that ring after that go to the phones (mission-126); a line still in its window when the operator leaves goes where the operator is when it rings.
With no desktop window connected the phones are the place, as before.

### Older phones and computers

A phone's registration says what its app opens beyond an agent's line (`opens`): `own` for a line no agent row carries and `list` for a batch.
A phone that does not say `list` is sent a batch's first line in its place, and one that does not say `own` is sent no line that is no agent's; the phone app's own notification code says `own` only, until it words a batch, and the phone page's worker says both.
A computer of a build before the one notifier (no `notice_lines` in its hello) is handed an agent's line alone and a batch as its first line when that is an agent's; a line it cannot read goes on to the next place.
A receiver that advertises `notice_state` gets its own standing tags.
An older computer gets a best-effort `notice_clear` while connected, and an older phone gets `clear` only on a push from the same pass.
The fallback names the tag the receiver was shown, provided no standing notice on that receiver still uses it.
An older device can miss a clear while offline or when no push carries it.

### Phone notices

Each push to a modern app carries `notice_state: {tags, complete}` for that phone, and the authenticated app connection also carries it on connect, right after `hello` and before any list, and whenever it changes, so an app that has a list from a computer and no set has it from a computer that sends none.
On a complete state the phone closes this computer's turn notices absent from the set.
If the full set cannot fit within the transport budget, the sender sets `complete: false` with an empty list and the phone makes no withdrawals from that frame.
The phone app's reconciliation, including the operating system's background delivery limits, is owned by the companion app.
Each notice handed to delivery takes a serial of the daemon's life (`LiveNotices`).
The worker checks the serial before each send and again after any hold, so a closed notice that has yet to go out is withdrawn from delivery.
Relay-only holds keep their eight-per-phone payload cap and sixty-second expiry, and recheck resting on reconnect before transport.
The notifier tracks standing notices for offline modern recipients until they end.
An older app, whose registration has no `notice_state`, closes the `clear` tags a push carries, the apps only among that computer's notices; a later notice of the same line replaces it by tag and APNs collapse id.
The iOS app keeps the 내 차례 count a notice carries (`needs_you_lines`) per computer and shows on its icon every computer's count added.
When the page connects, the PWA closes the notices of agents no longer waiting; the apps settle each computer's notices once that computer's state or list came, the open computer's on its connection and every other computer they take notices from on a short connection each time the app comes to the front, on the start page's list of computers too, closing that computer's notices by its `notice_state` and, from a computer that sends none, those whose lines its list no longer holds, and, on iOS, setting the icon number again (`web/src/mobile/appNotices.ts`, mission-126).
Only a line's notice closes there, never the new-phone notice, and from the lists only one that carried every line of its kind: the agents frame's `omitted` and the `notices` frame's `omitted` say when one did not, and then no agent's, or no mission's, automation's or thread's, notice closes on open; the count is the `notices` frame's `needs_you`, the core's own count of 내 차례, and is not set before that frame came (mission-135).
One computer's settles run one at a time, the newest state replacing one that waited, and one read before the app last came to the front or left it changes nothing.
Known gap: the relay sends the apps alert pushes only, so a phone closes a notice whose line left only when that computer's next notice arrives or when the app opens, never at once ([INSTALL.md, What each system supports](../install/systems.md#what-each-system-supports)).
Regression owners: `hided/src/notifier_tests.rs` (the five rules and batching for every kind, the restart through a real save and load, a wait for a place across starts, the ledger at its cap), `hided/src/mobile/mod.rs` (`a_new_line_rings_in_one_place`, `lines_with_nowhere_to_go_ring_once_for_the_first_place_that_comes`, `after_stepping_away_only_new_lines_reach_the_phones`, the B71 cases), the loopback ciphertext regressions in `hided/src/mobile/clear_tests.rs`, the apps' own (`NoticeCleanupTests` in `HidePushCore`, `NotificationServiceTests` in `AppTests`, `NoticeTest` and `HidePushServiceTest` in the Android app, `web/src/mobile/appNotices.test.tsx`), `hided/src/desktop_notices.rs` (`an_older_computer_is_handed_only_an_agents_line`), and `a_conductors_decision_is_announced_once_however_often_its_row_comes_back_to_it` in `hide-core/src/runtime/tests/missions.rs`.

### With and without Hide AI

Here “on” means Agent summaries is enabled and the current session has a proven label.
Before a proven label exists, an unavailable provider or failed analysis adds no generated title or sentence; an existing proven label can remain while an analysis is unavailable.
“Off” means Agent summaries is disabled, including Hide AI being off; native session facts, engine lifecycle, lineage, read state and notification settings still apply.
The table describes operator-owned roots; delegated rows and the six escalation causes keep their ownership rules above.
Sentences keep their original language in every mode.

| Surface or condition | Hide AI on | Hide AI off |
| --- | --- | --- |
| Row title | Every adapter: the name a person gave the session (a Hide rename or the agent's manual title, whichever came later), then Hide AI goal, then proven native automatic title, then provider. See [Task identity](github-status.md#task-identity). | Every adapter: that person-given name, then proven native automatic title, then provider. No workspace label or control name becomes a title. See [Task identity](github-status.md#task-identity). |
| Pending native question | The turn mark, Question, Needs You until answered, including after reading. Second line: turn-end `expected_reply`, otherwise the question's first non-empty line (80 characters including a truncation ellipsis), otherwise `progress`. | The same turn mark, Question and Needs You until answered; its first non-empty line supplies the second line without an AI call. With no question text the status word stands in. |
| Plain-text question at the end of a turn, with no native wait | If the analysis identifies a question: the turn mark, Question, Needs You while unread, with `expected_reply`, the question's own sentence ([questions.md](questions.md#one-sentence-for-a-question)). Reading moves it to Seen unless it is still running; the request sentence remains until resolved. | Text alone creates no question, no turn mark and no Needs You. A stopped, unread engine `done` is in Unread with the plain dot, the word Stopped on hover and no sentence. An engine `idle` is Seen, not Unread. |
| An agent at rest that holds the operator's open to-do ([How a run ends](../ui-behavior/task-board.md#how-a-run-ends)) | The turn mark, Needs You until answered, including after reading and beside a View to look at, whose chip stays. With a word to look at: Question, and that word as the line. Without one: Stopped, and its turn's line, otherwise its own last words. Never Finished. | The same; with no summary of the turn its own last words are the line. |
| Approval / engine blocked pane / native plan wait | The turn mark, Approval, Needs You until answered, including after reading. The second line follows `expected_reply`, native question, then `progress`, which only the first permission prompt of a message has ([Agent labels](../adr/0021-agent-labels.md)); a plan document's heading is never extracted as a sentence. | The same turn mark, Approval and Needs You; without a native question sentence the word Approval stands in, including for a plan document. |
| AI-identified error or block with a named cause, without a native wait | The turn mark, Blocked, Needs You while unread; the second line is the cause in `progress`. Reading leaves the dimmed mark and cause in Seen unless it is running. | No cause is inferred from plain text and no Blocked mark is invented. The engine's own lifecycle decides the group: an unread `done` is Done with no sentence, an `idle` is Seen. A native blocked pane still uses Approval above. |
| Working second line | `progress`; with an unresolved demand, `expected_reply`, native question, then `progress`. A quiet working row's display can hide its sentence until hover or selection. | No generated progress; Working stands in when there is no sentence. A working row with a native question still carries that question. Proven background tasks, working children and replies still being made still supply Waiting independently of AI. |
| Unread (unread) mark and second line | The green dot only for a finished verdict, the plain dot for work left or an unproven wait; the line leads with `끝남` or `일 남음` (an unproven wait is work left, D-17) and then `expected_reply`, otherwise `progress`, ending with `· 백그라운드 N` when a finished turn left background tasks (D-19), and with `· 자식 N개 작업 중` when a root's finished answer to the operator not read yet has children still working ([A quiet row that waits](quiet-row-and-sources.md#a-quiet-row-that-waits)). A turn that ended on its pull request's running checks is in progress until they end, and their end is the line. | The plain dot, no line; the word Stopped is said only on hover, in accessible names and in notifications. No inferred unfinished verdict; proven waits, running checks included, still prevent a premature stop. |
| Seen second line | A read unresolved demand keeps its sentence; a read completion, idle or unknown row has none. | A native unresolved question keeps its question; ordinary read completion, idle and unknown rows have no sentence. |
| Whether a root enters Needs You | Native question/approval/block, an unread AI question or named block, or one of the explicit delegated escalations. Working and Done alone do not enter it. | Native question/approval/block and the same explicit escalations; a plain-text end question alone does not enter it. |
| App icon count | The 내 차례 number alone while the notifications switch is on: root Needs You rows across devices, folded rows included, with each device's missions, automations and Hide Bot threads that are their own Needs You item; unread Done is never counted (operator decision 2026-11-23, replacing 2026-10-18's Done in the icon). With the switch off it shows no count. | The same count rule, with fewer inferred demands. macOS uses the Dock, Linux a supported launcher, Windows a taskbar dot with the count in its description. |
| Desktop notification title | The root's row title, capped by the host at 120 characters. | The root's row title by the off priority above, with the same cap. |
| Desktop notification body | With `detail`: translated row `status_code` word ` · ` exact `detail` ` · ` project. A View to look at is `look`, worded as `To look at`, with the newest View as `detail` (`To look at · report.html · my-app`). Examples: `Question · Choose staging? · my-app`, `Approval · Review the plan · my-app`, `Blocked · Login required · my-app`. Without `detail` the row's word and the project (`Approval · my-app`); a frame with no `status_code` says the line's kind or its section (`Mission`, `Needs You · my-app`); a batch says `Needs You: 3` and `<first line> and 2 more`. | The same composition. Native question: `Question · Choose staging? · my-app`. Approval without a sentence: `Approval · my-app`. A plain-text end question on an unread completed turn is no notice. |
| Phone push title and body | Title is the same root row title. With `detail`, the phone language's row status word, exact sentence and project use the desktop format. Without `detail`, the row's word and the project; a payload with no `status_code` says the section (`내 차례 · my-app` in Korean). Only a line of 내 차례 is pushed (One notifier, five rules). | The same composition from native facts only. Native question in Korean: `확인할 것 · Choose staging? · my-app`; approval without text: `승인 · my-app`; a plain-text question on an unread completed turn sends no push (Phone notices). |

The status prefix is the row's translated `status_code`, not a new classification: English uses To check, Approval and Blocked; Korean uses 확인할 것, 승인 대기 and 막힘.
An empty project omits its separator, and the desktop host's existing 400-character body cap still applies.
Both transports copy the root's published `detail`, even when the phone's compact row hides that detail; neither recomputes a sentence or takes a descendant's text as its root's.
The desktop has one switch, for 내 차례: it enables the notices, the icon count and the permission/test row; phone delivery keeps its independent desktop pause and phone receiving choices.
A sentence changing by itself sends no second notification, and replacement tags, withdrawal, the desktop backlog of 16 and each channel's focus rules are unchanged.

This is the operator-approved reversal (2026-10-13) of mobile-companion's “never a sentence” rule: a phone lock-screen preview can now show the agent's or generated sentence, according to the phone's preview setting.
First-run-onboarding D-11 changes with it: both channels use the same status/sentence/project order, while their existing no-sentence translations remain intact.
The payload is encrypted, terminal content is still excluded, and neither transport logs the sentence.
The phone's serialized JSON is limited to 3,993 bytes before encryption; the 86-byte aes128gcm header, one-byte delimiter and 16-byte authentication tag make the largest accepted HTTP body exactly 4,096 bytes.
An oversized payload, including project, identifiers and the existing `clear` list, fails delivery before any POST with a fixed size-limit diagnostic; the sentence is never silently shortened to fit.
The status and sentence fields are additive: a cached old worker ignores them and keeps the previous body; a new worker with an older page's cached words falls back to that page's group word, and with no stored words it can show only the sentence and project.
Regression owners: `hided/src/desktop_notices.rs`, `hided/src/mobile/push.rs`, `web/src/agentNotices.test.tsx`, `web/src/mobile/language.test.tsx` and `web/src/mobile/serviceWorker.test.ts`.

### Scope projections

`agent_state/tally/scope.rs` publishes `agent_scope` on the navigator, each device, each project and each checkout.
Physical group totals preserve every reported row; Overview members use the first checkout owner and deduplicate a pane within each project, while checkout marks retain the existing last-owner rule.
Physical row references include an occurrence index so duplicate pane IDs keep their distinct labels and states; Overview and task membership retain the first source occurrence.
The retained request projection keeps its previous internal scope semantics.
The device's tasks separately take delegated children only under their root.
Disconnected devices have empty physical totals but retain their last Overview members, matching the existing rail and board behavior.
The scope cache compares owned agent rows, device connection facts and checkout membership and summaries; it restores cached values after a catalog rebuild and recomputes only when those inputs change.
The frozen screen counts are asserted by `agent_state::tally::scope_tests::physical_groups_root_headings_and_requests_keep_the_frozen_screen_values`; ownership, unchanged projection and disconnect retention are asserted by `runtime::tests::agent_scopes`.

`agent_state/tally/lineage.rs` projects the list headings, the sidebar tree, folded checkout badges and checkout trees with their two card representatives.
The sidebar uses the connected-device tree.
A done descendant turns a card yellow only when it is a root relative to that checkout.
Folded checkout lines carry status-priority tiers; the browser keeps its existing locale-aware alphabetical placement inside a tier so Korean and English labels keep their displayed order.
The cross-checkout counts, relative-root highlight and fold transitions are asserted by `runtime::tests::agent_scopes::checkout_trees_and_folded_badges_preserve_cross_checkout_lineage_and_priority`.

`agent_state/work/board.rs` owns the PR list's branch and maker association, issue chip source, ancestor rows, attention ordering, groups and open count.
The maker remains listed after moving to other work, but only the branch's agents can make the PR read as fixing or needing review.
`runtime::tests::agent_scopes::pr_board_keeps_branch_turn_separate_from_its_maker_and_tracks_issue_changes` pins that distinction and GitHub-only invalidation.
`agent_state/work.rs::row_work` supplies the selected PR, additional-PR count and ordered issue keys for expanded and folded request rows.
It preserves live-PR-first selection, checkout-task precedence and issues closed after the request; issue facts and checkout task changes invalidate the scope cache.
The agent palette receives its checkout and closing-issue keys from `tally/relations.rs`.
The device scope also carries raised sections (five Needs You rows and three Done rows before overflow) and each numbered agent's first checkout owner.
`runtime::tests::agent_scopes::raised_sections_keep_five_questions_three_completions_and_first_number_owner` pins those limits.

`agent_state/tally/close.rs` publishes the existing pane, tab, checkout and project close targets' confirmation decision, stop-work rows and outside-descendant lists and counts.
The first unknown target still takes priority over confirmation; a subtree sheet includes every target while counting only descendants outside it.
The shell chooses the current target and translates the published states; runtime close enforcement is unchanged.
A removal dialog whose target has left the catalog keeps its existing result without requesting live close consequences.
`runtime::tests::agent_scopes::close_consequences_keep_unknown_priority_and_outside_descendant_counts` pins these rules and pane-only invalidation.

`agent_state/tally/tasks.rs` publishes each project's tasks with the scope: cards in state order, their members on every device root first, the devices and projects they delegated into, the incoming entries of another device's roots, and the Needs You count.
A pane is placed once, at its first occurrence across the local and last-known remote catalogs, so the same task is never counted on two devices, and a child whose parent's machine cannot be resolved is a root of its own.
A card stands in its root row's group: a row still in Working, its turn's end having reached the core before the screen stopped, keeps its card working rather than resting for one snapshot on its way to Done (operator decision 2026-12-06), and only a wait keeps a state of its own there; `agent_state::tally::tasks::tests::a_card_stands_in_its_rows_group_while_the_screen_still_works` pins it.
`runtime::tests::agent_scopes::a_task_is_its_root_and_every_descendant_with_their_projects_and_devices` and `runtime::tests::agent_scopes::tasks_stand_by_state_and_fold_a_merged_worktree_as_cleanup` pin these rules.

`tally.rs` also owns local and remote device counts and project-removal running-agent totals.
Device scopes publish the current listed rows by source index, preserving duplicate physical rows and local-first order, and the first checkout place for each pane.
The overall scope concatenates connected listings; a disconnected device keeps its catalog places but marks them unavailable to the live sidebar.
The PR board publishes its turn/fixing/blocked counts and the review/draft/finished-agent breakdown, including the existing precedence of a finished agent over draft status.
The scope ownership/disconnect and PR-board tests above assert these values.

The command palette reads `tally/relations.rs` groups and row depths for the selected agent, including its in-checkout ancestors, outside parent and descendants in other checkouts.
It translates their tags and resolves PR/issue labels without rebuilding lineage membership.
The relation fixture in `runtime::tests::agent_scopes` covers both the parent caption and the cross-checkout child group.

`turn.rs::AgentUse` and `tally/cleanup.rs` retain checkout-removal use counts, including the last known busy descendants on disconnected devices.
Their unknown-state and per-ancestor counting rules remain distinct from live close-sheet consequences.
The existing cleanup tests in `runtime::tests::lineage` continue to exercise the public runtime entrypoint.
Delegated-tab placement, active-agent project context, request descendant-question counts and the cleanup row's working indicator also read module-owned answers.
