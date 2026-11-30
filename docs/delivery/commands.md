# Delivery commands, caller identity and the letter contract

- Code: `hided/src/cli_contract.rs`, `hide-core/src/runtime/delivery.rs`, `hide-core/src/delivery/mailbox.rs`, `hide-core/src/delivery/answer.rs`, `hide-core/src/runtime/tests/mission_letters.rs`, `hide-shell/src/retired.rs`, `hided/assets/guide.md`
- Index: [delivery.md](../delivery.md)

## Commands and caller identity

These commands, the `hide agent` commands among them, need the running daemon and a current agent pane in a registered checkout, or a connected bot's key ([Bots](identities-and-views.md#bots)); they work without an open renderer.
`hide guide` is an agent's guide to all of them, and to the Workspace commands and Project Memory, and needs neither: it prints `hided/assets/guide.md` with the full intent table (`hide_agent_hooks::intent_table!`) as its first section, so the guide and the `hide` skill cannot say two different things, and a skill or a hook that teaches an agent Hide points at it rather than copying it.
`hide guide <topic>` prints one section, named by its heading (`letters`, `agents`, `panes`, `operators-screen`, `automations`, `project-memory`, ...), and `hide guide` alone lists the topics before the whole guide; the session-start text (`hide_agent_hooks::START_CONTEXT`) is short and points at the topics, so every rule it no longer carries lives in its section ([agent-hooks.md](../agent-hooks.md#what-the-hook-returns-and-reports-back)).
The daemon binds the caller through the existing Workspace credential boundary and resolves the actual pane, provider and native-session identity from the engine.
Only a pane-bound caller is accepted: a checkout-bound caller (a plain terminal, or a tool shell inside Codex's shared app-server daemon) is refused `agent_pane_required` whatever pane it names, and its next step is to run the command inside the agent's own pane, or to run that Codex without the shared daemon (`--no-daemon`).
Hide's own code-owned identities are the exceptions, each with a credential of its own: Desk ([Desk](identities-and-views.md#desk)) and a bot the operator approved ([Bots](identities-and-views.md#bots)).
A pane hint cannot replace that binding: a pane-bound caller whose hint names another pane is refused `caller_identity_conflict`, and an absent, ambiguous or changed occupant returns an explicit error.
Each queued command revalidates the caller's pane against the prepared Workspace and checkout context before applying or saving; a moved checkout returns `caller_context_changed`.
Mailbox callers and new recipients require a positive native-session binding; a missing binding returns `native_identity_required`.
On the core's own engine every supported agent's integration reports the pane's session when it starts or the pane switches to another, so its mailbox identity is there before its first turn ([agent-hooks.md](../agent-hooks.md#which-session-is-the-panes)).
Two missing native references in the same pane never authorize retained mail.
A pane's public address can change while its native terminal and session stay the same.
The registration stores the terminal identity separately from its address; a unique fresh observation on the same device and engine scope with the same native session and agent kind continues that registration, letters, watches and spawn receipt in one ledger transaction.
A missing identity, another session, a reused address or an ambiguous terminal never proves continuity.

A letter is addressed to an agent, not to a pane: it names the registrations it is between (`from` and `to`, PRD letters-missions-simplify D-01, D-02), and its `recipient` is where that registration runs now.
A pane move, a wake, an archive resume and Reopen carry the registration (`coordination::rebind`), and with it every letter to it, which also gets three bells again when its earlier ones were spent on the run that ended (`Letter::renew_bells`, B6).
A send between agents that have no registration registers them first (`Runtime::prepare_as`), so a letter an agent, a tool or Desk sends always names one; `hide letter send` keeps its targets and its answer, which gains the two ids.
When an agent's conversation ends and another starts in the same pane of the same machine (the engine shows the same terminal with another session), the new agent takes the registration over in one ledger transaction, the one place this happens (`coordination::succeed`, B2): the old record ends naming its `successor`, and the successor takes the letters still waiting for it, rung as new letters are, the answers its open requests wait for, its children with their spawn receipts, its watches, and its roles in open missions (Conductor, node worker, checker; `Runtime::follow_successors`), and the old agent's parent (PRD letters-missions-simplify D-24): whoever answered for the agent before answers for the one after it, so a mission worker's successor is its Conductor's child and an operator's root is followed by a root.
The parent is the one answer to who answers for an agent, read the same wherever Hide asks it: the agent its row is a child of (the lineage writer writes it as the pane's `parent_pane`, [status-model.md](../status-model.md)), so its block is that agent's child cell and its asks rise through it rather than reaching the operator as a root's; the `parent` a letter is sent to; who hears of its heal (the line to go on, `Resumed`, `Could not wake`); whose report marks it to sleep; and, beside the agent itself, who may put it to sleep, archive or end it.
A role in a mission grants none of that: a Conductor that binds an agent it does not parent as a worker or a checker gets no say over it.
A successor that came with a parent or an origin of its own (a fork names its source) keeps it and takes no other.
A spawn that started the old agent keeps naming it, the child it was made with, and whatever counts the work now (a mission's or a plan's cap, a Desk card) reads the live agent after it (`coordination::at_work`).
The mission roles follow from what the ledger and the mission book hold, so a stop between the ledger's save and the book's leaves no role behind: the first ledger after a start, and the book when it loads, move every role an ended registration with a successor still holds.
An agent that ends with no agent after it in its pane ends the letters still waiting for it `no_recipient`, which only their senders see, under `returned` in `hide inbox` (B7); a letter a hook already handed it ends `delivered` without a receipt (`Ledger::end_letters_to`).
An answer to a letter goes to the agent that runs in its sender's place now: the sender's successor, or back to the answering agent as `no_recipient` when the sender ended with none.
An inherited Workspace capability follows the pane's caller alias only after the terminal identity and shell process birth still match, and its registered checkout context must remain the same.
Target names and pane IDs resolve against the daemon's current observations.
Each machine's engine numbers its panes, and an agent learns the numbers from its own machine's engine, so a bare pane ID (`w1:p2`) names the pane on the caller's own machine: a device agent's `w1:p2` is that device's pane, and the core's own agent's `w1:p2` is the core's.
A bare pane ID never reaches a pane on another machine, even when only that machine has the number: the command is refused `target_unavailable`.
A pane on another machine is reached by the agent's name or registration ID, or by the full address of a device's pane, `remote:<device>:pane:<id>`.
An agent or a pane that another machine's own core keeps is named `core:<device>:agent:<id>` or `core:<device>:pane:<id>` ([Another machine's agents](ps-and-machines.md#another-machines-agents)); `remote:<device>:…` names only what this core keeps on that machine.
One machine can hold a pane of each with the same engine id, so the two forms never stand in for each other.
Every pane an answer names is the address its caller uses as written, and no caller builds one from `device_id` and `pane`: one function spells it (`address::pane_for_caller`), from who reads the answer (`Actor::pane_reader`).
`hide ps`, `hide agent spawn`, `list`, `show`, `hide agent read`, `hide pane read` and `hide pane send` name a pane of the caller's machine bare and any other pane this core runs `remote:<device>:pane:<id>`, the core's own node included for a device's caller; `hide agent end` answers `pane` with what became of the pane instead.
Every command reads those addresses back through one reading (`address::named_pane_id`), which takes `remote:<the core's node>:pane:<id>` as the node's own pane, so `hide agent show`, `hide agent read`, `hide letter send`, a watch and `hide pane read|send` all take what an answer gave.
An agent of another machine's core that asks this one (`Actor::core`) is answered with this core's panes as `core:<this machine's device id>:pane:<id>`, a refusal's pane included (a spawn that stopped partway), so its own core passes the answer on unchanged; a core of an older build answers its panes bare, as before.
The reference the shell copies for a device's pane (Copy name and ID, a dragged agent row, a pane's `@`) carries that full address, so an agent anywhere can read, type into or write to it as written; a pane of the caller's machine is copied bare. The shell writes it for the operator of this machine (`web/src/agentReference.ts`), by the same rule `address::pane_for_caller` follows for a reader on this machine.
`hide guide panes` says so, and the `pane_unavailable` and `agent_unavailable` refusals name both full addresses in their `next_action`.
The same reading applies to the pane IDs of `--actor` and `--observer`.
A name that two machines share, such as the default `hide-claude-w1-p2`, is refused `target_ambiguous`.
A letter's target `parent` names the sender's own parent, the registration that answers for it, because a child is never told its parent's id; it wins over an agent registered under that name, and a sender with no parent is refused `no_parent`, whose `next_action` says no agent answers for it.
Each refusal's `next_action` says so: `target_ambiguous` points to the registration ID from `hide agent list` or the full address, and `target_unavailable` says a bare pane ID names a pane on the caller's own machine and points to the name or registration ID; neither is told to retry.
A letter may also go to a registered agent Hide put to sleep, by its name, registration ID or the pane it sleeps in (PRD mission-worker-sleep B1): the agent no longer runs, so no observation answers for it, and the registration whose pane keeps its sleep record for the same session, or whose ID a dormant record holds, is the recipient ([ARCHITECTURE.md: Sleep by mission, letter and command](../ARCHITECTURE.md#sleep-by-mission-letter-and-command)).
The letter is pending at once; a `request` or `block`, and the operator's Done on a person's turn, wakes the agent with its conversation resumed, at most four such wakes at a time, in the order the letters came, and the letter is handed over by the usual bell once the agent is back, while any other `report` or `progress` waits for whatever wakes it next (`Letter::wakes_a_sleeper`).
Until a bell names a letter (its own, or another one's typed after it, since a bell at rest names every letter waiting and the prompt hook that takes it is handed them all, while Codex, Grok and a kind with no prompt hook get the others through `hide inbox`) or a prompt hook is handed it, no automatic sleep (the hours, memory pressure, a finished mission node or report) takes its recipient, so an agent a letter woke stays awake through the doorbell's quiet period; a `progress` letter, which no bell rings for, holds no one awake (`Ledger::unannounced`); a letter whose bell was typed and not taken still wakes its recipient after a later sleep unless it already woke it once ([ARCHITECTURE.md: Agent sleep](../ARCHITECTURE.md#agent-sleep)).
A wake refused before it typed anything, for a cause that passes on its own (the pane's machine could not take the input now or read its shell, a program still held the pane's terminal, another change of its holder held its turn, or the link lost the answer), is tried again after 5 seconds and then 10, three wakes in all, so a passing refusal no longer ends a letter at once (with-hide/hide-private#660, #675).
A wake that fails otherwise (it may have typed the start, its folder is gone, its profile, launch choice or name is refused, its shell had not finished starting or waits for a key), or the third wake refused for a passing cause, leaves the `request` and `block` letters that waited on it pending without a wake of their own, and the sender's cell for that letter says so, naming the recipient and why ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)); the next `request` or `block` tries the wake again, and the letters' bells bring them once the agent is back (B6).
A connected device recipient uses its node's pane service over that device's existing SSH link; the credential fixes its device, link, pane, sender and kind, and losing the link revokes that credential immediately.
The only ledger remains on the controlling daemon.
A disconnected device hook finishes within its two-second budget with no letters, leaving them pending in that ledger.

An installed hook carries the state folder of the daemon whose kit wrote it, independent of the agent shell's `XDG_STATE_HOME`.
The helper sends its hook requests, the pull and the confirmation alike, to that captured route only when `HIDE_STATE_DIR` is absent or empty; capability validation and caller binding remain the daemon's ([agent-hooks.md](../agent-hooks.md#what-the-hook-returns-and-reports-back)).
This keeps a Dock-launched app reachable when the shell uses another state home or the agent omits Hide's environment from a hook.
After a state move, the next kit pass rewrites an unedited generated route to the running daemon's folder, while an operator-edited command waits for Reinstall.
Until then, a missing old daemon leaves the letter pending and records the helper's existing `intake.failed` diagnostic with code `unavailable`, rather than confirming mail it did not deliver.
See [agent-hooks.md](../agent-hooks.md#what-is-written-and-where) for the argument, install versions and the separate pane-report protocol, which stays at 8 through this update.

```sh
hide letter send child-name --intent task-question-1 --body 'Please report the check result.'
hide letter reply letter-1 --intent task-answer-1 --body 'The check passed.'
hide letter show letter-1
hide letter ack letter-1
hide letter cancel letter-1
hide inbox
hide inbox ack letter-9~3f9a1c2b7d4e
hide watch start child-name
hide watch list
hide watch stop watch-2
hide letter send parent-name --kind progress --intent task-plan-1 --body 'Plan: core first, then web.'
hide letter send parent-name --kind report --intent task-complete-1 --body 'The check passed.'
hide letter send child-name --intent task-stop-1 --body 'Stop and report what you have.' --force
```

`hide letter` was spelled with the topic word `request` until the command line's one-name-per-thing pass; that spelling (`request send`, `reply`, `show`, `cancel` and `ack` after `hide`) still runs as the same command for good, because session files, an operator's edited skills and calling tools keep it, and the contract keeps those entries marked `retired_for` ([The contract a calling tool checks](#the-contract-a-calling-tool-checks)).
`request` stays a letter's kind (`--kind request`) and the verb of `hide device request` and `hide bot request`.

A `request` or `block` letter waits for an answer; a `progress` letter is an interim report, such as a plan or a checkpoint, and a `report` letter says the work is finished.
Only a `report` ends the parent's watch on its sender ([Watch activity and completion](notices-persistence-watch.md#watch-activity-and-completion)), so a child that has more to do after what it writes sends `progress`.
A `report` to its parent also puts the child to sleep once it rests off the operator's screen, without waiting for the idle hours, and its next letter to its parent of another kind, or a letter to it that would wake it asleep (a `request`, a `block` or the operator's Done on its person's turn), takes that back before it sleeps; a child whose pull request's checks still run sleeps once they end; a `request` or `block` wakes it with its conversation afterwards ([ARCHITECTURE.md: Sleep by mission, letter and command](../ARCHITECTURE.md#sleep-by-mission-letter-and-command)).
A mission checker's `hide mission record` of its `review` or `verify` line is its report, with no letter: it puts the checker to sleep the same way, and its parent's watch on it ends as a confirmed report ends it (below); the next round's cell wakes it ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)).
`hide guide` tells an agent to send `progress` at a plan, a change of direction or before a long wait, not at every step, since its recipient reads only its newest three in full ([One bundle per handover](letters-while-working.md#one-bundle-per-handover)).

No bell rings for a `progress` letter, at rest or at work, `--now` included (`Letter::rings`): it is news, never the reason a turn starts, and it rides whatever next hands its recipient's letters over.
On Claude Code and Codex that is the bell of another letter, at rest or mid-turn, whose line counts it among the letters waiting and whose prompt hook hands it over in the same bundle, or `hide inbox`; an operator's prompt hands over no letter body, only the count line, and a status cell's bell takes no letters ([Hide's notices are status cells](notices-persistence-watch.md#hides-notices-are-status-cells)).
A kind that takes letters at its tools takes it at a tool call once its wait is over, as any letter ([Letters while the agent works](letters-while-working.md#letters-while-the-agent-works)), but at Grok's turn end only beside a letter that rings, since that handover continues the turn; OpenCode, Pi and omp take it on their next prompt too; asleep, it waits for whatever wakes the agent, as before.
A `--force` progress letter keeps the bell its sender asked for, and one whose forced bell was refused rides like any other.
So a letter that needs its recipient to act is a `request` or a `block`, never `progress`; a worker that stops without saying so is still raised by its stopped warning and its watch.
The doorbell logs the wait as `doorbell.held` with `rides_next_handover`, a hold that is not the operator's to lift, so no pane shows it waiting and a mission's map never counts it as held.

The recipient can acknowledge or reply; the sender can cancel.
A `request` or `block` letter waits for its answer until one of four things ends the wait: the recipient replies, the sender cancels, either side's registration ends, or 24 hours pass since it was sent ([Persistence, clocks and limits](notices-persistence-watch.md#persistence-clocks-and-limits)).
When the last two end it, the letter keeps its `state`, `waiting_answer` turns `false`, `finished_at_unix_ms` is set, and `answer_wait_ended` says why: `party_ended` or `deadline`; it is `null` on every other letter.
The sender reads it in the answer of `hide letter show` (and in every other answer that carries the letter); `hide inbox` lists the same letters as before and does not announce a wait that ended.
A letter that ended its wait without an answer no longer counts against the open-letter limit, and the recipient can still reply to it by the same rules.
It is still a retained letter: it leaves the ledger one day after its wait ended, or earlier when the 5000-letter total is full and it is the finished letter that finished first (see [Persistence, clocks and limits](notices-persistence-watch.md#persistence-clocks-and-limits)).
Acknowledgement is the recipient's receipt for every agent kind: only the recipient's own pane and native session can acknowledge (`hide letter ack` from a pane-bound caller is the only path, with no operator or helper path), so it records `hook_confirmed: true` and ends a matching report watch (a `progress` letter ends none); a reply separately closes the original request's answer wait.
Retry the same intent after an interrupted call: the same sender identity, intent, recipient, kind and body return the newest such letter during its retention period, including after cancellation or delivery, for one day after the letter finished or until a full ledger drops it first; a send with the same intent after that creates a new letter.
The recipient is matched by the name, registration id or pane id the send names, and the store is handed the recipient of the letter the core found the send repeats, so a retry still converges after the recipient left and never answers with a letter under the same intent to another agent.
The same intent to the same recipient with another body is a newer version: it ends the letter still waiting under that intent `superseded`, and the answer names the new letter (PRD letters-missions-simplify D-04, B5); to another recipient, as another kind or as a reply to another letter, it is a letter of its own, so no send is refused for the intent it reuses.
A body is compared on what its sender wrote: a report keeps how many bytes of its body that was (`Letter::written`) when the core appended the list of Views its sender opened, so the same words again are the same report, and fewer words, even the start of what it wrote, are another body.
A superseded letter whose recipient's hook took it before it was replaced keeps that late receipt and stays `superseded`, as a cancelled letter does.
A reply is the same letter when it answers the same letter with the same body, and another body under its intent is a newer version of the reply.
Use a new intent for a new letter, and the same intent for a newer version of one.
The envelope identifies the sender and letter kind; it is not a session-level authority or anti-forgery proof.
The current first-line format is `Hide letter <id> from <name> (<agent>) [<kind>]`, with independent writer and transcript-reader examples in [delivery-envelope.json](../../contracts/delivery-envelope.json).

A pane of another Hide's work on this machine, while that Hide is not connected, has no core to ask: `hide letter send` there is kept by the pane's node and answers `{"queued": true, "intent": …}` (the `queued` answer of the contract), and the letter is recorded with its id once that Hide is back, under the same intent, as its sender's whether or not the sender's pane still runs then.
A full box refuses the send `outbox_full`, a box the node could not write `outbox_unavailable`, and every other command there answers `owner_offline` at once; the contract's `away` section lists the three with their next actions ([ARCHITECTURE.md](../ARCHITECTURE.md#a-guest-nodes-events-while-its-core-is-away)).

### Who may read a letter

`hide letter show <id>` answers a letter's sender and its recipient, and every other caller is refused `letter_unavailable`, as for a letter that does not exist; its `next_action` says to ask the agent that named the letter for its body.
The other readers are the agents bound to a mission node, its worker (`agent_id`) and the checkers bound to its lines (its reviewer and verifier): each may read a letter between the mission's Conductor and another agent bound to that same node, either way.
A Conductor hands a node's work around by a letter's id, the worker's design to the reviewer and the review to the verifier, so without it the checker was refused the letter it was pointed at and asked for the text again (with-hide/hide#2298), as the worker once was for its reviewer's verdict (with-hide/hide-private#656).
The core works the pairs out under its lock from the mission book at each call (`MissionBook::node_letters_read_by`, `Runtime::node_exchanges`): the reader is bound to the node, the other party of the letter is the Conductor of the same mission, and its writer or recipient is another agent bound to that node.
It hands them to the store as data (`Authority::also_reads`), and the store alone decides the read (`mailbox::show`), so what a read answers is the same for every reader.
An agent of another node, of another mission or of no mission, an agent its node no longer binds, and a letter of the node's agents to anyone but the Conductor, such as the worker's letter to its reviewer, are read by nobody beyond the letter's own two parties.
The grant is a read and nothing else: taking the letter in, cancelling it and answering it stay with its sender and recipient (`mailbox::authorized`), and an agent of the node that tries is refused `letter_unavailable` as before.
`hide-core/src/runtime/tests/mission_letters.rs` holds the boundary.
`<name>` is the sender's [wire name](identities-and-views.md#names-on-the-wire-and-on-screen), and so are the names of a letter's and a watch's endpoints in every answer.
A batch keeps the first letter's sender attribution in the request view; neither later headers nor older delivery formats select a sender.

### The contract a calling tool checks

A tool that runs these commands from a program (such as a dispatch client) checks the installed `hide` before it calls one.
`hide version --json` answers `{"version", "commit", "contract"}`: the version the build reports, the commit it was built from (`null` for a debug build given none, or a build from a tree with no Git), and the `sha256:` digest of the command contract; neither it nor `hide contract --json` needs a daemon or a pane.
`hide contract --json` answers that contract:

- `format`: the document's own format, now 2.
- `commands`: each command's words, its positional `arguments` with their value types (`"required": false` on one it takes without, which leaves out every argument after it, and `value_with` naming the option that widens what it admits: `hide pane send`'s text is `text`, and `paste_text`, line breaks and tabs too, with `--paste`), `repeats_at_most` for a last argument that repeats, its `options` (each with `name`, `value` type or `null` for a switch, `required`, the options it `requires`, the ones it `conflicts` with, `--` among them for one that cannot come with the words after `--`, such as `hide mcp add`'s `--url`, and an argument the option stands for, such as `hide browser click`'s `target` beside `--text` and `--xy`, `values` for an option whose value is more than one word, such as `--xy <x> <y>`, and `repeats_at_most` for one given more than once), `needs_one_of` for a command that needs at least one of the arguments and options it names (`hide pane send`: its text, a `--key` or `--enter`), what `rest` passes through after `--` (or, on `hide browser`'s page commands, that the words after it are the command's own arguments, one of which may start with `--`), the names of the `answers` it can return, and, where the contract declares them, the `refusals` its own rule answers with; those are not every failure, since every command can also fail for the daemon, the pane or the ledger.
- `value_types`: what each value type admits (`text`, `key`, `body`, `paste_text`, `approval`, `unsigned`, `change_request` (a change request's number, bare, with its host's label `#12` or `!12`, or its address), `one_of` with its `values`, `either` with the two value types it lists under `of`, `word` and `words`, which a word that starts with `--` can be: one word taken as written, and free text to the end of the line, such as `hide memory add`'s, and `any` and `filled`, a `hide browser` value taken as written, empty or not, whose leading `--` goes after the command's `--`).
- `envelopes`: for each topic, where the printed line carries `ok`, the `answer` and the failure `code`; a failure also exits non-zero.
  The commands of `browser`, `file`, `diff`, `view`, `links`, `session` and `memory` are in `commands` with their words, arguments and options, but their answers are not in the contract yet: they name no `answers`, and those topics have no envelope, since their commands do not print one shape today (`session fold-ask` names its answer, `fold_ask`, which it prints like a `hide agent` answer).
- `bot`: how a bot is chosen (`choose`, the variable `HIDE_BOT`), its `modes`, and the refusals any command may answer a bot with, each with its next action.
- `away`: the refusals a command may answer in a pane of another Hide's work on this machine while that Hide is not connected.
- `renamed`: what format 1 printed under another name, old to new, under `codes` (refusal codes and the one automation code), `fields` (answer fields), `answers` (answer names), `variables` and `sections` (the document's own top-level sections).
- `answers`: the JSON Schema of each answer, and `digest`, the `sha256:` of the document without it, its keys sorted and written compactly.

A caller compares the digest it was written against, or the commands and options it uses, and refuses a mismatch before running anything.

The contract only grows within a `format`: a caller looks a command up by the words it types, its arguments by name and its envelope by topic, so none of them leaves the document while the CLI still runs it.
A renamed command keeps its old spelling for good, read as the command it is now by the one retired-words table every reader of a `hide` command shares (`hide-shell/src/retired.rs`), and keeps its entry: the current entry's own arguments, options and answers under the old words, with `retired_for` naming the command it is now (the entry `plan set` carries `"retired_for": "task set"`, and `request send` carries `"retired_for": "letter send"` with its argument `target`, so a tool written against `request` still finds every command, argument and type it checks).
A renamed option stays in its command's `options` with the value type it had and `retired_for` naming the option it is now, and a retired topic word keeps its key in `envelopes` beside the new one (`plan` beside `task`, `request` beside `letter`).
`retired_words` lists the table's command rows (`{"old": ["plan"], "now": ["task"]}`), rows that keep a longer old spelling as it is included, for a reader that reads old spellings in text.
A list of options a command takes any of (`conflicts`, `needs_one_of`) names a retired option right before the one it is now, while `requires`, which takes all it names, names only the current option: a caller reads a retired option through its `retired_for` before it reads `requires`.
An argument's name and a value's type do not change within a `format`.

Format 2 is the one release that renamed what Hide prints rather than what a caller types: a machine that runs panes is a device and an outside tool a bot, so `machine_unknown` prints `device_unknown`, `access_revoked` `bot_revoked`, an answer's `machine` `device_id`, the section `access` is `bot` and the variable `HIDE_ACCESS` is `HIDE_BOT`.
Every typed spelling of format 1 still runs and keeps its entry: the topic word `access` is the retired spelling of `bot`, `--machine` of `--device` on each command that took it, and `HIDE_ACCESS` is still read beside `HIDE_BOT` (both set to different names is refused).
A tool written against format 1 moves by the `renamed` map: it reads each old code, field and answer name it knows through it, and nothing else of what it reads changed name.
The names change only where the command line prints: the core, the screen, the phone and the link between two Hides keep the old words, so a Hide of an earlier version on the other end of the link sends and receives what it always did, and the command line prints its answers by the new names like this Hide's own (`hided/src/cli_answer.rs`, from which `renamed`, the codes each command declares and the answer schemas are written).
A field is renamed only where the command's own answer carries it, never inside what an answer passes on as it was written, such as a plan, a letter's body or a mission's legacy `checkers`.
The verbs one Hide runs on another (`hidden`), `hide version`, `hide status` and `hide contract` print as they did.

A calling tool offers neither a `retired_for` nor a `hidden` entry to a person; `hided/AGENTS.md`, Renaming, owns how a rename is written.
The CLI admits only the commands and flags the contract names (`hided/src/cli_contract.rs`), its tests hold each parser to the table, and the answer schemas come from the core's answer types (`hide-core/src/delivery/answer.rs`), so a changed command name, option or answer field changes the exported contract.
A command whose standard output is closed by its reader (`hide agent list | head`) ends quietly with status 141 and prints nothing to standard error; `docs/ARCHITECTURE.md`, The platform layer, owns the rule.
`contracts/hide-cli.json` is the committed copy, and a test fails until it is regenerated with `target/debug/hide contract --json | python3 -m json.tool > contracts/hide-cli.json`.
A merge of main into a branch merges the file command by command through a git merge driver a clone registers once (`docs/BUILD.md`, Merging contracts/hide-cli.json).
