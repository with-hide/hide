# Agent Hooks

How Hide learns what an agent has spawned inside its own process, and what it writes to the operator's machine to learn it.

The engine lists panes.
An agent that spawns a subagent in-process creates no pane, so nothing about it reaches the engine's pane list, and a pane running six subagents is indistinguishable from one working alone.
This is the only part of the tree Hide cannot read from the session snapshot, and it is why anything is written to the operator's configuration at all.

This guide is kept as pieces under [docs/agent-hooks/](agent-hooks/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/agent-hooks.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [What is written, how it is installed and judged](agent-hooks/installing.md) | `hide-agent-hooks/src/install.rs`, `hide-agent-hooks/src/hook_request/install.rs`, `hide-agent-hooks/src/diagnosis.rs`, `hide-agent-hooks/src/account.rs`, `hide-kit/src/targets.rs`, `hide-kit/src/local.rs`, `hide-host/src/kit.rs` |
| [The hook report: what it returns and which session it names](agent-hooks/hook-report.md) | `hide-agent-hooks/src/hook_request.rs`, `hide-agent-hooks/src/runtime.rs`, `hide-agent-hooks/src/workspace_context.rs`, `hide-core/src/links/session_brief.rs`, `hided/src/hook_request.rs`, `hided/src/pane_auth.rs`, `hide-core/src/agent_hooks/facts.rs` |
| [The turn and the subagents a hook reports](agent-hooks/turn-and-subagents.md) | `hide-session/src/turns/native.rs`, `hide-session/src/calls.rs`, `hide-agent-hooks/src/report.rs`, `hide-agent-hooks/src/counters.rs`, `hide-agent-hooks/src/basic.rs` |
| [The global instruction and where a hook keeps its records](agent-hooks/hook-records.md) | `hide-agent-hooks/src/delivery.rs`, `hide-agent-hooks/src/owed.rs`, `hide-agent-hooks/src/memory.rs`, `hided/src/hook_request.rs`, `scripts/agent_journey/hook_records.py` |
| [The opener guard, project guardrails and the plan record](agent-hooks/guards.md) | `hide-agent-hooks/src/guardrails.rs`, `hide-agent-hooks/src/guardrails/`, `hide-agent-hooks/src/plan_record.rs`, `hide-session/src/call_shell.rs`, `hide-agent-hooks/tests/it/opener_guard.rs` |
| [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md) | `hide-agent-hooks/src/folder_trust.rs`, `hide-agent-hooks/src/folder_trust/`, `hide-core/src/agent_start.rs`, `hide-kit/src/store.rs`, `hide-kit/src/store/mcp.rs` |
| [Pi and omp: Hide's extension](agent-hooks/pi-omp.md) | `hide-agent-hooks/src/plugin.rs`, `hide-agent-hooks/src/pi_extension.rs`, `hide-agent-hooks/src/pi_extension/extension.js` |
| [Hermes Agent: Hide's plugin](agent-hooks/hermes.md) | `hide-agent-hooks/src/hermes_plugin.rs`, `hide-agent-hooks/src/hermes_plugin/plugin.py`, `hide-agent-hooks/src/yaml_list.rs`, `hide-agent-hooks/src/plugin/helper.rs`, `hide-host/src/shared_process.rs` |
| [Gajae-Code: Hide's extension](agent-hooks/gjc.md) | `hide-agent-hooks/src/pi_extension/gjc_host.js`, `hide-session/src/gjc.rs`, `hide-agent-adapter/agents/gjc.toml` |
| [OpenCode: Hide's plugin](agent-hooks/opencode.md) | `hide-agent-hooks/src/opencode_plugin.rs`, `hide-agent-hooks/src/opencode_plugin/server.js`, `hide-agent-hooks/src/opencode_plugin/tui.js`, `hide-agent-hooks/src/plugin/guard_look.js`, `hide-agent-hooks/src/plugin/helper_call.js`, `scripts/agent_journey/opencode_words.py` |
| [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md) | `hide-agent-adapter/src/declarations.rs`, `hide-agent-adapter/tests/it/contract.rs`, `hide-kit/src/agents.rs`, `contracts/agent-adapters.json`, `scripts/install-agent-clis.py` |
| [Grok, Antigravity and Codex: their own hooks](agent-hooks/native-agent-hooks.md) | `hide-agent-hooks/src/antigravity.rs`, `hide-agent-hooks/src/codex_trust.rs`, `hide-agent-hooks/tests/it/grok_cursor_hooks.rs`, `hide-agent-hooks/tests/it/agy_hooks.rs`, `hide-agent-hooks/tests/it/codex_trust.rs` |
| [Which agents are supported, installed and updated](agent-hooks/agent-support.md) | `hide-kit/src/agent_update.rs`, `hide-agent-adapter/src/declarations.rs`, `hide-platform/tests/it/programs.rs`, `hide-ai/src/program.rs`, `hide-core/src/runtime/tests/agent_features.rs`, `contracts/agent-journey.json` |
| [Testing the hooks](agent-hooks/testing.md) | `hide-agent-hooks/src/plugin/tests.rs`, `web/e2e/pi-omp-extension.spec.ts`, `scripts/agent_journey/routes.py`, `scripts/agent_journey/hook_records.py` |

## What is written, and where

Moved to [What is written, how it is installed and judged](agent-hooks/installing.md#what-is-written-and-where).

## What the hook returns and reports back

Moved to [The hook report: what it returns and which session it names](agent-hooks/hook-report.md#what-the-hook-returns-and-reports-back).

#### Which session is the pane's

Moved to [The hook report: what it returns and which session it names](agent-hooks/hook-report.md#which-session-is-the-panes).

#### The turn the hook reports

Moved to [The turn and the subagents a hook reports](agent-hooks/turn-and-subagents.md#the-turn-the-hook-reports).

#### Which subagents run

Moved to [The turn and the subagents a hook reports](agent-hooks/turn-and-subagents.md#which-subagents-run).

#### What the hook keeps of each subagent

Moved to [The turn and the subagents a hook reports](agent-hooks/turn-and-subagents.md#what-the-hook-keeps-of-each-subagent).

### The Hide global instruction

Moved to [The global instruction and where a hook keeps its records](agent-hooks/hook-records.md#the-hide-global-instruction).

### Where the hooks keep their records

Moved to [The global instruction and where a hook keeps its records](agent-hooks/hook-records.md#where-the-hooks-keep-their-records).

### What a hook records when it fails

Moved to [The global instruction and where a hook keeps its records](agent-hooks/hook-records.md#what-a-hook-records-when-it-fails).

### What the report records when it fails

Moved to [The global instruction and where a hook keeps its records](agent-hooks/hook-records.md#what-the-report-records-when-it-fails).

## Native questions

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#native-questions).

## The opener guard

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#the-opener-guard).

## Which shell reads a call

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#which-shell-reads-a-call).

## Folder trust for the folders Hide starts agents in

Moved to [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in).

### Agents whose folder trust Hide does not record

Moved to [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md#agents-whose-folder-trust-hide-does-not-record).

## MCP servers

Moved to [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md#mcp-servers).

### MCP keys

Moved to [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md#mcp-keys).

### When the MCP keys' secret is lost

Moved to [Folder trust and MCP servers](agent-hooks/folder-trust-and-mcp.md#when-the-mcp-keys-secret-is-lost).

## Project guardrails

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#project-guardrails).

### The merge option's decisions

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#the-merge-options-decisions).

## The pane's plan record

Moved to [The opener guard, project guardrails and the plan record](agent-hooks/guards.md#the-panes-plan-record).

## Pi and omp: Hide's extension

Moved to [Pi and omp: Hide's extension](agent-hooks/pi-omp.md#pi-and-omp-hides-extension).

## Other agents: skill and guidance hook

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#other-agents-skill-and-guidance-hook).

### Which agents Hide supports

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#which-agents-hide-supports).

### ACP servers

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#acp-servers).

### Adding an agent

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#adding-an-agent).

### What the kit puts down

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#what-the-kit-puts-down).

### The operator's skills from the store

Moved to [Other agents: skill and guidance hook, adding an agent](agent-hooks/other-agents.md#the-operators-skills-from-the-store).

### Grok's own hooks

Moved to [Grok, Antigravity and Codex: their own hooks](agent-hooks/native-agent-hooks.md#groks-own-hooks).

### Antigravity: Hide's hook block

Moved to [Grok, Antigravity and Codex: their own hooks](agent-hooks/native-agent-hooks.md#antigravity-hides-hook-block).

### Installed means the program is found

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#installed-means-the-program-is-found).

### When the program is gone

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#when-the-program-is-gone).

### Support table

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#support-table).

### The oldest version of each agent

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#the-oldest-version-of-each-agent).

### Updating an agent that is too old

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#updating-an-agent-that-is-too-old).

### Herdr's integration an earlier Hide installed

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#herdrs-integration-an-earlier-hide-installed).

### Which agents ask for a review

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#which-agents-ask-for-a-review).

### Retired agents

Moved to [Which agents are supported, installed and updated](agent-hooks/agent-support.md#retired-agents).

### Codex trusts Hide's own hooks

Moved to [Grok, Antigravity and Codex: their own hooks](agent-hooks/native-agent-hooks.md#codex-trusts-hides-own-hooks).

## Judging what is installed

Moved to [What is written, how it is installed and judged](agent-hooks/installing.md#judging-what-is-installed).

## Installing

Moved to [What is written, how it is installed and judged](agent-hooks/installing.md#installing).

### More than one Hide on an account

Moved to [What is written, how it is installed and judged](agent-hooks/installing.md#more-than-one-hide-on-an-account).

### Profile accounts

Moved to [What is written, how it is installed and judged](agent-hooks/installing.md#profile-accounts).

## Testing

Moved to [Testing the hooks](agent-hooks/testing.md#testing).
