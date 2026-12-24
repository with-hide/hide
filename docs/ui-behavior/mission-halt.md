# Stopping a whole mission

- Code: `web/src/MissionHalt.tsx`, `web/src/MissionMap.tsx`, `web/src/missions.ts`, `web/src/missionList.ts`, `web/src/components/mission-hold.tsx`, `hide-core/src/mission_halt.rs`, `hide-core/src/runtime/mission_halt.rs`, `web/e2e/mission-halt.spec.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Stopping a whole mission

A running mission's head on the map has `모두 멈추기`, a pause mark and the words, left of its `⋯` (operator decision 2026-12-24; `HaltButton`).
One press, with no confirmation since going on undoes it, rests its Conductor, every worker and checker of its nodes and the agents those started, on whichever device each runs; nothing is closed, and processes, conversations, worktrees and pull requests stay.
Who a stop holds and what waits for them is the core's (hide-private `docs/missions-stop.md`); the screens read one value, `MissionView::halt`, and work nothing out.

While everyone rests the head's pill reads `멈춤` in grey, the button is gone, and under the Conductor's row a box opens in place (`HaltBox`): `무엇을 바꿀까요?` over a field, `한 일은 그대로 있어요`, and `다시 시작`.
The window whose press stopped the mission puts the keyboard in the field, and no other window does.
Enter sends what is written and Shift+Enter breaks a line; with nothing written only the button goes on, and everyone goes on where they were.
The field takes 2,000 characters and shows how many are left from the last 100.
With a Conductor Hide cannot type to (`conductor.takes_answers`), or none, the box has no field, says so, and still goes on.

With words, the pill stays `멈춤` while the box shows them on their way, with what they wait for in the words an answer to a decision uses and its `지금 보내기` where that lifts the wait, and `다시 적기`, which stops the mission again with the words back in the field; words whose delivery was not confirmed offer `다시 보내기`.
They count as arrived once the Conductor's own prompt hook or record shows them or a turn of its is seen to have taken them, and as unconfirmed 15 seconds after they were typed, counted from the end of a turn that ran then; until then the core keeps them, so a stop pressed again, `미션 종료` or a delivery that failed starts the box with them in every window.
Once the Conductor has them the head reads `진행 중` with `모두 멈추기` again, and the box is one line saying what the others wait on: the Conductor changing the plan, the operator's answer to its question, that its turn ended on an error, at its usage limit or interrupted before the plan changed, or that it is ending the mission, with how to keep it instead.
The line goes when the others go on: at once after a turn the words began, and a minute after the end of a turn they were put into with `지금 보내기`, unless the agent begins one for them, whose end counts then.
Until then the resting steps stay stopped everywhere, and the mission's row, its Conductor pane's second line and its bot thread's line say the same thing short (`haltLine`): `Conductor가 계획을 고치는 중`, `내 답을 기다리는 중`, or that the Conductor stopped before the plan changed; the row's mark moves only while the Conductor works.

An agent that is not at rest under the stop is named in the box with why, and opens on a press: its device is not connected, it has no key that stops it, its interrupt was not confirmed, work it left in the background still runs, or it works again since the operator typed to it.
`다시 멈추기` beside them tries again; it is not offered for background work alone, which no key ends.
A node whose worker is not seen at rest, or has work of its own left running, is drawn working, never stopped.

A resting node's cell, card, edges and step draw the stopped grey a stopped worker's do ([The mission screen](missions.md#the-mission-screen)); its card says since when and not why, since the head does, and the summary beside the map lists them under `멈춤 N` with where each stopped, apart from a step whose worker is still at work, and says `모두 쉬는 중` for its workers once every one rests; until then it counts the ones still at work, as the core does.
Every chip of the mission wears the stopped colour with the grey pause a delay has, its name saying `내가 멈춤` (`heldBy`, `missionStalled`), the mission's list row has a still mark and the line `내가 멈춤`, and the thread of a Hide Bot that conducts it reads stopped.
The stop adds no row to 내 차례 and no notice, and a worker's prompt or the safety net does not raise the mission there while it stands; a decision already open stays.
An answer the operator gives to it meanwhile says `미션이 다시 시작되면 가요`, with nothing to press, and so does the first line of the operator's own that waits over an agent's input box, on the desktop and the phone.

The phone has no button for it yet.
Its frame tells each resting step as stopped and asleep, so a phone from before the stop draws the step `멈춤`, the cells grey and the mission's row with a still mark and no step at work (`a_stopped_missions_resting_step_reads_as_one_no_one_works`).
