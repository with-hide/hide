# 0071. Bots talk to bots in a thread

- Status: Accepted
- Date: 2026-12-20
- Code: `hide-core/src/desk/thread_store/talk.rs`, `hide-core/src/runtime/desk/talk.rs`, `hide-core/src/runtime/desk/round.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/runtime/desk/delegate.rs`, `hide-core/src/runtime/desk/results.rs`, `hide-core/src/runtime/desk/in_room.rs`, `hide-core/src/desk/thread_store/in_room.rs`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/desk/bots.rs`, `hide-core/src/desk/carry.rs`, `hide-core/src/model/desk.rs`, `hide-desk/src/lib.rs`, `hided/src/thread_cli.rs`, `hided/src/cli_contract.rs`, `hided/assets/guide.md`

## Context

[ADR 0066](0066-hide-bot-threads.md) gave each bot its room and its threads, each thread one agent of its room's bot.
A bot could not ask another bot, and the person could not bring another bot into a room or a thread, so with several bots the person carried words between rooms by hand.
The PRD `bot-to-bot-talk` (mission-173) lets a bot call another bot and the person call one with `@`, each woken only by an explicit call, in a talk whose count always ends.
It held two bots at most in a thread; mission-194 (2027-01-02) made that five and gave the thread one owner, and this record reads as it is since.
The reasons are with-hide/hide-private `docs/desk-threads.md`, sections `Why bots talk to bots`, `Why a count ends the chain`, `Why a thread lives in one room and one bot answers for it` and `Why a role is the bot's own words`, and `docs/desk-automations.md`, section `Why an automation run starts a chain`.

## Decision

### Who takes part

A thread stays in its room (`ThreadLine::bot`, unchanged), and at most five bots take part in it (`THREAD_BOTS_MAX`), one of which owns it: its lead.
The lead (`ThreadLine::lead`, none for the room's bot) takes the person's messages with no `@` in the line's own seat, which runs as that bot: its folder, words, Memory, default project and agent (`ThreadLine::seat_bot`, the one answer every seat rule reads; [ADR 0068](0068-hide-bot-seat-hooks.md) as it is).
The others are its guests (`ThreadLine::guests`) and, for a thread the room's bot opened from its conversation for another lead, that room's bot (`ThreadLine::caller`), which speaks from its conversation.
The first guest is kept where the one guest was (`ThreadLine::guest`) and the rest beside it (`more_guests`), so an older Hide reads a thread of two bots and the words of the others.
A guest's seat is a line of its own that names the thread as its host (`ThreadLine::host`), so it opens, waits for a seat under the same caps and closes as any seat; that line stands on no list, count, unread, 내 차례 line, `@` menu or phone page, and leaves with its thread (`ThreadLine::listed`, the one predicate those read, and the sweep).
A guest's reply is placed in the thread as its bot's (`DeskItem::Reply::bot`), and what it is handed is the thread's words since it last read (`ThreadGuest::read`), cited as a first prompt's handover (64 KiB), once both threads' words are in memory (`Runtime::desk_talk_hand_owed`), which every dispatch reads in where they are not, as after a restart (`desk_read_going_bodies`).
Where a message goes is decided once (`Runtime::talk_route`): the lead, a guest, the calling room bot, or a bot that takes no part yet, which joins as a guest; a sixth bot is refused `desk_thread_bots_full` with nothing placed.
A person's message that names one bot goes to that bot, and one that names several goes to the lead with their ids (`ThreadTalk::named`), which hands each its part and answers once for all of them (`desk_hand_out_note`); in a room, the room's bot leads the thread such a message opens.
It is refused whole when one of the bots cannot be called or the thread would hold more than five (`desk_talk_named`).
A deleted bot leaves the threads it took part in with a `guest_left` line, and one it led goes back to its room's bot, which takes over the calls that are out.

### The lead's calls

A thread is a star: every call has the lead at one end, and only the lead asks the person.
Another bot calls the lead back and nobody else (`desk_call_not_lead`), and its question goes in its reply, so to the lead (`desk_ask_not_lead`); its permission cards and its ask to use the screen stand in the thread as before, since only the person can answer those.
A question Hide AI reads in such a reply is the lead's to ask on as well, so it stands on no list of the person's; one in a reply to the person's own `@` is theirs (`desk_reply_to_lead`).

The calls the lead has out are one state (`ThreadTalk::round`): each call once, and how it ended.
A call ends once, with what its bot said, a reply or its own call back to the lead, or with nothing and why: its turn ended without a word, failed or was cut short, the person stopped it, its bot was deleted, its device refused it, or its bot could not go on with it for an automation run's five minutes (`SEAT_WAIT_MS`), since no seat came (`seats_full`), its agent cannot run or its device is away (`desk_talk_stuck`).
A call that reached no bot gives its count back.
Once every call has ended and no turn of the lead runs, the lead is told of them all in one message, each with its bot's words or why there are none (`desk_talk_tell`, `talk_told`).
That is a pass over the state on every dispatch rather than a step of any one end, so a bot that answers first ends nothing for the others, and a restart, an update or a device that was away comes to the same one message.
The lead's turn that calls nobody, with nothing of its round still to come, is the talk's conclusion, in a thread of two bots too, where the called bot's reply was the conclusion before; the message that tells it asks for the conclusion alone, short enough to read by itself, since what the bots said stands right above it.
A call it makes instead begins the next round.
A call goes out again, as the one call it was, when `다시 시도` hands it to its bot once more (`desk_call_again`), and a talk of a file from before rounds gets its round at the first start (`desk_calls_of_before`).
An answer to a call that is out no more, since the lead went on without it, is told the lead all the same and the talk goes on for it, so no answer of a called bot is dropped (`desk_guest_turn_ended`).
■ drops the round, its calls that wait and its bots' turns together, and wakes no one.

### The talk

A thread's talk (`ThreadLine::talk`) begins at a person's message or an automation run and counts the calls bots make in it, up to the room bot's setting (`Bot::talk_limit`, 0 to 20, 6 when unset).
Only a call counts: a person's `@`, a bot's question to the person and the return of a conclusion are free, and a call retried with the same intent answers the call it made (`ThreadTalk::call`).
A person's new message starts a new talk in its place, with the count from the start; the lead's calls still out go on in the new one and count there, and its conclusion answers the earlier message too (`ThreadTalk::anew`, `ThreadTalk::asked`).
A turn may call while the message it answers is a person's, an automation run's or a call of the talk (`Talking`); the room's bot that called may answer in that thread while its talk has calls left, which is the one widening of [delegating's](../delivery/identities-and-views.md#delegating-from-the-conversation) rule that a turn with no person's message starts no work.
The conclusion (`ThreadTalk::ended`) goes on today's result return, which carries it to the room's bot that called; a reply while the talk is open returns nothing (`awaits_conclusion`).
A call to the room's bot reaches its conversation as a receipt of the same return, marked as a call (`ThreadResult::call`), never as a result.
A message that names more bots than the setting allows calls raises that talk's count to one call each, since the person asked for them.
With the count used up, a call is held in the thread (`ThreadTalk::held`) and the bot that made the talk's first call gets one last turn that can only ask the person, once every call still out has ended; its question carries `3번 더`, which adds three calls, sends the held call and closes the question as answered with no turn of the bot that asked (`talk_more`).
The call that uses the last of the count tells the bot it wakes so, and how to ask the person in that thread (`hide thread ask … --thread <n>` from the room's conversation).
A bot that the call using the last of the count woke and that asks the person at once holds no call: its question carries `3번 더` all the same; the press adds three calls and hands the bot that asked the press itself, saying it may call again (`more_stands`, `ThreadTalk::more_at`).
A turn that asks the person once the count is used up keeps the talk open as a turn that calls a bot does, so its end concludes nothing whether the press comes before or after it, for the last turn and the bot that asked at once alike (`desk_talk_kept_open`).
From a `3번 더` on, every bot the talk wakes is told calls are open again with the count left, so the last turn's note that no bot can be called stops in its session; what a woken bot is told about the count is said in one place (`with_count_note`).
A count of zero refuses every call in that room's talks (`desk_talk_off`); a person's `@` still goes.
An automation run is a talk's start, so a run whose count ran out waits on its last question as a run that asks does ([ADR 0070](0070-one-thread-per-bot-automation.md)).

### Called from the room

A bot the operator calls with `@` in a room's box, or the room's own bot where they name several, leads a thread of that room and answers in the room's conversation (operator decision 2027-01-02, mission-194), instead of the room's bot telling its result: two bots had said one answer, the second in its own words, and the operator read it a press away.
The thread's line says so (`ThreadLine::in_room`), set as the post is placed for a lead the operator picked or for several bots they named, and for nothing else, so a bot's call, an automation, talk from outside, a thread opened from a message and every thread from before it return their results as above.
It keeps which of the thread's messages were said in the room (`InRoom::asks`: the post, an answer given over the room's box, one of those sent again, and the answer to a question put up before anything was answered there), and which replies stand there (`InRoom::answers`, the newest 16).

What comes to the room is decided in two places alone.
The end of a turn that answered one of those messages puts its reply there at once, whatever goes on after it (`desk_room_answered`), unless it only put up a question (`Conversation::only_asked`), was stopped or failed.
While the thread's talk is open no reply goes there, its own lead's among them: the talk's conclusion is the one answer, to the message the talk began at and to those before it whose calls it took over (`desk_answered_by`).
The result return's own judgement that the work is at rest puts the thread's last reply there as its finished result, unless it answers what the operator typed in the thread (`desk_settle_in_room`); nothing else judges it finished.
The return counts a thread at rest while its agent's background command still runs, so a thread that left work running goes on owing (`desk_left_running`), and its agent's own turn that tells how it ended is the finished result.
What such a turn says while more of that work still runs (`Facts::left_running`) is a step and stays in the thread; only Hide AI's reading of it as finished brings it (`desk_room_judged`), since what runs then is a server left up for good, and with Hide AI off it stays there.

An answer is a copy in the room's conversation: the reply's own item under the bot that wrote it, `told_threads` naming the thread, with its words, what they name, its files and the automations it changed, while the steps of its turn and a draft card stay in the thread, which registers it.
A copy, not a reference, so the room reads, pages and hands over as it always did with the thread's words away or the thread gone, and deleting the thread leaves what the operator read.
No new kind of item was made for it: an older Hide and an older phone draw it as the room's bot's reply, under the thread's name.
Everything a conversation reads of its own replies, its unread reply, its preview, a turn's end, the questions of its last turn and Hide AI's judgement, goes by `DeskItem::is_own_reply`, which leaves the copies out; the thread holds the reply that is counted, judged, read and found.
A receipt beside it (`ThreadResult::answered`) makes placing it again after a stop find the one there.

The same receipt hands the answer to the room's bot with its next turn and wakes none (`desk_with_answers`), a message given to a running turn included: whole up to 8 KiB, the size of a topic's summary, and past that cut with the cut said and the command that reads the rest.
Each goes once: a message given to a running turn leaves out what that turn was handed, and a turn that ends done ends the receipts it took.
Nothing makes the room's bot take a turn, so the receipts together hold 64 KiB, one prompt's worth: an older answer's words are let go as a newer one comes, and the prompt names its thread, 16 at most.
A thread whose answer waits so is left out of the passive changes line, a new session is handed the conversation itself, and a new topic lets the answers before it go.
Seeing an answer in the room reads the thread through the reply it is of, once (`RoomAnswer::shown`).

### The command and the roster

A bot calls by id with `hide thread call <bot> --body <text> --intent <key>`: from its conversation it opens a thread that bot leads through `thread open`'s path and caps, or with `--thread` speaks in one that room opened; from a thread it speaks there.
The words' `@name` is drawn and never read.
Every seat's first message names the machine's other bots with the first sentence of their words (`hide_desk::OtherBot`, `ROLE_CHARS`), so a bot knows whom it can call, and a change of them reaches a running session as an edit of its words does.
A bot of another device, which the roster names too, takes part and is called by [ADR 0072](0072-bots-of-another-device.md).

### On the wire

Every field is optional and written only where used, so an older Hide reads the thread files and the bot book as its room bot's threads, and an older phone (protocol 6) or Mac reads the snapshot: a row's `lead`, `in_room`, `participants` and `talk`, an item's `call` and writer `bot`, a bot's `role` and `talk_limit`, an ask's `asker`, `in_thread` and `more`, and the notices `guest_joined`, `guest_left`, `seats_full` and `bot_held`, the last of which an older phone passes by.
The desk says how many bots a thread takes (`thread_bots`), as the phone's `hello` does, and a screen that reads none offers two, so a new screen of an older Hide asks for nothing it refuses.
An older Hide that opens a newer thread file reads its first guest and every reply, and ends the talk at the first reply that calls nobody; back on a newer one, a guest's seat that its thread does not name any more is named again (`name_guests`).

## Consequences

ADR 0066's thread of one agent holds for a thread no bot called in; the sentences on a thread's agent and its result return read with this record.
A called bot's answer is kept twice, in its thread and in the room, each under its own conversation's caps.
A guest's seat is one more line in the index, four a thread at most, kept within the 1,000 threads by going with its host.
A thread's answer waits for its slowest bot, five minutes at most for one that cannot go on, and for as long as a bot's turn runs otherwise, which ■ ends.
The lead takes one turn more in a thread of two bots than before, whose conclusion is its own words and not the called bot's.
The diagnostic log names talks by thread and bot ids and never carries a message's words.
