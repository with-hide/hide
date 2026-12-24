# 0068. A Hide Bot seat gets Hide's hooks

- Status: Accepted
- Date: 2026-12-04
- Code: `hide-agent-hooks/src/pane.rs`, `hide-agent-hooks/src/delivery.rs`, `hided/src/pane_auth.rs`, `hided/src/hook_request.rs`, `hide-core/src/memory_hook.rs`, `hide-desk/src/instructions.md`

## Context

[ADR 0032](0032-desk.md) started Hide Bot's agent with no `HIDE_*` variable but its capability, in a folder no checkout holds, so a Hide hook did nothing in a thread.
A thread's agent therefore ran without what an agent in a pane gets from the same hooks: the operator's global instruction, the guide table, Project Memory, the project's open sessions and the opener guard.
Desk's instructions repeated a part of that by hand and told the bot not to do the work itself and to spawn a Conductor rather than ask, so a bot and a pane given the same request answered differently.
The operator decided on 2026-12-04 that a bot is an agent like a pane's: it gets the same hooks with the same content, and only the thread's own facts stay in its instructions.

## Decision

### A seat is a hook caller

The helper reads a process with no pane variable (`HIDE_PANE_ID`) but a capability (`HIDE_CAP_REF`, which Desk sets, with `HIDE_DESK_SEAT`, and nothing else in its environment does) as a Hide Bot seat (`hide_agent_hooks::pane::in_seat`); Pi's and omp's extension reads the same rule.
hided proves it from the capability the core already handed the seat: a hook request with no pane whose token names a live Desk capability, bound to a process the caller descends from, is that seat's (`Registry::seat_caller`), and is answered with the seat's own token, so a seat has no second credential and no new grant.
The same token from a process outside the seat's tree is no seat and falls to the checkout proof every hook has.
The seat's identity acts from the moment its process is bound, not from the moment its session opens: an agent runs its session start's hooks while it opens the session, so the worker tells the core the grant at the bind (`SeatReport::Bound`), and a process that never opened its session takes the grant with it.
The core answers the seat for its thread's bot's default project, when that project is registered on this machine (`desk_seat_context`): the global instruction, the guide table, the Memory index and cards, and the project's open sessions, as a pane of that project gets them.
A bot with no default project gets the global instruction, the guide table and its bot's own Memory, and no project's Memory.
The index the seat is given points at the cards, so the seat reads them the same way (`hide_core::access::Need::Project`), while a change to a card, its stale report included, stays an agent's in the project, and a seat whose process no longer holds its grant is refused.
A seat is given two Memories whose cards the store numbers alike, its project's and its bot's own while that is on, both from its hooks in one answer, the project's first (`Runtime::desk_seat_memory`, `hide_core::memory_hook::joined`): a session start, the start an agent runs again after compacting its context, and each prompt carry both indexes or both matching cards, so a question asked after another, or after a compaction, still finds the bot's (mission-163 fix d1, where the bot's index, given only in the first message, was lost to a compaction or buried under a long handover).
The two share the one quota a pane's Memory answer has (`hide_memory::hook::RENDERED_TOKEN_LIMIT`, `memory_hook::seat_within`), so the hook's quota and the session start's length hold as a pane's do: when both together pass it, a side that needs at most half keeps it and the other is read again within what is left, else each within half, its least salient cards giving way, and a side left empty by half gives the other its whole read; a side whose read missed its deadline or failed keeps the start owed while the other's context still goes.
Only an agent whose own hooks give no Memory gets its bot's index in its first message instead (`AdapterId::memory_by_hooks`), so no agent is given it twice: Grok, whose adapter row declares `memory` unsupported because its session start adds no context, and an agent a definition file adds, which runs no Hide hook.
A bot's card is named by the bot (`b3:m12`) and a project's keeps its bare name (`m12`), as a pane's always did (`hide_memory::owned_card_name`).
Each index names its source in its first line, Project Memory's and bot `b3`'s own, and the bot's says to read the matching cards of both and name each source in the answer (`hide_memory::Injection::context_of`), so a reader given both never takes one card for the other and still reads the project's when the bot's Memory is off (mission-163 fix ②).
`hide memory show` answers when a card was learned and last changed (`learned_at_unix_ms`, `updated_at_unix_ms`), which the command line writes in the caller's zone as `hide thread search` writes its matches' times, so an agent can date what a card says (mission-163 fix ③).
`hide memory show` reads a card in the Memory its name says (`hide_core::memory_command::CardId`, the one reading of a card's name, and `PreparedMemory::memory_of`): a bot's card only in that bot's own seat, while its Memory is on, and a bare one in the bot's default project, found by `desk_seat_context`; a card of another bot, or a bare one where the bot has no default project, is refused, never read as the other Memory's card, and only `show` takes a bot's card.
`hide memory search` lists the cards of both, the bot's first, each by the name it is shown by, and only the bot's where it has no default project.
A seat gets no Workspace note, since its capability binds no checkout, and its start text is a pane's less what only a pane has, its own checkout (`hide checkout show`), a pane beside it (`hide agent spawn --beside`) and a diff shown beside it (`hide diff open`): both are made from one list of lines, with the caller's kind choosing (`hide_agent_hooks::runtime::start_context`), so the two never drift apart.
The opener guard holds in a seat as in a pane, in every agent's hook, plugin and extension.

### One path for letters and questions

A thread's letters keep the one path they had: the core hands them with the thread's next turn ([ADR 0066](0066-hide-bot-threads.md)).
So no hook, plugin or extension of a seat asks for a letter (`delivery::pull_answer`), and hided refuses a letter pull or confirm from a Desk capability (`letters_with_thread_turn`), so none reaches the bot twice.
A seat's open question is the one its thread holds for the operator, read or not, until answered or folded: its own `hide thread ask`, a reply Hide AI read as a question, or a session's it left to the operator, given at each prompt in the open-questions slot a pane's session gets (`GiveScope::Thread`, `desk_seat_question`); a card that waits is not on it.
A main conversation's seat gets none there: what waits over its box, its own questions and its threads', comes with each message the core sends it (`Runtime::desk_with_checks`), so every agent has it, one whose prompt hooks add no context too, and exactly with the operator's words that may answer one (mission-181, 2026-12-23).
A seat reports no turn, subagent count or session to a pane row: its thread's state is the core's own.

### The folder a seat works in

A bot's default project is where it starts work, not a boundary: the bot works across the operator's projects as an agent in a pane can, and hands work to a session or asks about a mission by the pane's rule, a bot with no default project too (operator decision, 2026-12-04).
Its seat's agent still runs in the bot's own folder, Desk's working folder for the default bot, as before.
Every reader of an agent's sessions finds them by the folder the agent kept them under, on this machine and on a device (Sessions, Memory, labels), so a seat started in a project's folder would be read as that project's session, learned into that project's Memory and not into the bot's.
In its own folder a seat's conversations are learned into the bot's own Memory wherever it works, and every thread loads its session where it was made.
The hooks answer the seat for its bot's default project, as a pane of that project (the project's Memory cards and sessions), and with its bot's own Memory beside it, read in the bot's folder's Memory ([A seat is a hook caller](#a-seat-is-a-hook-caller)).
The default project's own agent files (its `CLAUDE.md` or `AGENTS.md`, its agent settings and project hooks) do not load for a bot, as for any agent working outside its own folder; big work in a project goes to a session there by the pane rule, which loads them, and Hide's project guardrails still hold, since they judge a call by its path.

### Every agent

Each agent's ACP mode runs the operator's own hooks, measured on 2026-12-04: Claude's adapter loads the user, project and local settings; Codex's adapter runs `codex app-server`, which runs `hooks.json`; agy's `acp` and Grok's `agent stdio` run their hook files; Pi and omp load their extension folder in RPC mode.
Pi's and omp's extension served only the host's TUI, so it now counts a seat's RPC session as its own (`root`), which no other RPC session is.
Grok's session start adds no context in a pane either ([INSTALL.md](../INSTALL.md#what-each-system-supports)), so a Grok seat gets the opener guard and nothing at its start, as a Grok pane does, and its bot's own Memory in its first message.

## Consequences

A bot follows the operator's global instruction and Project Memory, and asks about a mission for complex work, as an agent in a pane does.
A bot edits a project's files with the approval mode its agent runs with in a terminal, beside the operator and the project's panes; Desk's instructions send work that changes code another session is changing, or that ends in a pull request, to a session on its own branch.
Desk's instructions keep only what differs in a thread: no pane, the thread commands, the work across projects, the parent role and the chip formats.
A seat keeps what its session start owed in a record of its own, named from its capability reference, so a start whose answer missed its deadline is given with the next prompt as in a pane, and a record goes once its seat's reference is gone ([hook-records.md](../agent-hooks/hook-records.md)).
