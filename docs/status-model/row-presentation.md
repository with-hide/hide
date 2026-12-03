# How rows are drawn and what reaches the phone

- Code: `hided/src/desktop_notices.rs`, `hided/src/mobile/push.rs`, `hided/src/mobile/mod.rs`, `hide-core/src/agent_state/turn.rs`
- Index: [status-model.md](../status-model.md)

## Row presentation and phone notifications

`agent_state/turn.rs::row_state` supplies each row’s attention, title emphasis, line mode, semantic tones, priority, search tone, close state and request timing.
The shell maps semantic tones to its existing tokens and translates status words; a tab carries only the mark tone it needs.
A waiting root intentionally keeps its still dot in the working tone, and a subdued chip and search result.
`row_tests::read_question_keeps_its_request_line_and_hue_without_operator_attention` and `row_tests::waiting_root_keeps_distinct_row_and_chip_decisions` pin these surface differences.

`agent_state/tally.rs::phone` projects the phone’s groups, roots, places and safe row values from the published snapshot.
`agent_state/turn.rs::push` owns the effective notification state and transition ledger; hided keeps pairing, push encryption, transport and delivery policy.
A read root question clears the server’s effective push state, while the phone’s existing open-page rule keeps its notification while the demand remains.
The phone reads the core’s `holds_notification` value, and `emphasized` controls its compact title.
When a new turn's read finishes before that pane's previous analysis, the label worker keeps one entry in its existing analysis queue and reconsiders the current turn after the old result lands.
The old result cannot release the new turn's notice, and the new turn needs no further read to receive its judgment (`labels::notification_tests::a_late_analysis_cannot_release_the_next_turns_notice`).
The projection and push regression tests remain in `hided/src/mobile/{projection,push}.rs`, exercising the same public core functions the transport calls.
With the phone-rest switch on, an attached host reporting computer use rests pushes only if an attached desktop window enables Needs You notices.
Ten minutes without system input, screen lock, suspend, the last active host disconnecting, or all desktop Needs You switches turning off releases each still-current rested wait once.
A wait that ended first is withdrawn by its notice serial.
Rested responsibility lives in each existing current-root notice entry, at most one per currently paired phone (four), with only a consumed-observation watermark and a rested bit per phone; it stores no payload or declaration ID and evicts no live wait.
The common transition ledger keeps observation order in its existing current declaration-ID entries, plus the start of the current wait; its current/grace cardinality is unchanged.
Replay asks for a current wait after the phone's consumed boundary and through the last settled boundary.
An added declaration that disappears cannot erase an earlier current unconsumed declaration; when all additions disappear an initial wait already consumed never repeats.
A freshly judged projection rebuilds only rested attempts; admission marks them queued before releasing the Mobile mutex.
A job captures its root lifetime and settled boundary, so an older transport can finish consuming its own boundary while a newer job is admitted, without consuming the newer boundary or a later lifetime.
Revocation, phone inactivity expiry, pairing-scope changes and follower reset or end release the corresponding responsibility.
Relay-only holds keep their eight-per-phone payload cap and sixty-second expiry, and recheck resting before transport on reconnect.
The desktop app's agent notifications run the same transitions on their own ledger (`hided/src/desktop_notices.rs`, PRD first-run-onboarding D-09), so a desktop notification and a phone push agree on what is new without either one's seed or mode moving the other.
Each of the two announces a new wait by its own switch, and only the phones rest while the computer is in use; in a build where two Hides can connect a new wait reaches one place of the two instead, the computer while someone uses it and the phones otherwise (`hide_core::notice_place`; `docs/ARCHITECTURE.md`, Whose work is whose between machines).
A Hide AI row for a home is on the phone's list, and in these transitions, only while it is in Needs You (or, for a repeating automation's run, while its View waits to be read; [Ownership](ownership.md)), so the notification follows the group: one notice when it enters, none when the home's turn changes inside it, and none for its progress (PRD hide-ai-work-home B2, B10); the phone opens the agent's detail from it.

Both ledgers announce a root in Needs You once per ask, not once per entry (the operator's report of 2026-11-25: one mission decision rang the phone nine times in eight minutes, each time its Conductor's row turned unread again with nothing new asked).
The core names every ask a Needs You row stands for (`RowState::ask_keys`, `ask_keys` in `agent_state/turn.rs`): each question it laid on the row by the id it laid it under (`laid:decision:<mission>#<key>`, a plan review, a question still waiting), which the agent's turns under it do not move; a person's turn by its declaration; each raised descendant's ask by that descendant, its verb and since when; and a row's own demand that the core did not lay by the moment the agent last changed state, the turn the phone's reply is checked against.
The ledger remembers every ask each root has stood in Needs You with (`Known`, at most 32 per root and 1,024 roots, the oldest dropped first), and a root that comes back to Needs You with only asks it already stood with is announced nothing, whatever took it away: a read that turned unread again, a descendant's news, a finished turn or a View between, the root's agent woken and resting again, a device gone past the ten-minute disappearance grace, or a reset that seeded the ledger again.
A root that comes back with any ask it has not stood with, a new raise counted behind an old lead included, is announced once; an ask the root stood with while the ledger seeded, or while it already stood in Needs You for another, is never announced; a row without keys is judged by its move alone, as before.
A finished turn is announced the same way, once per turn: a Done row stands for the turn that finished, by its number (`done:<number>`, the core's clock when the turn began, never empty, and carried on a device's row; a device of an older build numbers no turn and its row is announced on its move), so a root that leaves Done and comes back to it for the same turn, a resize or a key the screen read as work between, is announced nothing, while a turn a letter began after it is announced again; only a turn that ended done is finished (ADR 0064), so a cancelled turn or one that never ran is no Done notice.

### Phone notices

A phone hears only what waits on the operator's answer (operator decision 2026-11-11, after a TestFlight trial where one stop and the question it ended on were two notifications and pushes came too often).
That is a root whose ledger state is `NeedsYou` (`Transitions::waits_on_operator`): its own group without a View is Needs You and it is unread, so a question, an approval, a block, a descendant's raised ask, a person's turn (each new declaration, B17), a mission decision or node attention, a plan review and a Hide AI home turn; the two human delivery notices (`push_delivery`: an unconfirmed observer and a mission node waiting on the operator with no Needs You row), each claimed once by its ledger, also stay.
A finished turn (끝남, 일 남음, 멈춤), a View to look at alone, and anything Working, Seen or resting send no push; the desktop's own ledger and its Done switch are unchanged.
A root that enters the operator's turn is held for `push::SETTLE` (3 s) from that moment, a deadline that never moves, and then sent worded from its row as it is then, so an agent that passes through an approval or a stop on its way to a question is one notice of the question; one that leaves the operator's turn before then sends nothing (`push::PhoneNotices`).
The follower wakes for the earliest deadline without waiting for another change, at most `push::SETTLE_CAP` (64) roots wait at once, and past it the one due first goes out at once with a `push.settle_capped` diagnostic, so none is dropped.
Every root waiting on the operator is either pending (it entered and nothing went out yet) or standing (its notice went to delivery, or it already waited when the ledger seeded, since a notice from before a restart may be on a phone).
A root that leaves the operator's turn while pending sends nothing; one that leaves while standing, unread to Done, to a View alone or back to work, is closed once, as is one the ledger reports seen; a root absent from the list keeps its notice through the ledger's ten-minute disappearance grace.
A person's turn added to a standing wait is sent only while that turn stands, never in favour of the row's older ask; a root that newly waits says its row's latest ask.
A close rides as a `clear` tag on each phone's next push, which the PWA's worker closes, and a later notice of the same agent replaces it by tag and APNs collapse id.
Mobile keeps closes per phone until transport preparation succeeds, separately from the notice carrying them, so withdrawing a queued job or closing, replacing, capping or expiring a held notice loses no close.
Preparation failure restores the reserved closes alongside newer ones; crypto, signing and network work stay outside the Mobile lock.
A prepared notice follows the existing transport's delivery outcome without retrying the notice; the app may still trim trailing clear tags to fit its existing plaintext bound.
Each notice handed to delivery takes a serial of the Mobile's life (`LiveNotices`), and a close withdraws it: the worker checks it right before each send, a hold for a relay that is down refuses it, a flush checks it right before each send, and what is held for a closed root goes, so a notice closed before it went out is never sent; one already handed to the network is not recalled.
The ledger-claimed human delivery notices carry no serial and are never withdrawn by a close.
Nothing waiting is kept across a restart and the ledger seeds silently, so a restart sends nothing twice; when the follower stops tracking (Mobile off, no phone, or the follower ends) every waiting notice it handed out is withdrawn.
Known gap: the iOS app's notification extension does not apply `clear`, so on iOS an answered ask stays on the lock screen until that agent asks again or the operator dismisses it; closing it needs the extension to remove delivered notifications whose thread is listed in `clear`.
Regression owners: the loopback ciphertext regressions in `hided/src/mobile/clear_tests.rs`, the `PhoneNotices` tests in `hided/src/mobile/push.rs` (`an_ask_read_and_unread_again_is_not_sent_again`, `a_new_ask_is_sent_once` and `an_ask_back_after_its_root_was_gone_is_not_sent_again` for one notice per ask), `a_conductors_decision_is_announced_once_however_often_its_row_comes_back_to_it` in `hide-core/src/runtime/tests/missions.rs`, and `each_side_announces_only_while_on_and_a_late_side_is_seeded_not_told`, `a_job_of_a_closed_wait_is_withdrawn_and_the_next_wait_of_its_root_goes` and `a_held_notice_of_a_closed_wait_is_never_sent_and_a_delivery_notice_stays` in `hided/src/mobile/mod.rs`.

### With and without Hide AI

Here “on” means Agent summaries is enabled and the current session has a proven label.
Before a proven label exists, an unavailable provider or failed analysis adds no generated title or sentence; an existing proven label can remain while an analysis is unavailable.
“Off” means Agent summaries is disabled, including Hide AI being off; native session facts, engine lifecycle, lineage, read state and notification settings still apply.
The table describes operator-owned roots; delegated rows and the six escalation causes keep their ownership rules above.
Sentences keep their original language in every mode.

| Surface or condition | Hide AI on | Hide AI off |
| --- | --- | --- |
| Row title | Every adapter: the name a person gave the session (a Hide rename or the agent's manual title, whichever came later), then Hide AI goal, then proven native automatic title, then provider. See [Task identity](github-status.md#task-identity). | Every adapter: that person-given name, then proven native automatic title, then provider. No workspace label or control name becomes a title. See [Task identity](github-status.md#task-identity). |
| Pending native question | The turn mark, Question, Needs You until answered, including after reading. Second line: turn-end `expected_reply`, otherwise the question's first non-empty line (40 characters including a truncation ellipsis), otherwise `progress`. | The same turn mark, Question and Needs You until answered; its first non-empty line supplies the second line without an AI call. With no question text the status word stands in. |
| Plain-text question at the end of a turn, with no native wait | If the analysis identifies a question: the turn mark, Question, Needs You while unread, with `expected_reply`. Reading moves it to Seen unless it is still running; the request sentence remains until resolved. | Text alone creates no question, no turn mark and no Needs You. A stopped, unread engine `done` is in Unread with the plain dot, the word Stopped on hover and no sentence. An engine `idle` is Seen, not Unread. |
| Approval / engine blocked pane / native plan wait | The turn mark, Approval, Needs You until answered, including after reading. The second line follows `expected_reply`, native question, then `progress`; a plan document's heading is never extracted as a sentence. | The same turn mark, Approval and Needs You; without a native question sentence the word Approval stands in, including for a plan document. |
| AI-identified error or block with a named cause, without a native wait | The turn mark, Blocked, Needs You while unread; the second line is the cause in `progress`. Reading leaves the dimmed mark and cause in Seen unless it is running. | No cause is inferred from plain text and no Blocked mark is invented. The engine's own lifecycle decides the group: an unread `done` is Done with no sentence, an `idle` is Seen. A native blocked pane still uses Approval above. |
| Working second line | `progress`; with an unresolved demand, `expected_reply`, native question, then `progress`. A quiet working row's display can hide its sentence until hover or selection. | No generated progress; Working stands in when there is no sentence. A working row with a native question still carries that question. Proven background tasks, working children and replies still being made still supply Waiting independently of AI. |
| Unread (unread) mark and second line | The green dot only for a finished verdict, the plain dot for work left or an unproven wait; the line leads with `끝남` or `일 남음` (an unproven wait is work left, D-17) and then `expected_reply`, otherwise `progress`, ending with `· 백그라운드 N` when a finished turn left background tasks (D-19), and with `· 자식 N개 작업 중` when a root's finished turn not read yet has children still working. A turn that ended on its pull request's running checks is in progress until they end, and their end is the line. | The plain dot, no line; the word Stopped is said only on hover, in accessible names and in notifications. No inferred unfinished verdict; proven waits, running checks included, still prevent a premature stop. |
| Seen second line | A read unresolved demand keeps its sentence; a read completion, idle or unknown row has none. | A native unresolved question keeps its question; ordinary read completion, idle and unknown rows have no sentence. |
| Whether a root enters Needs You | Native question/approval/block, an unread AI question or named block, or one of the explicit delegated escalations. Working and Done alone do not enter it. | Native question/approval/block and the same explicit escalations; a plain-text end question alone does not enter it. |
| App icon count | The 내 차례 number alone while the Needs You switch is on: root Needs You rows across devices, folded rows included, with each device's missions, automations and Hide Bot threads that are their own Needs You item; unread Done is never counted, whatever its switch says (operator decision 2026-11-23, replacing 2026-10-18's Done in the icon). With the Needs You switch off it shows no count. | The same count rule, with fewer inferred demands. macOS uses the Dock, Linux a supported launcher, Windows a taskbar dot with the count in its description. |
| Desktop notification title | The root's row title, capped by the host at 120 characters. | The root's row title by the off priority above, with the same cap. |
| Desktop notification body | With `detail`: translated row `status_code` word ` · ` exact `detail` ` · ` project. A View to look at is `look`, worded as `To look at`, with the newest View as `detail` (`To look at · report.html · my-app`). Examples: `Question · Choose staging? · my-app`, `Approval · Review the plan · my-app`, `Blocked · Login required · my-app`, `Done · Build fixed · my-app`, `Unfinished · Three tests remain · my-app`, `Stopped · my-app` for a stop no label judged. Without `detail` the row's word and the project (`Approval · my-app`); a frame with no `status_code` says its section (`Needs You · my-app`, `Unread · my-app`). | The same composition. Native question: `Question · Choose staging? · my-app`. Approval without a sentence: `Approval · my-app`. Plain-text end question on an unread completed turn: `Done · my-app`. |
| Phone push title and body | Title is the same root row title. With `detail`, the phone language's row status word, exact sentence and project use the desktop format. Without `detail`, the row's word and the project; a payload with no `status_code` says the section (`내 차례 · my-app` in Korean). Only a wait on the operator's answer is pushed (Phone notices). | The same composition from native facts only. Native question in Korean: `확인할 것 · Choose staging? · my-app`; approval without text: `승인 · my-app`; a plain-text question on an unread completed turn sends no push (Phone notices). |

The status prefix is the row's translated `status_code`, not a new classification: English uses To check, Approval, Blocked, Done and Stopped; Korean uses 확인할 것, 승인 대기, 막힘, 완료 and 멈춤.
An empty project omits its separator, and the desktop host's existing 400-character body cap still applies.
Both transports copy the root's published `detail`, even when the phone's compact row hides that detail; neither recomputes a sentence or takes a descendant's text as its root's.
Each desktop group has its own switch: Needs You enables demands and the icon count, Done enables completions only, and either enables the permission/test row; phone delivery keeps its independent desktop pause and phone receiving choices.
Only a transition into an enabled group announces anything: a sentence changing by itself sends no second notification, and replacement tags, withdrawal, the desktop backlog of 16 and each channel's existing mode and focus rules are unchanged.

This is the operator-approved reversal (2026-10-13) of mobile-companion's “never a sentence” rule: a phone lock-screen preview can now show the agent's or generated sentence, according to the phone's preview setting.
First-run-onboarding D-11 changes with it: both channels use the same status/sentence/project order, while their existing no-sentence translations remain intact.
The payload is encrypted, terminal content is still excluded, and neither transport logs the sentence.
The phone's serialized JSON is limited to 3,993 bytes before encryption; the 86-byte aes128gcm header, one-byte delimiter and 16-byte authentication tag make the largest accepted HTTP body exactly 4,096 bytes.
An oversized payload, including project, identifiers and the existing `clear` list, fails delivery before any POST with a fixed size-limit diagnostic; the sentence is never silently shortened to fit.
The status and sentence fields are additive: a cached old worker ignores them and keeps the previous body; a new worker with an older page's cached words falls back to that page's group word, and with no stored words it can show only the sentence and project.
Human delivery notices keep their existing words and carry no row sentence.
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
