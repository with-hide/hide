# What is written, how it is installed and judged

- Code: `hide-agent-hooks/src/install.rs`, `hide-agent-hooks/src/hook_request/install.rs`, `hide-agent-hooks/src/diagnosis.rs`, `hide-agent-hooks/src/account.rs`, `hide-kit/src/targets.rs`, `hide-kit/src/local.rs`, `hide-host/src/kit.rs`
- Index: [agent-hooks.md](../agent-hooks.md)

## What is written, and where

`hide-agent-hooks/` is the only code path in the product that writes a file the operator owns outside the app's own state.
Its own records are the exception: they stay in the state folder of the daemon that reads them ([Where the hooks keep their records](hook-records.md#where-the-hooks-keep-their-records)), so a candidate Hide started with a state folder of its own writes there rather than into the operator's `~/.hide`.

| Runtime | File |
| --- | --- |
| Claude Code | `~/.claude/settings.json` |
| Codex | `~/.codex/hooks.json` |
| Pi | `~/.pi/agent/extensions/hide.ts` (see [Pi and omp: Hide's extension](pi-omp.md#pi-and-omp-hides-extension)) |
| omp | `~/.omp/agent/extensions/hide.ts` (same section) |
| Hermes Agent | `~/.hermes/plugins/hide/` (`%LOCALAPPDATA%\hermes` on Windows), and the one name `hide` in `config.yaml` ([Hermes Agent: Hide's plugin](hermes.md#what-is-written)) |
| Gajae-Code | `~/.gjc/agent/extensions/hide.ts` ([Gajae-Code: Hide's extension](gjc.md)) |
| OpenCode, once Hide offers it | `~/.config/opencode/plugins/hide/` ([OpenCode: Hide's plugin](opencode.md#what-is-written)) |
| Grok | `~/.grok/hooks/hide.json`, Hide's own file ([Grok's own hooks](native-agent-hooks.md#groks-own-hooks)) |

On Windows `~` is the account's profile folder (`%USERPROFILE%`), where Claude Code, Codex, Grok keeps these files and Pi, omp and Gajae-Code load their extensions from.
Beside the hooks, Hide records Claude Code's, Codex's, agy's, Grok's, Pi's and Qwen Code's own folder trust for the worktree or automation folder it starts that agent in, in each agent's own file ([Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in)).
It also writes the MCP servers the operator keeps in Hide's store into each agent's own MCP file, one entry per server, and takes them out again ([MCP servers](folder-trust-and-mcp.md#mcp-servers)).

One entry is appended per registered event, and nothing else in the file is touched.
The common writer retains JSON source spans through `serde_json::value::RawValue`, splicing only owned changes so unrelated members, groups and handlers retain their literal whitespace, ordering and escapes.
Removing a Hide handler from a mixed group keeps every unowned sibling.
Duplicate decoded member names, malformed JSON, nesting beyond serde's limit, or input/output beyond 16 MiB are refused without replacement.
The write is atomic - a temporary file beside the target, created private to the account (0600 on macOS and Linux, an access list naming only the account on Windows), that replaces the target in one step (`hide_platform::fs::atomic::write_file`).
The kit holds its account lock around the pass, and the writer refuses an observed source edit or resolved-link change before replacement.
That comparison is not an operating-system compare-and-swap: an arbitrary editor can still race after it.
The file keeps its mode, a new one is created 0600, and a file that is a symlink stays one: the write lands at the file the link resolves to, so a settings file kept in a dotfiles repository is edited there.
Entries belonging to other tools are counted before and after, and a regression test asserts they survive.

Both runtimes register `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `SubagentStart`, `SubagentStop`, `Stop`, `PostToolUse` and `PermissionRequest`.
Claude Code also registers `PostToolUseFailure`, `StopFailure` and `Notification`, the latter for `permission_prompt|elicitation_dialog|idle_prompt|quota_auto_resume_fired` only, and Codex registers `Interrupt`; Codex reports nonzero outcomes through Post and declares no failure event, no refused-turn event and no notification, and Claude Code declares no interrupt event, so neither gets an event it would not send.
`PermissionRequest`, `StopFailure`, `Notification` and `Interrupt` only report the session's turn ([The turn the hook reports](turn-and-subagents.md#the-turn-the-hook-reports)): they carry no Memory, print nothing and decide no permission.
Codex declares both of its events from 0.155.1, its minimum, in `codex-rs/config/src/hook_config.rs` of `rust-v0.155.1`, and the installed 0.166.0 lists them among its hook events.
The Post entries have no matcher in Claude Code, so the end of every call reaches the helper (the end of the call a permission waited on is what says the turn runs again), and select `Bash|PowerShell` in Codex; they produce no replacement output or permission decision, and only a shell call's result is observed.
Codex runs an `Interrupt` hook for at most three seconds and warns at its start when an entry asks for more (Codex 0.166.0), so that entry's timeout is three seconds and every other entry's eight (`install::hook_timeout`); an entry of Hide's with another timeout or matcher than an install writes reads Outdated.
`SessionEnd` is not registered by either: a session's record is read only while the engine records that session for the pane, so a session that ends needs no event to be forgotten.
`PreToolUse` has no matcher in Claude Code and selects `Bash|request_user_input|request_user_input_async|apply_patch|Edit|Write` in Codex (`install::hook_matcher`, the one function the writer and Codex's trust check both read).
In Claude Code every tool call reaches the helper, an MCP tool, a search, a subagent's `Task` or a `Skill` included, because an approval sends no event of its own: the next tool call is what says the turn runs again ([The turn the hook reports](turn-and-subagents.md#the-turn-the-hook-reports)); the guards judge the shell, the native questions and the file tools the [project guardrails](guards.md#project-guardrails) read, and refuse nothing a call of another tool asks.
In Codex the matcher keeps to the shell, the native questions and those file tools.
Codex matches a tool by its whole name: with a hook on `request_user_input` alone, the async question tool of 0.162.1 never reached the helper (measured 2026-10-15 in an isolated `CODEX_HOME`), so each question tool is named.
An entry of Hide's whose matcher differs from the one written today reads Outdated at its own version, so the next kit pass rewrites it and records its Codex trust.
The version-thirteen marker (Claude Code's `StopFailure` and its `quota_auto_resume_fired` notice, [The turn the hook reports](turn-and-subagents.md#the-turn-the-hook-reports)) makes earlier entries Outdated until the normal kit pass at launch, connection or Reinstall replaces Hide's entries and records their exact Codex trust.
Already-running sessions pick up the changed hooks when restarted.
The installed-command version (`HOOK_ENTRY_VERSION`, now 13) is separate from the pane-report protocol (`HOOK_VERSION`, still 8).
A pane already reporting protocol 8 keeps its connection and child counts both before and after that kit pass; updating a command does not invalidate a readable report.

Every entry carries `--runtime claude-code|codex` and `--source hide-subagents@<version>` inside its command (in Claude Code's Windows entry, inside its `args`).
The runtime argument selects that runtime's stdout envelope; the current marker also replaces commands not guarded against a missing helper.
The source name proves the entry is Hide's, and the version after the `@` separates a current hook from an outdated one.
The kit also compares the generated command, including its helper and state route; an unedited command for another state folder is stale, while an operator edit stays until Reinstall.
The helper does not pass the marker on: it is an install marker only.

Every active agent's hook or extension carries the installing daemon's state folder as `--state-dir-b64`, a URL-safe base64 argument that preserves spaces, quotes and non-ASCII names across POSIX shells, PowerShell and JavaScript argument arrays.
The helper sends its own hook requests to the daemon of this state folder when `HIDE_STATE_DIR` is absent; an explicit pane route and the pane's capability reference retain their existing priority and authentication checks.
The installer rejects relative, non-UTF-8, NUL-containing or oversized state paths before writing an entry.
Without a nonempty explicit `HIDE_STATE_DIR`, a malformed, relative or duplicate captured route fails the call rather than falling back to another daemon.
This covers an app opened from the Dock without `XDG_STATE_HOME` while an agent's shell exports it, and agents whose hooks do not inherit Hide's environment.
The current Grok and agy entries and the Pi and omp extensions use the same rule; the kit updates their owned entries through its normal pass and records the exact route-bearing Codex command as trusted.
The install versions are Claude Code and Codex 11, Grok 9, agy 10, and Pi and omp 12.
Every kit pass compares the captured folder with the running daemon's folder, so a state move or a daemon started with another environment rewrites an unedited generated command without another version bump.
The account kit records which daemon state folder owns those commands; a different daemon sharing that HOME cannot change them while the recorded owner's lifetime lock is held.
File identity treats aliases or case changes of the same state folder as the same owner.
After that daemon ends, the next pass may take ownership and refresh the entries.
Development and QA candidates use a private HOME as well as a private state folder, because changing only the state folder still shares the account's hook files.
Before that pass, an unavailable old folder leaves mail pending and refuses the call with the cause it names (`unavailable`; an invalid captured argument is `record`), and the refusal is printed on the helper's standard error with that cause and the folder's own sentence: the account's records folder belongs to another daemon, so nothing is written there on the moved entry's behalf, and the next kit pass rewrites the entry.

The shared SessionStart text (`hide_agent_hooks::START_CONTEXT`) is English and short, because Claude Code saves a session-start context of about 10,000 characters or more to a file and shows the model only its first 2,000 (the 1.2.13 release candidate lost its Project Memory index that way).
A Hide Bot seat's agent gets the same text less what only a pane has, its checkout, a pane beside it and a diff shown beside it, with a Memory line that names its bot's own cards (`<bot>:m<n>`) beside its project's (`SEAT_START_CONTEXT`), made from the same list of lines ([ADR 0068](../adr/0068-hide-bot-seat-hooks.md#a-seat-is-a-hook-caller)).
It points at where to read more when the agent needs it: `hide guide <topic>`, which prints one section of the guide, `hide checkout show`, `hide session list` and `hide session show <id>`, and `hide memory show <id>`.
Then a six-row table turns what the operator asks most into its command: show a file, a diff or a page, or what the agent made for the operator, as soon as it is ready and without asking, never with the system opener (`hide file|diff|browser open …`); an agent beside you (`hide agent spawn --beside …`, after `hide guide agents`); work handed to an agent whose result you collect (`--parent here`); telling another agent something (`hide letter send`, never typing into its pane); complex work (ask once whether to run a mission, `hide mission help`); and Hide itself misbehaving (`hide issue help`).
The full intent table (`hide_agent_hooks::intent_table!`, one literal) is the first section of `hide guide` (`what-the-operator-asks`) and the body of the `hide` skill (version 16), and every rule the session start no longer carries is in the guide section an agent looks for it in: pane reading and other machines' pane addresses in `panes`, the two delegation modes, `--beside`, `--device` and `hide agent ask-human` in `agents`, opening a result unasked and the system opener in `operators-screen`, a task at a later time in `automations` (`hided/src/guide.rs` tests hold that none was lost).
A stub's older version is replaced at the next kit pass.
A test pins each stub's text to its version (`a_stub_text_changes_only_with_its_version`): a stub whose text changed at the same version would read as edited by the operator on every machine with the released stub, and would never be replaced.
The guidance names Hide's commands only, never Herdr's program, its variables or its commands (PRD engine-bundle-1 D-6): a pane is read and driven with `hide pane read|send|open` and `hide agent read`, a worktree's purpose is set with `hide checkout purpose` and a worktree is removed with `hide checkout remove`, and input for another agent goes as a letter, `hide letter send`, with `--force` to put it into the agent's input now ([delivery.md](../delivery.md#pane-commands)).
`hided/src/guide.rs` holds the session-start text, `hide guide` and `hide mission help` to that: none names Herdr, and every command of the contract's topics they teach is one `hide contract --json` names.
Supervised delegation uses `hide agent spawn --parent here` to record responsibility and start the automatic watch.

## Judging what is installed

`hide_agent_hooks::diagnosis` resolves one reason, in a fixed order, and the first match wins:

1. `config_unreadable` - the file could not be read or parsed, so nothing was installed into it.
2. `hooks_not_installed` - the runtime is here and carries no hook of Hide's.
3. `session_predates_install` - the hook is installed and this pane carries none of Hide's tokens, so the session was already running when it was installed. Restarting the agent instruments it (the pane's Reopen does that in place); on a Codex whose machine has the shared server on, the same finding is read as the shared server instead (`PaneConnectionReason`). A pane whose reports the daemon refuses lands here too; `last_report_failure` is what tells the two apart.
4. `hook_outdated` - the session is reporting through an older hook than this Hide writes.
5. `unknown` - genuinely unknown, and said to be.

Both the pane's own mark and the Settings diagnosis read that one function, and every projection carries the reason's stable code alongside its sentence so no surface has to recognise its own operator-facing text.
A pane on a device is judged by the same function, against that device's hooks as its kit last reported them (`agent_hooks::device_hook_status`), with the pane's tokens carried from the device's engine.
A device where Hide may not install, or whose platform this build does not carry, reads `hooks_not_installed`; a device whose kit Hide has not read yet reads `unknown`.

## Installing

Hide's hooks are one part of its install kit (`hide-kit`; [ARCHITECTURE.md, The install kit](../ARCHITECTURE.md#the-install-kit)), which installs the same set on this machine at every launch of the packaged app and on every device at every helper connection, without asking: the operator agreed to it once, by installing the app or by adding the device; a core moved to another machine before 1.2.0 installs it on its machine at every start, and the machine it was moved off at every link until the two are split ([ARCHITECTURE.md, A core on another machine](../ARCHITECTURE.md#a-core-on-another-machine)).
Every entry's command is guarded, so a session whose app or helper was moved or deleted carries on without a hook error (PRD device-parity B3), and it is written in the form its runtime runs a hook on that system:

| System | Runtime | Entry |
| --- | --- | --- |
| macOS, Linux | both | `"command": "if [ -x '<kit folder>/hide-agent-hooks' ]; then exec '<kit folder>/hide-agent-hooks' hook ...; fi"` |
| Windows | Claude Code | `"command": "powershell.exe", "args": ["-NoProfile", "-NonInteractive", "-Command", "<guard>"]` |
| Windows | Codex, Grok | `"command": "<guard>"` |

On Windows `<guard>` is `if ([System.IO.File]::Exists('<kit folder>\hide-agent-hooks.exe')) { & '<kit folder>\hide-agent-hooks.exe' hook ... }`, with a quote inside the path doubled, as PowerShell reads it.
The test for the helper is a .NET call, not the `Test-Path` cmdlet entries before command version 12 used: Windows PowerShell loads a cmdlet's module on its first use and, on an account with no module cache, first builds that cache for every installed module ("Preparing modules for first use"), which on a fresh CI runner took four hooks started together 38 to 48 s, past the 8 s a hook is given (with-hide/hide-private#318).
No Windows guard Hide installs, Grok's and agy's included, calls a cmdlet: `install::tests::a_windows_guard_calls_no_cmdlet` and `guidance::tests::the_windows_guidance_commands_call_no_cmdlet` read each one as PowerShell does and find no command but the helper, and the Windows lane runs each with an empty module cache inside its hook timeout (`windows_hook_command::a_windows_guard_with_an_empty_module_cache_answers_inside_its_hook_timeout`).
The forms follow what each runtime documents or, where its documentation is silent, what its source does:

- Claude Code passes a command string to `sh -c` on macOS and Linux, to Git Bash on Windows, or to PowerShell when Git Bash is not installed, and spawns `command` with `args` directly, with no shell, on every system (hooks reference, "Exec form and shell form", <https://code.claude.com/docs/en/hooks>; `args` since 2.1.139, below the 2.1.278 Memory needs). A string would meet two different shells on two Windows machines, so the Windows entry names PowerShell in exec form and the guard always runs in PowerShell.
- Codex documents `commandWindows` as a Windows override without saying what runs it (<https://developers.openai.com/codex/hooks>). Its source at `rust-v0.160.0`, and the same code at `rust-v0.155.1`, the oldest Codex Hide installs into, runs a command through the session's shell (`core/src/session/mod.rs`, `build_hooks_config`), which on Windows is PowerShell 7 or else Windows PowerShell, started `-NoProfile -Command <command>` (`shell-command/src/shell_detect.rs`, `default_user_shell`; `core/src/shell.rs`, `derive_exec_args`), and through `%COMSPEC% /C` only when the session reports no shell (`hooks/src/engine/command_runner.rs`, `build_command`). The file is that machine's, so the guard is written as `command`.
- A Codex session that falls back to `cmd` cannot read the PowerShell guard: its hooks fail with cmd's syntax error, the turn goes on without Hide's context, and nothing else on the machine changes.
- Grok runs a command that holds a space as `pwsh -NoProfile -NonInteractive -Command <command>`, with Windows PowerShell when PowerShell 7 is not found and Git Bash only when neither is, or when `GROK_SHELL` names it, with the event on stdin (its shipped hooks guide, `10-hooks.md`: "under the detected Windows shell (pwsh, Windows PowerShell, or Git Bash)"; the order is its source's, `xai-grok-config/src/shell.rs`, `detect_windows_shell`, at grok-build `2bdd1d6a`). Windows PowerShell is part of every Windows, so the Git Bash fallback is reached only through `GROK_SHELL`; a `GROK_SHELL=bash` makes the guard a bash syntax error, whose exit 2 Grok reads as a refusal of every shell call, and `GROK_SHELL=cmd` a cmd error, which Grok lets through without Hide's hook. Grok skips a handler that carries `args`, so its entry is the string form Codex's is.

Earlier Cursor Windows entries used a PowerShell script block, prepared stdin with `$input | Out-String -Stream` before starting the helper, and answered `{"permission":"allow"}` when a permission hook could not run.
The retained byte-order-mark fixtures describe that historical format and its fail-open transition behavior; the Windows fixture separately proves that a fresh Cursor install is refused and historical owned hooks can be removed while the operator's hooks remain.
Retirement removes only Hide-owned entries and retires a recorded `herdr:cursor` piece before forgetting ownership, preserving operator settings and stored conversations.
Foreign-origin exclusions remain so another runtime loading an old hook cannot emit duplicate reports.

PowerShell starts before the helper on every Windows hook, which Codex does for any hook there; the 1,250 ms Memory wait above counts from the helper's own start.
PowerShell can read what the helper prints in the console code page and write it out again, as the historical Cursor wrapper fixture demonstrated on Windows PowerShell 5.1, so on Windows the helper prints every hook's JSON in ASCII, every other character as a `\u` escape that decodes to the same text.
The marker is looked for in an entry's `command` and in each of its `args`, where Claude Code's Windows entry carries it, so a second install on Windows recognises its entries and converges as it does elsewhere.
The current marker also captures the daemon state route; the shell guards and quoting remain the same on each system.
`hide-agent-hooks/tests/it/windows_hook_command.rs` owns the Windows command fixtures in the `windows check` lane.
`the_windows_entries_run_the_helper_through_powershell_only_while_it_is_there` exercises Claude Code and Codex with the real helper in a folder whose name has a space, a quote, brackets and a `$`; the Memory request recorded as `memory_unavailable` proves stdin reached the helper.
The Grok PowerShell fixture proves event intake through the opener guard's `daemon.unreachable` line.
Antigravity's `agys_windows_session_hook_reads_its_input_and_injects_guidance`, `agys_cmd_tool_command_leaves_the_call_to_agy_when_the_helper_is_gone_or_fails` and `agys_windows_guard_preserves_korean_and_non_bmp_hook_answers` cover its cmd boundary, guidance, fallback and Unicode answers.
Version 6 is the first guarded command, so an older entry reads outdated and the next launch or connection replaces it.
The kit folder is a path that survives a rebuild: the installed app bundle's `Contents/Resources` on macOS, the unpacked package's `resources` on Windows/Linux, and the helper root's `current` on a device (a link to the build on macOS and Linux, a folder of the build's two programs on Windows; [ARCHITECTURE.md](../ARCHITECTURE.md#the-install-kit)), which each new build of the helper points at itself, as a moved core does at the build it runs.

A `hided` outside a desktop package and outside a build Hide placed in one of the account's install roots installs nothing, and This machine's row in Settings says the packaged app is where the kit comes from.
`hide_kit::bundled_kit_dir` decides the package from the layout: macOS `*.app/Contents/Resources`, or Windows/Linux `resources` with `app.asar` inside and Electron `hide[.exe]` in its parent folder; a build is `~/.hide/core/<16 hex>/` or `~/.hide/host-helper/<16 hex>/` in the account's own home (`hide_kit::layout::placed_roots`), holding `hide` and `hide-agent-hooks` beside `hided`: the folder a login item's core runs from and a core update makes, or the one a core move before 1.2.0 made (`KitPlace::of_program`, held by `a_core_installs_from_its_package_or_a_placed_build_and_never_from_another_copy`).
Its hook entries carry that root's installation name, and the panes that core starts carry the same name, taken from the same kit place (`a_process_s_panes_name_the_installation_its_kit_writes_the_hooks_of`, [More than one Hide on an account](#more-than-one-hide-on-an-account)).
A folder merely named `resources` grants no install authority.
The rule exists because a hook command outlives the process that wrote it.
It is a path stored in the operator's own configuration file and run by every future session of that agent, so the only path worth writing is one that survives a rebuild.
On 2026-09-10 a development build resolved the helper beside its own executable under `target/debug/deps`, which Cargo deletes on the next build, and wrote that path into both `~/.claude/settings.json` and `~/.codex/hooks.json`.
Every Claude and Codex session on the machine then failed four hooks per turn with `No such file or directory` until the entries were taken out by hand.
Resolving "beside the executable" was the defect; the package layout is the boundary, and `only_a_daemon_inside_an_app_bundle_has_a_kit_folder` plus `unpacked_package_requires_both_the_shell_archive_and_electron` keep it.

The kit records what it installed in `~/.hide/kit/installed.json`.
A hook it installed that the operator then removed is not put back by the next launch or connection: its part reads Removed and comes back only through Reinstall (D-26).
An entry another installation took over is not such a removal: before a pass writes over or takes out entries that name another installation whose helper is gone (`route::owns_entry`), it forgets them from that installation's record and saves the record, and only then writes the file (`hide_agent_hooks::install_with` and `remove_with`, `hide_kit::record::taking_over`), so the owner's next pass reads them as not installed and puts them back, and a crash between the two leaves the same.
Every path that strips does this: a pass's write, an agent switched off, a profile account's take-out and a machine leaving Hide, which reads the record once before anything goes and, when it cannot read it, refuses a removal that would take another installation's entries rather than leave them unrecorded (`record::taking_over_read`); a retired agent's entries are taken out without it, since no start judges a retired agent.
What was taken is what the strip returned, never a second read of the file, and the owner never writes an entry whose helper is missing, so two installations do not take one entry back and forth (`entries_another_installation_took_over_are_put_back_and_the_operators_removal_stays`, `entries_an_agent_switched_off_took_with_its_own_are_put_back_by_their_owner`).
A build from before that rule took such entries without a word, which left the owner's record holding entries the file no longer had, read as Removed for good: a device row asked for Reinstall while the device was connected, and a start there was refused `agent_hook_missing` (with-hide/hide#2741, the Mac mini on 2026-12-11).
Every build that keeps the rule writes `takeovers_told` into the record, and an installation's entry that is missing while another installation's entry is in the same file (`hide_agent_hooks::install::others_hold`, `guidance::others_hold`) counts as the operator's removal only in a record that carries it (`hide_kit::kept`); in a record without it, last written by an earlier build, the entry reads as not installed and the owner's next pass puts it back, and that pass writes the field, so a removal by hand after it is the operator's again (`entries_an_earlier_build_took_without_a_word_are_put_back`).
An entry missing from a file that holds no other installation's entry is the operator's removal, as before.
The `~/.hide/agent-hooks/installed-once` marker from before the kit is not such a record, so a machine that has it and no Hide hook gets one (B20).
A configuration file that could not be read is not written to on a guess: its part reads Failed with the reason, and the kit's other parts are installed anyway (B6).
A runtime whose CLI answers with a version older than its declared minimum is not installed into and its part says to update the CLI ([The oldest version of each agent](agent-support.md#the-oldest-version-of-each-agent)); a runtime whose home folder does not exist reads Not on this machine.
The write itself runs off `Mutex<Runtime>` (on the core's own node for this Mac, on the helper for a device), and the diagnosis is read back from the file afterwards so the screen shows what the file now says rather than what was asked for.

Settings shows each machine's hook parts under Agents and its whole kit under Devices, This Mac first and then each device.
Reinstall, the `kit_reinstall` event, is offered only where a part is outdated, not installed, removed or failed, repairs only those parts, and leaves the ones in place untouched (B8); pressing it twice is one install.
Whether Reinstall repairs a part is one judgment made in the core where the machine's report or its profile list lands, not per snapshot (`hide_core::model::reinstall_repairs`, `KitSnapshot::judge_reinstall`): it is each part's and agent piece's `repairs`, the machine's `problems` the Devices row lists (the parts, the pieces of each agent that is on, and the pieces in the own account of a profile of such an agent, named with the profile, such as `Claude Code hook (work)`), its `offers_reinstall`, what the Reinstall press repairs (`request_kit_reinstall`), and what refuses an agent's start for a missing hook (`start_hook`, `piece_start`), so a start refused for a hook and the row that offers to repair it never disagree (`a_start_refused_for_a_missing_hook_and_the_machines_row_read_one_judgment`, `a_profiles_missing_hook_refuses_its_start_and_the_row_names_it_until_reinstall`).
A hook an agent older than its minimum cannot take is no Reinstall's: the row offers none for it, and a spawn of that agent is refused as `agent_too_old`, which says to update it ([Updating an agent that is too old](agent-support.md#updating-an-agent-that-is-too-old)).
Project Memory's "update hooks" sends the same Reinstall for this Mac's hook parts.
Reinstall repairs what is on: the hook part of an agent that is switched off reads Off whatever its file says, the machine row does not offer Reinstall for it, and a pane of that agent says its hook is switched off in Settings, Agents (`hooks_switched_off`), not that it was never installed.
A switch pressed while an earlier press for the same agent is still queued replaces it, so the latest press is what the machine ends up with.
The kit looks for the agents once per pass, asks the login shell for its `PATH` only when a startup file changed, and asks a CLI for its version once per version of its file, so Settings re-reading the kit every few seconds runs no subprocess.

Removal does not need the helper, and must not: it reads the configuration file and takes out the entries carrying Hide's marker, and nothing else.
Removing a device from Hide does that on the device while its helper is connected (D-16); the operator removes a hook on their own machine by editing the file, and the kit then leaves it removed.

`hide-agent-hooks doctor [--json]` prints the same judgement in a terminal, because a broken hook shows on screen only as a Not connected chip on a Claude Code or Codex pane and nowhere for any other agent, and the output of that command is the evidence.
Install and remove are deliberately not CLI subcommands: writing to the operator's configuration is the kit's decision, agreed to when the app was installed or a device's helper allowed in Settings › Devices, not something a stray command line performs.
`hide device add` from a Hide pane registers a device without that agreement, so it installs nothing; at the operator's own terminal, outside Hide's panes, the command is that agreement for a machine it connects as a server, as Add device's press is (`add_server`), and `--ssh` adds without it. `hide device remove` takes the kit off only as removing the device in Settings does, and `hide device leftover remove` takes off only what another installation, the desktop app's, left ([More than one Hide on an account](#more-than-one-hide-on-an-account)).

### More than one Hide on an account

An account can hold more than one Hide installation: the desktop app, one per account and named `app`; a device helper another machine's Hide put under a helper root, or a build Hide placed there, named `root:<helper root>` (`hide_agent_hooks::route::install_of_root`); and a login item's core run from `~/.hide/core` with no app, as on a machine connected as a server, named `root:<home>/.hide/core`.
Each installation's kit writes its own entries and acts only in its own panes, so a Windows PC that runs Hide and is also a Mac's device keeps both sets of agents reporting.
Every entry carries its installation (`--install-b64`), and Pi's and omp's extension files carry it in their names: the app's keep the names earlier builds wrote, and another installation's add a 16-hex mark (`route::mark`).
A pass judges, installs and takes out only its own entries: those that name its installation, those an earlier build wrote without naming one, which read as an older version and are replaced, and those whose helper is gone.
A device helper's first pass takes out the extension files its earlier build wrote under the app's names.
A third kind is another machine's work on this account, a guest's (PRD device-connect-iroh D-77 (4), [ARCHITECTURE.md](../ARCHITECTURE.md#a-guests-hook-entries)): its builds sit under that guest's install root in the host's state folder, and it is named `guest-root:<install root>` (`route::install_of_guest_root`, which `hide_kit::layout::install_of_root` picks for a folder spelled as a guest's install root), and its kit keeps the hook entries and plugin files and nothing else (`hide_kit::guest_target`, `KitTarget::hooks_only`).
It takes no `hide` command or `PATH` link, writes and removes no skill, which every Hide of the account shares, and retires no old layout; the host's Hide takes its entries out by that name when nothing of the guest runs on the machine (`hide_kit::remove_guest`), so the name's start is in `contracts/peer-link.json` for the two builds to spell alike.
A guest's entries are on the account while its node runs, and every pane of a guest's installation names it, so a guest's entry acts in its own panes alone: in a pane of another installation and in a place that names none, a terminal outside Hide among them, its helper reads its environment and arguments, says nothing and ends, with no file or socket touched (`route::foreign_pane`).
A guest's installation owns only the entries that carry its own name (`route::owns_entry`, the one rule the hook files and the guidance files ask): an entry that names no installation, which a build from before installation names wrote, is the account's own Hide's, so a guest's pass neither rewrites nor removes it, and one whose helper is gone is left for the Hide that wrote it.
The account's folder trust is the host's too: one record per account says which worktrees Hide trusted there, so taking a guest's entries out leaves it and every trusted worktree as they were (`hide_kit::hooks::remove`, `Plugin::remove` and `guidance::remove_entries` for a `hooks_only` target).
That start is what a guest costs every other agent's event on its host, and `hide-agent-hooks/tests/it/other_install.rs` runs it as each agent starts a hook and prints what it took.
Codex trusts an exact command, so each installation's pass trusts its own entries.

A pane holder's pane names the installation that started it (`HIDE_INSTALL`) and that installation's own `hide` (`HIDE_INSTALL_CLI`, the `hide` in its `current` for a helper root, which a Windows device pane also finds first on its `PATH`).
The name comes from the kit place: each role decides its installation once, at its start and before its first pane, and hands it by value to the node that starts its panes (`hide_host::kit::Installation::of`): a core in `always_on::core_installation`, a node that dials a core in `node_role`, a guest's node in `guest_node::installation` and a device's helper in `node_cli`, so a pane never names an installation whose entries nobody writes and no process-wide value or folder guess decides it.
One that installs nothing, a development build among them, names none, and still answers a call from a pane an earlier start named by its folder when the call holds the node's reference (`Installation::also`); bridge discovery finds a node by its own name only.
A node on a folder a split left names the installation the split recorded (`Installation::left_by_split`), so the panes it starts there carry the name the handed-over panes already carry, and keeps nothing (`KitPlace::KeptByAccount`, `hide_kit::Keeps::Nothing`): its report reads every part and piece as absent with the cause `other_install`, the machine's own Hide's, in the default account and in each profile's own account alike, so a start with a profile is not checked for a hook either, and no pass, agent switch or Reinstall from its row writes a file or the record (`an_installation_that_keeps_nothing_reads_the_accounts_own_and_writes_nothing`, `an_installation_that_keeps_nothing_reads_a_profiles_account_as_the_accounts_own`).
That machine's row is quiet and a spawn there is not judged on a hook, since the node cannot repair the hooks that act there; [What each system supports](../install/systems.md#what-each-system-supports) records that gap.
Each role's real start path is held by a test that its panes name the installation its kit writes the hooks of, which runs on the macOS, Linux and Windows lanes: `every_core_names_its_panes_by_the_installation_its_kit_writes_the_hooks_of`, `a_node_roles_panes_name_the_installation_its_kit_writes_the_hooks_of`, `a_guest_nodes_panes_name_the_installation_its_kit_writes_the_hooks_of` and `a_helpers_panes_name_the_installation_its_kit_writes_the_hooks_of`.
An entry another installation wrote exits at once in such a pane, with nothing to say and no report: Cursor's permission hook answers allow and agy's tool hook ask, as when the helper is gone, and a plugin's helper call prints nothing, which the script reads as nothing to do.
Each event therefore also starts the other installation's helper once, which ends before it reads its input.
Claude Code and Codex start an event's matching hooks together, so that costs little time: on a Windows PC, where each entry starts `powershell.exe`, the other installation's entry added about 50 ms to a 1.6 s Stop event at the median (2026-11-04), and on a Mac the helper alone takes about 5 ms.
A pane that names no installation, such as a plain terminal, lets every entry act, as before.

A `hide` that another installation put first on the pane's `PATH` hands the call to `HIDE_INSTALL_CLI` (`hided::pane_install`), so the call speaks its own daemon's protocol.
The procedure around this rule is written once, in `hook_request::install`, and `hide`, the hooks, this account's daemon (`pane_auth`) and a device's node (`hide_host::panes`) all call it: one request (`PaneRequest`), one refusal (`refuse_other`), one way to name the installation in an answer (`stamp`) and in a bridge folder (`declare_bridge`), one asking order (`order`), one rule for the bridges (`may_answer`, `single_bridge`, `settle_bridges`) and the next step each of its refusals names (`next_action`).
In a pane of an installation other than the app, `hide` asks the device bridges first and this account's daemon after (`workspace_cli::bootstrap`), since the daemon would bind the pane by its folder alone.
The call names the pane's installation, and a daemon or device node of another one refuses it with `other_install` before it looks at the folder.
Each node names its installation in its bridge folder (the file `install`, written before its socket exists), so a pane that names an installation never connects to a node declaring another one, or none; a node from before bridges declared theirs may be the pane's and is asked.
The refusal alone cannot hold against an earlier build, which ignores the name it does not know and binds the pane by its folder, so the answer names its installation too and the call takes a reference only from an answer naming the pane's own (`hook_request::install::confirm`, which `workspace_cli::read_bootstrap_answer` applies); an answer naming none or another is `install_unconfirmed`, its reference is never used, and a node that answers so neither succeeds for the pane nor makes it ambiguous.
A refusal of another installation's node (`other_install`) is no answer either, in any bridge order, so it never replaces the reason of the daemon or a node that may be the pane's own.
When only another installation answered, `hide` says to open the Hide that started the pane, or reconnect the device in it, and retry; an earlier build's answer says to quit and reopen that Hide.
A pane whose own Hide does not answer therefore never runs its calls against another, whatever build the other runs.
The same holds against an earlier build of the pane's own installation: in the app's case that is the time between the bundle being replaced and the next app launch, whose `hide connect` replaces the daemon, and the refusal says to quit and reopen Hide.
The added answer field moves no schema or protocol number: an earlier `hide` reads only `ok`, `reason` and `reference`.

An agent hook's request to its daemon (the letter pull, Memory, the status report and the SessionStart probe, `hook_request::send`) follows the same rule, kept once in `hook_request::install`.
It names the pane's installation (`HIDE_INSTALL`, which the hook inherits from the agent), and a daemon or device node of another one refuses it with `other_install` before it proves the caller or runs the command; the daemon's and the node's answers to a hook name their installation as a reference does.
Without a reference naming its route, a hook in a pane of an installation other than the app asks this device's node first and this account's daemon after, as `hide` does, and an app pane asks the daemon first.
Of the device's nodes, it leaves out those whose bridge folder declares another installation, as `hide` does, so another installation's node beside the pane's own neither answers nor makes the pane ambiguous.
A command runs where it lands, so the hook chooses before it sends: with one node left it asks that one, and with more than one, two that declare the pane's installation or one from before nodes declared theirs, it asks none and records `ambiguous_pane`, where `hide`, whose credential runs nothing, asks each and keeps the one answer that confirms the pane.
The request moves to the next route only when nothing ran there: nothing took the connection, or another installation refused it.
An answer that does not name the pane's installation is `install_unconfirmed`: an earlier build ran the command without knowing whose pane it was, so its answer is dropped and the command is not sent again to another route.
The hook then goes on without it, as with any failure, and records the cause ([What a hook records when it fails](hook-records.md#what-a-hook-records-when-it-fails)): no letters are handed to the agent and none is confirmed, so they stay waiting for the next prompt or tool event; the prompt has no Memory; SessionStart gives no `HIDE_CAP_REF`, so the agent is never told another installation's reference; and the status report's failure is kept like any other.
Against an earlier build of the pane's own installation that lasts until the same launch that replaced the kit replaces the daemon (`hide connect`), and a device's node and kit are installed together when its link starts.
The request and the answer each gain one field, `install`, outside the hook request itself; an earlier daemon or node ignores it, and no schema, link or hook version number moves.
A computer that once ran the desktop app and is a device now keeps the app's entries and its `hide` command for as long as the app's files stay, since nothing on the machine tells an app that is closed from one that is gone.
So a person says it: `hide device leftover show <device>`, or with no device on a machine whose Hide runs without the app, lists what the app left (`hide_kit::app_pieces`) and says whether the app's programs are still there, and `hide device leftover remove` takes off its hook entries and agent pieces, its `hide` command, whose name the installation there takes, and its part of the kit record (`hide_kit::remove_app`), and leaves the app's files, the skills, the store and the folder trust.
A Claude Code or Codex entry whose command someone changed, one that names the app's installation and is no longer the guard Hide writes around its helper, stays and is named in the answer (`hide_agent_hooks::install::remove_unedited`, which taking out a guest's entries uses too), as an edited Pi or omp extension file does; Grok's and agy's entries go by Hide's marker alone.
When the installation there cannot put its own `hide` in the place of the app's, the answer says so instead of calling the command removed.
Asked again it finds nothing more to take.
The removal is refused while a process there runs the app's `hided` (`device_app_running`), on a paired computer, which runs its own Hide (`device_keeps_its_own`), and where the installation asked is the app's own (`device_app_own`); an app opened again finds no record of its pieces and puts them back (with-hide/hide#3848).
The `hide` link in the command folder stays with the installation that holds it while that installation's command is there: the other's part reads Not on this machine, "another Hide on this account holds it", and takes the name back once that command is gone.

The kit record keeps the app's parts, command and hook route where earlier builds read them, and every other installation's under `installs`.
A record without `installs` is an earlier build's, which was the account's, and another installation starts from it once.
A record that cannot be read, damaged or written by a newer build, stays as it is when an installation goes, since it may hold the other's part and the account's choices; removing that installation reports the record as kept.
The operator's agent choices and the retirements stay the account's.
A pane of an installation other than the app keeps its subagent counts and plan record under `installs/<mark>/` in its own records folder, so the app's core neither reads nor sweeps them and equal pane ids never meet.

The two coexist once both installations run a build with this rule.
An installation still on an earlier build treats every Hide entry, plugin file, the `hide` link and the whole record as its own, and can take the other's away until it updates.
What stays shared: the skill stubs and the folder trust Hide records for Grok, agy, Pi and Codex, so switching one of those agents off in one installation removes the trust recorded for both, and the next start Hide makes trusts the folder again.

### Profile accounts

A profile whose account is not its agent's default ([ARCHITECTURE.md](../ARCHITECTURE.md#agent-profiles-and-accounts)) gets the agent's pieces in that account too: its hook (the entries in the hook file, Grok's and agy's hook files, or the extension script) and, for an agent that keeps its skills in its own folder (Claude Code), Hide's skill stubs.
The skill folder every agent shares (`~/.agents/skills`) is the default account's alone, so a profile adds nothing there.
Every place comes from `hide_agent_adapter::resolve` for a node that honours none of the agent's variables, and the hook code takes it as an `AccountAt` (`hide-agent-hooks/src/account.rs`), so neither crate names an account folder.
A pass reads the profiles from the node's profile file ([ARCHITECTURE.md](../ARCHITECTURE.md#the-nodes-profile-file)), the ones in use and the ones being removed, once it holds the account's lock (`KitTarget::profiles`, a `ProfileSource`), so it installs and takes out by the file as it is while it writes; every change of the file is followed by a pass of its own. It answers each profile's place and pieces (`ProfileReport`, `hide-kit/src/targets.rs`).

The account of a copy of an agent that a definition file gives a folder of its own ([ADR 0019, A copy's own account](../adr/0019-agent-profiles-and-accounts.md#a-copys-own-account)) is judged by the copy alone: its pieces go in while the copy's own program is found, with the copied agent switched off or not on the machine, and they come out when the file is gone.
Hide does not know the copy's version, so it judges none too old, as it judges a program whose version it cannot read; the copied agent's installed version says nothing of it.
Hide makes no folder for it: until the program has made its own, or while the program is not found, the hook waits as an agent's does (`NotCreatedYet`, `ProgramMissing`), and a start asks the pass that puts it in.
A hook taken out of its folder by hand goes back in on the next pass, since the file is the copy's one switch.

The kit record keeps what each installation put in an account by target.
The default account's pieces stay in `installed`, where every earlier build reads and writes them, and the built-in default profile refers to them for good, so no profile's removal takes them out.
Every other account is a target under the installation's `targets`, keyed by the agent and the agent's own folder there (the `state` place) as the file system names it, with the account as the file system names it too (every link resolved), the pieces put there, the skills folder its stubs went into, and the profiles that refer to it.
Profiles whose folders are one folder, however each spells it, are one target: it is installed into once, its pieces come out when the last profile that refers to it goes, and the record forgets it once they are out.
A target whose pieces could not all come out stays recorded with no profile, and the next pass tries again; the profile being removed reports why meanwhile.
A profile whose folder is the default account's by another spelling, such as a link to `~/.claude`, is the default account's, which only the agent's switch changes.
Taking a target's pieces out goes through the account the record keeps, so it reaches the folder they went into even after a link the profile spelled was moved to another account; a recorded folder that now leads to another account, because a link inside it moved, has nothing taken out and is forgotten, and the log says so.
Every path the kit writes or takes out in a profile account passes one judgment: it must lie in the account's own folder with no link from that folder down to it, the file itself included, so a write or a removal never follows a link out of the account.
The paths come from the account's places the kit writes (its hooks file, its hook trust file, its plugins folder and its skills folder), named once for every place an account has, so a write the agent makes for Hide, such as Codex storing its trust of Hide's hooks in `config.toml`, is judged with the hook, and a refused hook asks Codex for nothing.
A profile account whose hooks file, hook trust file, skills folder, skill folder or `SKILL.md` is a link has that piece left as it is, the link included, and the piece reads Absent with the link named.
A file is taken out only when no one else keeps its real place: a default account (the shared skills folder among its places), a target still in use, or another installation on the account, since the skill stubs every installation writes are alike; a piece kept that way stays and the log says why.
Hook entries carry their installation, so each installation takes out only its own.
A record from before profiles has no `targets` and reads as the default target alone, so an upgrade writes nothing new into it; an earlier build drops `targets` when it saves, and the next pass of this build finds Hide's pieces in place and records them again.

Every rule of the default account holds in a profile account: only Hide's marked entries and unedited files are written or taken out, by the same code with its source check, link keeping and atomic replacement; a piece the operator took out stays out until a Reinstall asks for it (of the agent's part, or of that profile, `ProfileInstall`); switching the agent off takes its pieces out of every account and switching it on puts them back; removing the device takes them out of every target the record holds.
Hide writes in a profile account only while every folder from the one the profile named down to the agent's own folder is a real folder, not a link, that belongs to this account and that no other account can change; otherwise each piece reads Failed with that reason and nothing is written.
The default account keeps the checks it always had, so an account whose `~/.claude` is group-writable, as a Linux umask of 002 leaves it, is not refused by an update.
Codex's trust of Hide's entries is asked of the account's own Codex, in that account's `config.toml`, as for the default account.
The folder trust the node writes for a start with a profile ([Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in)) is one of the places the kit judges (`PieceKind::FolderTrust` in `written_by`): the node writes it only when the account's trust file passes the same judgment (`hide_kit::trust_writable`), and the kit takes Hide's entries out of it whenever it takes the account's other pieces out (the last profile going, the agent's switch, the machine's removal), found in Hide's record by the account as the file system names it, so a profile that spelled the folder another way finds them too (`folder_trust::forget_account`).
A trust file that cannot be read, or a removal that fails (Codex's own program missing included), fails the take-out as any piece's does: the account's target stays recorded and the going profile reads `Removing` with the failure, so the next pass, or a reinstall that brings Codex back, takes the entries out; a place Hide may not write is left as it is, and the log says why.
Removing a worktree takes its entries out of a profile account without that judgment: the folder is gone by then, so the entry it takes out trusts nothing.
