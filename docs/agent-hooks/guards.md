# The opener guard, project guardrails and the plan record

- Code: `hide-agent-hooks/src/guardrails.rs`, `hide-agent-hooks/src/guardrails/`, `hide-agent-hooks/src/plan_record.rs`, `hide-session/src/call_shell.rs`, `hide-agent-hooks/tests/it/opener_guard.rs`
- Index: [agent-hooks.md](../agent-hooks.md)

## Native questions

Agent question tools keep their native UI.
This release has no Factory question guard or private command route.

## The opener guard

`PreToolUse` carries the opener guard: a shell call that hands a result to the system opener is refused before it runs, because the page, image or document lands in an app outside Hide, where nothing reaches Hide's View and the operator's Needs You never says which agent opened something to look at.
The session guidance already names `hide file open` and `hide browser open`, and says never to use the system opener, but a skill's or a habit's `open` wins over guidance, so the call is refused where it is made (`hide_agent_hooks::opener_guard`).
The reason gives one filled command per target, through the `hide` beside the helper as the session guidance names it: `hide browser open <target>` for an HTML file or a URL, `hide file open <target>` for the rest.
It says the view opens as a tab of the View beside the agent and that the operator's Needs You tells them to look at it, that this holds for a file outside the checkout too, and that a path Hide refuses is reported in the reply rather than handed to the system opener.

What is refused, in a pane of a registered checkout, is an opener command whose operands include a viewable target (the call is read after any `VAR=value` words and the prefix words `time`, `exec`, `command`, `nohup`, `env` and, at the start of a command in a shell line, `if`, `then`, `elif`, `else`, `while`, `until`, `do`, `{` and `!`):

- macOS `open`, also with `-a <app>`, `-b <bundle>`, `-e`, `-t`, `-u <url>`, `-n`, `-g`, `-j`, `-F` and `-W`; the words after `--args` are the app's own;
- `xdg-open`, `gio open`, `sensible-browser`, `x-www-browser`, `www-browser`, `wslview` and the desktops' `gnome-open`, `kde-open`, `kde-open5`, `exo-open` and `gvfs-open`;
- cmd's `start` (and Git Bash's `start` script, which calls it), PowerShell's `Start-Process` with its aliases `start` and `saps`, `Invoke-Item` and its alias `ii`, and `explorer`, matched without case as Windows matches them; cmd's `/` switches and an empty window title are skipped, and any viewable operand is a target, since `start chrome x.html` shows `x.html` as `start x.html` does;
- `python -m webbrowser <url>`, the system opener through Python;
- each of these as the line `cmd /c` (`/k`, Git Bash's `//c`) or `powershell -Command` (`pwsh`, `-c`) is handed, one level deep: PowerShell's line as PowerShell reads it, and cmd's, whose own syntax Hide does not read, in the syntax of the call it came in.

A viewable target is an `http:`, `https:` or `file:` URL, or a path whose extension Hide's View shows: `html` and `htm`; `png`, `jpg`, `jpeg`, `gif`, `webp`, `bmp`, `avif`, `svg` and `ico`; `pdf`; `md`, `markdown` and `mdx`; `txt`, `log`, `csv`, `json`, `yaml` and `yml`; `mp4`, `webm` and `mov`.
A pattern (`out/*.png`) is refused with a `<path>` to fill once per file it matches, since `hide file open` takes one path.
Everything else runs untouched: a folder (`open .`), a reveal (`open -R`, `explorer /select,`), a header search (`open -h`), `open -f`, an app with no target (`open -a Simulator`), an app bundle, a project (`.xcodeproj`), a source file, `--help`, a browser program run directly (`google-chrome --headless`, `firefox x.html`), which is a QA tool as often as a viewer, and an opener hidden in `bash -c`, `$(...)` or a script.
The guard reads the whole call as the shell that runs it would read it (`hide-shell`, in the syntax [Which shell reads a call](#which-shell-reads-a-call) names), one top-level simple command at a time (`&&`, `||`, `;`, `|`, `&`, newline, and in PowerShell a `{ }` block), with quotes, escapes, heredoc bodies and here-strings and comments set aside, so a commit message or a heredoc that quotes `open x.html` is not an opening.
In PowerShell `\` is a plain character and `` ` `` the escape, which before a line end, `\n` or `\r\n`, continues the line, and the typographic double quotes (U+201C to U+201E) quote as `"` does (`hide_shell::quote::POWERSHELL_DOUBLE_QUOTES`), so `ii .\out.png` names `.\out.png`; in Git Bash, a POSIX shell, the same text names `.out.png`, as Git Bash would run it.
The command the refusal offers is written for the same shell, so its path is the one the agent wrote: `hide file open .\out.png` for PowerShell, `hide file open 'C:\a b\x.png'` for `Invoke-Item 'C:\a b\x.png'`, and a quoted `hide` called with `&` there.
A heredoc inside `$(...)` is read as text to its delimiter line, so a quote or a parenthesis in its body does not count, and text that still ends inside a quote, a backtick or a `$(` (in PowerShell also a block, a here-string, a `<# #>` comment, a stray closing bracket or a `<`) is a syntax error the shell would not run, so it holds no opening and the call runs.
An opening chained behind another command (`npm run build && open dist/index.html`) is refused as a whole and nothing in the chain runs, since the hook sees the tool call and not one command of it; the reason says to run the other commands separately.

The registered-checkout test is the hook's own `registration` request, the proof `hide workspace bootstrap` and `SessionStart` give, needing no renderer and starting no program, and it is asked only for a call about to be refused.
Only the daemon's own "this caller is not in a Hide checkout" answers (`checkout_not_registered`, `caller_unavailable`, `pane_not_connected`, `pane_unavailable`, `pane_changed`, `caller_not_in_pane`, `pane_opening`) mean the call is not Hide's to guide, and it runs silently.
Any other outcome, a daemon that is not running, a bridge to a device that is gone, an answer that does not come within the guard's 2.5 second budget, an unreadable answer and a reason this build does not know, lets the call run and appends one `daemon.unreachable` line with its cause to the hooks' log, throttled to one per ten minutes through the delivery diagnostics' store (cause `guard`), because a refusal Hide cannot explain would be worse than a result shown outside Hide.
The line goes to the log only: a hook's standard error reaches nobody the operator or the agent could act on.
Outside a pane Hide manages (no `HIDE_PANE_ID`) and a Hide Bot seat the call runs without asking anything; a seat's agent is guarded as a pane's, its refusal naming the `hide` commands that open in its thread's tab panel ([ADR 0068](../adr/0068-hide-bot-seat-hooks.md)).
Inside a Grok session Claude Code's hook says nothing at all and Grok's own hook guards in its own answer shape ([Grok's own hooks](native-agent-hooks.md#groks-own-hooks)); inside OpenCode it ends silently as well.
Claude Code and Codex share one deny envelope, `hookSpecificOutput.permissionDecision = "deny"` with `permissionDecisionReason`; a call that runs in a turn whose prompt hook had no time for its letter is answered with that letter as `additionalContext`, which decides nothing about the call ([delivery.md](../delivery/letters-while-working.md#a-letter-its-prompt-hook-did-not-bring)), every other path prints nothing, and all of them exit 0, and the whole entry runs inside `catch_unwind`, so a defect allows the call rather than refusing an ordinary one; a failed owner handshake in the environment ends the outer hook with 0 as well, since exit 2 from a pre-tool hook would refuse the call.

Each refusal appends one `opener.refused` line to the hooks' log, `spawn-guard.log` in the records folder of its daemon ([Where the hooks keep their records](hook-records.md#where-the-hooks-keep-their-records); private, capped at 256 KiB with one rotation, and named for the guard that first wrote it), and echoes it on standard error, with the pane, the runtime, the openers and the kinds of their targets (`html`, `image`, `url` and so on); neither the command nor a path is written, since either can hold a name the operator keeps private.
The per-call cost is what an ordinary shell call pays: the payload is read within 0.5 seconds, and a call is parsed only when it holds both a word of an opener (`open`, `start`, `saps`, `invoke-item`, `explorer`, `browser`, `wslview`, or `ii` as a word) and a viewable mark (a URL scheme, or a `.` followed by one of the extensions above and no further letter or digit), so any other call costs one process start and the [project guardrails](#project-guardrails)' policy read.
Pi's and omp's extension applies the same test in JavaScript before it starts the helper.
`hide-agent-hooks/tests/it/opener_guard.rs` runs the helper for Claude Code, Codex and Grok beside a stand-in `hide`, `tests/it/agy_hooks.rs` for agy and `tests/it/plugin_helper.rs` for the Pi and omp helper, the extension's host tests check that the call reaches the helper, and `src/opener_guard.rs` holds the reading's table tests.

## Which shell reads a call

A shell call is read in the syntax of the shell that runs it, decided once, by `hide_session::call_shell::syntax` from the runtime, its tool and the system, and carried in the call (`pre_tool::Call::syntax`); a guard reads the call in that syntax and never guesses it, and every difference between the syntaxes is read in `hide-shell` (`hide_shell::Syntax`).
The tool decides, not the shell of the pane: an agent starts a shell of its own for each call.
The session readers read a call a session file recorded by the same table: each reader names its runtime and the record's tool (Claude Code's `tool_use` name, `Bash` or `PowerShell`), the file is read on the machine whose agent wrote it, so that machine's system is the session's, and the call's pull requests, commits, failed-call kind, reads and searches and `hide` command are read in that syntax (`hide_session::named_prs`, `tools`, and `thread::hide_call` through the shell a thread's command call carries, [ARCHITECTURE.md](../ARCHITECTURE.md)), so a PowerShell `cd .\app; gh pr view 5` names pull request 5 in `app` (`hide-session/tests/it/links.rs`, `a_recorded_call_is_read_in_the_syntax_of_the_shell_that_ran_it`).

| Runtime | Tool | macOS, Linux | Windows | Source |
| --- | --- | --- | --- | --- |
| Claude Code | `Bash` | POSIX | POSIX (Git Bash) | tools reference, "PowerShell tool"; hooks reference: on Windows without Git Bash Claude Code "doesn't register the Bash tool at all" |
| Claude Code | `PowerShell` | PowerShell | PowerShell | tools reference, "PowerShell tool": on by default on Windows, `pwsh` on macOS and Linux when enabled; its payload has the `Bash` tool's fields |
| Codex | `Bash` | POSIX | PowerShell | `codex-rs/shell-command/src/shell_detect.rs`, `default_user_shell`: PowerShell on every Windows |
| Grok | `run_terminal_command` | POSIX | PowerShell | Grok's hooks guide and `detect_windows_shell` (above); Git Bash only through `GROK_SHELL` |
| agy | `run_command` | POSIX | PowerShell, unconfirmed | no capture of a Windows call yet |
| Pi, omp | `bash` | POSIX | POSIX | their bash tool runs a POSIX shell; unconfirmed on Windows |

No payload names its shell beyond the tool: Claude Code's `Bash` and `PowerShell` calls carry the same fields, and no hook variable says which shell a call runs in.
Claude Code's Windows hook entry has no matcher, so a `PowerShell` tool call reaches the helper as a `Bash` call does, and every guard judges it: the opener guard through `pre_tool::Call`, and the guardrails, the global instruction's guard and the plan record through the same syntax carried in the call they read (`guardrails::Action::Shell`, set by `guardrails::payload::action` from `hide_session::call_shell::syntax`).
What a PowerShell line means beyond its words is read in `hide-shell` too, so no guard spells it on its own: a word's `\` separates names on every system, as PowerShell reads a path (`Syntax::path_word`: `.\.env` is `./.env`, `C:\repo` is `C:/repo`), a word passes a path as a `-Name:value` parameter value and as each item of a comma-separated array as well as itself (`Syntax::path_values`: `-LiteralPath:.\.env`, `a.txt,.env`, beside both shells' `--name=value`), a command name is found without case (`Syntax::program`, the one place a command's name is read: `Set-Location`, `GIT.EXE`), `Set-Location` with its aliases `sl` and `chdir`, and `Push-Location`, move the folder as `cd` and `pushd` do (`Syntax::changes_folder`, which also says where a bare one goes), and an assignment in front of a command is not part of it, since what runs is the command after it: when a command's first word starts with `$` or `[` and an assignment operator (`=`, `+=` and the others) stands outside its brackets, everything up to the first one is the target and the rest is the command, and without one the words stay as they are (`$r == 1`, `$r -eq 1`, `[IO.File]::Exists`).

## Project guardrails

The pre-tool hook also refuses what a project's protections name, the four switches of Project Settings > Working style ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#project-settings), PRD agent-guardrails).
They are protections, not a security boundary: they stop the ordinary tool calls and shell words below, and a write a script, `sed -i`, `bash -c`, `$(...)`, an alias or an MCP server makes is not seen (D-18).

The core publishes one policy file per machine, `~/.hide/agent-hooks/guardrails.json` (`hide_agent_hooks::guardrails::policy_path`), naming each project of that machine with a protection on: its main worktree root, the base branch the operator chose (none for Auto, which reads `origin/HEAD`, or in a repository with no remote the branch its main worktree has out, as the worktree reader names the default branch), its four switches, the merge option and its protected paths.
This Mac's file is written by its own node and a connected device's by that device's node, through `Call::GuardrailPolicy` ([ARCHITECTURE.md](../ARCHITECTURE.md#project-guardrails)); a saved switch shows Saved only after that machine has the new file, and every daemon start and device connection writes the file again from the current settings, empty when nothing is on.
The hook reads that file and the repository's own Git files on the machine the agent runs on and asks the daemon nothing, so a saved change applies from the agent's next tool call without a restart.
A project removed from Hide loses its protections, and a project turns them on again only from Project Settings.

What each protection refuses, in any checkout of the project and in any agent session there, a pane or not (B22): outside a pane the hooks and scripts run the guardrails and nothing else.

- Guard working folders: `git switch`, and a `git checkout`, `gh pr checkout` or `glab mr checkout` that changes branch, in the project's original checkout (`glab mr co` is no alias of it: glab 1.130.0 answers it with `glab mr`'s help); a file tool's write into another checkout of the same repository than the one the agent works in.
- Guard the base branch: a file tool's write, `git commit`, `merge` (a fast-forward too), `rebase`, `cherry-pick`, `revert`, `am` and `pull` (each but its `--abort`, `--quit` or `--skip` forms, and `pull --ff-only`, which takes only the remote's own commits) in a checkout that has the base branch checked out, and a `git push` whose destination is the base branch (`--all`, `--mirror`, an explicit refspec, a pattern refspec such as `refs/heads/*:refs/heads/*`, or the current branch); with its merge option, Block agents from merging pull requests and merge requests, a merge on either code host as well.
  What it refuses and what it lets run is the table in [The merge option's decisions](#the-merge-options-decisions).
- Block risky Git commands: `git push --force` or `--mirror` without a lease and `--no-verify` on a push or commit, always; `git reset --hard`, `git checkout -- <path>`, `git checkout <tree> -- <path>` or `-f`, `git restore` of the worktree and `git switch -f`, only while the checkout has uncommitted changes to tracked files, and `git clean -f` only while it has untracked ones (`git -c core.fsmonitor=false --no-optional-locks status --porcelain`, the one Git process the guardrails start, once per checkout and call, with a 2 second budget, no `GIT_*` variable of the hook's and no fsmonitor command the repository configures, since the hook runs with the operator's rights).
- Guard files: a file tool's read or write of a path on the project's list, and a shell call that names one as a word or a redirect target; `.env.*` leaves out `.env.example` and `.env.sample` unless the list names them too.
  A word with a space in it that is text, the value of an option that takes text in `git`, `gh`, `glab`, an interpreter, a search or a stream editor (`-m`, `--message`, `--title`, `--body`, `--description`, `-c`, `-e` and their `=` forms, and `glab`'s description `-d`, never another program's `touch -m`, `curl -c` or `gh release create -d`), what `echo` or `printf` prints, or the pattern or script `grep`, `rg`, `sed`, `awk` or `jq` takes first, is read as a path only when it names something that is there; any other such word is a path, which `cp`, `touch` or `tee -a` may be about to make.
  Programs are known by their exact file name, so one spelled otherwise (`python3.12`, `sudo git`) has its text read as a path, which refuses a protected name rather than letting one through.
  The list holds at most 32 entries of at most 200 characters, each a gitignore pattern relative to the checkout or a `~/` path under the account's home, which the agent's own project lists wherever a `cd` in the line went; the default is `.env`, `.env.*`, `*.pem`, `*.key` and `~/.ssh/`.
  The first 512 candidate words of one shell call are checked; past them the words go unchecked, the `git`, `gh` and `glab` commands after them are still judged, and one `guard.word_limit` line per ten minutes says so.

A plain folder project takes only Guard files.
`git checkout <word>` reads `<word>` as Git does: a local branch of that name first, then a path that is there, then a commit; anything after `--` is paths.
A repository nested in a checkout, a submodule or a clone, is a folder of the checkout around it, so its files take that checkout's protections and no protection locks an agent out of it; a `git` or `gh` command run there works on the nested repository, which no protection guards; only a project whose own repository cannot be read refuses, and then only a write or a `git` command a protection that is on needs the repository for.
Paths are compared after links are followed, and with or without case as the folder compares names, judged from the entries the folder already holds so the hook writes nothing there, and taken as ignoring case when no entry tells (B24).
A `cd` or `pushd` earlier in a shell line (in PowerShell also `Set-Location`, `sl`, `chdir` and `Push-Location`) moves where the commands after it run (a bare `cd` goes home), and `git -C <dir>` moves one command; the line is read in the [syntax of the shell that runs it](#which-shell-reads-a-call), one simple command at a time with quotes, heredoc bodies and comments set aside, and a line that shell would refuse to parse holds no command and runs.
In PowerShell a backslash path is the path as written, on every system: `Get-Content .\.env`, `Get-Content -LiteralPath:.\.env` and `Get-Content a.txt,.env` read the protected `.env`, and `git -C C:\repo` and `Set-Location ..\repo` aim at that checkout; a command name is matched without case (`Git push --force`), and an assigned command is judged as itself, whatever the target (`$r = git push --force`, `[int] $r = git push`, `$r.x = git push`, `$h['k'] = git push`, `$a, $b = git push`).
An array item is read wherever the comma stands, inside quotes too, so `echo 'a,.env'` is refused: the reading refuses more than PowerShell would pass a path, never less.
A word holding a variable (`$PWD\.env`, `$env:USERPROFILE\.ssh`) is not read in either shell, since its path is known only when it runs.
In Git Bash, the shell Claude Code runs on Windows, a backslash path is read as that shell runs it: quoted (`git -C 'C:\repo'`) it is the path, unquoted its backslashes are escapes, there and in the hook alike; a drive mount (`/c/work/...`, `/cygdrive/c/...`) is the drive's path (`hide_platform::path::shell_drive_path`).

The refusal reaches the agent in English, in its runtime's deny shape, and names the protection, what the call did in its host's words (a pull request on GitHub, a merge request on GitLab) and what to do instead: `Not run: the "Guard files" protection is on for this project in Hide. This call reads or changes a path on the project's protected list. Ask the operator ...`.
Each refusal appends one `guard.refused` line (rule, whether a fact was unread, runtime, pane; never the command, its paths or a file's contents) to `spawn-guard.log` in the hooks' records folder, and the operator's screen shows nothing for it.

How it fails (D-27):

- A fact a protection that is on needs cannot be read (the checkout's repository, its branch, the base branch, whether it has changes): the call is refused and the reason says which fact; with no base branch to read (Auto, no `origin/HEAD`, and a remote, so the main worktree's branch does not count), the reason asks the operator to choose one in Project Settings.
- The policy file is missing, unreadable, corrupt or of another version: the call runs, and one `policy.unreadable` line with its cause is appended to the same log, throttled to one per ten minutes through the delivery diagnostics' store (cause `guardrails`).
- The hook panics, or the payload does not arrive within 0.5 seconds, while some project has a protection on: the call runs, and one `guard.failed` line with its cause (`panic`, `payload_deadline`) is appended, throttled the same way (cause `guardrails_failed`).
  A hook the runtime kills at its own timeout leaves no line, since the process is gone, and the call takes that runtime's default.
- A payload past the helper's 256 KiB read is judged by the tool name and the paths that arrived, a patch's file lines included; a shell command cut short is not judged.
- agy sorts its payload's keys, so a long file write is cut inside its new text, before the tool's name and target; such a write is refused in a project where a protection judges writes, since its target may be one the protection guards.

### What the guards judge

The project guardrails, the pane's plan, the Hide global instruction's guard and the opener guard judge a call by what it is read as, by one rule for every agent.
`hide_agent_hooks::guardrails::payload` reads it for all of them but one: the opener guard of an agent with a command hook reads the shell call through `pre_tool::read_call`.

- A shell tool's command, by its words, in [the syntax of the shell that runs it](#which-shell-reads-a-call).
- Code a call carries as text, run inline (`python3 -c`, `node -e`) or by a tool for it (Hermes's `execute_code` and `browser_exec`, the `eval` of omp, omo and Gajae-Code, whose `python` too), as the shell command that runs the same text inline.
  The guards read no programming language: such code that writes a protected file, pushes to the base branch or opens a page by its own calls runs, and is refused only for naming the Hide global instruction beside its folder, or a protected file by a text that is that file's path.
  What the code does through the agent's own tools is a call of that tool, and is judged as one.
- A write or a read of the files the call names.
  A script's write whose files Hide cannot read is refused where a guard judges writes; a command hook's with no path it knows runs.
- Nothing else, in any agent: search, the web and its pages, questions, plans, messages, the agent's own memory, notes, skills and jobs, and the tools of an MCP server or of another extension or plugin.

An agent with a script of Hide's gets these lists written into it by the kit, and they hold every built-in tool of the version its guide names, judged or not: a tool in neither part is one nobody has decided on.
Which of its tools is read as what is in the agent's guide: [Pi and omp](pi-omp.md#the-tools-the-guards-judge), [Gajae-Code](gjc.md#the-tools-the-guards-judge), [Hermes](hermes.md#the-tools-the-guards-judge), [OpenCode](opencode.md#the-tools-the-guards-judge).

The payload each runtime sends, observed on the versions Hide installs into:

| Runtime | Reads | Writes | Shell |
|---|---|---|---|
| Claude Code 2.1.300 | `Read` | `Edit`, `Write`, `MultiEdit`, `NotebookEdit` (`file_path`, `notebook_path`) | `Bash`, `PowerShell` |
| Codex 0.162.1 | no read tool; the shell words only | `apply_patch` (the patch's file lines) | `Bash` |
| Grok 1.0.52 | `read_file`, `Read` | `search_replace`, `write`, `Edit`, `Write` | `Bash` |
| Pi 1.9.1, omp 19.4.11, omo 5.1.193 | `read` | `edit`, `write` (`path`; omp lists several files of one `edit` in `paths`, and its patch form's file lines are in `input`), omp's `ast_edit` and `lsp` ([The tools the guards judge](pi-omp.md#the-tools-the-guards-judge)) | `bash`, and `powershell` where a start names it (read as PowerShell); the `eval` of omp and omo by its text |
| Hermes 1.1.1 | `read_file`, `vision_analyze`, `video_analyze` | `write_file`, `patch`, `text_to_speech` | `terminal`, `process_manage`, `execute_code`, `browser_exec` ([The tools the guards judge](hermes.md#the-tools-the-guards-judge)) |
| Gajae-Code 0.24.1 | `read` | `edit`, `write`, `vim`, `ast_edit` and `lsp` | `bash`, `monitor`, `bisect`, `python`, `eval` ([The tools the guards judge](gjc.md#the-tools-the-guards-judge)) |
| OpenCode 2.6.7 | `read` | `write`, `edit`, `patch` (the patch's file lines, in `patchText`), `opencode_worktree_remove` | `shell` ([The tools the guards judge](opencode.md#the-tools-the-guards-judge)) |

A key another version renames reads as no path, and the call runs.
Every agent whose row declares `guard` has a shell call and a file write in the lists, or `every_guarded_agents_shell_and_file_tool_are_read_and_refused` fails for it.
Claude Code's and Codex's hooks select the file tools from matcher version eight (`hide-subagents@8`) and Grok's from `hide-guidance@5` (from `@6` their entries carry no matcher at all, so every tool call reaches the hook for the letters due while the agent works); the Pi and omp extension sends a call of the guards' own list (`guardrails::payload::script_tools`) to the helper only while some project of the machine has a protection on, read again when the policy file changes, or the pane's plan bounds it ([The pane's plan record](#the-panes-plan-record)), so a machine with neither starts no helper for a file tool (B27); a write whose file it cannot read is judged as one Hide could not read; a missing or unreadable policy sends the call in a pane, where the helper records why, and starts nothing outside one.
A session outside a pane, or an agent started in another agent's shell, says so (`guard_only`), and the helper then runs the guardrails alone, whatever pane variables the shell inherited.
A command hook pays one policy read per call and parses the payload only when some protection is on ([PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md#the-guardrails-on-a-pre-tool-call)).
`hide-agent-hooks/src/guardrails/tests.rs` holds each runtime's payload and each protection's table tests.

### The merge option's decisions

Block agents from merging pull requests and merge requests, and a mission worker's merge bar (`mission_merge`, [The pane's plan record](#the-panes-plan-record)), decide one table, read by one reader (`hide_agent_hooks::guardrails::host`), so a form one refuses the other refuses too.
The guard is a guardrail for what an agent ordinarily writes, not a sandbox against a line built to hide its meaning: where the line cannot be decided it refuses, an operand never turns a write into a read, and a line built to hide its meaning is the limit below.

| Answer | Calls |
| --- | --- |
| Refused | `gh pr merge`, `glab mr merge` and its alias `glab mr accept`, with options before, between or after the command words and `-R`/`--repo`; `gh` and `glab` are read as they find their command, where a flag without `=` before a command word takes the next word unless the command above declares it as taking none (above `pr`/`mr` and their verbs only `--help` and `--version` do), so `glab mr --sha <sha> merge` is a merge |
| Refused | `gh api` on `repos/<owner>/<repo>/pulls/<n>/merge` and `glab api` on `projects/<id>/merge_requests/<iid>/merge` unless the request is provably a read: every method given (`-X`, `-XPUT`, `-X=PUT`, `--method`, `--method=put`) is `GET` or `HEAD`, or none is given and no `-f`, `-F`, `--input` or `--form` makes the CLI send a POST; a write, a method held in a variable and method flags that disagree (`-X PUT -X GET`) all refuse |
| Refused | `glab mr create` or its alias `glab mr new` with `--auto-merge` on, by its last spelling, or held in a variable |
| Refused | `git push` with a push option that makes GitLab merge the merge request by itself, `merge_request.auto_merge` or the deprecated `merge_request.merge_when_pipeline_succeeds`, under `merge_request.` or GitLab's alias `mr.`, given by `-o`, `--push-option`, `git -c push.pushOption=` or `git --config-env push.pushOption=<variable>`; a key or a value the line does not spell out beside a merge-capable other half refuses |
| Refused | `git config` whose action, read at its own position (a subcommand as its first operand, or an action option before the first operand), is not a read or an unset, and whose operands are `push.pushOption` (or a key the line does not spell out) and such an option (or a value it does not spell out); `git config push.pushOption <option> get` writes, since `get` there is a value pattern |
| Runs | `glab mr create`, `glab mr new` and `gh pr create` without auto-merge, and a push option that only opens a merge request (`merge_request.create`), as `gh pr create` runs |
| Runs | view, list, diff and status commands; `api` with an explicit `GET` on a merge endpoint, or a write to an endpoint that is not one |
| Runs | `git -c push.pushOption=... <a command that cannot push>`; `git config` reads and unsets by their action |
| Runs | a description, title or field value that holds a merge word, flag or endpoint (`glab mr create -d --auto-merge`, `glab mr --title merge create`, `-f description=.../merge`) |
| Not seen | a command run indirectly: a script file, `sh -c` or `eval` with a built string, `xargs`, `env -S`, an alias or function defined elsewhere, or a variable that holds the command or its subcommand; a GraphQL merge mutation (`gh api graphql`, `glab api graphql`); an MCP server's merge tool (with-hide/hide#2822) |

A wrapper's own options do not hide the command after them (`command -- glab mr merge`, `env -u NAME`, `env -i NAME=value`, `exec -a name`, `time -p`), for every protection, while `command -v` and `command -V` only look a name up and run nothing (`hide_shell::command_words`).
The refusal names the change request in its host's words, a pull request on GitHub and a merge request on GitLab.

## The pane's plan record

The prompt hook and the pre-tool hook know a pane's plan and mission work from one small file, `plans/<pane>.json` in the hooks' records folder (`hide_agent_hooks::plan_record`), written whole and private to the account: `{"version":1,"session":<native session>,"bounds":{"write":<true while a plan waits for review>,"shell":<that, or a mission node binds the agent>},"context":<plan_context>}`, under 16 KiB (PRD hide-plan D-14, D-15, D-30).
`plan_context` is the summary the core sends ([delivery.md: Plans](../delivery.md#plans)), fixed in `contracts/delivery-envelope.json`; the prompt hook writes it from its letter pull's answer, which already asks the core, and every `hide task` command writes it from its own answer, so an approval lets the next write through in the same turn.
A script (Pi, omp, Hermes, OpenCode, Gajae-Code) reads `bounds` alone, before it asks the helper about a call of that kind, and only when the file changed since; a record that does not read, or whose place no answer told it yet, is asked about.
A pane with no record, and a record of another session than the call's, gives neither a line nor a refusal, so a new session in a reused pane starts clean.
A record written before node criteria still reads: a mission's missing `role` is a worker's, and missing `line`, `criteria` and `unmet` are empty, so it gives the lines it gave before.
The other way round, a hook from before node criteria reads its records with unknown fields refused, so a record a newer core wrote reads as no record there: that hook gives no plan or mission line and refuses nothing until the kit installs the hook of the running Hide, which a Hide update does.

The prompt hook adds the record's lines to the session context:

- the plan's, `Task: now <step> (n/m) · next <step> · updated <N> min ago`, with the review's rule after it while the plan waits for review, or, when it was not updated for 30 minutes, the `hide task node <key> --status done` command; a finished plan has none;
- a mission worker's, `Mission <id> · node <key> · range <its own lines or title> · criteria <met>/<total> · left: <keys> · no merging · no starting agents`, without `no merging` for a mission that goes through the merge, and without the criteria for a mission made before node criteria (PRD mission-map-git-criteria D-19, B22); while a line is left, a second line names `hide mission record <node> <line> --pass|--fail --evidence <one line>`, the check line with `--commit <sha>`;
- a checker's, `Mission <id> · checking node <key> (<review or verify>) · range <its own lines or title> · criteria …`, followed by the one `hide mission record` command for its own line, with every finding graded in `--evidence`, and that the record is its answer, so it sends its Conductor no letter about it;
- a Conductor's, `Mission <done>/<nodes> · working <n> · letters <n> · decision waiting: <yes/no>`, with ` · reported with lines left: <nodes>` when a worker sent its report while its node still has a line open.

The lines only tell: no hook refuses a call or ends a turn because a line is open, and the core alone refuses a node's `done` (D-12).

The pre-tool hook reads only the record, after the project guardrails and before the opener guard, and never asks the daemon; a tool call refused here is logged in the hooks' log as `plan.refused` with the rule, the runtime and the pane, never the command.
It refuses three things and lets everything else run, reading and searching included; no reason names another command to run in the refused one's place, because an agent follows such a reason over what the operator asked for:

- a file write, `git commit` or `git push` while the plan waits for the operator's review (`plan_proposed`), with `hide task approve` as the way on and `hide task set --inline '<plan>' --ask` as the way to send a revised plan without writing a file;
- a merge by a worker of a mission that goes up to pull requests (`mission_merge`), every call [The merge option's decisions](#the-merge-options-decisions) refuses; the reason names the pull request or the merge request by the host the call names;
- `git push` with `--force`, `--force-with-lease`, a short flag holding `f` or a `+` refspec, and `git rebase` other than `--abort` or `--quit`, by an agent of a mission node, worker or checker, so the commit a node was checked on stays the one checked (`history_rewrite`); outside a mission a rebase or a force push is the operator's call, and only the [project guardrails](#project-guardrails) judge it.

The shell words are read the way the opener guard reads them (`hide_shell::shell_line`), each command of a line on its own, so `cd repo && git commit` is seen; a write a script or `bash -c` makes is not, as the guardrails say of theirs.
Pi's, omp's and Gajae-Code's extension and Hermes's and OpenCode's plugins start the helper only for a call a guard could refuse, so they read the record's `bounds` themselves before each write and command, again only when the file changed; the helper names the file in its answer to each prompt (`plan_record`).
A plan put up or approved in the middle of a turn therefore counts from the next call there too, as it does for a command hook, which reads the record at every call.
No record is no plan; one that is half written, does not say `bounds`, as an older `hide` writes it, or whose place no prompt's answer named yet is asked about, never let pass.
`tests/it/plan_record.rs` runs the compiled hook beside a stand-in `hide` that records every call: the prompt hook's one letter pull writes the record, and the pre-tool hook then refuses a write and a commit and lets `git status` and a read run with no further call.
