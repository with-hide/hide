# A Hide Bot thread's missions

- Code: `web/src/threadMission.ts`, `web/src/deskRoom.ts`, `web/src/components/desk/thread-mission.tsx`, `web/src/components/mission-answer-input.tsx`, `web/src/components/conversation/mission-answer-line.tsx`, `web/src/components/conversation/mission-merge-card.tsx`, `web/src/mobile/BotThread.tsx`, `web/src/MissionTurn.tsx`, `web/src/DeskScreen.tsx`, `web/src/ownAsks.ts`, `web/src/mobile/OwnRows.tsx`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/mission_events.rs`, `hide-core/src/runtime/desk/made.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/runtime/missions.rs`, `hide-core/src/runtime/mission_views.rs`, `hide-core/src/runtime/desk/views.rs`, `hide-core/src/agent_state/notices.rs`, `hide-core/src/agent_state/notice_table.rs`, `hide-desk/src/instructions.md`, `hided/src/thread_cli.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

A mission started from a Hide Bot thread asks and ends in that thread (with-hide/hide#3802, the approved drawing of 2026-12-09 ① ②); the thread's head keeps the mission chip [hide-bot.md](hide-bot.md) describes.
A Hide Bot thread conducts its own mission and starts workers directly under itself.
While Hide Bot is on, only a mission the thread currently conducts calls through it.

## The thread keeps its missions

The core records each mission id once at creation in the thread index (`ThreadLine::missions`), oldest first.
The record keeps the chip and end card across a restart or takeover, while Hide still holds the mission.
After a takeover, questions and answers follow the new Conductor.
A pane mission handed off by an earlier version has its own row and keeps its pane delivery controls.
At 64 (`MAX_THREAD_MISSIONS`) the oldest finished mission makes room; with none finished the new one is left out and `desk.thread_missions_full` is logged.
Deleting the thread leaves its missions running, as every session it started runs on ([hide-bot.md](hide-bot.md)).
A mission it conducted has no Conductor and no thread destination on the map, on the phone or in `hide mission show` until someone takes over.
A phone opening the deleted thread by an old address shows only the missing-thread message and a way back.

Why: the chip came from the Conductor's card alone, so a mission taken over by another session or whose Conductor closed left its thread silent.

Check: `a_thread_keeps_the_mission_its_session_led_after_another_session_takes_it_over` (`hide-core/src/runtime/desk/threads/mission_record_tests.rs`) and `a_line_keeps_its_missions_across_the_index_and_drops_the_oldest_finished_at_the_cap` (`hide-core/src/desk/thread_store/tests.rs`).

## What the mission asks, over the thread's box

Rule: the card above the box belongs only to the mission whose Conductor names this thread (`conductor.thread.thread`).
The core names the missions the thread conducts that ask now in `asking_missions`, earliest question first.
The first of these holds the card over the box and is named on the thread's 내 차례 line.
Otherwise the thread takes its newest open mission from the snapshot, even if absent from the capped history (`threadMissions`).
A mission handed off or taken over stays in history without taking that place.
A decision card above the box opens its map from the heading `M140 · <question>`.
Other asks keep the heading `미션이 묻는 것 · M140 · <how long ago>` and open the map from the mission number.
The map opens at the thread's left, as the head's mission chip does.
A worker named by `터미널로 이동` opens at the thread's left too, with the thread still in view (operator, thread #94, 2026-12-11).
Its decision is its question, the reason under it, the files and pages it shows (`decision_views`) as the mission screen's own `볼 자료` list (`DecisionViews`), each choice a row with the recommended one marked `추천` in the accent, the rows wrapping long words; a press sends that choice as the operator's own answer through the mission's one answer path (`answerView`, `mission_answer`), never through the bot.
`치우기` at the card's top right says `모두 치우기` (`Put all away`) when two or more items await the operator, excluding answered decisions, and keeps its place; it is the sidebar mission row's own action with the same icon and event (`MissionPutAway`, `mission_put_away`; with-hide/hide#3995): the card leaves the thread and the mission leaves 내 차례 until something newer asks, and what it asks stays on its map to answer.
The card always shows the map banner's `MissionAnswerInput`, including when there are no choices.
Enter sends a written answer, which asks for a fix at a gate.
A refusal or a disconnected device is shown on the question where the operator pressed.
Everything else it asks (a gate, a merge, a held raise, held letters, a person's step) is the mission map's 내 차례 row (`MissionTurnItem`) inside the same card, and a mission no Conductor holds with no raise held, which the map says on its Conductor row, is `Conductor 없음` with `이어받기` there.
A press belongs to the mission it was made on: another mission taking the place never shows it as its own answer.
Words written in the thread's box always go to its bot (operator decision 2026-12-09).
A press on one of those files or pages, open or closed, opens it on the thread's own desk beside the thread and the screen stays on the thread (operator decision 2026-12-09), a narrow window's thread giving way down to its 360px floor so the desk's 360px floor fits beside it over the sidebar, as in a 720px window, before the desk covers it (`roomWidths` in `web/src/deskRoom.ts`): the one press event (`mission_view_reopen`) names the thread, and the core resolves the link as for every press and opens it there as the desk opens a session's View (`desk_open_linked`), a closed one from what its link kept; a diff shows its file, since a desk has no diff tab, and an HTML file its page; the same press on the mission screen, the map or the phone still opens it in its own checkout.
A press on a choice takes the card away at once.
The core records the operator's answer from any screen once at that point in the conversation (`DeskItem::MissionAnswer`, `mission_answer` on the wire).
It keeps the mission, the question cut at 512 bytes, the answer, the option pressed, the question key and its node.
The line makes nothing unread.
When the thread body is out of memory, its index holds up to 16 answers in `ThreadLine::answers_to_draw`.
On load, `desk_draw_held` draws those answers and held session ends in the order they happened, once even after a stop between writing the body and the index.
The answer wakes the thread and becomes input to its next turn.
It settles when a turn that took it finishes successfully.
A failed or stopped turn leaves the answer for the next one, even if the question changed.
A gate acts on the operator's answer at once.
The thread holds up to 32 pending answers across all its missions, making room by dropping the oldest notice of an already settled gate.
When every place holds an unsettled answer, a new ordinary answer leaves the question open and shows the operator where they pressed to try again after the next turn.
A gate still takes the answer and records the line even without room for another notice.
The desktop, phone and `hide thread read` (`operator answered <mission>`, then the question and answer) read that same conversation item.
The desktop and phone draw the question, the answer and a map link together (`MissionAnswerLine`).
A press opens the mission map at the thread's left and picks the question's node when it names one, or opens the mission page on the phone.
A thread answer carries no delivery state or resend controls.
For pane missions and a phone reading an older computer, the line still shows delivery while the mission holds the answer under that key.
It shows `보냄 · 차례 기다림`, `Conductor가 읽는 중` or `전달 확인 안 됨` with `다시 보내기` and `지금 보내기` where available.
A phone resend (`answer_mission` with `resend` or `now`) shows as sending until the core replies (`usePressedAnswer`).
If a resend or Send now press fails to reach the core, the pressed line keeps the answer and shows the failure there.
The desktop uses the banner's `useMissionAnswer` and the phone its mission page's `missionAnswerError`, including when an older computer refuses Send now.
A press shows the answer at once: until the conversation holds the core's item for it, the answer stands as the conversation's newest line with the same part (`pendingAnswer`).
An answer an older build kept on the thread's line (`mission_answers`) is read past, not folded into the conversation, since it cannot be placed in time order; the mission map's history keeps every answer.

Why: the operator had to leave the thread for the Conductor or the mission screen to answer, and a reply in the box went through the bot; and what the question showed to look at was not on the card, or moved the screen to another session.
An answer drawn at the conversation's foot stayed below every later reply, and neither the operator nor the bot could tell afterwards what an option such as `계속 진행` had answered (operator, thread 105, mission-148).

Check: `web/src/threadMission.test.ts`, `web/src/components/desk/thread-mission.test.tsx`, `web/src/deskRoom.test.ts` (B24), `a_linked_view_pressed_in_a_thread_opens_on_that_threads_desk_open_or_closed` (`hide-core/src/runtime/tests/missions.rs`), `an_answer_to_a_threads_mission_stands_in_its_conversation_where_it_was_given` and `a_threads_answer_given_while_its_body_is_away_is_drawn_when_it_comes_back`, `an_answer_a_stop_left_in_the_body_and_on_the_line_is_drawn_once` and `held_ends_and_mission_answers_are_drawn_in_the_order_they_happened` (`hide-core/src/runtime/tests/desk_thread_missions.rs`), `a_phone_answer_is_the_one_event_the_desktop_banner_sends` (`hided/src/mobile/phone.rs`), `an_older_index_s_mission_answers_load_and_are_read_past` (`hide-core/src/desk/thread_store/tests.rs`), `a_read_shows_the_first_post_then_the_replies_and_says_what_it_left_out` (`hided/src/thread_cli.rs`), `draws the operator's answer to a mission as one line where it was given` (`web/src/DeskScreen.test.tsx`) and its phone twins in `web/src/mobile/botsTab.test.tsx`.

## The mission's end

Rule: a mission closed waiting to merge (`merge_wait`) leaves an end card with the mission mark, a link to its map and each remaining pull request in landing order.
On the desktop a press on a pull request opens its card.
The phone shows the same end card for the conducting thread, with the numbers the computer supplies and a link to the mission page.
When only the current request has a reference, its host also determines how the other numbers on that step are written, such as `!41` and `!42` on GitLab.
This list alone asks nothing of the operator.
Every finished or cancelled mission the thread's line records (the row's `missions`, at most 64, not the head's chips, which keep the open and the newest eight) leaves a card at the thread's conversation foot, oldest first, whatever mission holds the place over the box, read from the mission's record so it stands the same after a restart: the mission's mark (`KindIcon`), `미션 완료 · 13/13` or `미션 취소 · 8/13`, `머지를 기다리는 PR이 n개 있어요` while its pull requests wait to merge (else its title), `보고서 보기`, which opens the mission's map, and `PR 목록`, a menu of its pull requests, each opening its card, both at the thread's left as the head's chips open them, the room staying (operator, thread #94, 2026-12-11).

Why: the thread said nothing when the mission finished, and a card drawn only for the mission in the place lost an earlier mission's end.

Check: `web/src/components/desk/thread-mission.test.tsx`, `leaves the completion card when the mission ends` and `keeps a finished mission's report and pull requests past the head's eight chips`.

## 내 차례

The thread's 내 차례 line represents only the missions it conducts now, taking the earliest question first.
That one line (`DeskThreadAskKind::Mission`) reads `M140 · <its decision>` or `M140 · 미션이 묻는 것` for anything else (operator decision 2026-12-09).
It counts once, with no second line from `mission_asks`.
Desktop and phone read the missions on the thread's line (`DeskThreadAsk::missions`), which no row cap drops, so a thread past the rows calls the same.
The notice list keeps the mission as `thread_mission_ask`, counted nowhere, so the Missions list, the mission's mark and the phone's 미션 tab still stand it in 내 차례 to be answered there; the phone's thread line opens the mission's page.
Off, Hide Bot calls no one, and the mission's own line stands again; a mission the operator put away calls from neither until a newer ask.

Why: the same question called twice, as the thread's and the mission's line.

Check: `a_threads_mission_calls_once_as_its_threads_line_and_the_phone_keeps_it_to_answer`, `a_thread_whose_two_missions_ask_names_the_first_asked_and_calls_for_both`, `a_thread_past_the_row_caps_still_calls_once_for_its_mission` and the notice table's row (`hide-core/src/runtime/tests/notice_table.rs`, `web/src/noticeSurfaces.test.ts`).
