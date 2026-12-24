# 0074. Work an end of Hide cut

- Status: Accepted
- Date: 2026-12-23
- Code: `hide-core/src/desk/thread_store/turn.rs`, `hide-core/src/runtime/desk/cut.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/runtime/desk.rs`, `hide-core/src/runtime/desk/seat.rs`, `hide-core/src/runtime/desk/automation_threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/handle.rs`

## Context

A Hide bot's agent runs in a room that outlives `hided`, and a start goes on with its turn ([A bot's room](0073-bot-room.md#the-takeover)); a reboot, and an end that takes the room too, cuts it.
Nothing recorded that a turn ran: the thread read done after the start, with no answer and no mark, and a message that waited behind the turn went on as if the cut one had been answered (with-hide/hide#4110).
The operator decided on 2026-12-23 that Hide asks the person, in the words and with the two answers of the question about lost work of a bot of another device ([ADR 0072](0072-bots-of-another-device.md#a-gap-and-a-restart)), and never goes on by itself.

## Decision

### A turn under way

A thread's index line keeps one mark while a turn runs in its seat (`ThreadLine::turn`, `ThreadTurn`): the message the turn answers, or none; whether Hide started it on what the thread is owed (`woken`); the first number an item of its own can have (`from`); when it started, which is its prompt's id in the room (`at_ms`); the room's line with which its agent began it by itself (`own`); whether its prompt went into the agent's session (`prompted`); and whether the operator stopped it (`stopped`).
It is the one record that a turn runs.
How an automation's run ended (`ThreadRun::ended`) is the end of its last finished turn, read together with the mark (`ThreadLine::run_end`), and a hidden seat's `AskedSeat::behind` names only work left running after a turn.

The mark is written as the turn starts, and the seat's runner waits for the index holding it to reach the disk before it hands the agent the prompt; a write that fails or takes past ten seconds ends the turn as failed and prompts nothing (`desk.turn_unsaved`).
It goes when the turn ends in any way, in the index write that follows the body holding what the turn left, so no stop between the two files finds neither.

A start leaves a mark whose turn goes on in a room it took over, and settles every other from the thread's own words (`ThreadLine::settle_turn`).

| What the words say | What the turn was |
| --- | --- |
| its message still waits in the line | it never began, and the message goes as any that waits |
| a reply of the thread's own bot, numbered from `from` on, stands there | it ended with that reply |
| neither, and the operator had pressed ■ | they stopped it, and nothing is asked |
| neither | it was cut: the mark stays, with when it was found (`cut`) |

A message that left the line in the body while the index still counts it waiting, or never heard of it, is cut too, since no agent has it.
The second is a kill between the two files before Hide answered the message; the main conversation and a thread with work are asked about it at the start, and one at rest once its words are read, so the same press sent again finds its question.
The waiting cards of a process that is gone close at the same start.

### A message Hide took

A message is answered as taken, to a window, a phone and an outside connection alike, only once its thread and the index written after it are on disk (`Threads::unsaved`), waited for off the runtime's lock (`DeskThreadAnswer::settle`).
So a Hide killed right after that answer starts with the message, which goes or is asked about as above.
The wait is some tens of milliseconds, so the desktop's boxes let go of the words as the send is pressed, or keys typed meanwhile would send them a second time.
One whose write fails or takes past ten seconds is answered as taken all the same and told to the log (`desk.thread_call_unsaved`): it stands in its thread, where a turn that could not be written ends as failed, so a refusal would have the person send it twice.

### The question

A cut turn stands as Hide's own question, one a thread, in the thread, over the bot's main box and on the phone: `이어서 시키기`, `그만하기`, or words of the person's own (`desk_cut_asks`).
The question is an ordinary question card with `lost` set, so it is answered, counted and drawn by the rules a question has, and an older phone draws it as a plain one.
It waits for a question that already stands in a thread, and stands beside others in a main conversation; where a question the bot itself asked since that turn began still waits, that one stands alone, since its answer goes on with the work.
While the turn is cut nothing of the thread goes: what waits behind it, a session's letter and a result wait too (`ThreadLine::held`).
In a main conversation, whose bot otherwise judges what typed words answer, the operator's next message is their own words for the cut turn, since its bot reads nothing meanwhile.

- `이어서 시키기` goes ahead of what waits.
  It tells the agent that Hide stopped in the middle of its turn, to look at how far it got, and to do nothing that reached outside a second time; the message is not sent again, and a session that cannot be loaded is handed the conversation with it in it.
  A turn cut before its prompt went has a message its agent never got, so that message is handed again, with its files.
- `그만하기` sends nothing, and as with ■ the thread owes its conversation no result; what waited goes on.
- Words of their own go in its place, after one line of what happened.

A message handed again goes as it went, with the screen it was asked over.
The first message an agent may never have got stays on the line until a prompt reaches it (`ThreadLine::unheard`), and whatever goes to a session that goes on carries the messages from there, so another end of Hide before that loses none; `그만하기` drops them.

What the person decided is written in the body beside the message that goes on (`cut_id` in `ThreadBody::heard`), before the index lets the mark go, so a stop between the two sends once and asks nothing again.
A turn that goes on is a turn as any other, so one cut again is asked about again.
A new topic asked for while the cut turn ran (`topic_due`) stands after the turn that goes on; the operator's next words begin it instead, and one asked for while the question stands leaves the cut turn with it.

A bot another bot called has its question in the thread it was called in, a guest's under the guest's name.
`이어서 시키기` hands it the same call, whose reply ends the talk within the count it had; `그만하기` leaves the thread at rest with no word to the bot that called, as with a bot of another device.

### What is not asked

- A turn Hide started on a session's letter, a session's end, a mission's input or a thread's result (`woken`): nothing took what it was given, so it is given again, as before, with one line that part of it may be done already and nothing outside is to be done twice.
  Where that ends is marked, since a message that waited may follow it in the same prompt.
  The word is due for what the cut turn had been given and its agent may have got (`ThreadBody::given`): a turn cut before its prompt went leaves none, and one letter it was about brings it, whichever turn reads that letter.
  Asking would stop a mission a bot conducts at every update until a person looked.
- An automation's run: it failed, as its own report tells.
  A turn is the run's while the automations' book says that run goes (`desk_cut_runs`); a turn after it, in the thread the automation wakes, is the thread's own and is asked about.
  A run whose message waits behind a cut turn waits for the answer too.
- Work a finished turn had left running in the background, on this machine, when its room went; a hidden seat tells the device it works for, as before.

## Consequences

Every turn waits for one write of the thread's body and the index before its prompt, which runs beside the opening of a seat that is not open yet.
A thread file from before the mark asks about nothing it cut.
An older Hide reads past the mark and loses no thread; the question it finds standing reads as the bot's own, whose answer goes to the bot, and where none stands yet a cut thread reads done there, and what waited behind the turn goes, as before the mark.
A bot at work holds the daemon with no window open ([ADR 0007](0007-daemon-lives-with-its-panes.md#the-daemon-lives-with-its-panes)), so the idle exit cuts no turn; what holds it is logged as it changes (`idle.held`).
