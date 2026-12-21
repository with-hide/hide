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

The calling core owns the thread: its words, its talk and count, its state and 내 차례.
The working core owns the seat the called bot works in: its folder, its Memory, its agent and its permissions, and the seat caps it waits under.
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
| `bot_reply`, `bot_lost` | working | how that message's turn ended: a reply, or work that went with its machine's stop |
| `bot_seat` | working | what the seat does now, whole, the latest only: its state, agent, cards and question |
| `bot_answer` | calling | a person's answer to a card or a question |
| `bot_stop` | calling | stop the seat's turn, or let the seat go |
| `bot_taken`, `bot_refused` | either | the answer to each of the above: it is on disk, or nothing of it is kept and why |
| `call` with `bot_call` | working | a bot in a hidden seat runs `hide thread call`: the calling core counts it and answers |

Every message with an id waits in its sender's own thread files until it is answered, and goes again after 30 seconds or on the next stream, as a letter does.
A reader answers only once what it made of the message is on its disk, and knows an id it took before, so a message that comes twice starts work once and a reply that comes twice is placed once.
A message is worded from the thread each time it is sent, never stored a second time.
A stop is applied once: what a person writes after it is sent only when the stop was taken, and the seat keeps the stop applied last (`AskedSeat::stopped`), so the same one read again leaves later work alone.
A thread's words and its line are two files, written in that order, so what came is known by the words too when a start finds the line without it: a message by its id as its writer's retry key (`ThreadBody::sent_with`), a reply by `ThreadBody::heard`.
A refusal names a code (`bots::valid_code`); anything else a peer sends in its place is read as `invalid_response`, and is neither shown, handed to an agent nor logged.

### Calling, counting and refusing

`Runtime::desk_away_reach` is the one answer to whether a bot of another device can be called now, which the `@` menu, a thread's row, a person's `@` and `hide thread call` read: this machine opens the device, the two are connected, the Hide there names `bot_talk`, and the device told that bot.
A call that cannot reach its bot is refused with its reason (`machine_unavailable`, `machine_not_permitted`, `update_needed`, `desk_bot_unknown`) before it is counted; one refused after it was sent gives its count back, says so in the thread (`bot_refused`, or `seats_full`) and tells the bot that called.
Every call in a thread, whichever device's turn makes it, is admitted, counted, placed and handed by one function (`Runtime::desk_talk_call_in`), so a talk has one count and it is the calling core's.
A bot at work for another device calls a bot of that device or of its own; one of a third device is refused `desk_call_third_device`, so nothing is passed on through a machine.
A message to a bot that already takes part is kept while its device is away and goes when it is back; a new bot is not called until then.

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

### On the wire to a screen

Every field is optional: `desk.device_bots`, a row's `device_bots` and `reconnecting`, a card's `bot`, a question's `bot` and `lost`, an ask's `device_bot` and `lost`, and the notice `bot_refused` with its `bot`.
The question about lost work is an ordinary question card whose two answers are Hide's own, so an older phone draws and answers it.
A screen looks a bot up by id in `desk.bots` and `device_bots` alike.

## Consequences

Until the cards cross, an approval a hidden seat's agent asks for is refused at once with the agent's own refusing option and `hide thread ask` there is refused `desk_ask_other_device`; every prompt of the seat says so, and the bot says in its reply what it could not do.
A reply crosses as its words, its agent and how it ended; the steps of the turn and the files it opened stay on the machine it ran on, where their paths mean something.
An attachment is named in the prompt and its bytes do not cross.
The device's last list of bots is kept in `desk.json`, so the menu still names them while it is away and after a restart.
The diagnostic log names devices, threads, bots and message ids, and never a message's words.
