# Code-owned identities, View feedback and names

- Code: `hide-core/src/coordination/human_turn.rs`, `hide-core/src/access.rs`, `hided/src/access.rs`, `hide-core/src/runtime/desk/opens.rs`, `hided/src/pane_auth.rs`, `hided/src/desk_host.rs`, `contracts/delivery-envelope.json`
- Index: [delivery.md](../delivery.md)

## Code-owned identities

The `factory:` name prefix remains reserved for compatibility with historical registrations.
No Factory recipient is active in this release.

Hide itself is a code-owned identity, `hide:<role>` of kind `hide`: `hide:memory`, the origin of the agent a Memory card's promotion starts ([ARCHITECTURE.md: Project sessions and Memory](../ARCHITECTURE.md#project-sessions-and-memory)), and `hide:conductor`, `hide:delivery` and `hide:input`, which sent Hide's notices as letters before they became status cells ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)) and send nothing now: the update that converts an earlier build's ledger ends a notice letter it left pending as `expired` (`Ledger::address_letters`, PRD letters-missions-simplify B25), and their names stay reserved.
Each `hide:<role>` that starts agents (`hide:memory`, `hide:desk`) is registered by its first spawn without a parent, which takes that record as the origin, since Hide has no pane to report (`coordination::executor::spawn`, `Actor::hide_owned`); `hide:memory` sends nothing and receives nothing; and a pane or agent name that starts with `hide:` is refused at registration like `factory:`.
A spawn is Hide AI's own when it is a handoff whose origin is that identity (`coordination::started::hide_started`): a pane agent's handoff has a pane's identity as its origin, so neither counts, and no branch or worktree name ever decides it.
Only that identity may give a spawn a `task` (`SpawnTask`: a `kind` code such as `memory_promote` and a `target` such as the card `m72`, the codes the screen words), on a handoff; any other caller that sets one is refused `task_reserved`, and the task is part of the intent, so the same intent with another task is an `intent_conflict`.
A receipt from before the task existed has none, and its agent and checkout are still Hide AI's, which the screen names `Hide AI` alone.
The kind is a closed set in code (`TaskKind`), and each known kind names its home, the screen that shows its work (`TaskKind::home`: `memory_promote` and `suggestion_apply` to the Hide AI tool's 제안 tab); a new kind cannot be added without naming one.
A kind this build does not know loads from the ledger as it was written, so a record a newer build wrote never fails the load or loses the rest of the ledger, and its agent stays an operator's row.
A new spawn of a kind with no home is refused `task_kind_unknown`, and the first time an agent of such a kind is seen the diagnostic log records `hide_ai.task_kind_unknown` once.

### Desk

`hide:desk` is Desk's agent (PRD Desk 1차, [ARCHITECTURE.md: Desk](../ARCHITECTURE.md#desk)): the process the core starts for the agent the operator chose, which has no pane and no checkout.
Each seat's process ([ADR 0066](../adr/0066-hide-bot-threads.md), Seats) presents a capability hided binds to its pid and start time (`Binding::Desk`), recorded with the caller id `hide:desk:<grant>` (`workspace_control::desk_caller_id`), the grant the process took at its open, never handed out twice, and the context `desk_context`: this machine, workspace and checkout `hide:desk`, no path.
A delivery command on it (`hide agent`, `hide letter`, `hide inbox`, `hide watch`) acts as the thread sitting in the seat that holds its grant, `hide:thread:<n>` (`Actor::desk_thread`, PRD Hide Bot 2 D-33), while that seat opens or holds its session open (`desk_authority`), and on this machine only, so a thread is one identity whatever seat or program it runs in next; once that seat let the process go (another thread took the seat, the seat closed, the process ended, Hide Bot was turned off) every command on it is refused `desk_not_running`, by hided before the core is asked (`Registry::validate` asks `Core::desk_grant_live`, the same rule outside its lock), and the capability is revoked with the process.
Sending its first letter (to a local agent or an agent on a paired machine this one opened) lazily registers the thread (`sender_thread_registration`, sharing `code_owned_record`) so its registration id stands as `from`, since a thread has no pane for observed registration, and its registration ends when the thread leaves.
Desk uses `admit_seat` in the same command table as the operator and [bot connections](../ARCHITECTURE.md#bots).
A seat's thread makes and conducts the missions it starts itself (PRD bot-thread-conductor D-20, B23): `hide mission create` and every command of a mission its own thread conducts need `Conduct` (`access::mission_need`), which `admit_seat` admits in hided and in the core alike and a connection is refused `bot_needs_agent`; another thread's mission, a node of another mission that bound the thread's registration among them, is refused `mission_not_conductor`, and a seat its process left `desk_not_running`.
At creation the thread uses the registered project named with `@` in the operator's newest message, then its bot's default project, then the bot's own working folder on the core running that thread.
The last is a plain folder and stays off the project lists.
A project chosen but unavailable on that core stops creation with `mission_thread_project_unknown`.
A worker cannot use a different bot's folder if its original bot has gone away (`spawn_bot_folder_unavailable`).
The mission keeps that checkout even when the next message names a different project.
A worker started without `--repo` uses the Git repository named by its node's `repos`, otherwise that checkout.
hided registers the thread before its create, so the Conductor record is the thread: `hide:thread:<n>`, its registration, and the agent session and profile its seat's process runs: no session until the seat's open names one, then whatever its own seat opens, a new session after a failed resume or one in the old profile after a switch too (`Runtime::desk_thread_run`, `follow_thread_conductor`); the Conductor is the thread, not a process, so a mission made before an open that then failed keeps no session until the thread's next open, and `hide mission show` names it `Hide Bot thread #<n>`.
A thread conducts one open mission, one waiting for its merges included (`mission_already_conducting`, naming that mission), a session it holds makes or takes none (`mission_thread_session`: a session whose row the thread keeps, as the core lays the row's Hide Bot owner, `BotOwner::thread_answers`), and what only the operator answers stays theirs: its `hide mission gate --pass|--fix` is refused `mission_gate_operator_only`, since its box takes an outside connection's words as well as the operator's, and its `decide --clear` takes the question back as withdrawn (an `answered` event with no source, the one answer no build writes, which an older build keeps when it writes the history again), so no decision a skip could rest on is kept; the operator's own answers come only from a window (`mission_answer`, `mission_attention`, `mission_end`, with `mission_handover` and `desk_approval`, are `Window` events, never a tool's).
A thread follows the mission record and the same command guidance as a pane Conductor.
A thread's next turn takes Conductor status cells and answers without a pane bell.
The core logs the thread number, mission id and kind at handover and acknowledgement and keeps the content out of those logs.
Only a successful turn confirms delivery, and the answer record keeps its place across restarts.
`hide links` and `hide session` read every Project's, since Desk is in none.
A thread runs in a seat of its own, and a spawn a seat's process makes is recorded on the thread sitting in that seat when it is accepted (`desk_caller_thread`), so the thread keeps its sessions' tabs ([ADR 0066](../adr/0066-hide-bot-threads.md)).
`hide thread list` and `hide thread read` are allowed and refused exactly as `hide session` is, but that every outside connection reads them, a bot connection its own bot's threads alone ([ADR 0023](../adr/0023-bots.md#bots)); `hide thread ask` is a seat's process's alone, refused `desk_ask_not_bot` for any other caller, and puts its question in the thread it runs for, which holds one: a new question takes the place of one still waiting, whose card then says it was replaced; it answers once the question is on disk, and is refused `desk_ask_unsaved`, to be asked again, when it could not be kept.
`hide file open <path>` puts the file in front of Desk's own desk: a file of a project Hide shows (`desk_file_ambiguous_device` when projects on two machines hold it), or one outside every project, which is the core's machine's and opens by a grant there as a pane agent's outside file does ([file-boundary.md, Outside pages](../browser-displays/file-boundary.md#outside-pages)), a window showing Desk shows the desk for it and a window on another screen moves nothing, and it brings no checkout forward ([ARCHITECTURE.md: Desk](../ARCHITECTURE.md#desk)).
`hide browser open <path or address>` puts a page there the same way: an HTML file is checked as that file is (`not_html` or `html_unavailable` when its host cannot read it as a page, a link out of the project among them; `path_outside_checkout` for a `..` that leaves it; `invalid_address` for a `file:` address of another host) and loads from its checkout on its machine with the address's query or fragment, and any other address loads on the core's machine; the answer names the page and its load, and says no agent drives it (`desk_page_operator_only`), and that a `--wait` was not read.
With no window that draws pages it is refused `browser_unsupported` before anything opens, a page Desk's desk does not take is refused by its own reason with nothing shown on the operator's window (on a full desk the tab looked at longest ago leaves instead), and a request id that opened something else is refused `request_id_reused`, as a pane's is.
`hide diff open` is refused it `desk_diff_unsupported`, a page's own new target and every other Workspace and View command `desk_has_no_checkout`.
A spawn a thread makes with `--parent here` is the thread's child: its parent is the thread's registration, which its letters, blocks and prompts reach and which wakes to answer them ([Work a Hide Bot thread keeps](../status-model/ownership.md#work-a-hide-bot-thread-keeps)), and it goes through the same places as any spawn of Hide Bot's (B34).
An intent names one session across Hide Bot's threads, since its queue, its cards and their marks are keyed by the intent alone while the ledger keys a spawn by its parent too: a spawn whose intent another thread holds (queued, started or ended), or one the ledger or Hide Bot's queue holds under no thread (`hide:desk` before threads were parents, a thread that left), is refused `desk_intent_taken` before any place in the queue or session is answered, and the thread that holds the intent asks again as before.
A seat's spawn without a parent is refused with `mission_spawn_parent_required` and tells the caller to use `--parent here`.
Arguments for the agent's own CLI after `--` are refused with `desk_spawn_args`.
`hide:desk` and each thread's `hide:thread:<n>` are in `code_owned_authority_current` while this daemon runs Desk and keeps that thread, so a spawn waiting in its queue starts after a restart as the thread that asked for it; a seat's `hide:desk:<grant>` holds there only while its seat holds the grant, so a command checked again after the seat let its process go is refused, and its capability holds only while its process runs.
A spawn of Desk's past its places (Settings › 봇, 8 at most) is taken into Desk's queue in `desk.json` and answered `{"queued":true,"intent","position","next_action"}` without running; asking again with the same intent answers the same place.
The core starts the first waiting spawn as the thread that asked for it (`hide:desk` for one queued before threads were parents) on an OS thread of its own when a place frees.
An unfinished start in the ledger reads starting, on its card and in its thread's work, only while a run carries it (`coordination::running`).
With no run it reads failed, also when hided ended under it and when an earlier build left it (with-hide/hide#4585); while the queue has it waiting, starting again or cancelled, its card is the queue's.
A mission's and a plan's cap go by `SpawnRecord::going` instead, which also counts a start whose agent is still owed its registration, so one whose agent rests unregistered reads failed here and keeps its place there.
The queue's failed job only adds the code that says why, and is all there is of a start refused before the ledger held it.
The card of a failed start follows the agent it left in its pane, open while that agent works or asks, only while the ledger owes that agent its registration (`identity_wait`), since the pane's id can name another agent's later.
`다시 시도` queues a failed start again, from the queue's job or else from the ledger's record (`SpawnRecord::command`), and resumes the same intent, so the unfinished record converges.
It is offered only while the start can go on: one that made no place yet makes it, and one placed goes on only in the pane it made, so once that pane is gone the card reads failed with nothing to press (`no_retry`).
The queue asks the thread's mission again for a start whose command names none, as one read back from `desk.json` or made from the record does (`desk_admitted`): a mission's worker starts as one, or fails with the mission's refusal.
The parent's watch follows an ordinary delegation.
Older stored starts keep their existing watch handling.
The job counts as watched once the watch's answer came back; a refused ask is logged (`desk.watch_refused`) and asked again on a later publish, three times at most.

### Delegating from the conversation

The bot works in the lasting conversation by default: answers, research, a table, a note on how work goes, a small edit.
A thread is for complex or long work only, since each needless one makes the bot harder to follow: the bot opens one when the operator asks for it, or when the work is a code change carried to its merge, goes on for days, or takes several agents or a mission (`hide-desk/src/instructions.md`).
Unsure, it begins in the conversation and moves the work with its findings once it grows that big.
It opens a thread with `hide thread open --brief <text> --intent <key>` while answering the operator.
The thread belongs to that bot and points to the bot reply of that turn, even before the first word.
The handover ends at the operator message and the brief carries the bot's authorship.
A retry with the same brief and intent during that turn recovers the original number.
A different brief or turn needs a new key.
The refusal (`intent_conflict`) names the earlier thread so a bot can read it first.
Bot openings share four of the eight waiting places across all bots.
At either limit (`desk_bot_posts_full` or `desk_posts_full`), tell the operator and wait for a seat.
Starting a session or creating a mission from the conversation returns `desk_open_thread` with the command to run first.
To hand work to another bot, the bot runs `hide thread call <bot> --body <text> --intent <key>` instead: a thread that bot leads opens under the same reply, path and caps, and the call is the first of that thread's talk ([ADR 0071](../adr/0071-bots-talk-in-a-thread.md)).
A bot of a device this one opens is named with `--device <device id>` beside its id, as `hide bot list` prints it; called from a bot at work for another device, the command is counted by that device's core, and a third device's bot is refused `desk_call_third_device` ([ADR 0072](../adr/0072-bots-of-another-device.md)).

`hide letter send hide:thread:<n> --kind request --intent <key> --body <text>` addresses existing work even before the thread has a registered child.
The sender and receiver keep the other thread's number on the letter.
A request from a conversation brings the finished work back automatically, and an answer the operator gives there to the thread's question does too; one they give in the thread stays in it.
Like opening work, a new request to a thread requires a turn carrying an operator message.
A summary alone cannot start another round of work, but a turn carrying both the message and results can.
The one exception is a talk between bots: a turn with no operator message may answer, with `hide thread call <bot> --thread <n>`, in a thread its conversation opened while that thread's talk has calls left, each call counted ([ADR 0071](../adr/0071-bots-talk-in-a-thread.md), The talk).
Use `--kind report` for a note or when the operator wants the answer left there.
`hide thread stop <n>` uses the same stop as the box, or cancels a post still waiting for its first seat.
Stopping the current turn leaves separate sessions running.
Opening and stopping require a live conversation on the owning machine.
Neither selects the thread or opens a View.
The [return trip](../status-model/ownership.md#work-a-hide-bot-thread-keeps) uses the same seat and turn dispatcher.

### Bots

On this computer, outside a Hide pane or a seat, a direct command acts as `Actor::operator`.
The bootstrap checks the peer and hided issues a one-shot credential.
A core from before 1.5.0 cannot read that ask and refuses it `invalid_request`, which a newer `hide` meets when it runs beside an older core, such as another computer's build in `~/.hide/host-helper`; the command then asks as it did there, bound to the registered checkout holding its folder (`workspace_cli::Credential`, with-hide/hide#4148).
When the folder belongs to a guest, the normal folder handoff or the bridge of a moved core answers instead.
Within a registered checkout the terminal keeps that project's Memory access.
The operator reads agents and missions, sends letters and reads replies with `hide inbox`.
A spawn without `--parent` is a handoff with the operator as origin, registered with the same stable session across commands.
A parent, a pane-bound action or a Conductor role still needs its own caller.

A [bot connection](../ARCHITECTURE.md#bots) talks only with its one bot and has no delivery commands.
A converted key acts as the operator, with the former name as its default post attribution.
The old delivery identity ends at upkeep (`end_gone_tools`), including its mailbox and watches.
The handoffs and descendants it started stay with the operator and keep the old starter in their records.
A later bot connection with the same name has a different id.

## The operator's View feedback

The operator is a third code-owned identity, `operator` of kind `operator` (`Actor::operator`), the sender of the letter a View feedback Send makes ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#view-openers-and-comments), PRD view-opener-feedback D-17).
Only the operator's window can submit `view_feedback_send`.
A command from the same operator cannot substitute for that screen event.
Its letter is a `report` and waits for no answer.
Its first line reads `Hide letter <id> from operator (operator) [report]` (`contracts/delivery-envelope.json`).
The letter rings the recipient's doorbell and waits for rest exactly as any letter does.
Its body lists each comment in its recipient's order: a page's URL, View id, selector, element text, source location when known and screenshot path; a file's or diff's path, line range, quoted lines and note; an image's or PDF's path, page, area and screenshot path.
What a page wrote (its selector, element text and source attribute) is kept to one line of plain words, and a path, address or quoted line has its newlines and control characters as spaces, so nothing but the operator's own note can start a line in the operator's letter.
A body over the 16 KiB letter cap is written whole to an attachment file and the letter carries a summary and its path.
Screenshots and that file are attachments: they travel over the recipient device's existing link (node protocol 33's `feedback` call), land in an owner-only folder per letter under the recipient machine's `letter-attachments`, and are removed with the letter; hided sweeps orphans at start, and one machine's attachments are capped at 256 MiB, past which the Send is refused with its reason.
A Send to a device whose link is down waits like a letter and says so on the View's line.
The comments leave their View only once the letter is stored; the ledger's outcome decides the rest: delivered drops them, expired returns them marked `Not delivered`.
A Send names its own request id, and Retry names only that id (`to` `retry`): the core sends again to the agent and Views the Send asked for, so a retried Send converges on the same letter.

## Names on the wire and on screen

A new agent may not register or spawn as `Hide`, regardless of case or surrounding spaces, and receives `reserved_name`.
An earlier registration under that name can still send letters and be reached by its registration id.

An agent has two kinds of name, and each is made in one place.

- The wire name is what a program reads and compares: the envelope header, the `name` of a letter's or a watch's sender, recipient, target and observer, an agent's `name` in `hide agent show` and `list`, and the `parent_name` the label worker matches a parent's request against.
  It is the name the agent registered under, or its stable registration id (`agent-12`) if it has no name or had registered as `Hide`.
  `hide letter send` and `--parent` already resolve that id; an agent that has not registered yet (one with no confirmed session) is called by the only identifier the engine gave it, its agent name there or else its pane id.
  `coordination::wire_name` makes it, the writing side (`mailbox::send`, `watch::start`) and the reading side (`link_parent_facts`) both call it, and nothing else may spell it, because the label worker accepts a parent's request as the child's work only when the two strings are equal ([status-model.md](../status-model.md#task-identity)).
  It never follows a screen title, which changes every turn.
- The screen name is what a person reads: the name it registered under, else the title Hide's screens give it while its pane hosts it, else its runtime's name (the bell line, the turn card's letters, the sidebar and Sessions rows).
  A name Hide made up for the pane (`hide-<kind>-<pane>`, a wake or a fork name, `fork::hide_made_name`) only spells a pane id, so it counts as none (`AgentRecord::screen_name`).
  It is derived when it is drawn and stored nowhere.
  A pane whose name or title would read as `Hide` rings with its registration id, so the conversation can place the sender by that id.
  A conversation record that only saved `Hide` or `hide` reads as a Hide notice.

A registration stores a name only when it has one of its own.
A parent that `hide agent spawn --parent here` registers for the caller takes the name the engine has for the pane, and none when it has none, so a pane id is never stored as a name (`AgentRecord::name` is optional, and an executor-made record drops a name that only restates its pane).
On disk the field stays a string on every record, so a build before this one reads the ledger this one writes: an unnamed record is written under its registration id, and reading a name equal to the record's own id or to its pane as no name turns that back (`AgentRecordOnDisk`).
A ledger written by an earlier build can hold a pane id as a name; reading it that way gives such a record no name, with no migration file, and a code-owned identity keeps its name, which is also its pane.
A letter keeps the endpoint names it was written with, so a letter written before this rule keeps a pane id in its history until its one-day retention ends.
`hide inbox` and a letter's envelope show the registration id of an unnamed sender, not its title, and show the pane id of a sender that has not registered yet (no confirmed session) and that the engine never named.

## A person's turn

`hide agent ask-human auth|permission <where>` declares a step only a person can take, `hide agent ask-human --clear` takes it down, and `hide agent show` reads it as the `human_turn` waiting cause ([status-model.md: A person's turn an agent declares](../status-model.md#a-persons-turn-an-agent-declares)).
Only a registered agent in its own pane may declare (`agent_pane_required` otherwise); a kind other than the two is refused `human_kind_unknown` with the next action of a letter to the parent, a place that is empty or longer than 300 characters `human_place_required` or `human_place_too_long`; any other place is kept as written on one line, a URL's query and fragment included, and leaves the ledger with its declaration.
The answer is `{outcome, agent, machine, declaration, operator_notified}`: `declared`, `unchanged` for the same kind and place, `replaced` for another, `cleared`, and `nothing_to_clear` when nothing stood, which is no failure.
Only the operator's identity settles a declaration (`operator_authority_required` otherwise), by its id, so a settle of one that no longer stands does nothing.
Done sends the declaring agent one letter from the operator, kind `report` under the intent `ask-human-done:<id>`, first line in the operator's language naming the kind as their screen did (`Done by the operator: Sign-in` in English, `운영자가 처리함: 인증` in Korean), since the bell types it into the conversation as theirs, and without the place, since the letter stays after the declaration is gone, so two presses or two surfaces send one letter; it wakes the agent when it sleeps, the one report that does (`Letter::wakes_a_sleeper`), and waits for no answer, so the row has no reply to wait for after it.
The letter is saved before the declaration goes, so a letter that could not be saved leaves the declaration for another press, and the diagnostic log says why (`ask_human.settle_failed`); a press while one is being written starts nothing more.
When the agent's pane is gone, neither drawn nor asleep, no letter can reach it, and Done takes the declaration down with none (`ask_human.done_unaddressed`); a pane still drawn that Hide has not yet seen, as right after a restart, keeps the declaration for another press.
The operator's own message to the agent takes the declaration down with no letter.
The diagnostic records `ask_human.*` carry the agent, its lineage root, its device, the declaration id and the kind, never the place.
