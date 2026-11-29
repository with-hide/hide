# Other agents: skill and guidance hook, adding an agent

- Code: `hide-agent-adapter/src/declarations.rs`, `hide-agent-adapter/tests/it/contract.rs`, `hide-kit/src/agents.rs`, `contracts/agent-adapters.json`, `scripts/install-agent-clis.py`
- Index: [agent-hooks.md](../agent-hooks.md)

## Other agents: skill and guidance hook

On a machine where the kit has never run (no `~/.hide/kit/installed.json`), the default-on agents (Claude Code, Codex and agy) are recorded off in the same pass and the record is marked `awaiting_choice`, so nothing is written to any agent until the operator answers the first-run agent choice, the first step of the first-run wizard (UI_BEHAVIOR.md, First run).
The hold records the three default-on agents off explicitly, whether or not they are installed (operator decision D7): an agent installed later appears in Settings, Agents off and is never turned on by a pass, and the operator switches it on there.
An explicit agent choice in the same pass wins over the hold, and any explicit choice (a scope that names an agent, which the first-run answer always does, naming the unchosen default agents off) clears the mark; an existing install, a record without the field, is never held.
The mark lives in the same record as the choices, so it outlasts a quit between the hold and the answer, and `held_for_onboarding` in the report reads it on every pass.
The core follows it (`ui_state.agent_onboarding`), applies the answer to this Mac and to every device whose own record waits, and sends the saved choice once per run to a device that reports waiting later; one that still waits afterwards is logged, not asked again on every report.
The answer names only the agents installed on this Mac, which the step offered a switch for, so a device gets it with each agent this Mac lacks and the device has added on, and each agent the operator left off here off (`Runtime::send_first_run_choice`).
It is sent once this Mac's pass of the run has listed its agents, so a device that reports first, before that pass, waits for it rather than reading every agent as one this Mac lacks.
The same step reopened from Help > Set up Hide, once the question is answered, sends only the agents whose switch it changed, as Settings > Agents does, so it never rewrites an agent the operator left alone.

Claude Code and Codex are the agents the kit has always had a hook for; OpenCode has Hide's plugin, Pi and omp Hide's extension, and agy (the Antigravity CLI) Hide's block in its `hooks.json`.
Hide supports seven agents: Claude Code, Codex, Grok, OpenCode, Pi, omp and Antigravity, in that order.
Every agent is one row of `hide-agent-adapter/src/declarations.rs` (`ADAPTERS`), and one switch per agent per machine turns its pieces on and off, in Settings, Agents and in each device's row.
`hide-kit/src/agents.rs` projects those declarations into installation pieces; it does not maintain a second support table.
A row carries the agent's program names (`executables`), the folder it reads skills from, whether Hide writes a hook for it, the kind name Herdr's integration gave it, and the official page the row's answers come from (`doc_url`).
A test fails a row with no `https` `doc_url`, and a row with no program, so a claim in the table below always has a page behind it and every agent can be found.

### Which agents Hide supports

The support list began as the agents Herdr shipped an integration for (`herdr integration install <target>`), and a Herdr integration alone never granted Hide support (Gemini CLI left for that reason and is retired below).
Lineage, the mailbox identity, labels and sleep all read the session id the agent's own Hide piece reports ([Which session is the pane's](hook-report.md#which-session-is-the-panes)), and an agent without one could only have its state judged from its screen, a second kind of row that behaves unlike every other; so every supported agent reports one.
`AgentAdapter::herdr` is required, not optional: its `name` is the kind the product knows the agent by, and its `target` the `herdr integration install` name an earlier build used.
Among the supported agents, one gets the multi-agent collaboration tier (letters, the opener guard, Memory and the subagent count) when its official documentation or SDK types give a hook or plugin that can both put text into the prompt and refuse a tool call; today that is Claude Code and Codex, through their native hooks, OpenCode, through Hide's plugin, Pi and omp, through Hide's extension (Pi without a subagent count, since Pi runs none), and Antigravity, through Hide's `hide` block ([Antigravity: Hide's hook block](native-agent-hooks.md#antigravity-hides-hook-block)), with no bell yet.
Grok keeps the Basic tier: its hook carries the opener guard and subagent count, takes letters through its tool and turn-end events and is a bell target at rest.
It carries no new operator prompt's letters or Memory.
A new agent follows [Adding an agent](#adding-an-agent), which starts from these facts; the web shell reads the generated `contracts/agent-adapters.json` rather than maintaining its own order, names or links.

### ACP servers

The [Agent Client Protocol](https://agentclientprotocol.com) is how an editor drives a coding agent over stdio and receives its conversation as typed updates (messages, tool calls with their kind, diffs and output, plans).
Hide runs each agent in a pane and reads the agent's own session files (`hide-session/`); the one agent it drives over ACP is Desk's, through the pinned adapters in `contracts/desk-adapters/` ([ARCHITECTURE.md: Desk](../ARCHITECTURE.md#desk)), with no pane and no hook.
An agent's ACP server is still the vendor's own answer to how its conversation is shaped, so it is the reference to read before mapping that agent's session records onto a conversation view.

Find an agent's server in the ACP registry: [zed.dev/acp](https://zed.dev/acp) lists every registered agent with its page, and the machine-readable list is `https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, which names each server's version, launch command and per-system download with its sha256.
A server built into the CLI can be missing from the registry, so also read the CLI's own help.

As measured on 2026-10-30:

| Agent | ACP server |
| --- | --- |
| Claude Code | `@agentclientprotocol/claude-agent-acp` (registry `claude-acp`), a separate package |
| Codex | `@agentclientprotocol/codex-acp` (registry `codex-acp`), a separate package |
| OpenCode | built in, `opencode acp` (registry `opencode`, `opencode-v2`) |
| Pi | `pi-acp` (registry `pi-acp`), a separate package |
| omp | built in, `omp acp`; not in the registry |
| Grok | built in, `grok agent stdio` (registry `grok-build`); the top-level `grok --help` does not name ACP |
| Antigravity | built in since 1.4.12 as `agy acp` (`Antigravity ACP Server`, measured 2026-11-01); before it `agy_acp_server.par` (registry `antigravity-acp`), a separate program Google publishes for macOS, Linux and Windows |

`session/load` is not a read-only way to look at a session: on 2026-10-30 claude-agent-acp 0.97.0 appended a `cost-state` record and codex-acp 2.3.0 a `thread_settings_applied` record to the session file it loaded, and codex-acp refuses to load a sub-agent's session without its parent.
Replay quality differs by server: pi-acp 0.0.34 replayed tool calls titled only `bash`, `read` or `edit`, with no input, location, diff or command output, all of which Pi's own session file keeps.
An ACP server can keep sessions of its own: Antigravity's `agy_acp_server.par` 1.4.5 looks for `~/.gemini/antigravity-acp/conversations/<id>.db` and refused a conversation the `agy` CLI wrote under `~/.gemini/antigravity-cli/brain/`, and it asks for a sign-in of its own (its `authenticate` method or `auth.type` in `~/.gemini/antigravity-acp/settings.json`) rather than the CLI's.

### Adding an agent

Prove it on the real agent first, before any code, and pin what you measure with a test:

- A vendor document is a lead, not a fact.
  On 2026-10-16 agy 1.4.0 ignored `ANTIGRAVITY_CLI_CONFIG_DIR`, and its `/skills` listed a folder whose skills its model never received.
  Prove a skill by asking the model for its own list of skills, not by reading the agent's listing.
- Measure the hook failure matrix for the agent: a missing helper, a helper that is not executable, a crash, a non-zero exit, empty or malformed output, and a timeout.
  agy refuses the tool call on every one of them but an empty answer with exit 0 (measured 2026-10-16 and 2026-10-17), so each case has a test that the installed command still answers (`guidance::tests::agys_tool_command_leaves_the_call_to_agy_when_the_helper_is_gone_cannot_run_or_fails`).
- Measure how the engine's screen rules read the agent's permission and folder-trust prompts before relying on Needs You or the bell.
  On 2026-10-16 a probe outside the app read agy's permission question as `idle`, and the running app then showed Herdr 0.9.3 reading it as an approval; measure in the app; the folder-trust question read `blocked` on agy 1.5.6 (2026-11-12) and `idle`, its start still pending, on 1.5.11 (2026-11-19), and agy's bell types only into a screen its composer declaration reads as agy's empty prompt ([delivery.md](../delivery.md#a-screen-that-must-read-as-agys-empty-prompt)).
- Record the agent version every fact was proven on.
  agy moved from 1.3.6 to 1.4.0 on 2026-10-16, during the work, so every fact proven on 1.3.6 had to be proven again on 1.4.0.

Then add it in this order.
Each line says what to add, where, and the check that fails while it is missing; "no check" marks what only a person can see.
`python3 -m unittest scripts/tests/test_agent_journey_contract.py` reads every piece a script or a guide holds and names, in one verdict per agent, all it still lacks; the lines below call it the journey contract.

1. Vendor facts: the page that names the skills folder and the program the installer puts down, and a published mark (`docs/BRAND.md`) or a monogram; no check, so the row's `doc_url` cites that page.
   Note its ACP server too, from the registry or the CLI's help, in [ACP servers](#acp-servers); no check.
2. Declaration: an `AgentId` variant and one row of `ADAPTERS` in `hide-agent-adapter/src/declarations.rs`, with a canonical id that stays stable across records, hook commands and device reports, and the aliases on the row; the compiler and `declarations_match_independent_support_samples`.
   Its definition file's `[account]` names its account's places and the variables that move them ([ARCHITECTURE.md, Agent profiles and accounts](../ARCHITECTURE.md#agent-profiles-and-accounts)); every reader and installer of those places asks `hide_agent_adapter::resolve`; the definition reader, `hide-agent-adapter/tests/it/account.rs` and `scripts/check-agent-folders.sh`.
3. Capabilities: `guidance`, `memory` and `titles` as `Support::Supported` with the typed route or reader, or `Support::Unsupported(CapabilityAbsence)` with a reason, evidence and what would close it, and prompt intake, tool-call refusal (`guard`), subagent counts and bell each declared on its own; `context_and_title_support_require_matching_routes_or_documented_absences` and the bell assertions of `declarations_match_independent_support_samples`.
4. Hook, plugin or extension: a `HookDialect` or `PluginDialect` implemented in `hide-agent-hooks`, with its Windows form and its installed-command fixtures; the compiler's exhaustive matches, `adapter_contract` and `windows_hook_command`.
5. Session reader: a `SessionFormat` implemented in `hide-session`, and the agent's hook and session samples (or an absence reason) and feature list in `hide-agent-adapter/tests/fixtures/support.json`; `declarations_match_independent_support_samples` and the core's `all_core_gates_accept_the_same_aliases_without_enabling_other_agents`.
6. Thread: a converter for its `SessionFormat` in `hide-session/src/thread/` that draws the session as ACP session updates, mapping each tool's kind, title and content as the agent's ACP server does ([ACP servers](#acp-servers)); `thread` on the row as `Support::Supported(ThreadReading)`, which lists each part (an image, a file change, a command's output) its records cannot show with the reason, or `Support::Unsupported` with its absence; and a sample of the same task every agent records (read an image, write a new file, edit a file, run a command with output, and keep a plan where the agent has one) under `hide-session/tests/fixtures/thread/<agent>-<version>/`, registered in `SAMPLES` of `hide-session/tests/it/thread.rs`; the compiler (the exhaustive match of `thread::reader`), `every_declaration_matches_its_converter_and_has_a_sample` and `every_agents_sample_reads_to_the_task_it_recorded`.
7. Composer: its declaration and six captures in `hide-agent-adapter/tests/fixtures/composer/`; `tests/it/composer.rs`.
8. Scenes: all fourteen in `scenes` (`hide-agent-adapter/src/scene.rs`, [VERIFICATION.md: Agent scenes](../VERIFICATION.md#agent-scenes)), each a door the journey opens it through or an absence with its reason, evidence and what would change it, and each finding `Unknown` until a survey on the pinned CLI closes it; the compiler (a missing field does not compile), `every_agent_declares_every_scene_with_a_door_or_an_absence_that_says_why`, `a_door_fits_the_agent_it_opens_a_scene_on` and the journey contract, which lists all fourteen for every row.
   The agent's `bell` is declared by hand until the findings are measured, so a new agent rings only when its survey and its declaration say so in the same change.
9. Usage: every cell of its `UsageDeclaration`, then `contracts/usage-coverage.json` regenerated; `every_usage_cell_has_an_independent_declaration_and_unshipped_absences` and `usage_coverage_is_generated_from_the_complete_registry`.
10. Launch, resume, fork and sleep: a `LaunchDialect` in its owners, with its folder-trust answer in its definition file (`[account.paths] folder_trust` and `folder_trust_format`, or `folder_trust = false` for an agent that never asks; [Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in), checked by `folder_trust_contract`) and its full-access option (`LaunchOptions::full_access`: `FullAccess::Options` with the option its `--help` names for running without permission questions, plus any option that keeps the CLI from stopping to confirm it, or `FullAccess::NotAsked` for a CLI that asks none; start the CLI with it once in an empty HOME and a trusted folder to see whether it stops to confirm, as Claude Code does), which Settings › Agents › 권한 adds to every start and restart Hide makes; read in the CLI's help where the option goes relative to its resume and fork arguments; the compiler (every arm of `LaunchDialect::options()` fills the field), the start-dialect tests of `hide-agent-adapter/tests/it/contract.rs` (`every_started_agent_declares_how_it_starts_without_permission_questions`), the `agent CLIs` lane, which finds the declared option in the pinned CLI's `--help` on every system (or, for a CLI whose help cannot prove it, such as Codex's `-c` overrides, requires the access the words give in what the CLI renders with them, `FULL_ACCESS_PROOF` in `scripts/install-agent-clis.py`), the core gates test, and the fake-model journey's `start_untrusted` cell.
   Its first input is typed by default; declare the launch prompt in its `input` only for the systems the journey's `start` and `launch_brief` cells prove, under the one standard of [delivery.md](../delivery.md#the-input-ladder).
11. Title measurement: automatic or operator-named for its session format, in the exhaustive match of `hide-agent-adapter/src/journey.rs`; the compiler.
12. Skills folder and kit case: a `SkillLocation`, and the agent's expected features in `hide-kit/src/tests/agent_cases.rs`; the compiler and the kit tests, which list every id.
13. Program: the vendor's program names in `executables`, found only through `hide_platform::programs`, with a vendor install folder outside the usual ones added there; `no_product_code_outside_the_platform_looks_for_a_program_on_its_own` refuses a search of its own, and no check sees a missing folder, so install the CLI the vendor's way on each system and see Settings find it.
14. Minimum version: `minimum` with its evidence on the row, proven on macOS, Linux and Windows; `every_supported_agent_declares_a_comparable_minimum_version_with_its_proof`, and the journey contract for its row in [The oldest version of each agent](agent-support.md#the-oldest-version-of-each-agent).
    Its `updates` name each documented way of installing the CLI that Hide can tell from the program's path, with the vendor's update command and the page it is from ([Updating an agent that is too old](agent-support.md#updating-an-agent-that-is-too-old)); the journey contract, for the declaration and for its rows in that section.
15. Logo and links: its entry in `web/src/assets/agents/manifest.json`, and an `https` `doc_url` and `install_url`; `generated_web_contract_and_logo_document_sources_are_current`.
16. Generated contracts: `contracts/agent-adapters.json` with the `export_web_contract` example and `contracts/agent-journey.json` with `export_journey_contract` ([contracts/README.md](../../contracts/README.md#agent-adapters)); their drift checks in `hide-agent-adapter/tests/it/contract.rs`.
17. CLI pin: its row in `contracts/agent-clis.json`, at or above the minimum, with an installer `scripts/install-agent-clis.py` runs on Linux, macOS and Windows; the journey contract, `test_the_installed_cli_set_matches_the_registered_agents`, `scripts/tests/test_agent_clis.py`, and the `agent CLIs` lane on all three systems.
18. Canary: a latest-release source for its installer in `scripts/agent_journey/latest.py`; `test_every_pinned_cli_has_a_latest_source`.
19. Journey routes: local isolation (`scripts/agent_journey/local.py`, `ROUTES`), the disposable CI home (`ci.py`, `AGENT_ENV`) and the fake model (`fake_lane.py`, `PROVIDERS`), and in its declaration's `fake_home` the switch that turns its own update check off (`auto_update`), which every route applies through `update_policy.py`; the journey contract, then the fake-model lane, which fails a missing row or a declared cell that did not pass on any system ([VERIFICATION.md: The CI lanes](../VERIFICATION.md#the-ci-lanes)).
20. Operator watch: the agent's folder in `scripts/agent_journey/fake_private.py`, in `WATCH` or as its files in `CONFIGURATION`; the journey contract.
21. Hide AI: its declaration's `ai` (a provider id, or the absence with its reason), its default model in `BINDINGS` and its arm in `build_backend` (`hide-ai/src/registry.rs`, [AI_PROVIDERS.md](../AI_PROVIDERS.md)); the compiler for `ai`, `every_declared_provider_is_bound_and_nothing_else_is` in hide-ai, and `every_supported_agent_is_a_hide_ai_provider_in_the_adapter_order` in `adapter_contract`. Whether first run checks its sign-in (`SIGN_IN_CHECKED`, `web/src/firstRun.ts`) waits on its login files being measured; no check.
22. Guides: its row in [Support table](agent-support.md#support-table) and its column in that section's feature table, its row in [The oldest version of each agent](agent-support.md#the-oldest-version-of-each-agent), and, in [INSTALL.md: What each system supports](../INSTALL.md#what-each-system-supports), its name in the agents row and its own row under Letters to an agent while it works; the journey contract. The other sentences that name each agent (this guide's program names, Herdr integration names, hook reviews, folder trust and guardrails, and INSTALL.md's other rows) have no check; read them through for the agent.
23. Every system: a Windows or Linux gap only as a cell of INSTALL.md, What each system supports, with its reason and what would close it ([AGENTS.md](../../AGENTS.md)); no check.

What some lines take on:

- `memory` means automatic injection into the model's context, independently of storing, extracting or searching Memory cards.
- `ContextRoute` distinguishes a native hook, a guidance hook whose output reaches the model, and a plugin's prompt event; the latter carries the start guidance and Memory index on the first prompt rather than a native `SessionStart`.
- The journey export refuses a startable guidance-only declaration until a probe for that combination is implemented: today's combined probe proves injection through a private Memory-card token, so it cannot mark guidance-only support `N/A` or attest Memory support.
- The Settings `Feature::Titles` describes readable session features; `titles` selects the native-title reader used before a background label is available, and is a separate decision.
- A bell target requires a prompt hook and measured menu behavior in an isolated app; adding prompt intake alone never enables its bell.
- The owner's dialect tests and feature-gate cases, aliases included, go in without changing the pre-migration hook-byte fixtures.

### What the kit puts down

Two pieces of Hide's own are written per agent into the agent's own files; the skills the operator adds to the store go into the same skill folders beside them ([The operator's skills from the store](#the-operators-skills-from-the-store)):

- The skill stubs Hide puts down (`hide_kit::agents::SKILLS`), each as `<name>/SKILL.md` in the folder the agent reads, plain copies written by every pass into every folder: `hide`, the guide to Hide, `hide-mission` v3, proposing a mission before complex work, following the operator’s answer, sending an explicit mission request or `/hide-mission` straight to `hide mission help`, and leaving small work with the current agent without asking, and `hide-issue` v1, which points at `hide issue help` (`hided/assets/issue/help.md`): search `with-hide/hide` first, collect the raw error, versions, steps and `Logs/core.jsonl` lines into the bug form's sections under 6,000 characters (the public repository closes longer reports), strip private paths and tokens, add no root cause or fix, show the operator the report and run `gh issue create --repo with-hide/hide` only after their yes, falling back to the form's URL when `gh` is missing; a test pins the template's headings to the labels of `.github/ISSUE_TEMPLATE/bug.yml`; `hide` v10 carries the same session-start table; a further stub is one more entry of that array, and the observe, write and remove passes read the array.
  Each is a few lines that point at the CLI's own guide, `hide guide` or `hide mission help`, so it stays right as that guide changes; the `hide` guide sends browser work to `hide browser help`, so there is no separate browser skill, and it names `hide mission help` too, so an agent that did not pick the Conductor's skill still finds it.
  The folders are the agent's global ones, read in every terminal, so each description says the skill is only for a session in a pane Hide manages, and the body first has the agent check that (Hide's session guidance, or `hide checkout show` answering) and stop when it is not.
  The description is a quoted YAML string: Pi 1.0.4 parses front matter strictly and drops a skill whose plain description holds `: `, which is how the Conductor's first stub never reached Pi's model (measured on 2026-10-22).
  The `hide-browser` stub an earlier build wrote is retired by ownership (`RETIRED_SKILLS`): a pass takes it out when its bytes are exactly what that build wrote, with its folder when nothing else is in it, and keeps one the operator edited; a folder holding a retired stub reads Outdated until that pass, so a folder an earlier build filled gets the current stubs even though the kit had recorded it as written. An edited one decides nothing: a recorded folder that holds only edited ones reads as the operator's removal of Hide's stubs, which Reinstall undoes, so a stub the operator deleted is not written back on every pass.
  The Conductor's stub was named `hide-conductor` (versions 1 to 3) until 2026-11-02, when it took the name of `hide mission`; those versions are retired the same way, so a `hide-conductor` Hide wrote gives way to `hide-mission` and one the operator edited or wrote themselves stays, and their `RETIRED_SKILLS` entry goes once the oldest build that may update in place already writes `hide-mission`.
  The session's `hide-plan` v1 was renamed `hide-task` on 2026-11-04; `hide-task` v1 was folded into `hide-mission` v2 on 2026-11-09.
  Both are retired by exact bytes too, including on uninstall, while edited files stay.
  Keep the `hide-plan` retirement until the oldest supported updater writes `hide-task`, and keep the `hide-task` retirement until that updater writes only the two current stubs.
  A folder that holds one of Hide's stubs and lacks another is stale and gets the missing one.
  The row's skill state: unreadable, then missing, then outdated, then edited by the operator, then another tool's file, then current.
  Grok and omp read `~/.claude/skills` as well as `~/.agents/skills`; with Hide's `hide` stub in both, each listed it once in its model's request (Grok 1.0.62, omp 18.7.0, 2026-10-22), as did Claude Code 2.1.307, Codex 0.163.0, Pi 1.0.4 and agy from their one folder, each in an isolated HOME.
  OpenCode 2.0.29 also listed it once, but it read the account's own skill folders whatever `HOME` and `OPENCODE_TEST_HOME` said, so whether it lists a stub found in both folders twice is unmeasured.
  Its folder is `~/.agents/skills` for the agents that read it, `~/.claude/skills` for Claude Code (which documents that it does not read the shared folder), and `~/.gemini/config/skills` for agy, whose model is given neither of the others: agy 1.4.0 lists skills in its documented `~/.gemini/antigravity-cli/skills` under `/skills` but does not give them to the model, while those in `~/.gemini/config/skills` reach it (measured on 2026-10-16), so Hide writes there and never in `~/.gemini/antigravity-cli/skills`, where the operator's own links stay; agy's desktop app shares `~/.gemini/config`, so it sees the skill too.
  A shared folder is written while any agent that reads it is on and installed, and it is removed only when none is.
  A file is Hide's only when its marker line, `<!-- hide-skill@<version>: ... -->`, is the first line after the front matter; a file that merely mentions `hide-skill@` is never replaced or removed, and the agent's row says a skill that Hide did not write is already there.
  A stub with Hide's marker over text that is not Hide's was edited by the operator: no pass rewrites it and a switch-off leaves it, the row reads Outdated with that reason, and only Reinstall puts Hide's text back.
  A stub of an older marker version is Hide's own and is replaced by the next pass.
  An agent's own folder (`~/.claude`, `~/.gemini/config`) is never created for the stub: the hook code reads that folder as the agent's settings being there, so a pass that made it would write a hook on the next pass that it did not write on this one, and a second apply would not be a no-op; the row says the agent has not created its folder yet, and the stub goes in on the pass after it has.
  The read that finds the folder made, for an agent that is on, queues that pass without a press (`Runtime::install_updated_agents`, logged as `kit.agent_folder_created`), as an updated agent's read does ([Updating an agent that is too old](agent-support.md#updating-an-agent-that-is-too-old)), and its hook goes in with the stub.
- The agent hook, for the agents below marked as done; for OpenCode this piece is Hide's plugin, and for Pi and omp Hide's extension, which carry the guidance with the rest ([OpenCode: Hide's plugin](opencode-pi.md#opencode-hides-plugin), [Pi and omp: Hide's extension](opencode-pi.md#pi-and-omp-hides-extension)).
  It is one entry per event the agent's documentation names, in the agent's own format, whose command is `hide-agent-hooks hook --runtime <agent id> --event <event>`.
  `hide-agent-hooks` writes it (`src/guidance.rs`) and nothing else does, under the per-agent marker (`hide-guidance` with the active agent's version) that proves an entry is Hide's and separates a current one from an older one.
  These entries capture the installing daemon's state route; an earlier owned entry is replaced by the next pass.
  Antigravity retains the encoded Windows command introduced in version 7 across its Go-to-cmd boundary.
  Where the session start adds context (Antigravity), its output is the same start context every agent gets (the global instruction, the Memory index, the start text, the live Workspace note when the daemon answers, and the open sessions), in the field the agent documents.
  It prints no Memory index, because a Memory receipt is read back only from a session Hide reads it from: Claude Code's, Codex's, Pi's and omp's files and OpenCode's database.
  A second delivery of the same session prints the same guidance: the output is a pure function of the daemon's answer, and a test runs the hook twice and compares.
  The other events carry the opener guard, and Grok's subagent count ([Grok's own hooks](native-agent-hooks.md#groks-own-hooks)).

Cursor is retired from support, onboarding, new installation and provider selection.
The kit removes only its recorded, Hide-marked hook entries, including older event layouts; operator and other tools' entries stay.
A recorded `herdr:cursor` piece is retired like any agent's ([Herdr's integration an earlier Hide installed](agent-support.md#herdrs-integration-an-earlier-hide-installed)) before ownership is forgotten.
An uninstall failure retains that record for the next pass, including full kit removal.
The shared `hide` stub stays while any live enabled agent reads it, and stored Cursor conversations remain readable.

Cursor also loads Claude Code's hooks from `~/.claude/settings.json` (and the project's `.claude/settings*.json`) when "Include Third-Party Plugins, Skills, and Other Configs" is on, which is its default, and merges them with its own at the lowest priority without removing a duplicate ([third-party hooks](https://cursor.com/docs/reference/third-party-hooks)).
So on a machine where Claude Code is on in Hide a Cursor session would also run Hide's instrumented Claude Code hook (the pane counters and reports as `claude-code`, Memory), which is not what a Cursor session is.
The compatibility exclusion remains after retirement: `hide-agent-hooks hook --runtime claude-code` prints nothing and counts nothing when `CURSOR_VERSION` is in its environment, the variable Cursor documents as set for every hook it runs.
Cursor's page on third-party hooks does not say whether those get the variable, so this exclusion rests on the documented one; a session where it is missing cannot be identified as foreign through that variable.
Grok runs `~/.claude/settings.json` and `~/.cursor/hooks.json` beside its own hook files, so inside Grok (`GROK_HOOK_EVENT`, which Grok sets for every hook it runs and for nothing else; `GROK_SESSION_ID` can also reach a Claude Code started from a Grok shell, which keeps counting) Hide's Claude Code hook and Hide's Cursor entries end without a word or a count, and Hide's Grok file is the one that counts and refuses (PRD grok-cursor-hooks D-05).
Grok's session start is passive, so the guidance Claude Code's hook printed there never reached the model and nothing is lost.
OpenCode can run the hooks in `~/.claude/settings.json` too, through an operator's bridge plugin; it has Hide's own plugin, so Claude Code's hook ends silently as a whole there, as it does in Cursor, and nothing is counted or delivered twice (PRD opencode-plugin D-10).
What Claude Code's hook never does inside another agent's session is take or confirm letters: a letter is addressed to the pane's own session and is confirmed once that session has seen it, so a hook that runs inside another agent's session would take the letter and confirm it to nobody who reads it (PRD settings-cleanup D-25).
`hide_agent_hooks::runtime::ForeignOrigin` finds such a session by what its agent sets for the processes it starts: `CURSOR_VERSION` for Cursor, `OPENCODE` or `OPENCODE_PID` for OpenCode, and `GROK_HOOK_EVENT` or `GROK_SESSION_ID` for Grok (for letters; only `GROK_HOOK_EVENT` silences the hook).
`hide-agent-hooks/tests/it/letter_origin.rs` runs the built helper beside a stand-in `hide` that answers `inbox` with one letter and records its calls, once outside and once inside each of them.
On Windows active command hooks run through PowerShell, so Hide writes that form for Grok ([Installing](installing.md#installing)); retired Cursor layouts are read only for cleanup.

### The operator's skills from the store

The skills the operator adds in Settings go from the store (`~/.hide/store`, [ARCHITECTURE.md: The store of skills and MCP items](../ARCHITECTURE.md#the-store-of-skills-and-mcp-items)) into the same folders as Hide's stubs, one folder per skill with its `SKILL.md` and every other file of it, and into the same folder of each profile account.
They are switched per folder, not per agent: the `claude` switch is `~/.claude/skills` and each Claude profile's folder, the shared switch is `~/.agents/skills`, which Codex, Grok, OpenCode, Pi and omp read, and the `antigravity` switch is `~/.gemini/config/skills`; Grok and omp also read `~/.claude/skills`, so a skill on in both folders reaches them from both, which they each list once ([What the kit puts down](#what-the-kit-puts-down)).
When one folder is a link to another, such as `~/.agents/skills` to `~/.claude/skills`, the two are one place, which holds a skill while either switch is on.
A store copy carries no marker line: it is Hide's because the store's record names it with the digest of its files, so a copy the operator edited, or one they cloned a repository into, is theirs from then on and Hide leaves it, and a folder of the same name the operator put there is never replaced or removed until they take it over.
A take-over keeps the operator's folder where it is when Hide's copy is the same, and moves it whole into the undo list otherwise; a machine leaving Hide puts a moved one back and leaves a copy of a taken-over skill where it was, written back from the store when a switch had taken it out.
A skill on is written while any agent that reads its folder is on; with every such agent switched off in Settings › Agents its cell reads `agent_off` and nothing is written there.
Hide's own stubs are written by the kit alone and never shown in the store, and the store never writes a folder named after one of them.
