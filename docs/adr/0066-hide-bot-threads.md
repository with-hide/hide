# 0066. Hide Bot threads and seats

- Status: Accepted
- Date: 2026-12-02
- Code: `hide-core/src/desk/thread_store.rs`, `hide-core/src/desk/thread_store/`, `hide-core/src/desk/bots.rs`, `hide-core/src/desk/bots/`, `hide-core/src/runtime/desk/bots.rs`, `hide-core/src/runtime/desk/bots/`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/overview.rs`, `hide-core/src/runtime/desk/seats.rs`, `hide-core/src/runtime/desk/preload.rs`, `hide-core/src/runtime/desk/seat.rs`, `hide-core/src/runtime/desk/worker.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/parent.rs`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/thread_tab.rs`, `hide-core/src/runtime/desk/opens.rs`, `hided/src/thread_cli.rs`, `hided/src/desk_thread_call.rs`

## Context

Desk ([ADR 0032](0032-desk.md)) is one room with one conversation and one agent process: the core keeps the conversation, its waiting messages and its approval cards, and one worker owns the process.
Every message the operator sends goes into that one conversation, so a quick question waits behind a long job, and an answer about one task reads in the middle of another.
PRD hide-bot-threads (mission-122) renames Desk to Hide Bot and makes every post its own thread with its own agent conversation (D-02, D-03), which reverses ADR 0032's one conversation and one process.
This record holds the core side: the store, the seat a thread runs in, the one place that decides what goes next, a thread's state, and how threads are read; ADR 0032 still owns the agent boundary (`hide-desk`), the approval cards, the commands, the adapters and the switch in Settings › Labs.

## Decision

### Threads on disk

A thread is a number, its first post, its conversation and its waiting messages, and it keeps the agent it started with to its end (D-10).
Its line keeps who opened it (`opener`): the operator, or an automation with its id, name and day then, whose thread is titled `<name> · <MM-DD>` with its task as the first post and is named by the automation in the room, the thread and the phone (PRD bot-automation D-16, B9, [ADR 0031, Bot automations](0031-automations.md#bot-automations)).
They live in `~/.hide/state/desk/threads/` (`hide_kit::layout::desk_threads_dir`), beside `desk.json` and outside it, so an older Hide neither reads nor removes them (B44).
`index.json` holds the next number, the mark of the move from `desk.json`, and one line per thread (`ThreadLine`), which carries every fact the thread's state, counts and unread are read from: the stop cause, a paused line, its agent session, Hide AI's verdict, the reply the operator last read, the last reply, and the sessions it started (at most 64, D-28), each with the session identity its row last ran once a row was seen.
The line takes its preview and optional reply time from that same last reply, with a separate time for the thread's latest activity.
`<n>.json` holds a thread's body and is read only while the thread has work or a window or the command line asks for it.
One save thread (`LatestFiles`) writes them off the lock, keeping only each file's newest value, by tier rather than by when they were handed: every body waiting is written before the index, and each removal after the index that dropped its line.
So however a body handed again was folded into the one that waited, the index on disk never counts on a body that is not.
A write that fails, or a save thread that cannot start, stops the line there and drops nothing: what waits is tried again, in the same tiers, at the next save, and a wait on it is refused meanwhile.
The agent's question to the operator (`hide thread ask`) lives whole on its thread's line, and the agent is told it asked only once the index holding it is on disk, so a question a stop cut before then is one its agent asks again (`desk_ask_unsaved`); an answer is written in the body with the newest card answered (`settled_ask`, which only grows) before the index lets the question go, and each read of a body settles the two (`ThreadLine::settle_ask`): a card the body lost is made again from the line, an answered question waits no more, and a card no index ever held is closed.
No file is written past the cap its read takes (16 MiB for the index, 8 MiB for a body), so the file before it stays and a start never meets one it refuses.
A line whose file is gone at a start or a read gets its body made again with its first post, the question its line holds, and nothing waiting (`desk.thread_body_lost`).
Numbers only grow and a removed number is never used again (D-17).
At most 1,000 threads are kept: past it the oldest with no work left goes, and none with work does, so the folder may hold more until one ends (D-18).
A thread's conversation keeps 500 items and up to a ledger's worth of child-session end lines (2048), with ADR 0032's shared 2 MiB of text cap.
The oldest go first at each cap and the conversation reports the number dropped.

### The move from one conversation

The first start of this build moves `desk.json`'s conversation and waiting messages into thread 1, titled `이전 대화`, run by Desk's chosen agent, else the last that answered, else the first default (D-17).
Before it writes, it keeps `desk.json` as it was once, owner-only, in `desk.json.pre-threads.bak`, and the index marks the move, so a second start, or a start after the process ended between two of the move's writes, moves nothing again (B43).
`desk.json` stays readable by an older Hide: its settings are kept and every field this build adds may be absent.

### Seats

A seat is one agent process a thread sits in (D-06), and the seat line is the threads waiting for one (D-09).
The cap is a setting from 1 to 8, 8 by default (`threads_cap`, D-07), and `seats.rs` holds the rules that grant, take, close and count seats, for any cap.
A thread waiting in line takes an empty seat while fewer seats than the cap hold a thread and the seats hold no more than the memory total, else the one whose thread rested longest, never one that is busy (a turn runs, a card waits, a refusal is still to be told) or whose thread still has runnable messages (D-08).
A seat that takes another thread ends its process first (`idle_taken`), and the thread that gave it up loads its stored session on its next message (`session/load`); no session is deleted.
The thread that takes it starts on a closed host, so its session is told of the other threads and carries its conversation as a new one does.
A process runs in its thread's profile, resolved as a pane's start resolves one ([ADR 0019, A bot's seat](0019-agent-profiles-and-accounts.md#a-bots-seat)); a thread switched to another profile ends the process in the old one before its next turn.
The turn, the waiting cards, the refusal still to tell the agent, and a session not yet told the guide belong to the seat and leave with its process.
A thread's own facts stay on its line and outlive any seat: a stop (`Process`, `SignIn`, `Failed`, kept in the index), a paused line, its session, its verdict and what was read.

A box being written in opens the process its next message goes to ahead of it (mission-132, `preload.rs`).
The window tells the core when a thread's reply box or a bot's post box starts and stops holding words (`desk_typing`), and the core keeps the boxes written in, at most 16, dropping the oldest past it (`Writing`).
The fit at the end of `desk_dispatch` opens a process in an empty seat for each such box whose message would need a new seat (`SeatOrder::Open`), while its agent is ready and signed in and its thread is not stopped, held, in the line or unread from disk: a thread's box opens that thread's session as its next message would, and a bot's box a new session in the bot's pick, folder and profile with no thread yet; the box reads `준비 중` until it opened (`desk_live.opening`).
It takes an empty seat only while another stays empty for a message sent meanwhile, no thread waits in the line and the seats hold less than the memory total, and it closes no other seat (engineering principle 15); a seat it opened is a quiet seat a waiting thread may take.
The message the box sends takes that seat before the fit runs (`desk_preload_sent`): a reply as its thread's, and a new post as its new thread's while the post kept the pick the box opened with, which follows the current model and effort the session tells as the box's pick does (`desk_preloads_taught`), else the seat closes and the post opens its own; a message sent before the process opened waits in it and goes once it opened.
One step owns every seat a box opened and closes it on each way the box is left (`desk_preloads_settle`, at the head of the fit, engineering principle 14): the box cleared or left (`abandoned`), its pick or profile changed (closed, then opened again in the new one), its thread or bot deleted (`thread_deleted`, `bot_deleted`), Hide Bot off (`labs_off`), the sleep setting passing (`slept`), and the app's end with the worker's.
An open that fails, or a process that ends before its message, is logged (`desk.preload_failed`, `desk.open_failed` with `preloaded`) and drops the box until its next first keystroke; its thread is not stopped, and its message opens a process as any other does.

Each seat has a runner (`seat.rs`), its own channel and thread that start, drive, measure and end that seat's process, so one seat's start (up to 90 s), stop or measure never waits on another's.
The Desk worker (`worker.rs`) routes each seat's orders to its runner and starts the runner on the seat's first message or open; it is the one owner of at most eight, and Off and the worker's own end drop every runner, which ends its process and joins its thread.
A runner reports under a short lock, each report naming its seat and the turn or the process it answers: an open, its start and its refusal name their turn's tag, and a question, a measure and an end name their process's grant.
The core takes a report only while its seat still runs that turn or holds that grant, so what a process the seat let go says late (its open, a question it asks, its memory, its end) changes nothing, not even Hide's own answer to the question.
The worker stamps each message with the ends it asked of the runner before it, so a message handed over before an end (Off, or the seat closed) opens nothing, and a process opened for it while the end was on its way ends at once untold; the core's check above stays the rule.

Each process that opens a session takes a grant, a number the worker hands out once and never again, and acts as `hide:desk:<grant>` (D-06, B29).
The seat holds the grant from the moment its process is bound to it, while the session opens, until it lets the process go: its thread gives the seat up, the seat closes, the process ends, a session that never opened, or Hide Bot is turned off ([ADR 0068](0068-hide-bot-seat-hooks.md#a-seat-is-a-hook-caller): the hooks of a session start run while it opens).
The core accepts a command under that identity only while the seat holds the grant with its session opening or open, and acts for the thread sitting there ([identities and views](../delivery/identities-and-views.md#desk)); hided asks the core the same before it takes each command of that credential, and a runner reads only the running process's messages, each tagged with its grant, so the close of a process it ended to hand the seat over never ends the next one.
A seat acts on the ledger as the thread sitting in it, `hide:thread:<n>` (PRD Hide Bot 2 D-33), so a thread is one identity whatever seat or program it runs in next: the parent seat of the sessions it starts with `--parent here` and the one recipient of their letters, which wake it to answer them ([Work a Hide Bot thread keeps](../status-model/ownership.md#work-a-hide-bot-thread-keeps)); what Hide Bot started before threads were parents stays under its shared `hide:desk` and is counted with them.

### Memory and closing seats

Each runner measures its process tree's resident memory after the open and at each turn's end, and the core asks every other open seat to measure at each open and each turn's end, so the total is read again on each (D-07); each measure is logged as `desk.memory_total` with the seat, the total and the number of seats measured.
One process past its own cap (`hide_desk::host::MAX_RSS_BYTES`) ends there (`cap_crossed`).
The seats together may hold 8 GiB (`MAX_SEATS_RSS_BYTES`): past it no empty seat is granted, so a thread that wants one waits in line.
The fit step at the head of `desk_dispatch` is the one place a seat closes for the cap or the memory: while more seats hold a thread than the cap (`cap_lowered`, B27), or the seats hold more than 8 GiB (`memory_total`, B28), the quietest seat that is not busy closes, then the next while still past.
A busy seat never closes there, and since the fit runs after every report, it closes once its work ends.
A closed seat's thread gives the seat up without a stop and loads its session on its next message.
A seat that rests past the session sleep setting (`agent_sleep_after_hours`: 12 h by default, 1 to 24 h, or off) closes at the minute decision that puts sessions to sleep (`slept`, `desk_sleep_seats`), unless it is busy or its thread can go; with the setting off no seat closes for rest, and a box written in that long is written in no more.
Rest counts from the end of the seat's last turn, or from the open a box asked for.
Hide Bot off closes every seat that holds a thread or a box's open (`labs_off`), its turn cancelled and its cards closed; the threads, their waiting messages and the seat line stay, and on starts them again (D-19).
The log names each step by seat and thread (D-23): `desk.preload_started`, `desk.seat_started` (`preloaded` when a box opened it), `desk.seat_wait`, and `desk.seat_closed` with its reason, which for a process that ended on its own is its end (`crashed`, `cap_crossed`).

### One place decides what goes next

`desk_dispatch` runs after every event and every report and is the only start path (D-09).
A refusal due to its agent goes first, in its own seat; then for each thread that can go (`ThreadLine::can_go`, the one predicate the wanting list, a seat's keep and the waiting state read), oldest in the seat line first, its next message goes once nothing stands before it: no turn or refusal in its seat, its agent ready and Hide Bot on.
A thread can go while it is not held (a `Process` or `SignIn` stop) and has a message marked `once`, or waiting messages on a line that is not paused.
A hold ends only by the operator (a reply to the thread, `보내기` on its message, `다시 시작`) or, for a `SignIn` hold, once its account is signed in (`desk_signed_in`: a message turn answered in any thread of that agent and profile, or `다시 시작` on any thread of them, B35; each profile is its own account, mission-132); a session that opens frees nothing, since claude-agent-acp opens one signed out and refuses only the prompt, and two threads that freed each other at every open repeated the sign-in notice with no one pressing anything (mission-130 login-loop).
A reply to a paused thread, and `보내기` on one of its stopped messages, mark that message `once`: it goes ahead of the line alone, in a seat it has or the next one free, and the rest stay stopped; `보내기` is refused while the thread's own turn runs (PRD desk-queue B16).
Each kind has its own cap of eight, so a full stopped line never refuses the reply that would go, and the check hided makes before committing files reads the same rule.
A thread in a seat starts it there; one without takes a free or quiet seat, or stands in the line, where it reads `대기 중 · n번째`, and leaves the line once it can no longer go.
A new post waits with at most eight others, a ninth refused (`desk_posts_full`) with its words and files left in the box, and a waiting post can be taken back with its files held ten minutes for the next message (`DESK_KEPT_MS`), at most eight such holds.
A send refused after hided committed its staged files (another window filled the line between the check and the send) holds those files the same way and names them in the refusal (`kept`).
A held file leaves its hold only once the message that names it is taken, so a refused send leaves it for the next.

### A thread's state

The core decides one state per thread, read by every window and `hide thread list` alike (D-11), in this order: asking (a waiting card, a reply Hide AI read as a question, or a question of a session the thread started), thinking (its seat starts or writes), waiting in line, stopped, working (a session it started is working, starting, waiting, or open on a device that is not connected), done.
Hide AI reads the closing text of each finished reply on the label worker's path ([Desk reply lines and silent wakes](0032-desk.md)).
The turn's end queues one ask per thread, and the worker submits it off the lock.
Its answer, one line and whether the reply ends on a question, stays on the thread's index line while the reply is still its last.
The line is the reply's summary on the thread's row (`summary`) and moves the row's `rev`, so every window reads it; the question counts only while no turn runs in that thread and no reply of the operator's waits in it, and the next turn's start ends the question while the line stays until a newer reply.
A row carries the status mark the sidebar draws for a task row in the same state (`mark`, from the state alone) and, while it asks, whether that ask has left Needs You (`mark_read`, a hollow `!`), decided once in the core from the facts Needs You reads (the thread's own ask row, and whether a session it started has its row in the Needs You group), so the screen draws it without a rule of its own; unread is the row's own dot and never in the mark.
A verdict written by a build that kept only questions reads as a question.
What the sessions a thread started do is read once a pass, when the rows or Desk's queue move (`refresh_desk_jobs`, `compose_desk_jobs`), by intent through one card index and never from Desk's newest 64 cards; past the ledger's marks, or once its pane let it go, a session is found by its saved identity in whatever row runs it now.
When that read moves for a thread, its row's `rev` moves and the section is composed again, so its state, the counts and a window's tabs follow; every other read takes the last pass's facts.
A spawn is the thread's once Desk admits it, queued or started, and a session cancelled while it waited is not counted among the thread's sessions (D-16).
Unread is the last reply against the one the operator last read in a thread's reply tab, kept in the index, so it is the same in every window and after a restart (D-16); the section reads unread over every thread, a row the live rows' cap left out included.
The core moves it through the last reply while a window shows the thread's replies tab (the operator's look, [0063](0063-a-paired-view-is-the-operator.md)). A page moves it with `desk_thread_seen`: `{thread, through}` as a phone's `bot_seen` names them, `{thread}` to mark through the last reply from the menu, `{thread, unread: true}` to step back before the resting question's reply or the last reply, and `{bot}` to read every thread of one bot in one index write (PRD Hide Bot 2 B12); any other mix is refused `invalid_request`.
The phone names the thread its page shows (`bot_viewing`), which the core reads by the same look; an older phone bundle sends `bot_seen` with the thread and the item it read, which hided passes to `desk_thread_seen`.
A thread that calls the operator contributes one line to `desk_threads.asks` and `agent_scope.desk_asks`; the phone consumes that list in the agents tab's Needs You group.
The core keeps a card, a native prompt or an unanswered request ahead of a read question, and an unread thread verdict also takes precedence over a read child question.
For a session question Hide AI read, the thread's reply judgment names the specific child question it put to the operator and quotes the words that conveyed it.
The core checks the quote against the completed reply and records its item for that question alone.
It judges all handed questions in batches up to the existing turn-answer limit, using the whole stored reply with the same masking as the summary context.
A silent turn or a reply about another question leaves it unread.
Once the operator reads the associated item and nothing else calls them, the core puts the ask in `desk_threads.resting` for the desktop task list and sends the dimmed mark as `mark_read` to both clients.

### Reading threads

A row carries the first post's first three files with the count of all of them, kept on the index line when the post is made, so the list draws them without a body.
It carries the registered projects the thread worked in, each once in the order they were recorded (`projects`, PRD Hide Bot 2 D-14, B10; operator decision 2026-12-04), one record on its index line (`ThreadLine::projects`) that every reader reads: its bot's start folder when it is posted, while that is a registered project of this machine (`desk_bot_working`, the rule a spawn's place follows), so a bot whose project left Hide starts its threads in none; the registered project a session it started went to, read from the session's card in the same pass that reads what it does once the session left the seat line, so one cancelled while it waited went nowhere; and the project whose checkout holds a file, or an HTML file as its page, the thread's bot opened on its desk (`desk_commit_open`), never a web address and never a press of the operator's.
Nothing takes a project off the record until the line holds `MAX_THREAD_PROJECTS` (64, the sessions an older line could hold a project on): a later change of the bot's project leaves the threads before it, and a project removed from Hide, whose card then names none, stays recorded under the name it had, which the window draws dimmed.
Whether a recorded project is gone is judged in one place (`GoneProjects`), what the catalog lists taken again whenever a publish carries a catalog that moved and before a line full at the cap decides by it (one look-up per catalog project, no allocation when nothing moved), so only a record at the cap reads the catalog and a row's `projects[].gone`, its catalog name, 개요's parts and a bot's start folder all agree. At the cap a new project takes the place of the oldest one Hide knows is gone (this machine's, no longer in its catalog; a device's never, its list being away while it is), else it is not recorded, and the line keeps `projects_cut` from then on; a line read with more keeps every one.
An index an older build wrote kept a session's project on its spawned entry (`ThreadSpawned::project`); a start reads those into the line's record in the order the sessions started, through the one `record_project` and its cap, and the next write leaves them out, so an older Hide reads no project on a thread this build saved.
The snapshot section `desk_threads` carries the newest 50 rows, the older live rows, the counts, the active and resting asks and a sweep mark.
Above 200 older live rows, it drops the oldest rows with only an unread reply or a question first and keeps every row with work in progress.
A body never rides the snapshot.
Each active or resting ask carries its desktop menu's reply count, unread flag and running-session count even when the full row was cut; the first post is fetched through the existing page call when copied from such a menu.
A window reads a body with the call `desk_thread_call` (`read`, `list`, `send`, `cancel`, `delete`), answered by `desk_thread_result` to the asking window only, a page of at most 100 items and 256 KiB, its head (the first post) never repeated among them and never counted in the cut, so `more` says only that an older reply is left out.
`hide thread list [--limit <n>]` (20 by default, at most 100, newest first) and `hide thread read <n> [--before <item>]` (the first post, then replies newest first up to 64 KiB) are scoped requests answered from the same pages, allowed and refused exactly as `hide session` is, a limit outside 1 to 100 or thread 0 refused `invalid_request` rather than shortened (D-05).
A read names a chip by its name, never its hidden form, and carries no guide.
A row also counts its sessions that still run (`running`, `Runtime::desk_running_by_thread`), the one count its bot's card sums.
`delete` (a row's `스레드 지우기…`, operator 2026-12-03) takes one thread out through the step a bot's delete takes its threads by (`desk_threads_leave` in `hide-core/src/runtime/desk/bots.rs`): a turn under way stops, its seat closes (`thread_deleted`), its line leaves in one index write and its file follows, so its sessions are the operator's from the next read of the rows (`bot_work_kept`) and their registrations end at the next ledger install (`desk_end_left_threads`); its bot and that bot's Memory stay, and a deleted bot's thread is refused `thread_not_found`.
A new session is told, before its first ordinary message, the newest 20 other threads, one line each, cleaned of control characters and cut to 120 characters (D-04), and reads one with `hide thread read` when it needs it.

### Bots

PRD Hide Bot 2 (mission-124) makes Hide Bot one of many bots on a machine (D-06, D-09): each has a name, a face, an agent with its model and effort, a default project, words it always keeps in mind, a Memory switch and the selection its room's box holds.
They live in `~/.hide/state/desk/bots.json` (`hide_kit::layout::desk_bots_store`, `hide-core/src/desk/bots.rs`), beside the threads and outside `desk.json`, so an older Hide neither reads nor removes them, written by the thread store's one writer ahead of every thread file (`Tier::Base`), so no thread on disk names a bot the file does not hold; a file this build cannot read is left for the build that can, its bots the default one in memory, and no bot is made, changed or deleted meanwhile (`desk_bots_unreadable`).
The default bot, `hide`, comes first and cannot be deleted (B29, `desk_bot_default`); its box stays `desk.json`'s `selection`, which an older Hide reads too.
Its agent, model and effort are its record's, written together, and `desk.json`'s default agent is the copy an older Hide reads; Settings' default agent sets the three together, with no model or effort, and shows the record's (B8).
The copy has its own worker so other bots' file work can continue during a slow write.
The worker waits for the record and the copy target (`copy.copying` in `bots.json`) to reach disk before writing the copy.
Only a confirmed write advances the target and records what reached disk (`copy.copied`).
A write still running after ten seconds logs its age and the worker keeps waiting for that write.
So a start tells a write of this build that a stop cut short, at any of those writes and across two changes in a row, from a change an older Hide made: a copy this build wrote or was writing keeps the record and is written again, and a copy naming anything else, none included, takes the record to that agent with no model or effort (`Runtime::desk_bot_copy_matched`).
The first start of this build keeps the box's last pick as the default bot's own agent, model and effort together, so a post's one-off pick after it never becomes them; with no agent fixed at all, the bot has none of its own, the box keeps what it last picked, and a new bot starts on that pick (B8, B30).
A made bot's id is `b<n>` from a number that only grows, so a deleted bot's id never names another; at most 32 are live and 64 recorded with those being deleted (D-36, `desk_bots_full`); a name is 1 to 24 characters, the words at most 8 KiB and a model or effort 128 bytes (`desk_bot_value_long`), and a change whose list could pass the 2 MiB the file is read with is refused before it is kept (`desk_bots_large`).
Restoring the list drops and logs records with an id outside `hide` or `b` followed by a positive `u64` in decimal without leading zeros.
A make and a post sent again with their window's key (`intent`) answer the bot or thread the first one made, before or after a restart, and change nothing.
Before it commits a make's picture or a message's files, hided asks the core to admit the request (`check`, which a window never sends).
For a keyed make or a new thread, an existing result answers this check and needs no files committed again.
A reply's check returns the thread it will go to, and hided still commits the files and sends the reply.
hided runs such calls one at a time per key, from that check to the core's answer, and keeps the answer of one that committed its stages, a refusal with its kept files included, so the same call sent again, or at the same time from another window, waits for the first and gets its answer without its stages asked for again (`desk_thread_call::KeyedCalls`: at most 64 running and waiting, past which `desk_thread_unavailable`, and the newest 64 answers).
A restart of hided empties its staging folder, so a stage sent before it is `unknown_stage`, and the window uploads the files again and sends the same key; the core's record of a make or post key answers what it made, or the new files make it once.
A make or post the operator changes takes a new key.
A thread names its bot on its line and in its file (`bot`), and none is the default bot's, so every thread from before many bots is the default bot's with its number and no thread is written again (B30); a thread naming a bot the list does not hold is the default bot's.
An older Hide writes the index without each line's bot and without the index's `bots` mark; the next start of this build reads each line from the first made bot's first number on (`first_thread`) that names none back from its own file, which keeps it unless the older Hide wrote that file too, and a line whose file names none stays the default bot's (`thread_store::recover_bots`).
So a downgrade and an upgrade bring back every bot and every thread a made bot had before the downgrade untouched there, while a thread the older Hide made, or replied in and so wrote again, is the default bot's after.
A window makes, changes and deletes a bot with `desk_thread_call` (`bot_create`, `bot_edit`, `bot_delete`), answered to it alone with the refusal's code; a picture given as a face is a staged file hided commits into Desk's sent files (`hided/src/desk_thread_call.rs`), kept on the bot (`photo`, at most 1 MiB and a picture by its name), counted in use so hided's cap never removes it, read with `file_bytes` `sent`, and removed when it is replaced or the bot is deleted; with no face picked, every screen draws the one its name gives (`DeskBotLook::of_name`, the hash `web/src/bots.ts` reads an outside bot's face with).
The seats, the seat line, the conversation cap and the 1,000 threads are every bot's together (B27, D-36); `desk_threads` keeps the newest 50 rows of every bot and adds each bot's unread, turn, counts and whether older rows are left out (`bots`), and `list` with `bot` pages one bot's older rows.
The `@` menu lists each bot's newest 200 threads with their bot (`desk_mentions.threads`), so a room lists its own however many another bot has (B15), bounded by the 1,000 threads kept; a card names its thread's bot beside its thread (`bot`), and a View Hide Bot's agent opened names the thread whose seat opened it on its opener (`Opener::thread`, the one place a View gets its opener), which 한눈에's file carries with its bot (`thread`, `bot`, B47, B51).
A post goes on the agent, model and effort its bot's box picked, and the box then goes back to the bot's own (D-10, B8).
A made bot's sessions open in its folder, whatever its default project ([ADR 0068](0068-hide-bot-seat-hooks.md#the-folder-a-seat-works-in)), `~/.hide/state/desk/bots/<id>`, made on the seat's thread when it is not there.
The folder uses the `hide_kit::layout::DESK_BOTS_FOLDER` name followed by the validated bot id.
The default bot's sessions stay in Desk's own working folder, where its stored sessions load (D-17).
A new session's first message gets the bot's name (a made bot's), its default project unless the catalog no longer holds it (B9), its words, and what its Memory gives a session start, read on the seat's thread with Memory's own reader (`SeatMemory`, at most 2 seconds), the same for every agent (B25, B26).
A spawn a thread's session makes with no `--repo` starts in the newest registered project of this machine the operator's words in the thread name with `@`, else in its bot's default project, by the rule every spawn follows there: a Git project takes `--branch` and gets a worktree (`Runtime::desk_bot_place`, B9).
One worker changes what a bot keeps outside the runtime, off the lock, a bot at a time, each turn on what the bot wants when it runs (`runtime/desk/bot_files.rs`), started only once Desk's handle exists and given every bot at each start.
A made bot's folder is used only when it is its own: from Desk's folder as the machine spells it, the bots' folder and the bot's are each a folder of this account and no link, made owner-only name by name and nothing made below one that is refused (`desk::bots::bot_folder`); its Memory, its sessions' working folder and its delete all ask this one check.
Each bot's Memory switch uses the project of its own folder, including Desk's working folder for the default bot (B25), which every thread of the bot learns into wherever it works; the Memory a seat's hooks give is its default project's ([ADR 0068](0068-hide-bot-seat-hooks.md#the-folder-a-seat-works-in)).
Memory turns on only when the folder is its own and resolves to a project of that folder (else `memory_problem` `desk_bot_memory_not_own` on the bot).
The project it was turned on as is kept on the bot (`memory_project`) and on disk before Memory turns on, and turns on only if the bot still wants it, is not being deleted and kept that project once the write landed, so every later switch, delete and session read uses it even when the folder's ownership changes (`project_memory::switch_bot_memory`); a failure stands on the bot as `desk_bot_memory_failed` until a turn succeeds.
Hide Bot's folder is refused as a project of this machine by any spelling, its `.` and `..` read and its links followed, on Add a project and on a row's own registration (`workspace.create_bot_folder`, B31); another machine's folder of the same spelling is its own.
A delete is steps, each after the disk holds the one before, and survives a stop at any of them (B28): the record turns `deleting` with the threads it takes (with none when their numbers would pass the 2 MiB bound, the delete then finding them by the bot their lines name, so a bot can always be deleted), and at once leaves every list and takes no message; once that is on disk the threads' seats close and their lines leave in one index write, then their files; then its Memory by the project it was turned on as, only when the bot's own folder is still that project by its id and folder, so a record another build wrote never takes another folder's Memory; its folder, removed through an open handle on Desk's folder and the bots' folder, so a link swapped in at either name takes nothing outside Desk's folder, and left with a diagnostic when it is not the bot's own; its picture (only from Desk's sent files); and its record last.
A missing bot folder completes the folder step.
An ownership or link refusal logs the reason and lets the delete finish with the folder untouched.
A disappearing child, a permission error or another removal error leaves the bot marked for a retry.
A step that fails keeps the mark, and the next start goes on from what is on disk, never while the bots or the thread index cannot be read.
The sessions they started run on as the operator's by the rule a thread that left already follows (`Runtime::bot_work_kept`); `running` counts every live one, a mission's Conductor that one of them became and its workers among them.

### A thread's tab

Each bot has one reserved group in a checkout, and each of its threads one tab in it (operator decision 2026-12-04, ADR 0050, Agent groups): the thread's first session in that checkout makes its own tab the thread's tab, moved into the bot's group by membership alone, and every later session of the thread is split into that tab, halving its largest pane across its long side (down when the pane is less than twice as wide as tall), the newest of equal ones; the tab's size is the one a window last measured one of its panes at while in it, kept by the tab so a pane that moves carries none into another, and a tab no window measured reads as 160 by 44 (`runtime/desk/thread_tab.rs`, `desk_thread_place`).
The one step that moves a delegated child to its own tab (`relocate_delegated_child_panes`) places them, a session of a bot thread being its second target: it asks the engine for `PaneControlAction::MoveBeside` (the engine's `move_pane_beside`, which closes the emptied tab), for the sessions the ledger's record of what each thread started names (`HideStarted::bot_work`), never the sidebar rows, which come as each agent is read, taken in the order the thread started them (its line's `spawned`), whether each is registered yet or still owed its registration, so the first started is the one whose tab becomes the thread's when several are found at once, as after an update or a restart.
A join is one geometry operation of the tab it leaves and of the thread's tab (`JoinHold`, in `geometry_in_flight`): it is asked only while neither tab's line is busy, no close of either is on its way and neither is zoomed, which the engine moves nothing into or out of, and the layout that ends any of them asks it, and from the ask both tabs hold every split, zoom or close behind it, and a whole-tab close of either is refused, until a layout shows the pane in the thread's tab; the engine's answer, or its loss, asks for a fresh topology read, and the layout that read brings ends the join wherever the pane is, so a lost answer is never sent twice and never lets a close capture the tab without the pane.
A refused join lets both tabs go at once, and that session alone is asked again 5 seconds after the refusal, however late it came, by the operation tick when nothing else moves (`tick_relocation_retries`), and not before; a session whose thread tab's layout is not read yet waits for nothing but the frame that brings it.
Hide records on the session's job mark (`JobMark::bot_placed`) as it places it, with the move into its group, the tab's adoption, or the layout that shows a join landed, never with the ask, so a later move of it anywhere, another bot's group too, is the operator's and stays.
A closed thread tab is forgotten, so the thread's next session makes its tab again; a session the operator moved out of the bot's group stays where they put it, a Conductor a thread started is placed in that thread's tab as the thread's other sessions are, by the spawn the thread made for it, who started it and never its name (`Runtime::bot_starts`, the handoff's `BotWork::intent`; operator decision 2026-12-05, mission-132 final.html ⑤), while it stays the operator's own (D-39, `bot_work_kept` lays no thread on it), and a session on a connected device stays in its own tab (`docs/INSTALL.md`, What each system supports).
The one shared group of an older Hide is read as the default bot's, and each session in it of another bot moves, by membership, into its own bot's group, the first of each thread becoming the thread's tab, while each later session of a thread, whichever bot's, joins that tab as a new session would; nothing an older Hide placed counts as placed by this one.
A thread tab carries its thread's title from the thread index (`AgentGroupThreadSnapshot::title`), so a tab names its thread however many newer threads pushed it out of the rows.
The sessions in a bot group's tabs, a thread tab's or one the operator moved there, are drawn in its checkout's sidebar tree under the tab and nowhere else among the operator's lists (`docs/status-model/ownership.md`).

### The old room on `main` until the screen lands

`transition.rs` kept the room before threads working on `main` until the screen landed: the old room was the newest thread's conversation, its box's message a reply to it or a new thread, and the old `desk`, `desk_live` fields that thread's.
The screen's change deleted it with the old one-conversation fields and `desk_send`; every window now reads threads.

## Consequences

Up to eight agent processes run at once, each under its own grant, so what Hide Bot holds is bounded by each process's cap, the seat cap and the memory total together.
A downgrade hides the threads and reads `desk.json` as it was before the move; an upgrade brings them back.
A downgrade below many bots shows every thread as Hide Bot's; an upgrade gives a made bot back the threads the older Hide did not write again ([Bots](#bots)).
The diagnostic log names threads and seats by number and never carries a post's words (D-23).
ADR 0032's statements of one process and one conversation point here.
