# 0073. A bot's room

- Status: Accepted
- Date: 2026-12-23
- Code: `hide-holder/src/room.rs`, `hide-holder/src/kept.rs`, `hide-holder/src/opening.rs`, `hide-holder-protocol/src/room.rs`, `hide-kit/src/panes/rooms.rs`

## Context

A Hide bot's agent is a child of `hided` that talks in lines on its standard streams ([Desk](0032-desk.md#desk)), so it ends with `hided`: an update, a crash or a restart cuts the answer it was writing, a permission it waited on and the work it had started (with-hide/hide#4110).
A pane's agent does not, because its pane has a holder that outlives the daemon ([The pane holder](0010-pane-holder.md#the-pane-holder)).
The holder could not be used as it was: it keeps a terminal and a parsed screen, and what a new connection is sent is the screen as it is now, while a bot's connection is a stream of messages of which every one counts.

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

## Consequences

No bot runs in a room yet: `hided` starts its agents tied to itself until the takeover lands (with-hide/hide#4110).
A process a bot starts in a room has a program under `~/.hide/holders` above it, which `hided/src/access/origin.rs` reads as a caller inside a pane; the change that puts bots in rooms decides what such a caller is.
After a downgrade to a build without rooms, a room at work finishes its turn unseen and ends once it has been silent for a day.
