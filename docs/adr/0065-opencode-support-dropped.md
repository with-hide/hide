# 0065. OpenCode is no longer a supported agent

- Status: Superseded by 0076
- Date: 2026-12-01
- Code: `hide-kit/src/retired_agents.rs`, `hide-agent-hooks/src/plugin.rs`, `hide-kit/src/store.rs`, `hide-kit/src/store/mcp.rs`, `hide-agent-hooks/src/runtime.rs`, `hide-ai/src/settings.rs`, `hide-agent-adapter/src/declarations.rs`

[ADR 0076](0076-opencode-2-alone.md) replaces this record: Hide supports OpenCode 2 again, and the retirement pass below no longer touches OpenCode.
It stands as the reason Hide 1.3.0 to 1.5.4 had no OpenCode.

## Context

OpenCode was one of seven supported agents: Hide wrote a plugin into its configuration, read its sessions from its database, forked an OpenCode 2 session through its server, offered it in Desk and named it in Hide AI's provider list.
Over the 14 days before 2026-12-01, 4 of about 500 installs used OpenCode, against 322 for Claude Code, 150 for Codex and 34 for Antigravity.
Its database reader, its two plugin generations, its server fork and its own journey lane cost more upkeep than any other agent.
The operator decided on 2026-12-01 to stop supporting it in 1.3.0.

## Decision

From 1.3.0 Hide supports six agents: Claude Code, Codex, Grok, Pi, omp and Antigravity ([Which agents Hide supports](../agent-hooks/other-agents.md#which-agents-hide-supports)).
`opencode` started in a pane is a plain terminal program: no agent definition names it, so the pane gets no status, conversation, letters, Memory, sleep, fork, resume, usage or Desk, as any program Hide does not know.
Everything that existed only for OpenCode goes with it: its agent definition, its plugin and helper, its database reader and server fork (node link protocol 112 drops `opencode_fork`, and a node on 111 is refused at its Hello), its MCP shape, its Desk route and compaction mark, its composer trailer reading, its journey lane, and Hide AI's read-only refusal path, which OpenCode alone used.

What an earlier build left behind is handled once, by ownership, as the retired agents' pieces are ([Retired agents](../agent-hooks/agent-support.md#retired-agents)):

- The kit's retirement pass takes Hide's own plugin files out of `~/.config/opencode/plugins/` and out of the same folder of every profile account its record names, only when each file carries Hide's marker over an unedited body; one edited file keeps all three as the operator's (`hide_agent_hooks::plugin::RETIRED_OPENCODE`).
- The MCP servers Hide's store copied into OpenCode's `opencode.json` stay there, now the operator's, and the store's record lets go of them in its first pass (`Applier::retired`), so no pass reads a file whose shape Hide no longer knows.
- Saved state that names `opencode` (a profile, an agent switch, a Hide AI choice, a mission or Desk record, a pane recorded as an OpenCode agent) still loads: the value reads as an agent this build does not know, which gains no capability, and the pane comes back as a plain terminal.
- `hide agent spawn --kind opencode` is refused as a kind no agent definition names, the answer every unknown kind gets.
- Claude Code's hook still finds OpenCode's `OPENCODE` and `OPENCODE_PID` variables (`ForeignOrigin::OpenCode`) and says nothing inside an operator's bridge plugin, so an OpenCode session is never counted or delivered to as Claude Code's.

## Consequences

An OpenCode user who updates keeps OpenCode working as their own program, with their own configuration, sessions and MCP servers, and loses only what Hide added to it.
Hide's own OpenCode files are gone from the machine after the first kit pass, and Settings, the agent picker, Desk, Hide AI and the website no longer list OpenCode.
The retirement and the record's forgetting are transition paths: they go with the release after 1.3.0, together with `RETIRED_OPENCODE`.
Adding OpenCode back is adding an agent ([Adding an agent](../agent-hooks/other-agents.md#adding-an-agent)), not reverting this record.
