# Notices, persistence and watches

- Code: `hide-core/src/runtime/status_cells.rs`, `hide-core/src/delivery/store.rs`, `hide-core/src/delivery/ledger.rs`, `hide-core/src/delivery/watch.rs`, `hide-core/src/delivery/worker.rs`
- Index: [delivery.md](../delivery.md)

## Hide's notices are status cells

What Hide itself has to tell an agent is never a letter: it is the state of one subject, held once for the party responsible for it (`hide-core/src/runtime/status_cells.rs`, with-hide/hide-private `docs/missions.md` for a mission's).
A subject is a mission node or the mission itself (`node:<mission>:<node>`, `mission:<mission>`) for its Conductor, or a mission node for its worker or a checker of it (its check to review, a failed result, a conflict, a fix the operator asked for), a child agent (`child:<pane>`) for the agent that answers for it (its row's parent, [Commands and caller identity](commands.md#commands-and-caller-identity)) or its watch observer, a letter (`letter:<id>`) for its sender, or a heal (`heal:go-on:<agent>` for the resumed agent itself, `heal:children:<parent>:<batch>` for its parent, [ARCHITECTURE.md](../ARCHITECTURE.md), the heal).
Each subject has one cell, computed from facts Hide already holds: a mission's recorded wakes (CI, review, merge, raise, warning, a line that opened again, a worker's fix), a watch's warnings, a blocked child, and the notices about a letter or brief whose input is unconfirmed, whose bells are spent, whose session cannot be read or whose recipient's wake failed, and what a heal owes (the line to go on and what became of a parent's children).
A new fact about the same subject updates its cell, so one cause is one cell however often it is evaluated, and the cell is gone once its cause resolves: a passed CI or a merge ends a failed CI's cell, a child that moves ends its blocked cell, activity ends a watch's warning.
A cell is standing (a warning, a failed CI, changes requested, a raise, a blocked child) or news (a merge, a revival, a letter that ended); news is shown once and then gone.

The receiver is given only the cells that changed since it last looked: at its turn start, in the prompt hook's context beside the letters and the plan hint, under the heading `Hide status, changed since you last looked:`, at most 3 KiB of them with the rest waiting for the next turn, and in `hide inbox` as `status`, at most 64.
An agent whose prompt hook cannot hand it context (Grok) takes nothing at its prompt, so no cell is used up unseen; it reads them with `hide inbox`.
Both mark what they gave as seen, and what each registration saw is the one thing kept, in the delivery store (`status_seen`, the `seen` table: a subject and the revision seen, one row per agent); an agent with no parent is given no child cells, since no one is responsible for it.
A resting receiver is rung once, with a bell from `Hide`, when a cell it has neither seen nor been rung for appears, never for an update of one still standing; a receiver its own letter's bell already rang this episode is not rung again.
A mission's cell for a node's worker or checker asks it to act on its node now, so it does not wait for the receiver's rest: its bell goes as a `--now` letter's does, at the receiver's next safe gap while it works (after its current tool call for Claude Code and Codex, never typed over a draft and never forced), and a kind that takes letters at its tools takes such cells there too, after the letters in the same context, marked seen when handed over as a prompt's are; every other cell, the Conductor's included, waits for its receiver's turn as before.
Each cell carries its episode, the revision it began with, kept while facts update it and new once it went and comes back, so a cell that resolved and comes back rings and is given again even when nothing passed between the two; a news cell's seen and rung record goes once the news was given, so that memory holds standing cells only; past 256 subjects for one receiver the records of cells that no longer stand go first, oldest first, and a standing cell's never, and a receiver that ended keeps nothing.
A sleeping receiver reads its cells at its next turn and is not woken for one, except a mission node's worker or checker, whose new cell wakes it once, as the `request` it replaced did: a wake refused for a cause that can pass is asked again, and one that fails for good raises the node to its Conductor (`wake_refused`).
The cells a pass judges in memory are at most 1024: at the cap a cell whose receiver ended goes first, and only a full set of live cells refuses a new one, logged as `status.posted_refused_full`; the pass that posted it keeps its fact and posts it again on its next run, so the cell lands once there is room.

An agent's own wait (`hide wait`, PRD core-wait) is a news cell of its own subject, `wait:<id>`, for the agent that made it: one line saying what was met or how it failed, given once and then gone, the ended wait dropped with it; it wakes the agent asleep as a mission worker's cell does, and Hide sends no letter for it.

Whom the operator is told about follows from the cells: an observer that did not look at a watch's warning cell within the hour, and its target is the operator's (`observer_unconfirmed`, [Watch activity and completion](#watch-activity-and-completion)); a mission's safety net counts what only its Conductor moves and it left unresolved, a raise (a waiting node's failed wait among them) or a stopped worker's warning, never a failed CI its working worker answers, and only while the Conductor itself rests, one card per mission ([status-model.md](../status-model.md)).
What the operator reads, the safety-net card's row and the phone, words the cell's typed fact in the operator's language; the English line is for agents only.

Known limit: the cells of the notices judged in memory (a blocked child, an unconfirmed input, a spent bell, an unreadable session, a failed wake) are memory only, so a restart of hided loses their news, while the facts behind a standing one are judged again and stand again.

## Persistence, clocks and limits

The ledger (letters, watches, agent registrations and spawn records) lives in the state directory's `delivery.sqlite3`, named by `hide_kit::layout::delivery_store` and kept by `delivery::store` (PRD letters-missions-simplify D-22, D-31).
Every decision is made on the ledger in memory, as before; the file only keeps it.
Each letter, registration and spawn record is a row of its own table, its JSON encoding keyed by its number in the ledger's one id sequence, and the rest of the ledger (next id, watches, identity waits, declared turns) is one row.
What each registered agent saw of its status cells is a row per agent in the `seen` table, which is additive: every open makes it when it is missing and the schema version stays 1, so a build that does not know it, such as 1.2.11, reads the ledger as before and leaves the table alone; after such a build ran, what the table holds may be older than the cells, which only means a cell is given once more.
An admitted mutation is committed to the file, with SQLite WAL and full synchronous commits, before the daemon publishes it or returns success.
The store writes only when a batch of up to 32 admitted requests changed what it holds, and then only the rows that differ from what the file holds, found by comparing each record by id, in one transaction; an unchanged pass, such as a watch tick that moved nothing, writes nothing.
A failed write answers each request of its batch `ledger_unavailable` and logs `ledger.write_failed` with the ids of the records it was to put or take away (B29); a write SQLite refused leaves the file as it was, and a failed commit, which may or may not have kept the rows, disables further delivery effects until a validated restart.
The file's page cap sits above everything the size limit below lets through, so it only stops a write that limit did not bound, which then fails as any failed write does.

The first start of a build with the store imports `delivery-ledger.json`, where builds before it kept the ledger (`hide_kit::layout::delivery_ledger`), in the one transaction that makes the tables (D-08, D-20).
A start cut short before that commit, or one that could not read the old file, leaves no tables, and the next start imports again; a later start reads only the store.
This build never writes the old file, not even when it converts a folder from before node ids (`node_migration::convert` imports the ledger into the store first and rewrites its machine keys there), so an older build started on the same folder reads the ledger as the update found it and goes on from there (B27); what this build sent or ended since is in the store only.
A device's renaming at start rewrites the ledger's machine keys inside the store (`node_migration::read_store`, `write_store`, through the same `KEYS` paths the old file had).
A batch keeps one copy of the ledger and applies its requests to it in order; a refused request leaves the copy as it was before it, because the copy is made again from the published ledger with the requests accepted so far, which change nothing but the ledger they are given.
Each request is checked against the file's limits as it lands, by counting the ledger's encoding without keeping it, because a later request that drops a letter could bring the batch's end back under a limit an earlier one broke; a request that would pass the file's size first makes room as above, one that still breaks a limit is refused like any other, so the batch lands as its requests would one at a time, and the bytes written are encoded once, at the batch's end.
Every reply is the one the published copy gave its request: when a refused request makes the copy be made again, each earlier request is answered from that copy, so a sender is answered the letter id the file keeps.
Startup establishes the existing trusted ancestor's directory barriers, creates and syncs at most 64 private descendants, opens the store (importing the old file the first time), validates the ledger and commits what the start changed in it before admitting effects; a store made by this start is synced into its folder first.
A damaged store, one a newer build made, and incomplete directory chains remain as they are for recovery, never rebuilt by guess.

The update to letters addressed to agents (PRD letters-missions-simplify B25, D-24) changes no table and keeps the store's version at 1, so going back to the build before it (1.2.11) still opens the ledger.
Every field it adds (`from`, `to`, a registration's `successor`, the rest row's `addressed` mark) is one that build ignores, every field it dropped (a letter's `intake_from`, the rest row's `node_clocks`) one that build defaults, and a letter's row spells its state in that build's words: `superseded` is written `cancelled` and `no_recipient` `undelivered`, each with an `end` field this build reads back (`store::Row::encode` of a letter).
The first open of a store whose rest row lacks the `addressed` mark addresses its letters in one transaction (`store::upgrade`, `Ledger::address_letters`), as the import of the old file does: each letter names the registrations it is between, the live one or else the last; a pending letter to an agent whose registration lives keeps waiting for it; one to an agent with none ends `no_recipient`; and a pending notice Hide wrote (`hide:delivery`, `hide:wake`, `hide:blocked`, `hide:transition`, `hide:input`, `hide:conductor`; `runtime::hide_notice`) ends `expired`, the one place a letter does.
A letter Hide handed an agent for work (Desk, Memory, an automation) is a letter, not a notice, and keeps waiting.
`ledger.upgraded` logs how many letters ended each way.
The build before it drops the mark when it writes the rest row again, so letters it wrote after a downgrade are addressed at the next update; a downgraded build shows a superseded letter as cancelled and a no-recipient one as undelivered.
The ledger refuses a state folder that is a link or that other accounts can read; the daemon makes its own state folder private before the core starts ([ARCHITECTURE.md](../ARCHITECTURE.md#hided-and-the-websocket-boundary)), so a folder an earlier build left open, as a device helper's bridge folder did on a machine a core later moved to, still loads its letters.
These barriers are the platform layer's on every system ([ARCHITECTURE.md](../ARCHITECTURE.md#the-platform-layer)): on Windows each folder is flushed through a handle allowed to add an entry to it, a folder above the state folder is flushed only to keep a folder the account made in it, so `C:\` (whose `Users` the system made) and, for a standard account, `C:\Users` (which it may not flush) are passed over, and a flush that fails anywhere else leaves the ledger unavailable rather than ready without its barrier.
A corrupt, oversized or unsafe existing ledger is preserved, and commands return `ledger_unavailable` with a diagnostic instead of starting an empty ledger.
Capacity errors retain existing letters and watches.
Finished letters never refuse a new one: the one-day cleanup is the normal way a finished letter leaves, and a full total is the backstop, so a mailbox that finishes more than 5000 letters in a day keeps its newest finished letters and loses the oldest ahead of the day.
A full ledger drops them sooner too, by the same order and before anything else (`coordination::room::for_size`).
Neither rule drops a first inactivity warning to a pane observer while its escalation to the operator may still be owed (`Letter::escalation_owed`: not yet notified, neither acknowledged nor cancelled), since `human::claim` reads it an hour after it was sent; the one-day cleanup still takes it.
The store runs the cleanup on its own once a second when a finished letter is over a day old, including its first pass after start, so a ledger that was full of older finished letters shrinks without a new letter.
A dropped letter leaves no reference that must resolve: a reply's `reply_to` and an agent's escalation read the ledger as it is and treat a missing original as absent, as they already do after the one-day cleanup, and the same intent sent again after the drop is a new letter.
Every `capacity` refusal of a letter writes one `letter.capacity_refused` diagnostic with `cap` (`body`, `open`, or `total` when none of the 5000 can be dropped), both panes, the body size, the letter count and the open count, never the body.

| Resource or clock | Bound |
| --- | --- |
| Pending letter | No deadline: it waits for its agent, asleep, away on another machine or at rest, until the agent takes it or ends (then `delivered` when a hook handed it, else passed to the agent after it in its pane or `no_recipient`) |
| Quiet period | 30 seconds since hide last routed a key and since the engine last changed the pane's status |
| Doorbell reservations per letter | Three total, persisted across restart |
| First inactivity warning | 20 minutes without activity (30 for a code-owned observer); one minute (one tick) when the target stopped on a question or is held at an engine-blocked prompt and the observer is a pane |
| Second inactivity warning | First-warning time plus 60 minutes, at most two warnings per episode |
| Unanswered parent warning notification | First-warning time plus 60 minutes, once per native target and inactivity episode |
| Answer wait of a `request` or `block` | 24 hours from the send, then `answer_wait_ended: "deadline"`; an end of either registration ends it at once as `party_ended` for a letter the recipient took in |
| Intent retention and finished-letter cleanup | One day from the finish; open letters remain; a full 5000-letter total drops sooner (next row) |
| Open / retained letters | 1024 / 5000; a letter is open while it awaits intake or a reply; at 5000 a new letter drops the finished letter that finished first (ties: the earlier sent), never an open one or a warning whose escalation is owed, and is refused with `capacity` only when none can go |
| Watches | 32 |
| Letter body / ledger | 16 KiB / 16 MiB of the records' encoding; a change past 16 MiB drops finished letters, then finished spawn records nothing keeps, then ended registrations nothing names, the oldest first, and is refused with `capacity` only when that is not enough ([Agent registration and spawning](registration.md#agent-registration-and-spawning), `coordination::room::for_size`) |
| Hook bundle / context / total deadline | 1024 letters taken, each sender's three newest shown beside its questions and blocks / 8 KiB / two seconds |

Automatic doorbells apply only to `pending` letters, and only the ends above finish one, while watch clocks remain distinct.
A letter to an agent Hide put to sleep, or to one on a machine that is closed, asleep or away, waits at the core and is handed over when the agent is back, however long that takes; nothing counts its wait.
A bell reserved and then lost with its machine's link spends one of the letter's three attempts, as any bell that failed after its reservation does, because a failed call may still have typed it; the letter is still handed over at the agent's next turn.
A letter an earlier build acknowledged without a receipt stops awaiting intake when its agent ends: the hook no longer hands it over, its receipt reads `null` like the legacy acknowledged records below, and it no longer counts against the open-letter limit unless it still awaits a reply.
Legacy records with missing or null `hook_confirmed` prove intake only in `delivered` state; older `acknowledged` records remain unknown, excluded from pull and subject to their previous closed-state retention rules unless still awaiting a reply.
The 24-hour answer deadline is judged in the store's same maintenance pass, which runs when some letter or registration needs it: a wait past its deadline counts as such work, so no new thread or timer exists.
A registration ending hands the letters still awaiting intake to the agent after it, or ends them as above, and only a letter the recipient took in has its answer wait ended.
The first pass of a build that has this rule closes every wait older than 24 hours in the ledger it finds and leaves the younger ones; the ledger stays at version 1, and an older build ignores the new field and drops it at its next save.
Each closed wait logs one `delivery` diagnostic `answer_wait.ended` with the letter id, both agents' names and panes and the reason, never the body, and nothing reaches the screen.
`expired` is reached only at the update above; no letter end reaches the operator, the sender reads it in `hide letter show` and `hide inbox`.
First-warning time and count persist across daemon restarts; activity resets both.

## Watch activity and completion

The registered observer is given each inactivity warning as its cell about the target ([Hide's notices are status cells](#hides-notices-are-status-cells)), which the second warning updates; `hide watch assign` changes that observer without a polling interval flag.
The current observer can assign a new observer; an attested new observer can accept a handover with explicit `--approval <text>` and the current `--expected-generation <n>`.
Approval is nonblank text of at most 256 bytes without control characters, and does not replace the command's native caller binding.
For that acceptance, the requested observer must be the actual caller; `--actor` cannot select a different caller, and a missing or stale generation refuses the handover.
Activity is the engine's status transition or the target's write to its conversation, never a file's time: a look at the session whose write mark moved since the watch's last look (`SessionActivity::wrote_since`, the one rule, in `hide-session/src/session_activity.rs`) is the target's movement, dated at the tick that saw it.
The write mark moves on each write to the conversation and on nothing else: an append-only session file's length, where its last record ends (Claude Code, Codex, Grok, Pi, omp, agy); OpenCode's newest row write; Cursor's newest root.
So a session file whose time moves with nothing new at its end, a touch or a rewrite in place (Claude Code moves a resting session's time so), is not movement, and no file time is compared, so a device whose clock is behind this machine's hides no write (OpenCode's mark is a time its agent writes into its rows, so a clock stepped back on its machine hides its writes until it passes the newest one, as before); a session that turns to another file, a shrink or a rewrite that changes the length is movement, which errs toward a later notice.
The watch keeps the mark its last look answered (`Watch::last_write_mark`, absent while none): a new watch, or one an older core saved, takes its first look as where the session stands, and what the target wrote while the core was down is dated at the first tick after the start, so a notice can come later, never earlier or falsely.
An older node answers without a write mark, and the session's reach stands in for it: the same mark for every session file, a message count for OpenCode, which misses a message that grows, and the store's size for Cursor, which stays put while SQLite reuses its WAL, so a working Cursor agent on such a node can be told quiet at 20 minutes until the node upgrades.
The episode's activity only moves forward, and both of its warnings count quiet from it, never from one reading's own: a reading behind it (a session read that failed, which leaves only the older status time) moves no clock back.
A target that rests on work in progress and asks nothing is not quiet: its row's proven wait (working children, its own subagents, a background task, its pull request's running checks, a reply being made; [status-model.md](../status-model.md#a-quiet-row-that-waits)) or, for a mission worker, its node waiting on someone else (CI, a review, the merge).
A rest is not activity: before the episode's first warning it carries the quiet clock to its last tick, so quiet counts from the rest's end, and a quiet or question warning that already stands stays standing, never lifted to be raised again; a rest that lapses for a tick and comes back tells the parent nothing (with-hide/hide#3144).
A rest has a bound, the operator's rule: a stretch without the target's own movement still resting an hour after its rest began (`Watch::resting_since_unix_ms`, the one stored addition, absent while none) is told once, `Still waiting for N minutes (watch <id>).`, on a tick that rests; a lapse restarts neither the hour nor the notice, an hour that passes inside a lapse is told on the next tick that rests, a rest that ends before the hour is told as quiet once the 20 minutes have passed since its last tick, and only the target's own movement lifts the notice and starts a new stretch (`watch::waiting`).
While the waiting notice stands a rest goes on carrying the quiet clock, so no second warning climbs from it while the wait rests or flaps; once the rest ends and the target still does not move, the ladder goes on from it, the second warning an hour after the rest's last tick (`watch::warned_at`), as `No activity for 60 minutes`.
The operator is not told while the waiting notice stands (`human::claim`, the one place the operator's notice about a watch is claimed); the status cell, the phone and `hide watch list` read the same stored warning and word or escalate it no other way.
The runtime reads both from the target's row, once per tick, in one place (`Runtime::delivery_watch_work`), the same for a pane of this machine and of a connected device.
A status transition is a status other than the last settled one the watch read, or another state sequence on the same engine connection (`watch::StateRead`), since a sequence compares only within one engine ([status-model.md](../status-model.md#across-an-engine-restart)).
A device's link that comes back is no activity: its engine restores the target's pane at sequence 0, then `unknown`, which are no state, then at a sequence of its own, so a target that rested through any number of reconnects keeps its quiet episode, its warnings' hours and the human notice they owe.
A target found in another state once the link is back is one transition, as one found on the same link is, and its parent hears of the quiet after it once.
The engine connection a watch last read on is held in memory only: a watch loaded from the file compares its first reading by status.
While the link is down the watch reads the target's last observation, as for any failed read, and warns by it.
A local read and the device helper's `session_activity` use the same session ownership and root-confinement checks.
Session lookup has one total budget of 10000 directory entries, including skipped extensions and unmatched names, 64 visited directories and 8 MiB of retained path bytes.
Crossing a limit returns the path-free `session_capacity:<resource>:<limit>` outcome (a native header over the 1 MiB naming cap is `session_capacity:line_bytes:1048576`, never a session that is missing); the watch uses its existing status fallback and records the failure.
Below those limits, reported identity and provider ownership take precedence over cwd fallback, and each tick samples fresh metadata.
The helper returns only the session's modification time, its reach and its write mark; conversation text, paths and native IDs do not appear in the activity answer.
The helper acquires the platform's `OwnerWatch` before reading arguments, stdin or files and retains it through shutdown.
A protected launch ends with its owner even while stdin stays open; a standalone launch without ownership metadata keeps its existing contract.
A missing reference or failed helper read falls back to the current status-transition evidence, includes the reason in the digest and does not suppress warnings.
That status must still be attributable to the watch's original native binding.
An uncertain acquisition or loss of native identity preserves the original watch and clocks without rebinding or accepting new file metadata.
Its digest reports `projection_unavailable` and an unavailable current status; two missing references do not prove an unchanged execution.
Proven original-target absence or a different positive native identity ends the watch.
So does a deleted folder: when the target cannot be read, the tick asks the target's machine whether the folder it runs in still exists (`Call::PathFacts`), or, for a target a sleeping or archived session holds, the folder that session would open again, and a machine that answers that it does not ends the watch and logs `watch.target_folder_gone`.
Such a target can neither be read nor opened there again, so its watch would only fail every tick; a machine that does not answer proves nothing, and the watch stays.
A target that is read, and one away with no session holding it, costs no extra call.
There is no cached response or retry during the same tick.
Three consecutive read failures produce a rate-limited diagnostic.
The ledger counts failures only up to those three (`watch::READ_FAILURES_REPORTED`): a read that keeps failing is still reported every ten minutes, and changes nothing the file holds, where counting every tick rewrote the whole file every minute while one watched target could not be read.

A target that stopped on a question it asked only in its own pane is told to a pane observer after one tick, 60 seconds of no activity, instead of 20 minutes, so the parent decides within about a minute whether to answer the child or ask the operator.
The fact is the target's own row while its pane runs the watched session: activity stopped, a question demand ([status-model.md](../status-model.md#where-each-axis-comes-from)) and no blocked prompt, where the question is not Hide's own about input it typed (`AskSubject::InputUnconfirmed`, laid on the row as a question but told to the parent by its notice, [Input an agent did not take](input-ladder.md#input-an-agent-did-not-take)).
A target that asks never rests, so its question is told once, one tick after it stopped, whatever its mission node waits on.
A target held at a blocked prompt is not the watch's: its parent is told at once by a note of its own and its root is raised after a grace ([A blocked child](input-ladder.md#a-blocked-child)), so the watch keeps its ordinary window for it.
A child that works, such as Codex while its async question stays open, keeps the 20 minutes.
A question the target already sent this observer as a `request` or `block` letter still awaiting its answer keeps the 20 minutes too, since that letter rang the observer's doorbell.
The early warning is the episode's first warning, and only its first line differs: `Stopped with a question (watch <id>).` instead of `No activity for N minutes`.
Which sentence a warning says is read from the warning itself, by the same rule that made it due (`watch::first_warning_due`): the question's only when the full window had not yet passed when it was made, whenever the line is read; a question the watch first sees only after the full window, a tick that ran late, is told as `No activity for N minutes`.
The second warning, the unanswered-parent human notice and the escalation to the operator follow from its time exactly as from a 20-minute warning, and new activity of the target starts a new episode, so one question gives at most one early warning.
The runtime reads the row it already holds when it hands each watch to the tick, under the lock that builds the tick's work; nothing is added to the tick's reads, threads or timers.

The minute tick admits at most one read per watched target, and the folder question after a failed one, at most four targets at once, each call with a five-second deadline.
Different parents watching one exact target share that tick's activity sample while keeping independent warning clocks and intent keys.
A warning rejected by capacity leaves other targets' exits and activity resets intact.
Session discovery, ownership reads and helper I/O run outside `Mutex<Runtime>`.
A tick also performs one bounded ledger encoding and bounded per-watch admission checks; it publishes only watch start, warning and end transitions.
A target exit or parent's explicit stop ends the watch.
A normal reply closes the request's answer wait and leaves the watch active.
A done target remains watched until exit, explicit stop or a completion report.
The first receipt, an acknowledgement or the actual post-flush confirmation, records `hook_confirmed: true` and ends a matching sender-parent watch for `hide letter send --kind report`; a confirmation still does after cancellation, and replay after restart preserves a watch explicitly started after that receipt.
A `progress` letter is received the same way and ends no watch: it is the interim report, such as a plan, and the child is still at work after it.
A mission checker's record of its `review` or `verify` line is its report and ends its parent's watch on it the same way, each time it records, the same answer again included (`Effect::Reported`, `Ledger::end_parent_watch`): the record answers its Conductor, which a checker no longer writes, so its watch would otherwise warn every 20 minutes between rounds; a checker with no parent has no watch to end.
A report from an unwatched sender is an ordinary letter; the parent can restart a watch explicitly.
A report ends with the Views its sender opened that are still open, each with its id, what it shows and whether the operator has seen it, and how to read one or show it again (PRD unseen-agent-views D-21); the list stays inside the letter's size cap and ends with how many more there are when it is cut, and a repeated report adds nothing.
