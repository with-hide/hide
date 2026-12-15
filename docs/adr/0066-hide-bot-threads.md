# 0066. Hide Bot threads and seats

- Status: Accepted
- Date: 2026-12-02
- Code: `hided/src/demand.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/desk/thread_store/`, `hide-core/src/desk/bots.rs`, `hide-core/src/desk/bots/`, `hide-core/src/runtime/desk/bots.rs`, `hide-core/src/runtime/desk/bots/`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/overview.rs`, `hide-core/src/runtime/desk/thread_call/moved.rs`, `hide-core/src/runtime/desk/seats.rs`, `hide-platform/src/memory.rs`, `hide-core/src/runtime/desk/preload.rs`, `hide-core/src/runtime/desk/seat.rs`, `hide-core/src/runtime/desk/worker.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/thread_end.rs`, `hide-core/src/runtime/desk/parent.rs`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/thread_tab.rs`, `hide-core/src/runtime/desk/opens.rs`, `hided/src/thread_cli.rs`, `hided/src/desk_thread_call.rs`

## Context

Desk ([ADR 0032](0032-desk.md)) is one room with one conversation and one agent process: the core keeps the conversation, its waiting messages and its approval cards, and one worker owns the process.
Every message the operator sends goes into that one conversation, so a quick question waits behind a long job, and an answer about one task reads in the middle of another.
PRD hide-bot-threads (mission-122) renames Desk to Hide Bot and makes every post its own thread with its own agent conversation (D-02, D-03), which reverses ADR 0032's one conversation and one process.
This record holds the core side: the store, the seat a thread runs in, the one place that decides what goes next, a thread's state, and how threads are read; ADR 0032 still owns the agent boundary (`hide-desk`), the approval cards, the commands, the adapters and the switch in Settings › 봇.

## Decision

### The room conversation

The first message creates a thread named for the bot with `source: conversation`.
It lasts until the bot is deleted.
Send to that source to continue, or use `start: "new"` to place a message and open a thread together.
A window or phone post without either field also opens a thread.
A draft sends `start: {conversation, item}` and an intent with its first words.
Only a message or reply in that bot's conversation qualifies.
Retries return the same thread.
Its `origin` records the item, opener and request location.
Shortcuts and [work the bot opens or requests](../delivery/identities-and-views.md#delegating-from-the-conversation) return a result to the conversation.
Drafts and automation runs finish in the thread.
Pages link items to threads, which can quote a start even after it moves to a part.
Every adapter gets the latest 64 KiB of text through that message in placement order, with a read command if cut.
A draft omits previews that could reveal later words.
A session opened while typing gets this handover with its first prompt.
If the agent signs out, is disabled or goes missing, the operator can choose another ready agent for that conversation or thread alone.
This marks the switch like a profile change and carries the text and queue.
An empty `continue_with` send resumes waiting work once per intent.
New words go behind it.
Agent and profile defaults govern new threads, while a compatible model and effort follow the bot.
The conversation's guide digest includes the bot's words, default project and enabled Memory.
A turn records the guide it used, so even mid-turn edits reach the next ordinary prompt on a running session.
A question card, permission or [blocked work](../status-model/ownership.md#work-a-hide-bot-thread-keeps) calls the operator from the conversation.
The bot's unread dot and mark-all-read include it, as does weekly cost, outside thread counts.

### Threads on disk

A thread is a number, its first post, its conversation and its waiting messages, and it keeps the agent it started with until an explicit choice on a blocked thread (D-10).
Its line keeps who opened it (`opener`), the operator, a connection, a bot or an automation with its id, name and day then, whose thread is titled `<name> · <MM-DD>` with its task as the first post and is named by the automation in the room, the thread and the phone (PRD bot-automation D-16, B9, [ADR 0031, Bot automations](0031-automations.md#bot-automations)).
They live in `~/.hide/state/desk/threads/` (`hide_kit::layout::desk_threads_dir`), beside `desk.json` and outside it, so an older Hide neither reads nor removes them (B44).
`index.json` holds the next number, the mark of the move from `desk.json`, and one line per thread (`ThreadLine`), which carries every fact the thread's state, counts and unread are read from: the stop cause, a paused line, its agent session, Hide AI's verdict, the reply the operator last read, the last reply, and the sessions it started (at most 64, D-28), each with the session identity its row last ran once a row was seen.
The line takes its preview and optional reply time from that same last reply, with a separate time for the thread's latest activity.
`<n>.json` holds a thread's body and is read only while the thread has work or a window or the command line asks for it.
One save thread (`LatestFiles`) writes them off the lock, keeping only each file's newest value, by tier rather than by when they were handed: every body waiting is written before the index, and each removal after the index that dropped its line.
So however a body handed again was folded into the one that waited, the index on disk never counts on a body that is not.
A write that fails, or a save thread that cannot start, stops the line there and drops nothing: what waits is tried again, in the same tiers, at the next save, and a wait on it is refused meanwhile.
The agent's question to the operator (`hide thread ask`) lives whole on its thread's line, and the agent is told it asked only once the index holding it is on disk, so a question a stop cut before then is one its agent asks again (`desk_ask_unsaved`); an answer is written in the body with the newest card answered (`settled_ask`, which only grows) before the index lets the question go, and each read of a body settles the two (`ThreadLine::settle_ask`): a card the body lost is made again from the line, an answered question waits no more, and a card no index ever held is closed.
No file is written past the cap its read takes (16 MiB for the index, 8 MiB for a body), so the file before it stays and a start never meets one it refuses.
If a body disappears, a thread without parts is rebuilt from its line's first post and open question, with no queued work (`desk.thread_body_lost`).
A thread with parts recovers the full first post, reserved cards, part positions and last allocated id from one reduced body in `<n>.parts/recovery.json` (same 8 MiB ceiling).
The missing live tail becomes a gap and the queue is cleared.
If the recovery file is also missing or unreadable, the read fails without reusing any old part numbers.
An unreadable body is always left in place.
Numbers only grow and a removed number is never used again (D-17).
Past 1,000 threads the oldest without work goes, leaving its starting message in place.
The room and hotkey conversations survive every sweep (D-18).
The live tail keeps up to 500 items plus up to 2,048 child-session ends, 2 MiB of text, 1,000 tool lines and 1 MiB of those lines.
Past any bound, whole older items move in placement order to numbered JSON files in `<n>.parts/` (`hide-core/src/desk/thread_store/archive.rs`).
Each part holds up to 100 items and targets 512 KiB of text and tool lines, always taking a whole item, with an 8 MiB hard limit on both write and read.
Messages, replies, letters, child ends, questions and answers keep their ids and their stored content.
The existing one-line and per-turn limits in [ADR 0032](0032-desk.md) can shorten tool output before storage.
Moving to a part cuts no further lines.
An open question or approval stays in the body with its position reserved until it settles.
The old dropped count records only losses from earlier versions.

The same writer durably writes parts, id maps and the reduced body before replacing the body.
Once a thread has parts, each body save compares the recovery file and adds one durable replacement when its contents change, including when a new id is assigned.
It preserves any different unpublished part and any damaged map or recovery file beside the original path with an `.unreadable-<time>` suffix and logs the move.
Each such incident keeps at most one extra file per affected path.
Retrying identical bytes adds none, and the folder goes with its thread.
Each map covers 512 consecutive ids, at most 32 KiB, with a second copy so a failed map read still has a route to the item.
A save rebuilds a damaged page from its peer.
If both are unreadable, that page starts again with the new ids, so old ids in it can no longer locate an item directly.
The body's count commits the contiguous range of part numbers, except the reserved positions it names.
A stop before that replacement leaves the previous body authoritative, so uncommitted files do not appear twice.
Pending items remain readable in memory through failed writes and coalesced saves until the owning body is committed.
An archived question, including one replaced by a newer question, cannot be restored a second time from a stale index.
At 32 pending batches a thread refuses new messages and questions and holds queued work while already admitted work can finish.
The next save retries through the same failure path.
Part files grow with the history, without space-based eviction.
Deleting the thread, including by bot deletion or sweep, removes the folder after the index commit.
Startup removes unreferenced folders too.
Copy the entire stopped store, including these folders, for backup or restore.

Bodies without parts retain schema 1.
The first part changes only that body's schema to 2.
A schema-1 reader can list its row but refuses to open or replace that body and ignores the parts directory.
Use a current build for changes, including removal, since deleting a row on an old build can orphan its history.

The room uses a reserved read address from 2^52 and `room-<n>` filenames so an older build can allocate posts and sweep files safely.
`rooms.json` keeps the lines and links an older build cannot retain, written after bodies and before the post index by the same writer.
On restore, `thread_store/rooms.rs` joins these into one index, keeps the original index as `posts.before-rooms.json` and reserves destination item ids before copying unlinked posts.
Restart resumes at the first missing item, including posts made on a downgrade.
Every post has a link, including a hotkey conversation whose source an older host can omit.
The last published next number distinguishes a removed link from a number an older host could still allocate after an interrupted write.
A post removed during the move leaves its reserved id empty.
Even a lost tail cannot give a new message a surviving link's id.
If the entire link file was lost, a surviving conversation with messages is adopted without replaying the old posts or guessing their origins.
A shortcut keeps its intent on the placed message so a retry after the body write can complete the link.
An unreadable or missing old post contributes its saved title and keeps its original file if present.
An unreadable room retains its file and pending placements until the next start after repair.
Its sends, direct posts and drafts refuse with `desk_conversation_unreadable`.
Existing threads and other bots continue.
The link also says whether the post was itself the starting message.
A thread quotes the item at that address in the conversation, so a reply saved by an older host cannot replace the quotation with the thread's first request.
The existing thread keeps its work and session.
Connections, named programs and hotkey talk stay outside.
An older terminal post without a `--from` label has the same stored author as an operator post and moves with it.
New terminal posts carry their own source and stay outside.
The first new turn starts the room session.

### The move from one conversation

The first start of this build moves `desk.json`'s conversation and waiting messages into thread 1, titled `이전 대화`, run by Desk's chosen agent, else the last that answered, else the first default (D-17).
Before it writes, it keeps `desk.json` as it was once, owner-only, in `desk.json.pre-threads.bak`, and the index marks the move, so a second start, or a start after the process ended between two of the move's writes, moves nothing again (B43).
`desk.json` stays readable by an older Hide: its settings are kept and every field this build adds may be absent.

### Seats

A seat is one agent process a thread sits in (D-06), and the seat line is the threads waiting for one (D-09).
The ordinary seat line shares a cap and a memory total.
A room conversation opens above both, counts toward neither and sleeps as usual.
A thread conducting a planning or running mission keeps its seat under both limits.
When owed work, it takes the first available seat ahead of the line, opening another even above either limit.
After a process exit or restart, the next event reopens the seat and loads the session.
The cap is a setting from 1 to 1,000, or none for no limit, the default (`threads_cap`, D-07, mission-135), and `seats.rs` holds the rules that grant, take, close and count seats, for any cap or none: a seat opens when a thread or a box needs one and none is empty (`Seats::opened`), so with no limit every thread that has a message may run its own agent at once, and only the memory total below holds them back.
`desk.json` keeps it as `threads_limit` (`"none"` or the number) and writes `threads_cap` 1..8 and `cap` 8 beside it for an older Hide, which requires both: no limit and a number past eight are written as 8, its most; a store without `threads_limit` reads `threads_cap` 8 as no limit and a smaller one as that number (`settings_file` in `hide-core/src/model/desk.rs`).
A thread waiting in line takes an empty seat while fewer seats than the cap hold a thread and the seats hold no more than the memory total, else a seat a box opened ahead of a post, then the one whose thread rested longest, never one that is busy (a turn runs, a card waits, a refusal is still to be told) or whose thread still has runnable messages (D-08).
A seat that takes another thread ends its process first (`idle_taken`), and the thread that gave it up loads its stored session on its next message (`session/load`); no session is deleted.
The thread that takes it starts on a closed host, so its session is told of the other threads and carries its conversation as a new one does.
A process runs in its thread's profile, resolved as a pane's start resolves one ([ADR 0019, A bot's seat](0019-agent-profiles-and-accounts.md#a-bots-seat)); a thread switched to another profile ends the process in the old one before its next turn.
The turn, the waiting cards, the refusal still to tell the agent, and a session not yet told the guide belong to the seat and leave with its process.
A thread's own facts stay on its line and outlive any seat: a stop (`Process`, `SignIn`, `Failed`, kept in the index), a paused line, its session, its verdict and what was read.

A conversation, a thread reply and a new post each prepare one process while the operator writes (mission-132, `preload.rs`).
Opening and keeping it use the same bot brief (`desk_box_bot` in `threads.rs`), including the instructions specific to the conversation.
A window tells the daemon when a thread's reply box or a bot's post box starts and stops holding words (`desk_typing`); the daemon keeps each connection's boxes, at most 16, and tells the core every box some connection writes in, the 16 started last (`BoxDemand` in `hided/src/demand.rs`), so a window that closes, reloads or loses its connection lets go of its boxes as it lets go of the thread it shows, and two windows in one box hold it until both stop.
The core keeps that set and nothing per window (`Writing`); a thread box's body, which a saved idle thread holds on disk alone, is read off the lock when the set names it (`desk_event_threads` in `hide-core/src/handle.rs`) and stays in memory while its box is written in.
The fit at the end of `desk_dispatch` opens a process in an empty seat for each such box whose message would need a new seat (`SeatOrder::Open`), while its agent is ready and signed in and its thread is not stopped, held, in the line or unread from disk: a thread's box opens that thread's session as its next message would, and a bot's box a new session in the bot's pick, folder and profile with no thread yet; the box reads `준비 중` until it opened (`desk_live.opening`).
It takes an empty seat only while another stays empty for a message sent meanwhile, no thread waits in the line and the seats hold less than the memory total, and it closes no other seat (engineering principle 15); a seat it opened is the first given up, before any thread's, when a waiting thread needs a seat or the cap or the memory total is passed.
The message the box sends takes that seat before the fit runs (`desk_preload_sent`): a reply as its thread's, and a new post as its new thread's while the post kept the pick the box opened with, which follows the current model and effort the session tells as the box's pick does (`desk_preloads_taught`), else the seat closes and the post opens its own; a message sent before the process opened waits in it and goes once it opened.
One step owns every seat a box opened and closes it on each way the box is left (`desk_preloads_settle`, at the head of the fit, and `desk_preloads_refit` after a bot's edit, engineering principle 14): the box cleared or left, or its window gone (`abandoned`); the process it would open now another (`changed`, then opened again as it would now): its thread's profile switched, its bot's pick moved, or its bot edited (its brief, folder or Memory, compared with what the open was told); its thread or bot deleted (`thread_deleted`, `bot_deleted`); Hide Bot off (`labs_off`); and the app's end with the worker's.
A thread's model or effort switched while its process opens reaches that process in order (`SetChoice`), as an ordinary seat's does, and opens nothing more.
An open that fails, or a process that ends before its message, is logged (`desk.preload_failed`, `desk.open_failed` with `preloaded`); its box opens nothing again until the windows let it go and write in it anew, as a box a message was sent from; its thread is not stopped, and its message opens a process as any other does.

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
The seats together may hold half the machine's memory (`max_seats_rss_bytes`, read once through `hide_platform::memory::total`, mission-135), 8 GiB where the system does not say how much it has: past it no empty seat is granted, so a thread that wants one waits in line.
The fit step at the head of `desk_dispatch` is the one place a seat closes for the cap or the memory: while more seats hold a thread than the cap (`cap_lowered`, B27), or the seats hold more than that total (`memory_total`, B28), the seat a box opened ahead of a post closes first, then the quietest seat that is not busy, then the next while still past.
A busy seat never closes there, and since the fit runs after every report, it closes once its work ends.
A closed seat's thread gives the seat up without a stop and loads its session on its next message.
A seat that rests past the session sleep setting (`agent_sleep_after_hours`: 12 h by default, 1 to 24 h, or off) closes at the minute decision that puts sessions to sleep (`slept`, `desk_sleep_seats`), unless it is busy, its thread can go or its box is written in; with the setting off no seat closes for rest.
Rest counts from the end of the seat's last turn, or from the open a box asked for.
Hide Bot off closes every seat that holds a thread or a box's open (`labs_off`), its turn cancelled and its cards closed; the threads, their waiting messages and the seat line stay, and on starts them again (D-19).
The log names each step by seat and thread (D-23): `desk.preload_started`, `desk.seat_started` (`preloaded` when a box opened it), `desk.seat_wait`, and `desk.seat_closed` with its reason, which for a process that ended on its own is its end (`crashed`, `cap_crossed`).

### One place decides what goes next

`desk_dispatch` runs after every event and every report and is the only start path (D-09).
A refusal due to its agent goes first, in its own seat; then for each thread that can go (`ThreadLine::can_go`, the one predicate the wanting list, a seat's keep and the waiting state read), oldest in the seat line first, its next message goes once nothing stands before it: no turn or refusal in its seat, its agent ready and Hide Bot on.
A thread can go while it is not held (a `Process` or `SignIn` stop) and has a message marked `once`, or waiting messages on a line that is not paused.
A reply releases a process hold.
While its agent is unavailable, a conversation message or a reply waits in the same bounded queue.
A sign-in hold ends when that account reports a checked sign-in, a message succeeds in the same account or the operator restarts a thread on that account (`desk_signed_in`, B35).
A session opening alone proves nothing, since an agent can ask for sign-in only on its first prompt (mission-130 login-loop).
A different agent chosen for one blocked thread releases that thread alone.
A reply to a paused thread, and `보내기` on one of its stopped messages, mark that message `once`: it goes ahead of the line alone, in a seat it has or the next one free, and the rest stay stopped; `보내기` is refused while the thread's own turn runs (PRD desk-queue B16).
Each kind has its own cap of eight, so a full stopped line never refuses the reply that would go, and the check hided makes before committing files reads the same rule.
A thread in a seat starts it there; one without takes a free or quiet seat, or stands in the line, where it reads `대기 중 · n번째`, and leaves the line once it can no longer go.
A new post waits with at most eight others, a ninth refused (`desk_posts_full`) with its words and files left in the box, and a waiting post can be taken back with its files held ten minutes for the next message (`DESK_KEPT_MS`), at most eight such holds.
A send refused after hided committed its staged files (another window filled the line between the check and the send) holds those files the same way and names them in the refusal (`kept`).
A held file leaves its hold only once the message that names it is taken, so a refused send leaves it for the next.

### A turn the agent starts on its own

An agent can start a turn with no prompt of Hide's open: Claude Code and Grok wake themselves when a background command, subagent or monitor they did not wait on ends, and answer, as they do in a terminal.
ACP v1 answers no prompt for such a turn, but the adapter still sends its calls and words on the session after the answer to the last prompt, which Desk dropped until 2026-12-07: thread #41's bot said it would report when its search ended, woke and answered, and the operator saw only the end line and asked again.
The seat's runner reads them ([Desk](0032-desk.md), `hide_desk::session::TurnReader`): words, a thought or a tool call announced while no turn runs, after the session opened, begin a turn the agent started on its own, while a load's replay and an earlier call's late status are no new work.
The runner takes the turn's tag from the counter the runtime takes a message's from, so no two turns share one, and tells it (`SeatReport::OwnTurn`); the core takes it as the seat's turn (`desk_own_turn`) while the seat holds that process, a thread and no other turn.
From there it is a turn like a message's: the thread reads thinking, its words and calls are the live reply, a message sent meanwhile waits in the thread's line until it ends, ■ stops it, and its end leaves the bot's reply, which Hide AI reads and the thread holds unread.
It answers no message, so it tells the agent no guide and proves no sign-in, and one that ends done without closing words leaves no reply, as a wake of Hide's does.
Its end is the adapter's own message, read as data from its pin (`AdapterId::own_turn_end`): claude-agent-acp 0.99.1 ends the cycle at its result, whose `usage_update` alone carries the session's `cost`, and Grok sends `_x.ai/session_notification` `turn_completed`; ■ ends it at once, since no prompt will, and so does the process's end.
A message the core handed over before it learned of the turn still goes, and its prompt takes the turn over, as the agent folds it into the work under way.
Desk declares no JetBrains AIR capability: claude-agent-acp's `asyncTasks` announces such a turn and its end, but declaring it makes Desk an AIR client, whose tool calls lose the upstream fields every other turn's lines are read from (`rawOutput`, `_meta.claudeCode`), measured on 2026-12-07.
An adapter that tells no such end sends no such turn, and what it sends while no turn runs belongs to none and is logged once per process (`desk.unprompted_work`): codex-acp 2.5.0 and omp 18.7.0 leave a background end for the next prompt, Antigravity keeps its prompt open until its background command ends and answers inside that turn, and Pi runs none (measured on 2026-12-07).
Check: `a_turn_the_agent_starts_on_its_own_is_its_thread_s_reply_and_holds_the_next_message` (`seat.rs`), `work_the_agent_does_with_no_prompt_is_a_turn_of_its_own_until_its_end` and `only_an_adapter_that_tells_the_end_begins_a_turn_of_the_agent_s_own` (`hide-desk/src/session.rs`).

### A thread's state

The core decides one state per thread, read by every window and `hide thread list` alike (D-11), in this order: asking (a waiting card, a reply Hide AI read as a question, or a question of a session the thread started), thinking (its seat starts or writes), waiting in line, stopped, working (a session it started is working, starting, waiting, or open on a device that is not connected), done.
Hide AI reads a thread as one conversation of the label pipeline, as it reads a session ([0021, Hide Bot threads](0021-agent-labels.md#hide-bot-threads)): the desk tells this core's label worker when a thread's turn starts (`desk_start_turn`) and ends (`finish_turn`), and the worker judges the turn's start and end from the thread's items, off the lock.
What a judgment says comes back to the desk (`Runtime::desk_thread_labels`): the conversation's goal, which the thread's index line keeps as its title (`ai_title`) and its row, its `@` entry, its 내 차례 line, its tab and the phone show while Hide AI's summaries are on, a thread an automation posted keeping its name and day; the turn start's line, the row's `working_line` while that turn runs, in memory only; and at the turn's end the reply's one line and whether it ends on a question, which stays on the index line while the reply is still its last.
Before the first judgment, with Hide AI off and for a thread no turn ran in since the update, the row is titled by its first post's first line as before (`thread_store::post_title`), and the first post stays the row's `text`, which the title's hover shows and the searches match.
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
A thread that holds a reply no window has read, asks nothing and has nothing at work contributes one line to `desk_threads.reads` and `agent_scope.desk_reads`, counted in Done as a session's finished turn (mission-132 bot-reads); no phone frame carries it yet.
The core keeps a card, a native prompt or an unanswered request ahead of a read question, and an unread thread verdict also takes precedence over a read child question.
For a session question Hide AI read, the thread's turn-end judgment names the specific child question its reply put to the operator and quotes the words that conveyed it.
The core checks the quote against the completed reply and records its item for that question alone.
It judges the handed questions in that one turn end, every one of them, each with a line of its own in the answer beside the turn's own lines (`relay_children`), using the whole stored reply with the same masking as the summary context; they are at most one for each of the thread's sessions that asks on its own screen, so the thread's sessions bound them, as the batches of the path before did.
A silent turn or a reply about another question leaves it unread.
Once the operator reads the associated item and nothing else calls them, the core puts the ask in `desk_threads.resting` for the desktop task list and sends the dimmed mark as `mark_read` to both clients.

### Reading threads

A row carries the first post's first three files with the count of all of them, kept on the index line when the post is made, so the list draws them without a body.
It carries the registered projects the thread worked in, each once in the order they were recorded (`projects`, PRD Hide Bot 2 D-14, B10; operator decision 2026-12-04), one record on its index line (`ThreadLine::projects`) that every reader reads: its bot's start folder when it is posted, while that is a registered project of this machine (`desk_bot_working`, the rule a spawn's place follows), so a bot whose project left Hide starts its threads in none; the registered project a session it started went to, read from the session's card in the same pass that reads what it does once the session left the seat line, so one cancelled while it waited went nowhere; and the project whose checkout holds a file, or an HTML file as its page, the thread's bot opened on its desk (`desk_commit_open`), never a web address and never a press of the operator's.
Nothing takes a project off the record until the line holds `MAX_THREAD_PROJECTS` (64, the sessions an older line could hold a project on): a later change of the bot's project leaves the threads before it, and a project removed from Hide, whose card then names none, stays recorded under the name it had, which the window draws dimmed.
Whether a recorded project is gone is judged in one place (`GoneProjects`), what the catalog lists taken again whenever a publish carries a catalog that moved and before a line full at the cap decides by it (one look-up per catalog project, no allocation when nothing moved), so only a record at the cap reads the catalog and a row's `projects[].gone`, its catalog name, 개요's parts and a bot's start folder all agree. At the cap a new project takes the place of the oldest one Hide knows is gone (this machine's, no longer in its catalog; a device's never, its list being away while it is), else it is not recorded, and the line keeps `projects_cut` from then on; a line read with more keeps every one.
An index an older build wrote kept a session's project on its spawned entry (`ThreadSpawned::project`); a start reads those into the line's record in the order the sessions started, through the one `record_project` and its cap, and the next write leaves them out, so an older Hide reads no project on a thread this build saved.
The snapshot section `desk_threads` carries the newest 50 rows, the older live rows, the counts, the active and resting asks and a sweep mark; hotkey conversations ride in `sources` and the room in `bots[].conversation`, outside the post rows and `list` ([ask-window.md](../ui-behavior/ask-window.md#where-it-shows)).
Above 200 older live rows, it drops the oldest rows with only an unread reply or a question first and keeps every row with work in progress.
A body never rides the snapshot.
Each active or resting ask carries its desktop menu's reply count, unread flag and running-session count even when the full row was cut; the first post is fetched through the existing page call when copied from such a menu.
A window reads a body with the call `desk_thread_call` (`read`, `list`, `send`, `cancel`, `delete`), answered by `desk_thread_result` to the asking window only, a page of at most 100 items and 256 KiB, its head (the first post) never repeated among them and never counted in the cut, so `more` says only that an older reply is left out.
`hide thread list [--limit <n>]` (20 by default, at most 100, `conversation` first, then newest posts) and `hide thread read <n> [--before <item> | --after <item>]` (the first post, then a chronological page up to 64 KiB) are scoped requests answered from the same pages, allowed and refused exactly as `hide session` is, a limit outside 1 to 100 or thread 0 refused `invalid_request` rather than shortened (D-05).
A read names a chip by its name, never its hidden form, and carries no guide.
The single owner keeps the requested body resident until it finishes the answer, even if a report would normally evict it during an unlocked file read.
An actual deletion still wins.
Pages follow placement across the live tail and at most six ranges per call, by `before` going back and `after` going forward, allowing one whole item even past a page's byte budget.
A wait on a live item can keep waiting without making a page.
A poll anchored farther back copies the bounded body and pending references under the runtime lock, then reads up to two 32 KiB maps and six 8 MiB ranges outside it.
A find reads one part at a time off the runtime lock, checking cancellation between parts and keeping the newest 1,000 hits plus one to detect overflow.
A rare word can cost a scan of every part, including tool lines, though only the words of posts and replies are searched.
An item of an unknown kind is skipped with the same diagnostic as in a live body.
A part with no readable item is a gap.
A `through` read starts at the hit and reports `newer` when the next page continues from its last item.
An unreadable, missing or incomplete part yields a logged `history_gap` notice with its own paging id and leaves the other parts readable.
The read mark cannot advance into future replies even when an older phone reports that id as the newest item.
A forward relay or phone page keeps the earliest items that fit, a backward page the latest, so its cursor crosses no omitted items.
An outside connection ([ADR 0023](0023-bots.md)) talks with Hide Bot through the same calls on the `thread` frame of its own credential (`hided/src/desk_talk.rs`, the core's `runtime/desk/connections.rs`, PRD external-connections D-15, D-19, D-26 to D-31): `bots` lists the bots it may talk with, `list` takes a `bot`, `read` takes `after` (the items placed after one, in the order they stand, `newer` when more wait, so the next read on from the last of them misses none; a message keeps the number it was taken with from the line into the conversation, the number `send` and `reply` answered and a retry with its `intent` answers again, so a number names an item and never says where it stands: one still waiting in the line has nothing after it yet, a wait on it ending only on a reply placed after it, and one the thread no longer holds is refused `item_not_found`) and `wait`, `send` posts to a `bot` and `reply` answers a thread that connection opened, each with its words, up to eight absolute paths of files on the connection's machine, staged as the window's files are, and an `intent`; a bot connection is held to its own bot ([ADR 0023](0023-bots.md#bots)).
Each post, queued reply and question answer keeps its writer (`deskThreadOpener`), the first post's being the thread's opener.
A plain operator is implicit on a message. A local program adds `from` to that same operator kind, so older readers still show the operator.
The phone's row, messages and queue carry the optional `from` or `connection` name, and question answers keep their author.
A retry with the same writer and `intent` returns the first item (`DeskThreadSent::item`).
A read with `wait` holds until the thread's state ends the wait, checked in this order: Hide Bot switched off, its bot deleted, an approval card waiting, a question waiting, the thread stopped, a reply newer than `after`, or the connection gone, and otherwise ten minutes (`DESK_WAIT_MS`); the page names why (`ended`), and the daemon re-reads at most every 250 ms on the core's notifications, off the lock.
A reply carries the files Hide Bot's agent opened in its turn (`hide file open`), the newest eight, each once, as its machine, checkout and path (`DeskReplyFile`); a connection's read hands each as a path of this machine, a device's copied whole into Hide Bot's files first (at most the message size cap) and the same unchanged file read again answered with that copy after one range (at most 64 copies remembered), or the reason it could not be (`device_unavailable`, `too_large`, `device_file_changed`, `device_file_unavailable`).
A row also counts its sessions that still run (`running`, `Runtime::desk_running_by_thread`), the one count its bot's card sums.
`delete` (a row's `스레드 지우기…`, operator 2026-12-03) takes one thread out through the step a bot's delete takes its threads by (`desk_threads_leave` in `hide-core/src/runtime/desk/bots.rs`): a turn under way stops, its seat closes (`thread_deleted`), its line leaves in one index write and its file follows, so its sessions are the operator's from the next read of the rows (`bot_work_kept`) and their registrations end at the next ledger install (`desk_end_left_threads`); its bot and that bot's Memory stay, and a deleted bot's thread is refused `thread_not_found`. With `end_sessions` (`세션도 끝내기`, #3784) the same event also ends the sessions the thread started itself and still keeps (`bot_work_kept`), the direct children its row's `ending` lists, each as `hide agent end` ends one, as the thread, run by the call's answer off the lock (`DeskThreadAnswer::settle`, `hide-core/src/runtime/desk/thread_end.rs`); a session that did not end answers `desk_thread_sessions_not_ended` and stays pending, the same delete ends it again and `스레드만 지우기` lets it run on: the thread has left by then, so its identity may end exactly those registrations and nothing else (`desk_left_thread_ends_its_session`, beside `desk_left_thread_ends_itself`), and its own registration's end waits until none is pending, since a parent ended first would be refused `parent_authority_required`.
Except for a draft, a new session is told, before its first ordinary message, the newest 20 other threads, one line each, cleaned of control characters and cut to 120 characters (D-04), and reads one with `hide thread read` when it needs it.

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
`desk_thread_call` `threads` reads one bot's threads the one that moved last first, 50 a page, those started in Hide (`room`) or written from outside (`outside`), of one project, or those `find` names (`hide-core/src/runtime/desk/thread_call/moved.rs`; contract in `contracts/hided-ws.schema.json`, `deskThreadsRead`).
Its `find` judges a title, a number, a first post and the line under a title from the index, under the lock, and reads the record of a thread the index cannot answer for after it, on the asking call's own thread, so a find holds up no other work: at most 48 files or 16 MiB a call, older parts included, after which the answer names where to go on (`next`, inside a long thread too) and the window asks again only while it still wants the same words.
Each bot's `listed` counts what `room` reads, `outside` names each place outside talk came from with its count, and `parts` counts what each project's filter lists, so every number a screen draws is the length of the list behind it.
The `@` menu lists each bot's newest 200 threads with their bot (`desk_mentions.threads`), so a room lists its own however many another bot has (B15), bounded by the 1,000 threads kept; a card names its thread's bot beside its thread (`bot`), and a View Hide Bot's agent opened names the thread whose seat opened it on its opener (`Opener::thread`, the one place a View gets its opener), which 한눈에's file carries with its bot (`thread`, `bot`, B47, B51).
A post goes on the agent, model and effort its bot's box picked, and the box then goes back to the bot's own (D-10, B8); a source message (`source`, the small window's) goes on the bot's own and leaves the box's pick and its preloaded seat to the box.
A made bot's sessions open in its folder, whatever its default project ([ADR 0068](0068-hide-bot-seat-hooks.md#the-folder-a-seat-works-in)), `~/.hide/state/desk/bots/<id>`, made on the seat's thread when it is not there.
The folder uses the `hide_kit::layout::DESK_BOTS_FOLDER` name followed by the validated bot id.
The default bot's sessions stay in Desk's own working folder, where its stored sessions load (D-17).
A new session's first message gets the bot's name (a made bot's), its default project unless the catalog no longer holds it (B9), its words, and what its Memory gives a session start, read on the seat's thread with Memory's own reader (`SeatMemory`, at most 2 seconds), the same for every agent (B25, B26); its index names each card by the bot (`b3:m12`, `HookRequest::card_owner`), since the project's cards the seat's hooks give keep the same bare numbers ([ADR 0068](0068-hide-bot-seat-hooks.md#a-seat-is-a-hook-caller)).
That message is the operator's turn to every reader of the session's file, which takes a Memory receipt only from context the agent's own hook injected, so the seat hands the receipt its Memory signed for the new session to the thread a pane's receipts are recorded on once the message is in the session (`SeatReport::MemoryGiven`), named at the session's start as an agent's own session-start index is: the cards it lists were given to that session, for their age, for a repetition the session's analysis judges, and for the session's stale report, which an index line alone refuses as for any index.
Outside a mission, a start without `--repo` uses a registered project named with `@` in the latest message, else the bot's default project (`Runtime::desk_bot_place`, B9).
For a mission the thread keeps the folder chosen at creation, which can be its own working folder when neither project was set ([delivery](../delivery/identities-and-views.md)).
Workers in the bot's folder belong to the thread, and the folder stays off the project lists.
A mission plan from a pane or thread cannot use a Git repository inside Desk as a node's repository (`mission_repo_unknown`).
Move the repository outside Desk and register it as a project.
One worker changes what a bot keeps outside the runtime, off the lock, a bot at a time, each turn on what the bot wants when it runs (`runtime/desk/bot_files.rs`), started only once Desk's handle exists and given every bot at each start.
A made bot's folder is used only when it is its own: from Desk's folder as the machine spells it, the bots' folder and the bot's are each a folder of this account and no link, made owner-only name by name and nothing made below one that is refused (`desk::bots::bot_folder`); its Memory, its sessions' working folder and its delete all ask this one check.
Each bot's Memory switch uses the project of its own folder, including Desk's working folder for the default bot (B25), which every thread of the bot learns into wherever it works; the Memory a seat's hooks give is its default project's, and a seat reads both by a card's name ([ADR 0068](0068-hide-bot-seat-hooks.md#the-folder-a-seat-works-in)).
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

The thread itself conducts its missions.
Its worker sessions sit in its tab directly under it, with no extra Conductor pane.
Only a delegated start belongs there.
A node binding and an older parentless start do not place a session in the tab.
Each bot has one reserved group in a checkout, and each of its threads one tab in it (operator decision 2026-12-04, ADR 0050, Agent groups): the thread's first session in that checkout makes its own tab the thread's tab, moved into the bot's group by membership alone with the operator's own tabs left in front, even when that tab was the one they showed (operator decision 2026-12-13), and every later session of the thread is split into that tab, halving its largest pane across its long side (down when the pane is less than twice as wide as tall), the newest of equal ones; the tab's size is the one a window last measured one of its panes at while in it, kept by the tab so a pane that moves carries none into another, and a tab no window measured reads as 160 by 44 (`runtime/desk/thread_tab.rs`, `desk_thread_place`).
The one step that moves a delegated child to its own tab (`relocate_delegated_child_panes`) places them, a session of a bot thread being its second target: it asks the engine for `PaneControlAction::MoveBeside` (the engine's `move_pane_beside`, which closes the emptied tab), for the sessions the ledger's record of what each thread started names (`HideStarted::bot_work`), never the sidebar rows, which come as each agent is read, taken in the order the thread started them (its line's `spawned`), whether each is registered yet or still owed its registration, so the first started is the one whose tab becomes the thread's when several are found at once, as after an update or a restart.
A join is one geometry operation of the tab it leaves and of the thread's tab (`JoinHold`, in `geometry_in_flight`): it is asked only while neither tab's line is busy, no close of either is on its way and neither is zoomed, which the engine moves nothing into or out of, and the layout that ends any of them asks it, and from the ask both tabs hold every split, zoom or close behind it, and a whole-tab close of either is refused, until a layout shows the pane in the thread's tab; the engine's answer, or its loss, asks for a fresh topology read, and the layout that read brings ends the join wherever the pane is, so a lost answer is never sent twice and never lets a close capture the tab without the pane.
A refused join lets both tabs go at once, and that session alone is asked again 5 seconds after the refusal, however late it came, by the operation tick when nothing else moves (`tick_relocation_retries`), and not before; a session whose thread tab's layout is not read yet waits for nothing but the frame that brings it.
Hide records on the session's job mark (`JobMark::bot_placed`) as it places it, with the move into its group, the tab's adoption, or the layout that shows a join landed, never with the ask, so a later move of it anywhere, another bot's group too, is the operator's and stays.
A closed thread tab is forgotten, so the thread's next session makes its tab again.
A session the operator moved out of the bot's group stays where they put it.
A session on a connected device stays in its own tab ([What each system supports](../INSTALL.md)).
The one shared group of an older Hide is read as the default bot's, and each session in it of another bot moves, by membership, into its own bot's group, the first of each thread becoming the thread's tab, while each later session of a thread, whichever bot's, joins that tab as a new session would; nothing an older Hide placed counts as placed by this one.
A thread tab carries its thread's title from the thread index (`AgentGroupThreadSnapshot::title`), so a tab names its thread however many newer threads pushed it out of the rows.
The sessions in a bot group's tabs, a thread tab's or one the operator moved there, are drawn in its checkout's sidebar tree under the tab and nowhere else among the operator's lists (`docs/status-model/ownership.md`).

## Consequences

Each process keeps its own grant and limits.
Ordinary threads share the seat limits described above.
A downgrade hides the threads and reads `desk.json` as it was before the move; an upgrade brings them back.
A downgrade below many bots shows every thread as Hide Bot's; an upgrade gives a made bot back the threads the older Hide did not write again ([Bots](#bots)).
The diagnostic log names threads and seats by number and never carries a post's words (D-23).
ADR 0032's statements of one process and one conversation point here.
