# 0073. A bot's room

- Status: Accepted
- Date: 2026-12-23
- Code: `hide-holder/src/room.rs`, `hide-holder/src/kept.rs`, `hide-holder/src/opening.rs`, `hide-holder-protocol/src/room.rs`, `hide-kit/src/panes/rooms.rs`, `hide-desk/src/host.rs`, `hide-desk/src/rpc.rs`, `hide-core/src/desk/left_rooms.rs`, `hide-core/src/runtime/desk/take_over.rs`, `hide-core/src/runtime/desk/seat.rs`

## Context

A Hide bot's agent was a child of `hided` that talks in lines on its standard streams ([Desk](0032-desk.md#desk)), so it ended with `hided`: an update, a crash or a restart cut the answer it was writing, a permission it waited on and the work it had started (with-hide/hide#4110).
A pane's agent does not, because its pane has a holder that outlives the daemon ([The pane holder](0010-pane-holder.md#the-pane-holder)).
The holder could not be used as it was: it keeps a terminal and a parsed screen, and what a new connection is sent is the screen as it is now, while a bot's connection is a stream of messages of which every one counts.
Which bots go on by the operator's decision of 2026-12-23: every one at work, through an update, a restart, a stop or a crash, with no word to the person.

A room here is a process.
It is not the room a person sees in Hide Bot, which is a bot's conversation ([Bots talk to bots in a thread](0071-bots-talk-in-a-thread.md)).

## Decision

### The room

A bot's room is the `hide-holder` program in a second mode (`--lines`): one small process that keeps one agent on three plain pipes, with no terminal and no screen parser, and carries whole lines both ways between it and the one `hided` connected to it.
It is a mode and not a program of its own because the package, the version folders, the signing and the resident start of `hide-holder` already carry it to every system and every device.
Its code is its own modules; what it shares with a pane's holder is the start and its `ready` line (`main.rs`), the log, and how a connection opens (`opening.rs`: the listener, the bounded first message, the eight slots and the refusals).
Nothing on a pane's path asks which mode it is in.

The room reads no line's meaning and knows no agent, so every agent whose adapter talks in lines runs in one the same way.
The agent gets exactly the environment and folder the start names, and runs as `OwnedChild::spawn_tied` starts it, as it did under `hided`: its whole tree ends with the room however the room ends, killed outright included.

### One count and one file

Every line of either direction is put in one private file under one number, counted from 1 for the room's life in the order the room took them, before anyone hears it.
The thread that writes the agent's input and the one that writes the connection each follow the file with a place of their own, so an old line and a live one come to a connection the same way, and there is no moment at which a line could be missed or sent twice between a replay and the live talk.
Nothing waits in memory.
A connection is sent its own lines back in their place, so what it hears is the whole order of the talk.

`hided` says which lines it took (`ToRoom::Taken`), and those go once the agent was written what is among them; what is left is the turn under way.
A connection asks for the lines from a number on, or from the oldest one not taken, which is the turn's start.
When nothing is left to keep the file is cut to nothing.

The file holds at most 256 MiB (`LINES_CAP`), a ring whose form is no contract, since only the room's process reads it.
What happens at the cap depends on who is there:

| At the cap | What the room does |
| --- | --- |
| Nobody is connected | It reads no more of the agent's output, so the agent waits at its next write and nothing it said is lost; it goes on once a `hided` came and heard lines |
| A `hided` that keeps up | It lets the oldest lines that connection was already sent go, as many as the new line needs, so the live talk never waits on the file |
| A `hided` that does not read | The agent waits, as it did on a full pipe |

A connection that comes after lines went for room is told: `Welcome::from`, its first line, is past `Welcome::turn`, the turn's start.

A line is at most 8 MiB, the longest an agent's connection takes; a longer one is a broken stream and ends the agent.

### Whose version

The room speaks a protocol of its own (`hide_holder_protocol::room`, version 1) from the first message, which has its own opening bytes, so a pane's node and a room refuse each other at once.
A room lives through an update, so a later build goes on speaking every version a running room may have, and version 1's bytes are written out in a test that no change may touch.
The frames and the reasons for a close are the holder protocol's.

One connection holds the room at a time; a later one takes it over, the earlier is told `taken_over`, and what the earlier sends afterwards reaches nobody.
Which connection takes over is decided by order alone: one `hided` runs on a state folder.

### The record

A room's files are in a folder of their own, `<state>/bot-rooms` (`hide_kit::layout`): the record `<id>.json`, the socket, the log and the lines, each readable by the account alone.
They are not in `holders/records`, where the two were compared:

| Reader | A room as a new kind of pane record | A folder of its own |
| --- | --- | --- |
| An older Hide after a downgrade | Reads a format it does not know: counts it as a pane that may run, so it never idles out, and reports it at each start | Never looks there |
| `hided/src/access.rs`, who runs in a pane | Refuses every outside caller, since one record cannot be read | Unchanged |
| `Panes::live`, `live_ids`, `live_holders`, `reconcile`, the core's engine, `holder_restart`, a guest's node, the test cleanups | Each must learn to pass it over | Unchanged |

The record holds the room's id, the state folder and boot it was started in, the room's and the agent's process by pid and start time, and a note the starter gives, which the room never reads: what `hided` needs to know whose room it found.
The note is in the file and never on a command line.

Whether a room runs is not read from the record but asked of one fact, the lock its listener holds.
A room lets go of it only once its agent has ended and its record says why, and the system lets go of it when the process is killed, so a room found gone is over and its record is whole.
A reboot, a copied state folder and a pid used again all read as gone from it, and no process is ever ended by a pid of a room that is gone.
The pids in a record are only waited for, so the next agent never opens a session the last one still holds, and only where the record's folder and boot are this one's; a record of an earlier boot still answers for its room, since the work it names was cut like any other.
A room's id is made at its start and never given twice, so no two starts meet on a record and none needs a lock.

`hide_kit::panes::rooms::Rooms` starts, finds (`find`), takes over (`connect`) and ends (`end`) rooms.
A room is a bot's process and no pane, so `Panes::live` never counts one and `find` answers for rooms alone; whether a bot at work keeps `hided` up is the core's question, not a count's.
A state folder keeps at most 128 rooms, as many as panes; at the cap the oldest that is over goes, and with none over the start is refused.

### How a room ends

| What happens | The agent and everything it started | The room |
| --- | --- | --- |
| `hided` asks it to end | Ended | Ends, and removes its record and lines |
| The agent exits, or closes its output or its input | Ended | Stays, keeping its lines, and tells each connection of the end after the last line, until one asks it to end |
| Its connection goes, or `hided` ends | Goes on | Goes on |
| Nobody is connected and the agent says nothing for 24 hours | Ended | Ends, and writes `quiet` into its record |
| It cannot keep its lines, or panics | Ended | Ends; its record says why, or nothing after a panic |
| It is killed, or the machine restarts | Ended | Gone; its record stays as it was |
| Its starter is gone before it said it runs | Ended | Ends |

The last line of the agent's error output goes with its end, and with the answer to an ask to end, for the diagnostic of an agent that was of no use.
The agent's end does not end the room, so a `hided` that ends between hearing the last line and saving it leaves it for the next.

A room whose `hided` never comes back, because Hide was removed, may not live for ever, and it may not cut a turn that still works.
It cannot tell a turn that works from one that waits without reading what is said, so it goes by silence: a line from the agent starts the 24 hours again, however long the room has lived.
An agent at work says something far more often than that, a waiting permission nobody answers is over after a day, and a machine that sleeps does not count its sleep.

A room that ended without being asked leaves its record, and so does one that was killed, so the next `hided` finds it over, with its note and why, and can ask the person about the work.
The lines are what the person and the bot said, so they go at the first look at a room that is over (`find`), and lines no record names go with them; the record goes when `hided` ends the room.
Logs of rooms that are gone are kept to the newest 32; a log never holds what was said.

### Every agent runs in one

`hided` starts every agent of Hide Bot in a room (`hide_desk::host::Host`) and has no other way to start one: a thread's, a main conversation's, an automation run's, a called bot's, a seat's kept for another device, and the short start that reads an agent's commands.
The room's environment is the whole one the agent gets, the account's and Desk's own; nothing of `hided`'s, no pane's identity and no `HIDE_` variable but the bot's capability is in it.
Its caps count the tree from the agent's own process.
The note says whose the room is: the thread, the identity it acts under, the agent, its profile, account and session, what the session said it can do, the work it runs in the background, and the line its last finished turn ended with.

### The takeover

A start looks for rooms before it settles any mark of a turn ([ADR 0074](0074-cut-turns.md#a-turn-under-way)), so the work of a bot whose room it holds is neither asked about, nor given again, nor a failed run.

| What the start finds | What it does |
| --- | --- |
| A room that lives, whose thread has a turn under way | Takes it over, and goes on with the turn |
| A room that lives, whose thread rests and whose agent runs on work a finished turn left | Takes it over, and hears the turn its agent begins by itself |
| A room that lives, whose bot rests, whose thread is gone, or whose note this build cannot read; every room while Hide Bot is off | Ends it; the next message opens the session again |
| A room that is over, that speaks no version this build does, or whose process is not the one its record names | Ends it; its turn was cut, and ADR 0074 says what becomes of it |

The room wins on what was said, given and answered; the thread's mark wins on whether a turn goes on; and what the thread keeps of the turn (`TurnKept`) is read only for what neither holds, and says nothing of a turn that started at another time than the mark's.
So a turn that ended with no Hide there still has its mark: its room is read, its whole reply stands, its thread is told and rung once, and nothing is asked.

Whether something reached the agent is whether its line is in the room, by its number and never by what a file says was sent.
That holds because a room lets an earlier connection go, and drops what it had not read of it, before it answers the next: a line that is not there then never gets there.
The prompt goes as the request whose id is the mark's start (`ThreadTurn::at_ms`), a message given to a turn under way as one made from the message's own number (`session::steer_id`), and every other request of a `hided` takes ids from the first line it was new to the room at, so no id is used twice and an answer to an earlier `hided`'s call finds its place.

| What Hide gave | Its line is in the room | It is not |
| --- | --- | --- |
| The prompt | The turn goes on; it is not sent again | The message stands in line again and goes by itself; the room is ended |
| The answer to a permission | The card says so, saved or not | The card stands and waits, pressed or not |
| ■ | The turn ends as stopped | It is sent once the room is read |
| A waiting message, into the turn | It counts as given by the agent's own answer | It waits again |

A message goes again by itself only while its room lives to say that the agent never got it; with the room gone too, nobody can, and the person is asked.
One the person had stopped goes nowhere.

The seat's runner reads the lines of before, both sides, and tells them by the reports of a live turn, so the half reply, its steps and its cards are built by the one path that builds them.
While it reads, the seat sends, answers and opens nothing (`Seat::taking_over`), a press or a stop is kept or refused, and the cards that waited stand with the time they came, which is the ask every notice was rung for, so none rings twice or is withdrawn.
An agent asks before a step its own settings do not allow, and Hide answers most of those by itself; with no Hide there nobody does, so the bot goes on to the first such step and waits at it.
The room answers none in Hide's place, since what may run is decided by the rules and the settings of the Hide that is there.
What the agent asked meanwhile is answered or asked as the reading ends.
Where the room let the front of a long turn go (`Welcome::from` past `Welcome::turn`), the reply says so by beginning with `…`.

The thread's words keep, with the turn, only what the room does not hold and they do not say already: the message as it left the line, with what went to the agent of its screen and shortcut, its place among the turns and when it was sent; whether it was a command; the instructions its prompt was given; the letters, ends, results and mission inputs it was handed, and whether a thread whose result it was handed asks something; the files it opened, the automation drafts and changes on its reply, the bots it called; the messages that went into it; and where the thread's own items stand in its reply, with each card's request and time.
It is with the thread's words and not in the index, since a message is long and the index is written whole.
The rest is read back or follows: the words, the steps and the cards from the room, whom it talks with from its message, a stop from the mark and the room, and its place from the empty reply that holds it.
A step read again has no time of its own, so it shows none.

The bot's identity is given again under the same number and nonce, and only by the Hide that holds the room: the process that answers on the room's socket is the one its record names, and the program runs under it with the recorded start time.
A file alone gives nothing.
It is given before `hided` answers anyone, so a command of such a bot finds either no Hide or its own seat.
A `hide` command the bot runs with no Hide there is refused as a terminal agent's is, `hide_unavailable`.
A caller whose processes lead to a room's holder is no pane's (`hided/src/access/origin.rs`): it acts as its bot by the capability, and without one it is an outside program.

The turn ends as it began.
The message after it opens the session again in a new process, with the profile, the key, the instructions and the build there are then; an agent that loads no session, and one that still runs work in the background, keeps the process it has.

A second start inside the takeover, or an end during it, finds the same room and the same mark, and goes the same way: `hided`'s own end leaves a room it is reading, or whose message has not gone yet, as it leaves one at work.

`hided`'s own end, by `hide stop`, an update or a quit, leaves a bot at work in its room and ends one at rest; what counts as at work is the one answer that keeps a daemon up with no window ([ADR 0007](0007-daemon-lives-with-its-panes.md#the-daemon-lives-with-its-panes)).
`hide stop --bots` ends every room, and so does removing Hide on Windows ([Update and uninstall](../install/update-uninstall.md#uninstall)).
Turning Hide Bot off, removing a bot, deleting a thread and ■ end or stop the agent as before, one ordered while its room is read too.

## Consequences

A line between `hided` and an agent takes two more steps through the room's file; `docs/testing/holder-lanes.md` names the measurement.
After a downgrade to a build without rooms, a room at work finishes its turn unseen and ends once it has been silent for a day, and that build reads the turn as one its own end cut.
A message sent there meanwhile opens the same session beside the agent that still works on it, which nothing in that build can know; `hide stop --bots` of the newer build, before the older one is installed, leaves no room.
