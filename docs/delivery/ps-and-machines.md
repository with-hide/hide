# What runs now and another machine's agents

- Code: `hide-core/src/runtime/ps.rs`, `hide-node-link/src/address.rs`, `hide-core/src/runtime/mission_report.rs`, `hided/src/peer_core.rs`, `hided/tests/it/pairing/core_letters.rs`
- Index: [delivery.md](../delivery.md)

## What runs now: `hide ps`

`hide ps` prints every live pane and the agent in it as one tree: project, checkout, tab, then pane, with each delegated agent under the agent that delegated it.

```text
herdr-ide  /Users/me/projects/herdr-ide
└─ checkout main
   └─ tab Agents
      ├─ w9J:pHA  conductor-spec [agent-12829]  claude  going  "Conductor 관리"
      │  └─ wVD:p2  hide-ps [agent-12894]  claude  going  "hide ps"  (watched by conductor-spec)  @ worktree feat/hide-ps · tab hide-ps
      └─ w9J:p12  terminal  "zsh"  <- you
```

Every pane is printed once.
A pane whose agent has a live parent (the lineage the sidebar draws, [status-model.md](../status-model.md#where-a-parent-comes-from)) is printed under that parent, followed by `@` and where it lives when that is not the parent's tab, and is not printed again in its own tab; a tab or checkout that holds only such panes is not printed.
An orphan, whose parent is gone, is a root again and prints in its own tab until another agent of the same project adopts it with `hide agent adopt <id>` ([Delivery commands](commands.md#commands-and-caller-identity)).
A row reads: the pane's address as the caller passes it (bare on the caller's own machine, `remote:<device>:pane:<id>` on another), the agent's name and registration id, its kind, its state, its title in quotes, the open mission it conducts or works a node of, and who watches it; a pane with no agent reads `terminal` and its own title.
A Conductor is named as one only while its pane runs the Conductor's session (the map's `present`), and a worker by its registration; when the mission record could not be read, the answer's `missions_unreadable` is true and the tree ends with a line that says so, rather than drawing no mission as if there were none.
The state is the row's mark as every surface draws it ([status-model.md: The mark](../status-model.md#the-mark)): `turn`, `going`, `waiting`, `done`, `unread`, `quiet`, `unknown` or `asleep`, and `disconnected` for every agent on a device that does not answer.
A registered agent's state is its life first, the one `hide agent list` gives ([Agent registration and spawning](registration.md#agent-registration-and-spawning)): `ended` for an ended registration, then `disconnected` on a device that does not answer, then `asleep` while Hide holds it asleep and `closed` while its pane is closed for Reopen closed or waits for Retry with its shell gone, and the row's mark only while it runs; a live registration no row draws reads `unknown`.
A device's projects carry `@ <device>` on their line; its panes are the last ones Hide had from it while it does not answer.
After the tree, `Agents not in a pane` lists the live registrations no pane on screen holds (a sleeping agent, an older registration of a pane that now runs another session), and `--all` adds `Ended agents`, the ended registrations.
`--here` keeps every pane of the project of the pane it runs in, with its agents' delegated agents wherever they live (a pane of the project whose parent lives in another project is drawn in its own tab), and is refused `here_unavailable` from a caller with no pane in a project Hide shows.
`--json` prints the same answer as one line in the `agent` envelope, `{"ok":true,"value":{"panes":[…],"agents":[…],"missions_unreadable":false}}`, flat rather than nested: each pane carries its `device_id`, project, checkout, tab, `you`, and its agent with `parent_device_id` and `parent_pane` for the nesting; its schema is the contract's `ps` answer.
The tree uses box-drawing characters on every system: Rust writes UTF-8 to a pipe and UTF-16 to a Windows console, so no console Hide supports needs a fallback.

The answer is what the core already holds: the navigator's projects, tabs and agent rows, each device's last session, the mission map and the delivery ledger.
It asks the engine and the devices nothing; under the runtime's lock it copies one row per pane and per agent row, and the ledger join and serialization run after the lock (`hide-core/src/runtime/ps.rs`).
Like `hide agent catalog`, it needs the running daemon and a Hide credential but no open renderer, and a caller that is not an agent pane gets the same answer with no `you`.

### Another machine's agents

Two paired machines each run a core of their own ([ARCHITECTURE.md: The peer connection](../ARCHITECTURE.md#the-peer-connection)), and an agent of one reaches the other's agents through the grant between them (PRD device-connect-iroh D-71, D-72).
What the other core keeps is named `core:<device>:agent:<registration id>` or `core:<device>:pane:<pane id>`, read beside the `remote:` and `guest:` forms in `hide-node-link/src/address.rs` and nowhere else.
The `pane` of every answer that core gives back (`hide agent spawn`, `list --device`, `show`, `hide agent read`, `hide pane read`) comes back in that form: the answering core writes it so, because it reads the asker as another core's agent.
An agent of another core enters this core at the boundary an external tool does, as `Actor::core`: `hide:core:<device>:agent|pane:<id>`, named `hide:core:<machine's name>:<the agent's name there>`, of kind `hide`, on this core's machine, one identity per agent whatever it or its machine is called later.
The identity belongs to the connection its machine proved, not to the device id the machine says: its session is the digest of the caller it acts as, the connection id then that slot (`Actor::core_caller`), so the agents of two connections that say one device id are two identities, and a letter kept, a reply, a settle and a remembered start of one are never the other's.
A `core:` name whose device id two paired connections say names neither and is refused `device_ambiguous`.
A letter's `core:` address is read where every key that names an agent is (`Runtime::resolve_target`, as `Target::Core`), so the send, its retry and what holds a bot run on that one reading; the exact id of the registration this ledger keeps of such an agent wins as any registration id does, and names it on the connection it was registered on.
A letter it wrote shows that name, so its recipient reads which machine wrote it.

`hide_core::access` judges it from where its machine stands (`core_standing`), which the core reads from the paired machines the daemon told it in one event (`peer_machines`); the daemon filters nothing.
A machine this one opened itself to (its grant here is active) uses `core_admit` and `core_call_admit` for operations allowed by that grant. It writes letters, reads with `hide agent list --device <device>`, `hide agent show`, `hide agent read` and `hide pane read`, types into a pane there with `hide pane send core:<device>:pane:<id>` (its text, `--key` keys, `--enter` and `--paste`, which that core's own engine writes and answers as a send of its own agents), and starts agents with `hide agent spawn --device <device>` and no `--parent`.
A machine that is only opened (this machine's grant there is active, and none here) answers the letters it got and sends the `report` of a start this machine's agent asked it for, and writes nothing first: the rest is refused `device_not_permitted`, where it is written and again by the core that would keep it.
The receiving core judges it twice with the same table (`core_inbound_admit`): when the command is prepared and again just before it is stored or changes anything (`core_command_current`, `core_mutation_current`), so a first letter or a start prepared under a grant that was paused or taken back meanwhile is refused there, even while the other direction still stands.
With grants both ways both write.
Only a local agent or a local Hide Bot thread (`hide:thread:<n>`) acts across to another core (the thread keeps its own parent-required spawn and own-pane send boundaries, and registers as its sender when writing its first letter): a direct terminal, a tool, Hide's other own identities and another core's agent are refused `device_not_permitted`, so nothing is passed on through a third machine.
A bot connection is refused `bot_talk_only` before that, as it is every command but its own bot's threads (PRD external-connections D-10).
`hide pane send` names a pane there, as it does here, so one to an agent's address (`core:<device>:agent:<id>`) is refused `pane_unavailable`; a read, a send or a start asked while the two are not connected is refused `device_unavailable`.

A letter between two machines is between two registrations, as every letter is (PRD letters-missions-simplify D-21).
Its target is `core:<device>:agent:<id>`, the registration id or the registered name of an agent there; a pane's address is refused `recipient_not_agent` where it is written.
Its sender is the registration it writes as: a pane agent registers automatically once Hide observes its confirmed session ([A registration that waits for its agent's session](pane-commands.md#a-registration-that-waits-for-its-agents-session)), a Hide Bot thread registers on its first letter or start (`sender_thread_registration`), and one Hide reads no agent session from is refused `sender_not_registered`, for a letter and for a start, because the other machine answers an agent.
The letter is kept by the sending core's ledger as any letter is and waits there as `pending`, with no deadline, while the other machine is away.
The daemon carries it on the stream the two cores share ([ARCHITECTURE.md: The two cores' stream](../ARCHITECTURE.md#the-two-cores-stream)), named by that core's letter id and its sender's registration id and name; the other core keeps it under an id of its own and remembers the sender's (`core_id`), answers with the registration that took it, and a reply names the sender's id back.
The receiving core takes it for an agent only: the registration it names, or the agent that runs in that registration's place now (`coordination::live_successor`), never a pane and never one of Hide's own identities, and any other target is refused `target_unavailable`.
A letter is sent again until it is answered, and the receiving core keeps it once, by its sender's connection and letter id: asked again, it is answered as it stands, taken by its agent, or `no_recipient` once that agent ended with no agent after it.
A refusal there (its ledger's cap, an intent conflict, a recipient that is gone) is answered with its reason: the letter ends `no_recipient` with that reason as its failure code, its sender reads it once as a status cell (`letter:<id>`, which says why and how to send again), and the letters behind it go on.
A reply whose original the ledger no longer keeps and a letter whose sender has no registration end the same way before they leave (`letter_unavailable`, `sender_not_registered`).

A start asked of another core is that machine's operator's work (D-59): the agent runs and registers there, the asker's identity there is its origin, and this core keeps only who asked, by registration id, and on which connection (`ledger::CoreStart`, at most 256), saved before the ask leaves, which is what lets that machine's result report in.
The asker is registered with that write when Hide holds no registration for it, and the other core is told its registration id and name.
An asker whose pane another agent took hands its starts to that agent (`Ledger::hand_core_starts`), so the report reaches the agent that runs in its place.
Asked again, the record takes the newest place and time; at the cap the oldest record whose asker ended goes, since no report reaches an ended agent, and while every asker may still take its report the new start is refused `capacity` and nothing is dropped, so a long mission's report is not lost to newer starts.
When a pairing ends, the store's upkeep ends that machine's identities here and forgets the starts asked of it (`coordination::end_gone_cores`), as it does for a gone tool.

A Conductor an agent started with no parent reports to that agent, on its own machine as on another (PRD device-connect-iroh D-72): when its mission closes, by its own `hide mission close` or by Hide once every node is done, the core sends that origin the mission's report as a `report` letter, the Conductor's own (`hide-core/src/runtime/mission_report.rs`).
An origin of the Conductor's own core is named by the registration that runs in its place now, and one whose line ended with no agent after it is sent none; a Conductor the operator typed, a fork, and one Hide or an external tool started owe no report.
The debt is part of the mission's record: the close saves it with the close itself (`origin_report: owed`, `missions::OriginReport`), and a start reads the owed reports back from the stored missions, so a core that ends between the close and the letter writes it at its next start.
The letter is prepared at the next tick as a send from the Conductor's pane, so every rule of a letter applies to it, and written on a thread of its own.
It names an origin on another machine by the registration this ledger keeps of it, which is that agent on the connection its machine proved when it asked (`Runtime::core_send_target`): the device id is not read again, so a second paired connection that says the same id neither makes the report ambiguous nor takes it, and once the asker's connection is paired no longer the report is refused `device_not_permitted`.
Only what became of the letter settles the debt: kept by the store (`sent`, with the letter's id), or refused for good (`refused`, with the reason: the Conductor ended, the two machines are paired no longer, the origin is gone), which the Conductor reads once as a status cell (`mission-report:<id>`) so it can still write the letter itself.
A Conductor away from its pane and a store that could not keep the letter (`delivery_unavailable`, `ledger_unavailable`, `delivery_timeout`) leave the debt, which is tried again 30 s later.
The same close asked again is the same letter, and a close with another end or report (a mission that waited for its merges turning done) is a new one, which a send prepared for the earlier close does not settle.
A Conductor under a parent, a fork, and one an agent of its own machine, a tool or Hide started send none.
A question for a person (내 차례) reaches people only: no agent of another machine answers it.

`hide-core/src/runtime/tests/core_letters.rs` runs two cores against each other for each of these, and `hided/src/peer_core.rs` the stream between two endpoints.
What the ledger and a mission keep of another machine is also written over every released state folder and read by the next start ([TESTING.md: Upgrading a released state folder](../TESTING.md#upgrading-a-released-state-folder)).
`hided/tests/it/pairing/core_letters.rs` is the journey: two daemons of a shipped copy of the build pair by a link, and a stand-in agent in a pane of each runs the shipped `hide` through a letter and its reply, the reads, both refusals, a start with no parent and the closed mission's report.
