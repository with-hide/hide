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

Support returns over two pull requests, and the row stands outside `ADAPTERS` until the second ([Adding an agent](../agent-hooks/other-agents.md#adding-an-agent)): until then an `opencode` in a pane is a plain terminal program as [ADR 0065](0065-opencode-support-dropped.md) left it, and one a person described in a definition file of their own is what that file says.

## Consequences

Four of five npm downloads are still of a version Hide does not support, so many who try Hide with OpenCode meet the update first.
What an OpenCode 1 that a person goes back to after the move writes is not seen.
A second look at this is due if the vendor releases 1.x again; [ADR 0065](0065-opencode-support-dropped.md) keeps what its retirement does to files an earlier Hide left, until the pull request that lists OpenCode takes that out.
