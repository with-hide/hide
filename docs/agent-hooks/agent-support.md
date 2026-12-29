# Which agents are supported, installed and updated

- Code: `hide-kit/src/agent_update.rs`, `hide-agent-adapter/src/declarations.rs`, `hide-platform/tests/it/programs.rs`, `hide-ai/src/program.rs`, `hide-core/src/runtime/tests/agent_features.rs`, `contracts/agent-journey.json`
- Index: [agent-hooks.md](../agent-hooks.md)

## Installed means the program is found

An agent is installed on a machine when one of its programs is found there, the way the operator's terminal would find it; a folder the agent creates does not count, because a CLI that was removed leaves its folder behind (`~/.pi/agent` without `pi`).
The program names are the ones each vendor's install documentation and install script give the command: `claude`, `codex`, `grok`, `pi`, `omp`, `agy`, `hermes`, `opencode` (whose package puts `opencode2` down beside it) and `gjc`.
The program names live in the shared adapter declaration alone; Hide AI keeps no list of them, and an agent it cannot use yet is listed as not installed from what the kit found (`AiRequest.cli_found`).

The search is, in order, the folders the account's login shell puts on its `PATH`, the daemon's own `PATH`, and the usual install folders: `~/.local/bin`, pnpm's global folder (`~/Library/pnpm` on macOS and `~/.local/share/pnpm` on Linux, and the `bin` folder inside it from pnpm 11), agy's and Hermes's own on Windows (`%LOCALAPPDATA%\agy\bin`, `%LOCALAPPDATA%\hermes\bin`), OpenCode's (`~/.opencode/bin`), `~/.npm-global/bin`, `/opt/homebrew/bin` and `/usr/local/bin` (`hide_platform::programs`, the one search; Hide AI's backends find their CLIs with it too, so the kit's "installed" and Hide AI's "can be asked" cannot disagree about a program only the shell's `PATH` or an install folder reaches).
The login shell is asked because many installers put their own folder on the `PATH` by editing a startup file rather than using one of those folders: Grok's `~/.grok/bin` and Pi's `~/.pi/agent/bin` are written into `~/.zshrc`, `~/.bashrc` or `config.fish`, and a Node CLI installed under nvm lives in nvm's folder.
No daemon sees those folders on its own: an app opened from the Dock gets the system folders and the usual install folders from the desktop host, and a device helper started over an SSH exec channel gets the system folders alone (a non-interactive zsh reads only `~/.zshenv`).
`hide_platform::host::login_shell` runs `$SHELL -ilc` with the account's login variables and the home being searched, and reads the `PATH` it prints between two marks, past anything the startup files print, and the environment `env -0` lists after it, which Desk's agent starts with ([ARCHITECTURE.md](../ARCHITECTURE.md#desk)); it gives the shell ten seconds, the same as the desktop host's own ask, and ends it and everything it started after that or when Hide quits.
The kit asks, on the kit worker on this Mac and in the helper on a device, and Hide AI's backends, the hook diagnosis a node answers and a node's folder trust ask through the same cached answer on their own worker threads (the Settings reader, the label analyzer and Memory's analysis, never under the runtime lock).
Nothing that checks or runs an agent's CLI searches without the shell: whether an agent is installed, whether its version takes Hide's hook, and the Codex asked about hook trust, folder trust and its shared daemon, are all found on this one search.
A search that skipped the shell once found an older Codex left in `~/.local/bin` before the nvm Codex the operator's terminal ran, and refused the hook as needing an update the operator had already made; a refusal now names the program it judged.
`no_product_code_outside_the_platform_looks_for_a_program_on_its_own` (`hide-platform/tests/it/programs.rs`) fails when product code outside `hide-platform` looks for a program by the primitive, builds a search without the shell, or names a program by file instead of finding it.
The answer is kept until one of the shell's startup files changes (zsh's, bash's and sh's in the home and in `~/.config/zsh`, fish's, and the system's in `/etc`), which is how an installer adds a folder, so Settings re-reading the kit every few seconds starts no shell; a file those files read in turn is not watched, and is read again when `hided` or a device's helper next starts.
A shell that does not answer is logged as `platform.login_shell_unread` with its error kind, asked again after a minute, and the search goes on without its folders meanwhile; Windows has no login shell, and its search is the account's own `Path` plus the usual folders, which there include agy's own `%LOCALAPPDATA%\agy\bin`.
A program found by the search is also run with it, because a CLI installed as a script starts its interpreter by name (pnpm's and nvm's `codex` run `node`).
What finds an agent's CLI hands on a `hide_platform::programs::Program`, the program and the `PATH` it was found on, so the version probe, Codex's trust and daemon commands and the kit run the program they checked with that `PATH`; every child Hide AI starts does the same through its own resolver: a model-list or sign-in probe as much as a request, and the Codex app-server (`hide-ai/src/program.rs`, which `runner::run` and the Codex session apply).
A CLI named by file, which only a test does, keeps the process's own `PATH` unless the backend's `search_path` is set.

## When the program is gone

An agent that is on and whose program is no longer found (uninstalled, or moved where the search does not reach) keeps everything: the operator's choice stays on record, the stub and the hook Hide wrote stay where they are, and no pass installs, replaces or removes anything for it.
Taking them out on a guess would remove what the operator may want back, and an unused stub or a guarded hook does nothing; this is the kit's rule that only the operator takes a piece away (D-20, D-26).
Its row stays under Installed in Settings with its switch only when the record holds the operator's own choice for it (`AgentReport.chosen`, `KitAgentSnapshot.chosen`); Claude Code, Codex and agy are on by default with no recorded choice, so one of them with no program is listed under Not installed with no switch, and never reads Ready.
A kept row reads `Not on this machine` with the reason that its program is not found, and offers no Reinstall, since Reinstall cannot bring a CLI back; switching it off takes out Hide's pieces as for any agent, and once the program is found again the agent is whole with nothing asked.
Claude Code's and Codex's hook parts follow the kit-part rule instead: they are written while the agent is on and its folder (`~/.claude`, `~/.codex`) is there, found or not, because a CLI the search misses still runs the hook.

## Support table

Hook "done" means Hide writes the guidance hook; "none" rows have no command hook that Hide can write to put text into a session's context, and the row says why and where the documentation says so.
Every row gets the skill stub on every system Hide runs on.
On Windows `~/.agents/skills` is `%USERPROFILE%\.agents\skills`; no vendor page says so for Windows, so the folder rests on each agent's source at the version Hide installs into, none of which gates it by system: Codex `codex-rs/ext/skills/src/host_roots.rs` (`rust-v0.155.1` and `rust-v0.162.1`, the profile folder from `dirs::home_dir`), Grok `xai-grok-shell/src/extensions/skills.rs` (1.0.50, `std::env::home_dir`, which reads `USERPROFILE`), omp `src/discovery/agents.ts` (18.7.0, `os.homedir()`), and Pi `src/core/package-manager.ts` (1.0.4, `HOME` when set, else `os.homedir()`).

| Agent | Skill folder | Hook | Earlier Herdr integration | Why, and the page that says so |
| --- | --- | --- | --- | --- |
| Claude Code | `~/.claude/skills` | done: native hooks, a kit part | `claude` | [skills](https://code.claude.com/docs/en/skills) |
| Codex | `~/.agents/skills` | done: native hooks, a kit part | `codex` | [skills](https://learn.chatgpt.com/docs/build-skills) |
| Grok | `~/.agents/skills` | done: opener guard and subagent count in `~/.grok/hooks/hide.json`; no guidance, because `SessionStart` cannot add context, tool-call context and a Stop block reason can | `grok` | [skills](https://docs.x.ai/build/features/skills-plugins-marketplaces) |
| Pi | `~/.agents/skills` | done: Hide's extension in `~/.pi/agent/extensions/`, not a command hook; Pi has none, only TS extensions, whose `before_agent_start` adds a hidden message to the prompt and whose `tool_call` refuses a call ([Pi and omp: Hide's extension](pi-omp.md#pi-and-omp-hides-extension)) | `pi` | [skills](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/skills.md) |
| omp | `~/.agents/skills` | done: the same extension in `~/.omp/agent/extensions/`, with omp's subagent counts | `omp`, in `~/.omp/agent` | [skills](https://omp.sh/docs/skills) |
| Antigravity | `~/.gemini/config/skills` | done: the `hide` block in `~/.gemini/config/hooks.json`, with guidance, letters, Memory, the opener guard and the subagent count ([Antigravity: Hide's hook block](native-agent-hooks.md#antigravity-hides-hook-block)) | `antigravity-cli`, in `~/.gemini/config` | [skills](https://antigravity.google/docs/skills/) |
| Hermes | `~/.hermes/skills`, `%LOCALAPPDATA%\hermes\skills` on Windows | done: Hide's plugin in `plugins/hide/` of its folder, named in its `config.yaml`, with guidance, letters, Memory, the guards and the subagent count ([Hermes Agent: Hide's plugin](hermes.md)) | none | [skills](https://hermes-agent.nousresearch.com/docs/user-guide/features/skills) |
| OpenCode | `~/.agents/skills` | done: Hide's plugin in `~/.config/opencode/plugins/hide/`, with guidance, letters, Memory, the guards and the subagent count ([OpenCode: Hide's plugin](opencode.md)) | none | [skills](https://opencode.ai/v2/docs/skills/) |
| Gajae-Code | `~/.gjc/agent/skills` | done: Hide's extension `~/.gjc/agent/extensions/hide.ts`, with guidance, letters, Memory, the guards and the subagent count ([Gajae-Code: Hide's extension](gjc.md)) | none | [skills](https://github.com/Yeachan-Heo/gajae-code/blob/main/docs/skills.md) |

Each row also carries what Hide can do for that agent as a list of features (`hide_agent_adapter::Feature`, re-exported by `hide_kit::agents`, and `KitAgentSnapshot.features`).
An agent without both prompt intake and spawn refusal wears the `일부 기능` chip (`Some features`), regardless of other missing features.
Its popover groups the feature table into basics, session reading and multi-agent collaboration, retaining a mark and a supported/unavailable word for every feature:

| Feature | Supported when | Claude Code, Codex | Pi | omp | Grok | Antigravity | Hermes | OpenCode | Gajae-Code |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `skill` | always | yes | yes | yes | yes | yes | yes | yes | yes |
| `guidance` | Hide's hook or extension prints the session guidance | yes | yes | yes | no | yes | yes | yes | yes |
| `letters` | its prompt dialect declaration (a new prompt's letters; while the agent works, `tool_letters` names the dialect whose tool event hands them over: Pi, omp, Grok, Antigravity, Hermes, OpenCode and Gajae-Code; a kind with this path is belled only at rest) | yes | yes | yes | no | yes | yes | yes | yes |
| `memory` | its Memory dialect declaration | yes | yes | yes | no | yes | yes | yes | yes |
| `bell` | the core rings the doorbell for that agent (`AgentAdapter::bell`, tied to `delivery::doorbell::bell_target`) | yes | yes (at rest) | yes (at rest) | yes (at rest) | yes (at rest) | yes (at rest) | yes (at rest) | yes (at rest) |
| `start` | its launch declaration | yes | yes | yes | yes | yes | yes | yes | yes |
| `sleep` | its Sleep declaration | yes | yes | yes | yes | yes | yes | yes | yes |
| `fork` | its Fork declaration | yes | yes | yes | yes | yes | yes | yes | yes |
| `titles` | its conversation declaration enables generated labels | yes | yes | yes | yes | yes | yes | yes | yes |

Claude Code, Codex, Grok, Pi, omp, Antigravity, Hermes, OpenCode and Gajae-Code are the agents whose sessions Hide reads for these features, so only they get a per-agent session count, and the count is per machine and only of the sessions running now: one number of open panes holding an awake agent, never an accumulation of warnings.
`hide-core/src/runtime/tests/agent_features.rs` ties each flag to the gate in the core that decides it (`runtime_of`, `sleeps_kind`, `forkable`, `AGENT_KINDS`, `conversation_agent_kind`), so a flag cannot say yes where the core says no, and holds each row's kind name to the kind the engine reports its panes as.

An agent is a row only when its documentation confirms where it reads skills and the name of the program it installs.
The other sixteen agents earlier builds supported are no longer rows (see Retired agents below).
Hide does not write an agent's `AGENTS.md` or `CLAUDE.md` or its model settings, and it runs no installer for an agent.
The MCP servers the operator keeps in Hide are the one entry of an agent's own configuration it writes, one per server, in the agent's MCP file ([MCP servers](folder-trust-and-mcp.md#mcp-servers)).
The things it records in an agent's own state are Codex's trust for Hide's own hooks, below, and Claude Code's, Codex's, agy's, Grok's and Pi's folder trust for the folders Hide starts agents in ([Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in)).

## The oldest version of each agent

Each supported agent's declaration (`hide-agent-adapter/src/declarations.rs`, `AgentAdapter::minimum`) names the oldest version of its CLI that Hide's hook or extension was proven on, and where the proof is; nothing else keeps a copy.
It is one version per agent: the oldest proven on every system Hide runs on, macOS, Linux and Windows, not the oldest proven on any one of them, and there is no minimum per system; proven means run on that version, and a reading of the agent's source sets no minimum (operator decision, 2026-10-27).
The kit puts that piece in place only for a CLI that answers this version or a newer one to `--version`.
An older CLI is refused on every system with a reason that names the agent, the version it answered, the program's path and the minimum, such as `Pi 1.0.3 at ~/.local/bin/pi is older than 1.0.4, which Hide's extension needs; update it`, and nothing of Hide's is written for it; the screens say what to update and how ([Updating an agent that is too old](#updating-an-agent-that-is-too-old)).
A piece already current stays as it is, as Claude Code's and Codex's hook parts always have, and a CLI whose version Hide cannot read within the probe's 3 s is not judged too old.
The program asked is the one the operator's login shell runs ([Installed means the program is found](#installed-means-the-program-is-found)), run with the `PATH` it was found on, and it is asked once per version of its file: `hide_agent_hooks::program_version` remembers the answer by the file's path, search, write time and length, at most 32 programs, and asks again after a minute only when no version was read.
`contracts/agent-journey.json` carries each minimum as `minimum_version` for scripts.

| Agent | Minimum | The proof |
| --- | --- | --- |
| Claude Code | 2.1.278 | The hook output shape Memory injection needs (2026-09-21), pinned by `hide-agent-hooks/tests/fixtures/claude-user-prompt-submit.json`; the agent journey passes on 2.1.302 |
| Codex | 0.155.1 | The oldest Codex Hide installs into: its hook runner and skill folder read from its source at `rust-v0.155.1` ([Support table](#support-table), [Installing](installing.md#installing)), and the Memory hook shape of `hide-agent-hooks/tests/fixtures/codex-user-prompt-submit.json` |
| Grok | 1.0.52 | The agent journey ran on 1.0.52 on macOS, Linux and Windows (run 39152230964) with Hide's kit installed, its letter cell passing through Grok's hook; how Grok runs a hook on Windows (`xai-grok-hooks/src/runner/command.rs`, `xai-grok-config/src/shell.rs`, pinned by `hide-agent-hooks/tests/it/windows_hook_command.rs`) and its skill folder were read from its source at 1.0.50, which is a reading and not a run, so it sets no minimum |
| Pi | 1.0.4 | The extension's event and context shapes captured from 1.0.4 (`hide-agent-hooks/tests/fixtures/pi-extension/pi-1.0.4.json`), loaded on Windows on 1.0.4, and the journey on 1.0.4 |
| omp | 18.7.0 | The same for omp 18.7.0 (`hide-agent-hooks/tests/fixtures/pi-extension/omp-18.7.0.json`) |
| Antigravity | 1.4.2 | Windows: agy 1.4.2 starts a hook through `cmd /c` with Go's argument escaping, which broke the earlier guard, and Hide's encoded PowerShell guard was proven on it ([Antigravity: Hide's hook block](native-agent-hooks.md#antigravity-hides-hook-block)); the journey passes on 1.4.2 on macOS, Linux and Windows (run 39152230964); the block and skill folder were first measured live on 1.4.0 on macOS |
| Hermes | 0.23.4 | The oldest release Hide was run on: the start, resume, fork, first-run questions and scenes on macOS, Linux and Windows (run 52190225593, 2026-12-28; commit `8fc0374447`, `install.sh` of sha256 `c73dad4dcf7c9ecadb98578e28cc763d23d7be3fa1b513545319038795493214`, `install.ps1` of `9bd2c1402427414a2ac9a3c3f33c66d78073ba81bb2d15634c13a52e9615d2d7`). 0.23.1 to 0.23.3 hold what the plugin asks by their source and were not run; 0.23.0 names no pane's conversation |
| OpenCode | 2.1.0 | The first release whose terminal says how the agent stands (OSC 7501), and the oldest one Hide was run on: a start with a prompt, with a model and an effort, a resume, a fork, letters, refusals and the pickers, twenty checks of the program alone (run 52214125455) and the whole agent journey (run 52317593710) on macOS, Linux and Windows, 2026-12-28 |
| Gajae-Code | 0.24.1 | The one release Hide was run on: the start, resume, fork, first-run questions, extension and session records on macOS (2026-12-29). Windows and Linux are not yet run ([systems.md](../install/systems.md)), so there it is not yet a proven minimum; closes with the agent journey on both |

OpenCode 1 is too old for Hide, though most of OpenCode's downloads are still of it, and [ADR 0076](../adr/0076-opencode-2-alone.md) says why, with the numbers, and what a person on it sees.

A minimum moves only with new proof: a feature that needs a newer CLI raises it in the same change, with the fixture or measurement that shows the older one fails, and a lower one needs the integration proven on that version.

## Updating an agent that is too old

An agent whose copy is refused as too old is shown with the version it answered, the one it needs, and the one command that updates that copy, never a Reinstall, which would be refused again for the same reason; a spawn of it is refused as `agent_too_old`, which says to update it, not to press Reinstall (`runtime::start_hook`).
`AgentReport::update` (`hide_kit::AgentUpdate`, `KitAgentSnapshot.update`) carries it: present for an agent that is off whose found copy is older than its minimum, since switching it on would put nothing in (the first-run choice shows it), and for one that is on only while one of its pieces is refused as `update_agent`, so an old copy under a piece still current from a newer one says nothing.
The command is chosen in `hide-kit/src/agent_update.rs` from the path of the program the kit judged, the copy the operator's shell runs, and each agent's ways of installing are declared once, with their command and the vendor page it is from, in `AgentAdapter::updates` (`hide-agent-adapter/src/declarations.rs`).
A route is recognised by where the program really is, its links followed, in this order: a Homebrew keg (`Cellar/<formula>` or `Caskroom/<cask>`), a WinGet package (`WinGet/Packages/<id>_…`), the vendor installer's own place under the home folder, bun's global folder (`.bun/install/global/node_modules/<package>`), then npm's: the program inside `node_modules/<package>`, or beside a prefix that holds the package (`<prefix>/bin` with `<prefix>/lib/node_modules`, as nvm, fnm, Homebrew's Node and any npm prefix lay it out; `%AppData%\npm` with its `node_modules`; Volta's `bin` with `tools/image/packages`).
A route documented for one system is not offered on another.
A copy no route recognises, such as a system package, pnpm's global folder or a build of one's own, gets the agent's install page instead of a command, and the core shows a helper's command only when this build's declaration names it for the agent.
A command the vendor does not document is not written: where the vendor names a package but documents no update for it, the row reruns the documented install, which installs the newest release, or uses that package manager's own upgrade of it (operator decision, 2026-10-27).

| Agent | Installed by | Where the program is | Systems | Command | Source |
| --- | --- | --- | --- | --- | --- |
| Claude Code | its installer | `~/.local/share/claude/versions/`, or `~/.local/bin/claude.exe` | all | `claude update` | [setup](https://code.claude.com/docs/en/setup), [troubleshooting](https://code.claude.com/docs/en/troubleshoot-install) |
| Claude Code | Homebrew cask `claude-code` or `claude-code@latest` | `Caskroom/claude-code*/` | macOS | `brew upgrade claude-code`, `brew upgrade claude-code@latest` | [setup](https://code.claude.com/docs/en/setup) |
| Claude Code | WinGet `Anthropic.ClaudeCode` | `WinGet/Packages/Anthropic.ClaudeCode_…` | Windows | `winget upgrade Anthropic.ClaudeCode` | [setup](https://code.claude.com/docs/en/setup) |
| Claude Code | npm `@anthropic-ai/claude-code` | npm's global folder | all | `npm install -g @anthropic-ai/claude-code@latest` | [setup](https://code.claude.com/docs/en/setup) |
| Codex | its installer | `~/.codex/packages/standalone/` | macOS, Linux | `curl -fsSL https://chatgpt.com/codex/install.sh \| sh` | [Update Codex](https://learn.chatgpt.com/docs/codex/cli) |
| Codex | npm `@openai/codex` | npm's global folder | all | `npm install -g @openai/codex` | [README](https://github.com/openai/codex#installing-and-running-codex-cli) |
| Codex | Homebrew cask `codex` | `Caskroom/codex/` | macOS | `brew upgrade --cask codex` | [README](https://github.com/openai/codex#installing-and-running-codex-cli), [Homebrew](https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-) |
| Grok | its installer | `~/.grok/downloads/`, or `~/.grok/bin/grok.exe` | all | `grok update` | [CLI reference](https://docs.x.ai/build/cli/reference) |
| Grok | npm `@xai-official/grok` | npm's global folder | all | `npm install -g @xai-official/grok` | [enterprise](https://docs.x.ai/build/enterprise) |
| Pi | its installer | `~/.pi/agent/bin/` | macOS, Linux | `pi update` | [quickstart](https://pi.dev/docs/quickstart) |
| Pi | npm or bun `@earendil-works/pi-coding-agent` (Windows' installer uses npm) | npm's or bun's global folder | all | `npm install -g --ignore-scripts @earendil-works/pi-coding-agent`, `bun add -g --ignore-scripts @earendil-works/pi-coding-agent` | [README](https://github.com/earendil-works/pi#installation), [pi.dev](https://pi.dev/) |
| omp | its installer | `~/.local/bin/omp`, or `~/AppData/Local/omp/omp.exe` | all | `omp update` | [CLI](https://omp.sh/docs/cli) |
| omp | bun `@oh-my-pi/pi-coding-agent` | bun's global folder | all | `bun install -g @oh-my-pi/pi-coding-agent` | [README](https://github.com/can1357/oh-my-pi#installation) |
| omp | Homebrew `can1357/tap/omp` | `Cellar/omp/` | macOS, Linux | `brew upgrade can1357/tap/omp` | [README](https://github.com/can1357/oh-my-pi#installation), [Homebrew](https://docs.brew.sh/Manpage#upgrade-options-installed_formulainstalled_cask-) |
| Antigravity | its installer | `~/.local/bin/agy` | macOS, Linux | `curl -fsSL https://antigravity.google/cli/install.sh \| bash` | [getting started](https://antigravity.google/docs/getting-started?tab=cli) |
| Antigravity | its installer | `~/AppData/Local/agy/bin/agy.exe` | Windows | `irm https://antigravity.google/cli/install.ps1 \| iex` | [getting started](https://antigravity.google/docs/getting-started?tab=cli) |
| Hermes | its installer | `~/.local/bin/hermes`, or `~/AppData/Local/hermes/bin/hermes.exe` | all | `hermes update` | [installation](https://hermes-agent.nousresearch.com/docs/getting-started/installation) |
| OpenCode 1 | npm or bun `opencode-ai` | npm's or bun's global folder | all | `opencode upgrade --major` | [1.19.6's release notes](https://github.com/anomalyco/opencode/releases/tag/v1.19.6) |
| OpenCode | npm or bun `@opencode/cli` | npm's or bun's global folder | all | `npm install -g @opencode/cli`, `bun install -g @opencode/cli` | [docs](https://opencode.ai/v2/docs/) |
| OpenCode | its installer, 1's and 2's | `~/.opencode/bin/opencode` | macOS, Linux | `curl -fsSL https://opencode.ai/v2/install \| bash` | [docs](https://opencode.ai/v2/docs/) |
| OpenCode | Homebrew `anomalyco/tap/opencode-v2`, `opencode` | `Cellar/opencode-v2/`, `Cellar/opencode/` | macOS, Linux | `brew upgrade anomalyco/tap/opencode-v2`, `brew upgrade opencode` | [docs](https://opencode.ai/v2/docs/), [formula](https://formulae.brew.sh/formula/opencode) |
| Gajae-Code | its installer | `~/.local/bin/gjc`, or `~/AppData/Local/gjc/gjc.exe` | all | `gjc update` | [install](https://github.com/Yeachan-Heo/gajae-code/blob/main/docs/install.md) |
| Gajae-Code | npm or Bun | the package `gajae-code` | all | `gjc update`, which replaces a former npm or Bun install with the release's own program | [install](https://github.com/Yeachan-Heo/gajae-code/blob/main/docs/install.md) |

Claude Code's apt, dnf and apk packages, Codex's Windows installer, which documents no update, and Codex under pnpm get the install page; which of these rows were proven on which system is in [INSTALL.md: What each system supports](../INSTALL.md#what-each-system-supports).
`hide-kit/src/agent_update.rs`'s tests lay out each place in a private folder; `every_supported_agent_declares_how_each_documented_install_is_updated` (`adapter_contract`) and the journey contract refuse an agent with no route.

After the operator updates, nothing is pressed.
The version is asked once per version of the program's file ([The oldest version of each agent](#the-oldest-version-of-each-agent)), so the next kit read asks the new file, and a read that finds an agent which was too old in the machine's last report and is new enough now, with a piece still to put in, queues the automatic pass that puts it in (`Runtime::install_updated_agents`, logged as `kit.agent_updated`).
A read happens at launch and on each device connection, every 5 seconds while a Settings tab showing the kit is open, and once when a pane newly wears the update badge: an agent started in a pane, perhaps after its update, has the kit of its machine read (`Runtime::request_machine_kit_read`).
A session that was already running keeps the old process, which Hide's piece never reached, so it reads `started_before_hide` once instead of the badge ([status-model.md](../status-model.md#not-connected-and-what-fixes-it)); Hide judges the copy the operator's shell runs, and a pane that runs another copy by its full path is judged by that one only once the shell finds it.

## Herdr's integration an earlier Hide installed

Earlier builds put Herdr's own integration into each agent's configuration as a third piece of the agent's row, `herdr:<agent>` in the record.
This build runs no Herdr and installs nothing of Herdr's.
It takes nothing of Herdr's out of an agent's files either: the record still reads its `herdr_hooks` field and a `herdr:<agent>` piece, so an earlier Hide's record loads and the piece is forgotten without any write to the agent's configuration (`hide_kit::record`, `forget_piece`).
Codex's record that it trusted an entry stays in `~/.codex/config.toml`, where it trusts nothing that is not there.

## Which agents ask for a review

Only Codex asks the operator to approve a hook before it runs.
A survey on 2026-10-07 read each agent's official documentation and the executables installed on the maintainer's machine: Claude Code and Grok run a hook from the user folder with no approval screen, and the check a project folder's hook gets is a folder trust, not a hook review.
Pi 1.0.4 and omp 18.7.0 loaded Hide's extension from a private user folder with no approval screen on 2026-10-09.
agy 1.3.6 and 1.4.0 ran the user folder's `~/.gemini/config/hooks.json` with no approval screen on 2026-10-16, and neither its folder-trust dialog nor `/hooks` has a step that approves one hook; its folder trust, which Hide records for its own worktrees, is the check a workspace's hooks get.
Hide therefore writes no hook trust for any other agent (the folder trust it records for its own worktrees is a separate step, [Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in)), and an agent that starts asking for approval of a user-folder hook is a new row for this section and a new trust step beside Codex's, not a change to Codex's.

## Retired agents

Earlier builds supported fifteen more agents: Cursor, GitHub Copilot CLI, Amp, Factory Droid, Kiro, Qwen Code, Goose, Cline, Kilo Code, Crush, Junie, Augment, Kimi Code, Mistral Vibe and Gemini CLI.
Gemini CLI left later than the others, when the support list became the agents Herdr shipped an integration for; its retirement takes Hide's `hide-guidance` group out of `~/.gemini/settings.json` and leaves the operator's hooks, settings, sign-in and sessions there as they are.
OpenCode left in 1.3.0 and came back as OpenCode 2 ([adr/0076](../adr/0076-opencode-2-alone.md)), so it is no retired agent: a machine that updates from before 1.3.0 in one step has the plugin that build wrote, which today's takes the place of ([opencode.md](opencode.md#what-is-written)).
The kit takes out what it put on a machine for them, once, by ownership (`hide-kit/src/retired_agents.rs`): only a piece the record names is looked at, and then only what carries Hide's own marker, the skill stub's marker line and the hook entry's `hide-guidance` source.
A file the operator wrote or edited stays, and a file that does not parse is left as it is and reported on the machine's retirement line; its record entry stays too, so the next pass tries again.
Each piece leaves the record once it is out and an agent with nothing left in the record is not looked at again, so a second pass asks and rescans nothing.
The shared skill stub stays while a supported agent that reads it is on and installed, or was switched on by the operator and has lost its program.
Its record entry is what is retried, so a stub that could not be removed (a folder the account cannot write to) is removed by a later pass even after the retired agents that owned it have left the record.
`hide-agent-hooks` keeps the layouts of the seven retired guidance hooks so this removal can find them, and a hook entry that an earlier build left behind prints nothing and writes nothing when it runs.
This is a transition path: a machine updates in one step from any build, and a hook left behind goes on running Hide's helper at each start of an agent Hide no longer knows, so it stays until the first release after 2027-06-01, six months after 1.3.0.
