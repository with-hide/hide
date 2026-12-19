# 0070. One thread per bot automation

- Status: Accepted
- Date: 2026-12-19
- Code: `hide-core/src/automations.rs`, `hide-core/src/automations/schedule.rs`, `hide-core/src/runtime/automations.rs`, `hide-core/src/runtime/automations/waits.rs`, `hide-core/src/runtime/waits.rs`, `hide-desk/src/permission.rs`, `hide-core/src/runtime/desk/automation_threads.rs`, `hide-core/src/runtime/desk/automation_posts.rs`, `hided/src/automation_cli.rs`, `hided/assets/automation/help.md`, `hide-desk/src/instructions.md`

## Context

ADR 0031, Bot automations, wrote a new post in the bot's room at every time: each run opened its own thread and placed its post in the bot's conversation up front, and the run ended as soon as the post was saved.
A daily automation then filled the conversation with one post a day, its thread list with one thread a day, and the main bot learned of each run only through the thread-change lines, whether the run found anything or not.
Stage 3 of the bot's automations (mission-169) makes an automation one thread that keeps its own record, has the main bot speak only when a run has something to see, and keeps the person's attention for what needs them.
The reasons are with-hide/hide-private `docs/desk-automations.md`, sections `Why an automation wakes a bot's thread`, `Why one automation is one thread`, `Why the main bot speaks only when a run has something to see`, `Why three notify values`, `Why a run reports its result` and `Why older phones and Macs keep reading`, and `docs/desk-threads.md`, sections `Why seats` and `Why Hide AI reads the last reply`.

## Decision

A bot automation wakes one thread, its target (`BotRunState::thread`): its own, made by its first run, or, for a follow-up a bot makes from a work thread (`hide automation add` from that thread's seat), that work thread.
An automation made from the bot's conversation remembers the reply under way (`desk_work_anchor`), which holds its card, and its thread starts from that message (`origin`); one made from a window or a pane starts in no message.
No run is posted up front in the bot's conversation.
Every later run queues its task in that thread under its key (`automation-<id>-at<due>`, or `-r<n>` by hand), which a restart finds again, and clears the thread's session, so each run is a new conversation of the automation's agent that the thread's own words reach as stage 2's handover; Hide's lines (`automations::bot_prompt`) add how it checks, when it ends, the last three reports and the quiet runs, and the rules every agent gets alike.
A run lasts while its thread works or waits for the operator (`AutomationTurn`), and a time that comes meanwhile, or while the thread still asks the operator, is skipped and counted (`previous_running`); a run whose message the operator took out of the line ends stopped.
The thread's body is kept while a run goes in it, so the run reads its turn's end from memory.
A run's message that waits for a seat at the bot's cap longer than `SEAT_WAIT_MS` (5 minutes) is taken back and the time skipped as `seats_full`.

A run ends by its report, `hide automation report found|nothing|unchecked|done [--note <line>]`, made from the seat of the thread it woke; a run that reports nothing counts as `found`, so no safety net rests on Hide AI.
`Automation::conclude` is the one reader of a report: `nothing` keeps no record and is counted (`outcomes.quiet`, beside when one last found something), three `unchecked` in a row stop the automation for a person (`unchecked`, which rings), and `done` ends an automation whose end is `--until-done`.
`Notify::speaks` is the one answer to whether the main bot says a run: the thread's `reporting` is set at every wake and cleared by a quiet report, so a found run returns through the thread result return (`runtime/desk/results.rs`) as a new turn of the main bot with a line to the same thread.
`notify` keeps three values: `found` (the default), `collect`, which keeps every run in its thread, and `call`, which places Hide's own question in the thread at each run's end, answered `했어` or `30분 뒤에 다시` (`again_at_unix_ms`) by Hide with no agent woken; the run lasts until `했어`, which concludes it, so a once automation is not over and a repeating one skips its times while the call stands; folding the call ends the run as `했어` would, and no call stands again over it.
A run's reply is kept off 읽을 것 by its own mark on the thread line (`ThreadLine::run_read`), not by the operator's read (`seen`), so a question Hide AI reads in it after the run ended still stands in 내 차례.
A sign-in refused in the thread is read by the run's follow alone, which stops the automation only when the thread ran on the agent and the account the automation's runs take.
`until` is a day, past which no time is taken and whose last run ends the automation, or a condition a `done` report meets.
A thread question of an automation's thread stands whole in the section (`AutomationSnapshot::thread.ask`), so the bottom of the bot's conversation shows the one question 내 차례 shows and an answer anywhere answers it.
Each run's message in the thread names its run and, once its agent reported, how it ended (`RunMark` on the message's automation author), which the thread folds a quiet run by; a message followed by a reply with no outcome is a run that ended without a report.
A bot that cannot fill every line from the operator's words puts a draft on the reply it writes (`hide automation draft`, `DraftCard` on the reply item, at most four a reply), which makes nothing in the book; the operator's press registers it with one `add` that names the card (`Draft::card`), whose thread the automation starts from or follows as the bot's own make would, and the same card registered again answers the automation it made (`origin`, engineering rule 11).

A bot automation's 언제 is a schedule or a wait (`Schedule::Wait`, mission-169; with-hide/hide-private `docs/desk-automations.md`, sections `Why 언제 is a schedule or a wait` and `Why an automation can own a wait`, and `docs/missions-work.md`, section `Waiting nodes`): a pull request merged, its CI ended, a branch in its default branch, a mission or a node done, or a check command that exits 0, judged by the waits of [0030](0030-conductor-missions.md) with no runner of its own; free memory is refused (`automation_wait_memory`), and an agent automation takes no wait (`automation_wait_bot_only`).
The automation owns one stored wait (`OwnedWait` with an automation owner), held exactly while it is on, has not ended, has no run going, its thread asks the operator nothing and Hide Bot is not off, and a repeating one has rested since its last wake: every drive pass and every call holds or lets go of it by that rule (`sync_automation_waits`), so turning it off, removing it, its end and its thread's deletion let go of the wait it started (round-3 decision 24, engineering rule 14), and no wait of an automation has a deadline of its own.
The wait's end, met or failed, tells no agent and wakes the automation's thread on the clock's next pass as a time does (`fire_bot`, the same skips and report), its outcome and, for CI, the head kept as `woke` for the card's `마지막으로 깨운 때` and the run's first lines; a wait that wakes once ends the automation with that run (`Automation::conclude`), and `repeat`, which only CI and a check command take (`automation_wait_once`), waits again: CI passes over the head whose end woke it (`OwnedWait::passed_head`) until a newer push's checks end, ending with a merge or a close, and a check command `every` after its wake, so a restart, which runs every check at once, wakes it at most once a period.
A pull request, CI or branch is read in the automation's project, else its bot's default project (`wait_project_unknown` with neither); a check command runs on the machine that runs Hide in that project, else in the folder its thread works in (round-3 decision 14), through `/bin/sh -c` or Windows PowerShell on the waits' lane of four per machine (decision 19); a project or folder gone stops the automation for a person (`folder_missing`).
A bot's `hide automation add|edit --wait-run` is asked under the bot's approval mode as `hide wait run` is, the command shown whole (`hide_runs`, decision 5); `draft` makes nothing and asks nothing.

The operator deleting an automation's thread stops it quietly (`thread_deleted`, no ring), and turning it on again makes a new thread; a thread an automation wakes is kept from the 1,000-thread sweep and left out of the main bot's thread-change lines, and the 스레드 tab's 끝남 leaves it out: one an automation opened stands in `자동화가`, and a work thread a bot's follow-up wakes, opened in the room, stands in 진행 중.
A bot automation from before stage 3 keeps its per-run threads as records, and its next run makes its one thread.
Every field stage 3 adds to the book, the section, the phone's projection and the thread line is optional and written only where used, so an older phone (protocol 6) and an older Mac read the rest as before; an older build refuses a book holding one, as it refused a bot automation (0031).

## Consequences

The sentences of 0031, Bot automations, about a new post every time, the run ending at its post and the post's place in the conversation are superseded; the rest of 0031 stands.
A bot automation's run is followed every second while it lasts, reading its thread's state and line from memory; a thread's body an automation is about to wake is read in off the lock first and kept until its message is queued.
The bot's guidance for a run's report and for asking before a change the operator did not ask for is one text in Hide Bot's instructions and in `hide automation help`, held equal by a test.
