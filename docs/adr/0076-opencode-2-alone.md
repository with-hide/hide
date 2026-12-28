# 0076. Hide supports OpenCode 2 alone

- Status: Accepted
- Date: 2026-12-28
- Code: `hide-session/src/opencode.rs`, `hide-session/src/rows.rs`, `hide-session/src/thread/opencode.rs`, `hide-session/src/usage/opencode.rs`, `hide-agent-hooks/src/opencode_plugin.rs`, `hide-agent-adapter/agents/opencode.toml`, `hide-agent-adapter/src/declarations.rs`

## Context

Hide supported OpenCode until 1.3.0 and dropped it for its upkeep ([ADR 0065](0065-opencode-support-dropped.md)), which this record replaces: the operator decided on 2026-12-26 to support it in full, with omo and Hermes.
Two OpenCodes are in use, of one vendor, under one program name, one configuration folder and one database file: 1.x (npm `opencode-ai`, newest 1.19.6) and 2.x (`@opencode/cli`, newest 2.6.7).
They are two programs to Hide: a plugin of one does not run in the other, 1.x takes a model as a launch option and 2.x takes none, and each writes its conversations into tables of its own.
Both were measured on 2026-12-28, on a Mac and on GitHub's Linux, macOS and Windows runners.

| | 1.x | 2.x |
| --- | --- | --- |
| npm downloads in the week from 2026-12-21 | 3,168,410 (78.5 %) | 866,839 |
| The same in the week from 2026-09-14 | 2,610,993 (96.0 %) | 108,578 |
| Releases since 2026-11-17 | none, 1.19.6 was that day's | eighteen |
| What the vendor installs | the npm package `opencode-ai` alone | its installer, its install page and Homebrew's formula |

A download is not a person: a build machine fetches the package on every run, and nothing tells the two apart.
OpenCode 1.19.6 offers the move itself (`opencode upgrade --major`, "upgrade to OpenCode 2 and remove OpenCode 1").

## Decision

Hide supports OpenCode 2 from 2.1.0 on, pinned at 2.6.7, and takes OpenCode 1 as a version that is too old.
2.1.0 (2026-10-20) passed the same twenty checks as 2.6.7 on the three systems, and is the first whose terminal says how the agent stands.

Supporting 1.x beside it was measured and left out: it needs a second plugin, a second reader, a second pin and a second journey lane on three systems, and two launch tables under one program name, which a definition file cannot say.
Three things Hide needs stay broken on 1.x whatever Hide does: a resume with a first instruction drops the instruction, a fork with one sends it into another conversation, and a fork has no mark that tells it from its source.

A person on OpenCode 1 sees what an agent that is too old always shows ([Updating an agent that is too old](../agent-hooks/agent-support.md#updating-an-agent-that-is-too-old)): Hide puts nothing in, and names the command that updates the copy they have, `opencode upgrade --major` for the npm package.

What Hide reads of the database:

| What wrote the conversation | Where it stands | Read |
| --- | --- | --- |
| OpenCode 2 today (2.6.7) | `session_v2`, `session_message`, and an answer's parts as rows of `session_part` | yes |
| OpenCode 2.1.0 | the same without `session_part`: the parts stand in the message | yes |
| OpenCode 1, once OpenCode 2 opened it | moved into 2's tables, its parts in the message | yes |
| OpenCode 1 alone, or 1 again after the move | `session`, `message`, `part` | no |

The parts moved out of the message between the two; the reader asks each database which it has, and takes both from one that holds both, so the version in between that changed it does not matter.

So a person who moves to OpenCode 2 finds their older conversations in Hide too.
A database that holds 1's tables alone is refused as `opencode_db_version_1` and lists no session; one without a column the reads need is refused as `opencode_db_schema_unknown`.
A node answers both as a record it does not support, on this machine and on a connected device alike.

Hide starts, resumes and forks it, gives it guidance, letters, a bell, Memory and the guards through a plugin of its own, reads its conversations and counts what they spent ([opencode.md](../agent-hooks/opencode.md)).
It takes no model on its command line, so the start hands a chosen model to that plugin as a variable of its own process, by the way a profile's variables take.
The alternative, a second command before the start that makes the conversation (`opencode api POST /api/session`), was measured too and left out: two programs in one typed line, JSON quoted for three shells, and up to three seconds of a stopped pane.

What a person had of an earlier Hide:

- A machine that updates from before 1.3.0 in one step keeps its switch, and the first pass puts today's plugin in the place of the one that build wrote, in every account (`Plugin::replaces`).
  One that ran 1.3.0 or later has neither left, and OpenCode is off there until it is switched on.
- A definition file a person wrote for OpenCode meanwhile (`~/.hide/agents/opencode.toml`) gives way to Hide's own: it may change `[screen]` alone, and one that says more is refused with that reason in Settings › Agents.
  A bot that ran on it goes on, by the `[acp]` of Hide's file.
- The MCP servers a build before 1.3.0 wrote into `opencode.json` stay the person's.

## Consequences

Four of five npm downloads are still of a version Hide does not support, so many who try Hide with OpenCode meet the update first.
What an OpenCode 1 that a person goes back to after the move writes is not seen.
A second look at this is due if the vendor releases 1.x again, and when its new terminal program becomes the default ([what has to change then](../agent-hooks/opencode.md#when-opencodes-new-screen-becomes-the-default)).
