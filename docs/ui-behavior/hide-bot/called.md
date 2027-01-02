# A bot called into a room

- Code: `web/src/calledAnswers.ts`, `web/src/components/desk/called-answer.tsx`, `web/src/components/desk/thread-lines.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/DeskConversation.tsx`, `web/src/mobile/BotRoom.tsx`, `hide-core/src/runtime/desk/in_room.rs`, `hide-core/src/runtime/desk/round.rs`, `hide-core/src/desk/thread_store/in_room.rs`, `hide-core/src/runtime/desk/results.rs`
- Index: [hide-bot.md](../hide-bot.md)

Every room has one owner, its bot, who takes words with no `@`; a bot the operator calls with `@` in that room's box answers in the room's conversation, on the bots' side, and talk with it goes on in its thread (operator decision 2027-01-02, mission-194; the reasons and what is kept are [ADR 0071, Called from the room](../../adr/0071-bots-talk-in-a-thread.md#called-from-the-room)).
This is the operator's own `@` alone: a bot the room's bot calls, an automation, talk from outside and a thread opened from a message keep [a thread's line](room.md#a-threads-line) under the message they started from.
The desktop and the phone draw the same parts, and a bot of a connected device wears its device's name beside its own.

## Several bots in one message

A message in the room that names several bots opens one thread its room's bot leads, and the room gets one answer, that bot's (operator decision 2027-01-02, mission-194).
Hide hands each named bot its part, they answer in the thread, and the room's bot says what came of it in a few words that read by themselves, at most four bots beside it.
Its message in the room says `마케팅, 개발이 함께하는 중` while they work, and its thread's line says `마케팅, 개발과 함께함` once it answered; everything below holds for it as for a called bot's.
Under the box stands who takes the message before it goes, `Hide가 받아서 둘에게 나눠 줘요` ([threads.md](threads.md#several-bots-in-a-thread)).

## The called bot's message

The called bot stands in the conversation as a message of its own, its face, name and time, and nothing of it stands under the operator's bubble.
Until its first answer that message stands right after the operator's, drawn from the thread's row alone and kept nowhere (`CalledMessage`): it says what the thread's line would say, its working step or Hide AI's words for it with a breathing dot before them, its wait for a seat, its question in the warning colour or `답을 끝내지 못했어요` in red, without the bot's name, which heads it already.
What the operator presses, `취소` or `다시 시도`, stays at the end of the thread's line under it.

An answer lands at the end of the conversation, in the order it came, in its bot's own words.
Once anything stands between the operator's message and the answer, the answer heads itself with that message in one small muted line, `나 · <words>`, without the `@name` that called the bot (`askBefore`, `AskQuote`).
An answer longer than seven lines shows six and `더 보기`, which opens it in place, as a long post does (`FoldedWords`).
It names no thread over its words, as the room's bot's message that tells a result does, since its thread's line stands under it.

## What comes to the room

Two things come: the first answer to what the operator asked in the room, as soon as that turn ends, and the finished result of the same ask when its work went on after it, its sessions', a mission's or its own in the background.
What the thread says in between and its answers to what the operator typed in the thread stay in the thread.
Words its agent says while a command or a subagent it left running still runs are such a step, until Hide AI reads them as the end, as beside a server left up for good.
An answer the operator gives to the thread's question over the room's box is said in the room, so its answer comes there too; so does the one to a question answered in the thread before anything was answered in the room, and to a message sent again with `다시 시도`.
While bots still work on what the thread's lead handed them no reply of its lead comes either: the one that ends their talk is the answer.
A turn that only put up a question leaves no answer, and neither does one that was stopped or failed; a called bot's message with nothing left to say, stopped before its first word, says `답 없이 끝났어요`, also where its bots then concluded in the thread alone, which the thread's line under it says (`마케팅, 개발과 함께함`).

## The thread's one line

A thread has one line in the room: under its newest answer there, or under its message while it has none.
It is [a thread's line](room.md#a-threads-line) with its title and branch at the left, and it counts its replies from `답글 0`.
Under its title it says nothing while its last reply is the answer right over it, and as any line once it has something else: a newer reply, a question, work, a failure or a wait for a seat.

## Going on with it

The room's box speaks to the room's bot whatever stands over it, and says so: `<봇>에게 말하기 · @로 다른 봇 부르기` while another bot can be called.
`답하기` on a called bot's answer opens its thread with the answer quoted over the thread's box, and `스레드 열기` opens the same thread, since threads go one level deep.
The room's bot reads the answer with the operator's next message, so `첫 번째로 가자` means the answer's first; no answer wakes it, and it is handed each one once.
The next bot called reads the whole conversation up to its call, the answers among it.

## Read and gone

An answer is the thread's one reply to read and none of the room's: seeing it in the open room reads it in the thread, and reading the thread leaves nothing in the room.
Marked unread after that, the thread stays unread beside the open room.
A question or an approval of the called bot stands where any thread's does ([What waits over the main box](waiting.md#what-waits-over-the-main-box)).
A deleted thread takes its line away and leaves its answers under their bot's name; a deleted bot's answers read as `지워진 봇`'s, never as the room's bot's, and its thread, the room's bot's now, answers in the thread and stands under the operator's message.
⌘F in the room finds an answer where it stands, and a search over the bot's threads lists it once, in its thread.

A thread from before this keeps its line under the operator's message, as does every thread on a phone from before it, which draws an answer under the room's bot's face with its thread's name over it.
