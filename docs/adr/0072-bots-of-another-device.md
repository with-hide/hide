# 0072. A thread talks with a bot of another device

- Status: Accepted
- Date: 2026-12-21
- Code: `hide-peer-protocol/src/bots.rs`, `hide-peer-protocol/src/core.rs`, `hide-core/src/desk/thread_store/away.rs`, `hide-core/src/runtime/desk/away.rs`, `hide-core/src/runtime/desk/asked.rs`, `hide-core/src/runtime/desk/talk.rs`, `hide-core/src/core_calls.rs`, `hide-core/src/access.rs`, `hide-core/src/model/desk.rs`, `hided/src/peer_core.rs`, `hided/src/thread_cli.rs`

## Context

[ADR 0071](0071-bots-talk-in-a-thread.md) lets a person and a bot call another bot of the same machine.
A machine that opens another ([ADR 0041](0041-peer-connection.md)) reads and writes its agents, but its bots could be asked only at that machine's own screen.
The PRD `bot-other-device` (mission-175) lets a room on one device call a bot of another paired device that runs its own Hide, have it work there, and bring its answer, its approval cards and its questions back into the caller's thread.

## Decision

### Who owns what

The calling core owns the thread: its words, its talk and count, its state and 내 차례, where the bot's cards and questions stand.
The working core owns the seat the called bot works in: its folder, its Memory, its agent and its permissions, and the seat caps it waits under; an answer to a card is checked and applied there.
Each fact is said by the side that owns it, and the other keeps only what it needs to draw or to answer.

A bot of another device goes by one id wherever a bot's id stands (`lead`, `guest`, a call's two ends, a reply's `bot`, a send's `to`): `core:<device id>:bot:<its id there>`, spelled as an agent of another core is.
Bot ids are `b<n>` on every machine, so a bare id would name one of the reader's own; this one names none, and an older Hide that reads it falls back to the room's bot.

On the calling side the thread's line keeps each such bot (`ThreadLine::away`: its name, face and device, kept after it left) and, while it takes part, its seat there (`AwaySeat`): the connection key, the seat's name, the messages that have not ended and what the seat last told.
On the working side the seat is a guest's seat of ADR 0071 in every way but whose thread it is for: a line of its own whose `host` is 0, which no thread has, with `ThreadLine::asked` naming the calling connection, the seat and how each message it was handed ended.
It is `ThreadLine::listed` false, so every list, count, unread, 내 차례 line, `@` menu and phone page leaves it out by the one predicate that leaves a guest's seat out, on an older Hide too.

### What the two cores say

The messages travel on the `core` stream both already hold ([ADR 0041, The two cores' stream](0041-peer-connection.md)); no connection, stream or store is added.
`hide-peer-protocol/src/bots.rs` holds their shapes and bounds, and `contracts/peer-link.json` states them.

| Message | From | Says |
| --- | --- | --- |
| `bots` | working | its bots, whole, on each stream and on a change: id, name, face, first sentence of the role |
| `bot_said` | calling | a message to a bot in a hidden seat, with the words it is handed |
| `bot_reply`, `bot_lost` | working | how that message's turn ended: a reply, or work that went with its machine's stop; under an id that is not that end, what the agent wrote by itself after it, or lost of it |
| `bot_seat` | working | what the seat does now, whole, the latest only: its state, agent, cards and question, and the words on the way to them |
| `bot_answer` | calling | a person's answer to a card or a question |
| `bot_stop` | calling | stop the seat's turn, or let the seat go |
| `bot_taken`, `bot_refused` | either | the answer to each of the above: it is on disk, or nothing of it is kept and why |
| `call` with `bot_call` | working | a bot in a hidden seat runs `hide thread call`: the calling core counts it and answers |

Every message with an id waits in its sender's own thread files until it is answered, and goes again after 30 seconds or on the next stream, as a letter does.
A reader answers only once what it made of the message is on its disk, and knows an id it took before, so a message that comes twice starts work once and a reply that comes twice is placed once.
A message is worded from the thread each time it is sent, never stored a second time.
A stop is applied once: what a person writes after it is sent only when the stop was taken, and the seat keeps the stop applied last (`AskedSeat::stopped`), so the same one read again leaves later work alone.
Two machines that open each other hold two streams, each read by a task of its own, and a sender moves from the peer's to its own once that opens, so a seat's doing sent first can be read second: its id counts from its machine's start (`bots::seat_now_id`), and an earlier one of the same start changes nothing.
A thread's words and its line are two files, written in that order, so what came is known by the words too when a start finds the line without it: a message by its id as its writer's retry key (`ThreadBody::sent_with`), a reply by `ThreadBody::heard`.
A refusal names a code (`bots::valid_code`); anything else a peer sends in its place is read as `invalid_response`, and is neither shown, handed to an agent nor logged.

### What a person is asked

What a bot at work there asks a person crosses only to a Hide that names `bot_asks` beside `bot_talk`: a build with `bot_talk` alone would take a card as told and show none, so to it an approval is refused at once with the agent's own refusing option, `hide thread ask` is refused `desk_ask_other_device`, every prompt of the seat says so, and lost work waits until it is updated.
While the calling device is away its build is not known, so a card waits, and is refused if it comes back as such a build.

A card is the working seat's own approval, told whole with the agent's options and drawn in the thread as any approval is (`AwayCard` keeps its id there beside its item here); one that a message cannot carry whole is refused at once, since a person allows only what they can read, and past `MAX_CARDS` the next is told as one is settled.
The press is read here as a press on this machine's card is, kept on the card under a message id of its own, and sent; the working core gives it to the agent once, answers the same one again the same way, and refuses one for a card settled since, which then closes here.
What an option covers, `항상 허용` among them, is the agent's to remember where it works; neither Hide stores it.
A card gone from the seat's next telling is over here too.

A question of `hide thread ask` stands on the seat's line and crosses the same way, as the thread's one question, with its rules: another that takes its place, `3번 더`, or the answer ends it, and `bot_answer` closes it there and wakes no one.
One of a bot that does not lead the thread becomes that bot's words there and no card, since only the lead asks the person ([ADR 0071, The lead's calls](0071-bots-talk-in-a-thread.md#the-leads-calls)): it ends the lead's call as a reply does, and is closed on the device (`desk_away_guest_asked`).
The person's words go to the bot as a message, so they are worded, counted and kept as every message is.
That its turn finished nothing (`--no-result`) crosses with it (`Question::no_result`); a Hide from before it returns the turn's reply.
Its question outlives the turn that asked it: with no message under way there the turn is over, and its reply returns while the question stands.
It crosses before the end of the turn that asked it, also when both waited out a gap, since a question past a used-up count keeps that turn from concluding the talk.

### A gap and a restart

A gap changes nothing but what the thread says it waits for (`row.reconnecting`): each side keeps what it has to say, and a card that stands takes no answer meanwhile.
■ then ends the thread's work here at once, and the device is told once it is back.
What a seat asks while a stop is on its way to it is not answered, so what the stop did not close comes again.

A start of the working Hide reads what the stop cut from the seat's own words (`ThreadLine::settle_asked`): a message that waited goes on by itself, one whose reply stands in them ended with it, and one whose turn went is `Lost`.
The same is told of work a finished turn had left running (`AskedSeat::behind`, written only when it moves, from the record of what the agent runs), or of a turn the agent had begun by itself (the seat's mark of a turn under way, [ADR 0074](0074-cut-turns.md#a-turn-under-way)); while it goes on, the thread here reads at work.
Hide then asks the person, once and as the thread's one question, after any that waits and was not put away: `이어서 시키기` hands the same message again under a new id, saying what became of it and to do nothing outside twice, so a call keeps its place in its talk; `그만하기` leaves it; and words of their own go in its place.
Nothing is started again by itself.
Lost work is kept on the thread's line alone, at most one a seat besides its messages, and the words keep that the person decided on it, so telling it again asks nothing twice and loses no question to a stop between the two files.
A question the words say was answered, where that stop came before the line, is told answered at the next start, with the message that answered it (`ThreadLine::settle_away`).

An agent that goes on by itself after its turn, as when work it left running ended, answers no message: its reply crosses under the last message's id with an id of its own, joins the thread once and ends no talk, as a guest's of this machine does.

A Hide that has only started refuses nothing for what it has not read yet (its agents' check, its worker, its bots or threads): it does not answer, so the message comes again under its id, and it tells no empty list of bots, which would say its Hide Bot is off.
It tells its bots only once it takes a message for them, a check that always ends (the worker's first look gives every agent a state), and the calling daemon reads that list as the word to send at once what waits for that machine; the 30 seconds after which a message unanswered goes again stay for one that was lost.

### Calling, counting and refusing

`Runtime::desk_away_reach` is the one answer to whether a bot of another device can be called now, which the `@` menu, a thread's row, a person's `@` and `hide thread call` read: this machine opens the device, the two are connected, the Hide there names `bot_talk`, and the device told that bot.
A call that cannot reach its bot is refused with its reason (`machine_unavailable`, `machine_not_permitted`, `update_needed`, `desk_bot_unknown`) before it is counted; one refused after it was sent gives its count back, says so in the thread (`bot_refused`, or `seats_full`) and ends the call, which its thread's lead hears with the others.
A call whose bot's device is away for five minutes ends so too: one its device had not taken is taken back with its count, and one it had is stopped there once the two are connected.
A person's own message to that bot waits for the device as long as it takes.
Every call in a thread, whichever device's turn makes it, is admitted, counted, placed and handed by one function (`Runtime::desk_talk_call_in`), so a talk has one count and it is the calling core's.
A bot at work for another device calls a bot of that device or of its own; one of a third device is refused `desk_call_third_device`, so nothing is passed on through a machine.
A message to a bot that already takes part is kept while its device is away and goes when it is back, and is refused before it is placed once this machine may not open the device; a new bot is not called until then.

The bot is named on the command line by its id and its device: `hide thread call <bot> --device <device id>`.
Each seat's first message names the bots of the devices this machine opens after its own.

### Admission

A machine tells its bots to, and takes a message for them from, only a machine that holds an active grant to open it (`access::bots_admit`), judged where each message applies; the calling side hears a seat only for one it named, on the connection it named it on.

The two daemons open their stream as soon as they are connected, and each tells its core of the pairing on its own time, so a message can come before the core it is for knows the machine, or knows that it opens it.
Nothing waits or is tried again for that; what decides is read where it is already true:

- A list of bots is held by its connection whatever the core knows of the machine (`Desk::peer_told`, from a stream this machine opened alone), as a machine's work is, and is named and called from only while the paired machines' list says this machine opens it.
- A message to a bot is admitted by the record of this machine's grants, which its daemon reads as the message comes (`Peers::granting`), since the calling machine can know of a grant only after it stands there.
- A reply, and what a seat does, are taken for the seat and the message that still wait for them: a refusal is final, and the thread would wait for good.
- A bot's call is refused only where this machine opens the device no more.

The seat's agent works under the working machine's own settings: its permission, its account, its caps.

### What goes when

| What ended | On the working side | On the calling side |
| --- | --- | --- |
| The grant paused | the turn stops and the seat's process closes, with what it left running; nothing it did is sent while paused (`granted`, read from the record as the outbox is) | each open message is refused `machine_not_permitted` in the thread, its count goes back and its cards close; the seat stays for when it is given again |
| The grant withdrawn, or the pairing ended | the device's hidden seats go, with their words | the same, and the bot leaves: `guest_left`, the room's bot takes the next message; the told bots and the seats still to let go of that device go |
| Hide Bot turned off | the turn ends as cut, what waited is refused `desk_off`; the bot stays in the thread | each device at work is told to stop, as by ■ |
| The bot deleted there | its seats go with it | known by the device's list of bots, which is not empty and lacks it: `desk_bot_unknown` and `guest_left` |
| The thread deleted, or a bot that left it | the seat goes, once connected (`seats_gone`) | the thread's own end |
| ■ | the turn and what waits behind it stop, once connected | the cards close at once |

The thread and everything written in it stay in every case but its own deletion.
On the working side a device missing from the list of paired machines ended only if it stood on the list before, or at a start, since its message can come before the list names it.

### On the wire to a screen

Every field is optional: `desk.device_bots`, a row's `device_bots` and `reconnecting`, a card's `bot`, a question's `bot` and `lost`, an ask's `device_bot` and `lost`, and the notice `bot_refused` with its `bot`.
The question about lost work is an ordinary question card whose two answers are Hide's own, so an older phone draws and answers it.
A screen looks a bot up by id in `desk.bots` and `device_bots` alike.

## Consequences

A question of Hide's own for using the screen (`hide app`) does not cross: it is the working machine's to be asked at, and is refused `desk_ask_other_device`.
Work left running is known only for an agent whose record says where it started and ended, so for the others a restart asks nothing about it ([systems.md](../install/systems.md)).
An agent whose process dies before its Hide does, as a whole machine goes down, is told as a cut reply and not as lost work.
A reply crosses as its words, its agent and how it ended; the steps of the turn and the files it opened stay on the machine it ran on, where their paths mean something.
An attachment is named in the prompt and its bytes do not cross.
The device's last list of bots is kept in `desk.json`, so the menu still names them while it is away and after a restart.
The diagnostic log names devices, threads, bots and message ids, and never a message's words.
