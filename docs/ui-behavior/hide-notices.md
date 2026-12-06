# Hide's notices in a conversation

- Code: `web/src/components/conversation/hide-notice.tsx`, `web/src/components/conversation/rows.ts`, `web/src/components/conversation/writers.tsx`, `web/src/components/desk/thread-view.tsx`, `web/src/mobile/messages.tsx`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Rule

A notice Hide itself sent a session (its notifier's doorbell line, `🦉 Hide 진행: …`: a pull request merged, a wait met, a node ready), other than Hide's line for a delegated session's end ([The session thread](session-thread.md)), is no one's message and no letter: Hide's own log line (`HideNotices`, the `notices` row of `conversationRows`; operator decision 2026-12-06, Doop page `Hide가 에이전트에게 보낸 알림 · 봇과 다르게 (12-06)`, frames ⑥ E, ⑦ F and ⑫ K).
It has no face, no name head and no envelope, and stands inside a dashed box in the border colour with the large radius and no fill, as wide as a message.
In the box: a small dot in its kind's colour (a request `bg-warning`, as 내 차례 is; a report `bg-success`; a block `bg-destructive`; progress and the rest the working grey), `Hide` and its kind's word (`Hide 진행`), its line cut to one line, and its time at the line's end, in `text-caption` and muted.
A press shows its whole text in place, wrapped and selectable, and a press again cuts it to its line.
Notices one after another, with nothing between, fold into one line in the same box: a chevron, `Hide 알림 3개`, their lines joined with ` · ` and cut to one line, and their time span (`09:56–09:58`, one time when they share the minute).
A press unfolds each notice's line under it inside that box, and a press again folds them; one notice alone is just its line.
The agent's answer after a notice heads its own message, under its own face and name.
The same part draws it beside Desk, in a pane's conversation and on the phone, at the phone's reading size there (`size="phone"`), where each press reaches a finger's height.
A letter a Hide Bot thread sent stays that bot's message under its face and name on the phone as on the desktop: the phone reads the thread's bot from the bots and thread rows it already holds (`phoneBots` in `web/src/mobile/messages.tsx`), and a thread outside those rows is no one's, as the desktop draws a thread it cannot place; the phone is sent no card, so it knows no bot that handed the session its task.

## Why

Drawn as the Hide bot's message, with the owl's face and the name `Hide` at its head, a notice from Hide's notifier read as if the Hide bot had spoken in the conversation; the operator wanted Hide's own notices unlike any speaker.
The dashed edge says the line comes from no person, as an external connection's dashed face does, without a new colour; folding keeps a burst of notices from pushing the conversation off the screen.
The bot's face stays on what a bot really sent: the task a Hide Bot thread handed the session and a letter that thread sent.

## Check

`web/src/components/conversation/rows.test.ts` (`Hide's own notices`) holds the fold rule, `web/src/components/conversation/parts.test.tsx` the line, the box and the fold's press, `web/src/components/desk/thread-panel.test.tsx` that no notice stands in a message, `web/src/mobile/conversation.test.ts` that the phone writes a bot thread's letter as that bot's, and `web/e2e/hide-notice-log-line.spec.ts` the desktop's pane conversation and the phone's at 402 points drawing it alike, with a bot thread's letter under its bot's face on both.
