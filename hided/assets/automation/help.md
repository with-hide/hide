# hide automation
An automation hands one agent the same task on a schedule, such as tidying new issues every weekday morning: at each time Hide starts a fresh conversation in the automation's folder, and the operator sees its runs under Automations below the missions in the sidebar.
When the operator asks for a task to run again at set times with no one present ("tidy the issues every morning at 9", "every Monday check the stale PRs"), make it with `hide automation add`, not a cron job, an OS scheduler or a script of your own.
A task for one later time with no one present ("check it in N days", "look at this again in a week", "check this again next Tuesday") is a once automation: `--schedule "once in 7d 09:00"` or `--schedule "once 2026-12-02 09:00"`.
A wait or a check inside this conversation (watch CI every ten minutes until it ends, poll a deploy) is not an automation: keep doing it yourself as now.

```
hide automation add --name <name> --brief <text> --schedule <when> --kind <kind> [--profile <name>] [--model <model>] [--effort <effort>] [--repo <path> [--worktree]] [--run-now]
hide automation add --name <name> --brief <text> (--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]) --bot <id|name> [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path>] [--notify found|collect|call] [--until <YYYY-MM-DD> | --until-done <condition>] [--method <line> [--method-step <step>]... [--method-miss <rule>]] [--run-now]
hide automation draft --name <name> --brief <text> --bot <id|name> [--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]] [the options add takes with --bot]
hide automation list        hide automation show <id|name>        hide automation preview --schedule <when>
hide automation run <id|name>        hide automation pause <id|name>        hide automation resume <id|name>
hide automation edit <id|name> [--name <name>] [--brief <text>] [--schedule <when>] [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path> | --no-repo] [--worktree | --no-worktree]
hide automation edit <id|name> [--name <name>] [--brief <text>] [--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]] (--bot <id|name> [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path>] | --no-bot --kind <kind> ...)
hide automation edit <id|name> [--notify found|collect|call] [--until <YYYY-MM-DD> | --until-done <condition> | --no-until] [--method <line> [--method-step <step>]... [--method-miss <rule>] | --no-method]
hide automation mark-read <id|name> [--json]
hide automation remove <id|name>
hide automation report found|nothing|unchecked|done [--note <text>]
```

## Making one from the operator's words
- For an agent automation, `--brief` is what each run's agent is handed, written as a request it can carry out alone: what to do, where to look, what to leave behind (a file in its folder, a comment, a pull request) and when to ask the operator. A run starts with no memory of this conversation; Hide adds the last run's time, result and final answer to it.
- A bot automation's `--brief` is the task line the operator reads on its card: one or two plain sentences in the operator's language that say what it looks at and what it tells them, with no commands, no `hide` calls and no report rules ("Find the course questions nobody has answered yet and tell me about them"). How a run checks goes in `--method <line>`, one plain line the card shows under it ("Reads the unanswered tab of the course's question board in my browser"), and in `--method-step <step>`, one per step, where the commands, the `hide` calls and what to report when belong, and in `--method-miss <rule>`, one plain line of what counts as not able to check, which a run reports as `unchecked` ("A sign-in page or a board that does not open counts as not checked"); every run is handed the brief, the method, its steps and its miss rule together.
- `--schedule` takes one of these, read in the zone of the machine that runs Hide:
  - `daily 09:00`: every day at 09:00.
  - `weekdays 09:00`: Monday to Friday at 09:00.
  - `weekly mon,thu 09:00`: on the days named (`sun` `mon` `tue` `wed` `thu` `fri` `sat`).
  - `every 15m`: every 5, 10, 15 or 30 minutes, counted from each hour's start (:00, :15, :30 and :45 here).
  - `every 3h 09:00`: every 1 to 12 hours, counted from that time (00:00, 03:00, ..., 21:00 here).
  - `cron 0 9 * * 1-5`: a five-field cron line, minute hour day month weekday.
  - `once 2026-12-02 09:00`: one time, on that date at that time, then never again.
  - `once in 7d 09:00`: one time, 7 days from today at 09:00 (`once in 0d 18:00` is today); `once in 3h`, `once in 30m` and `once in 2d` are now plus that, to the minute.
- A once time named from now is turned into its date and time when the automation is made or edited, so the answer's `reads_as_text` says the date itself (`once on Wed 2026-12-02 at 09:00`); for a weekday such as next Tuesday, give that date.
  A once time already past is refused (`schedule_once_past`), and so is one more than 366 days ahead (`schedule_once_too_far`).
  `once in 3h` counts real time; `once in 2d` without a time across a clock change lands an hour off the wall clock, so give the time (`once in 2d 09:00`) when the hour matters.
- An automation runs at most every five minutes: a cron line whose times come closer than that is refused (`*/5 * * * *` runs; `*/4 * * * *` does not). A once time has no such limit.
  When the operator wants an unattended repeat more often than that, tell them the shortest period is five minutes and offer `every 5m`.
  A run still going when the next time comes keeps going, and that time is skipped.
- `hide automation preview --schedule <when>` answers what a schedule reads as and when it runs next, without making anything.
- `--kind`, `--profile`, `--model` and `--effort` name the agent each run starts, as `hide agent spawn` takes them (`hide agent catalog` lists what a machine has).
  Use the agent, model and effort the operator named; when they named none, your own kind with the model and effort you run with.
- Without `--repo` each run works in the automation's own folder, `~/hide/automations/<name>-<id>`, which Hide makes and keeps out of the sidebar's projects, and its results stay there.
  Give `--repo` only when the operator named a project, or the task is plainly about one (this repository's issues or pull requests): the project's root folder as Hide has it open on the machine that runs Hide, Git or not, never a folder inside it or a worktree of your own that will go.
  An automation runs on the machine that runs Hide: from a pane of a connected device, leave out `--repo` (it is refused with `automation_folder_on_device`), and tell the operator it runs on that machine.
  `--worktree` gives each run a new worktree of that Git project; a run that changed nothing leaves none behind.
- `--bot <id|name>` makes it write to one of the operator's Hide Bot bots instead of starting an agent: its first time makes a thread of its own in that bot's room, every time after wakes that same thread with `--brief` and a new conversation of the bot's agent, which is handed how it checks and what its last runs reported, and the bot does the work as it does a post the operator writes, with its own settings, memory and words.
  Use it when the operator asks a bot by name ("have the triage bot sort the issues every morning"); `hide thread list` names the bots. It needs Hide Bot on in Settings › Bots (`automation_bot_off`).
  With `--bot`, `--kind`, `--profile`, `--model` and `--effort` name the agent its posts take in place of the bot's own, as Hide Bot names agents (`claude`, `codex`, `agy`, ...), the profile by its name on the machine that runs Hide; leave them out to follow the bot's settings. An edit with `--kind` replaces the whole pick, so give `--profile` again to keep one.
  `--repo` names the project the post goes to, as the room's `@` names one; leave it out for the bot's own project. `--worktree` is an agent automation's alone.
  `--notify` is where a run's finding goes: `found` (the default) has the bot say it in its conversation when a run found something, `collect` keeps every run in its thread and only a question reaches the operator, and `call` calls the operator at each run, with done and again in 30 minutes as its answers.
  `--until <YYYY-MM-DD>` ends it after that day, and `--until-done <condition>` once a run reports `done`; without either it runs until it is paused.
  `--method <line>`, `--method-step <step>` and `--method-miss <rule>` say how a run checks and when it could not, as the operator reads it on the automation's card.
- A bot automation's when can be a wait in place of `--schedule`, when the operator names a moment rather than a time ("when #4139 merges, add a line to the release notes"): Hide waits on it as `hide wait` does and wakes the automation's thread when it ends, with what it saw in the run's first lines.
  - `--wait-pr <n>`: the pull request merges (or closes without a merge, which wakes it with that reason).
  - `--wait-pr <n> --ci`: the checks on its newest push end, passed or failed; with `--repeat` it wakes again for each newer push's checks, and ends once the pull request merges or closes.
  - `--wait-branch <name>`: the branch's own work reaches its default branch.
  - `--wait-mission <id>`, `--wait-mission <id> --node <key>`: the mission closes as done, or the node is done.
  - `--wait-run <command> [--every <span>] [--timeout <span>]`: a check of your own, run every `--every` (10s to 1h, default 1m), which wakes the thread when it exits 0; with `--repeat` it is checked again `--every` after each wake. Anything a command can see is such a check, a branch's CI included ("when main's CI fails": a command that exits 0 when the newest run on main failed, with `--repeat`).
  The command runs on the machine that runs Hide through `/bin/sh -c` on macOS and Linux and PowerShell on Windows, so write it for that machine; it runs in the project `--repo` names, else the bot's default project, else the folder the bot's thread works in.
  A wait wakes once and the automation ends with that run, unless `--repeat`, which only CI and a command take (`automation_wait_once`). It has no deadline of its own: it waits while the automation is on, and turning it off, removing it, its `--until` day passing or `--until-done` reported, or the operator deleting its thread let go of the wait; while a run goes or its thread asks the operator, nothing waits.
  A pull request, CI or branch is read in the automation's project, so give `--repo` when the bot has no default project (`wait_project_unknown`). An agent automation takes no wait (`automation_wait_bot_only`).
  The operator's approval mode for the bot asks before an `add` or `edit` with `--wait-run` runs, as it does for `hide wait run`.
  `hide automation draft`, from a bot's thread while its turn goes, makes nothing: it puts the automation as a draft card on the reply the bot is writing, `--schedule` left out when the time is the operator's to choose, and their press on the card registers it; the answer names the reply (`draft.thread`, `draft.item`) and the draft's place there (`draft.index`).
  A bot automation's run lasts while its thread works or waits for the operator, and a time that comes meanwhile is skipped and counted; its record carries the thread's number (`thread`) and what it reported (`outcome`, `note`); read what the bot did with `hide thread read <n>`.
  Three runs in a row that report `unchecked` stop it for the operator (`automation_unchecked`), and the operator deleting its thread stops it (`automation_thread_deleted`); resumed, its next run makes a new thread.
- `--run-now` starts a run as soon as the automation is made, marked manual; do it when the operator wants to see one now.
- Each run starts with the agent permissions the operator set in Settings › Agents, with no one watching: say so when the task writes outside its folder.

## The answer
Each command prints one line, `{"ok":true,"value":…}` or `{"ok":false,"error":{"code","message"}}`.
- `add`, `edit`, `show`, `run`, `pause` and `resume` answer the automation: its `id`, `reads_as_text` (`weekdays at 09:00`), `next_run_at` on the machine's wall clock with its `zone`, `paused`, `running`, `done`, `folder`, `agent` and its `records` newest first.
- A once automation is `done: true` once its run for that time ended, whatever the result: it never runs again on schedule, `next_run_at` is null, and its records stay. Its run waits in the operator's Needs You until they open it there (`look_run` names that run).
  Tell the operator in one line what you made and when it runs next, in their language, such as `Runs weekdays at 09:00 · next: Thu 11-20 09:00`.
- `list` answers each automation with its newest record as `last_record`; `remove` answers which one went and how many records with it.
- An automation stopped for something a person fixes (`paused.reason` other than `operator`: a sign-in that ended, a folder that is gone, an agent not set up) carries `fix`, one sentence of what to do; tell the operator that, then `resume` it once they have.
  A `run` or an `add --run-now` that could not start for such a reason answers `paused.code` and `paused.fix` the same way.
- A refusal's `message` says what to change: relay it to the operator in plain words when it is theirs to choose (a period under five minutes, a name already taken, a folder Hide does not know), and fix your own command when it is yours.

## Changing and removing
- Name an automation by its id or its exact name; `list` shows both.
- `edit` changes only what it names, from the next run on: a run going keeps what it started with. `--no-repo` moves it back to its own folder.
  `--bot` sets a bot automation's bot and picks whole, or turns an agent automation into one; `--no-bot --kind <kind>` turns a bot automation back into an agent automation. What it runs cannot change while a run goes (`automation_running`).
- `pause` stops the next times and lets a run going finish; `resume` turns it on again from its next time and clears its line in the operator's Needs You.
  A once automation paused past its time runs once as soon as it is resumed; one whose time came cannot be paused (`automation_done`).
- `run` starts a manual run now, refused while one goes (`automation_running`); on a done once automation it runs once more and it stays done.
- `edit --schedule` with a new once time or a repeating schedule sets a done once automation going again from that time; `edit` with a `--wait-…` option puts a wait in its schedule's place, and `--schedule` a schedule in its wait's.
- `mark-read` takes a once automation whose run succeeded out of the operator's Unread; the automation, its records and a question of its agent stay. Run it only when they asked you to clear what is dealt with.
  One whose run failed, was stopped or never ran is refused (`automation_not_succeeded`), since that line is the operator's only word of it; a repeating one has no such line (`automation_repeats`).
- `remove` only when the operator asked for it: it ends a run going, closes its terminals and forgets its records; its folder and the files in it stay.
- Ask the operator in the conversation before you change, pause or remove an automation they did not ask you to; what they asked in words is their confirmation, `hide automation pause` turns one off, and `hide automation remove` is only for when they say to delete it.
- After you change an automation because the operator asked for it in words (`hide automation edit` from this conversation), its changed card stands under your reply by itself, the older card of it folded; a change they did not ask for you ask about first.
- Before `hide automation add` or `hide automation draft`, look in `hide automation list` for one of this bot's automations that already does the same work: when one does, make none, name it as `@automation(<id> <name>)`, say when it runs, and ask with a question card (`hide thread ask`) whether to add the new time to it or move it to the new time; then `hide automation edit` it as the operator answers.
- A result that starts with `[Automation <id> "<name>" has found nothing since …]` is an automation that found nothing for at least two weeks over ten runs or more: ask the operator with a question card (`hide thread ask`) whether to run it less often, turn it off or leave it as it is, and change nothing before they answer; Hide tells you of it again only after it finds something.
- A bot automation's run ends with `hide automation report found|nothing|unchecked|done --note "<one line>"` from the thread it woke: `found` when the operator should see what it found, `nothing` when there is nothing, `unchecked` when it could not check (a sign-in page, an address that did not open), and `done` only when its `--until-done` condition holds, never because the run is over; a run that reports nothing counts as `found`, and `done` on an automation without `--until-done` is refused (`automation_report_not_until_done`), so report again.
