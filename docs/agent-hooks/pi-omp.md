# Pi and omp: Hide's extension

- Code: `hide-agent-hooks/src/plugin.rs`, `hide-agent-hooks/src/pi_extension.rs`, `hide-agent-hooks/src/pi_extension/extension.js`
- Index: [agent-hooks.md](../agent-hooks.md)

## Pi and omp: Hide's extension

Pi and omp have no command hook; their extension point is a module in the user extensions folder whose default export registers handlers for the host's events ([Pi extensions](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/extensions.md), [omp extensions](https://omp.sh/docs/extension-authoring)).
omp is a fork of Pi with the same extension shape, so Hide writes one source, `hide-agent-hooks/src/pi_extension/extension.js`, as `hide.ts` into `~/.pi/agent/extensions/` and `~/.omp/agent/extensions/`, beside any `herdr-agent-state.ts` and `herdr-omp-agent-state.ts` an earlier build's Herdr integration left there, and nothing else of either agent's (PRD pi-omp-extension D-01).
`hide-agent-hooks/src/pi_extension.rs` declares both files on the owned script file of `hide-agent-hooks/src/plugin.rs`, which writes, judges and removes them by the same code.
The first line, `// hide-extension@<version> sha256=<hash of the rest>`, proves the file is Hide's, carries its version and shows whether it was edited; the body holds `const HELPER`, `const AGENT = "pi"` or `"omp"` and `const VERSION`, and the two files differ only in `AGENT`, so the other agent's file copied into a folder reads Outdated and is replaced.
A script made from these templates, Hermes's and OpenCode's too, has LF line ends whatever the checkout it was built from has, and one a `__HIDE_...__` placeholder is left in is refused before anything is written, with an error that names the placeholder (`PluginFile::filled` and `whole`).
The file is plain JavaScript that is also TypeScript, as Herdr's own extension for these agents is, so both hosts load it without a build step.
It is written on Windows too: on a `windows-latest` runner on 2026-10-11, Pi 1.0.4 (Node 22) and omp 18.7.0 (Bun 1.3.14) loaded an extension from `%USERPROFILE%\.pi\agent\extensions` and `%USERPROFILE%\.omp\agent\extensions`, emitted `session_start` to it, and its `spawn` of an absolute `.exe` path with no shell crossed stdin and stdout and ended with `SIGKILL`; `hide-agent-hooks/tests/it/windows_scripts.rs` runs this build's file for both in Node on Windows against the real helper in a folder whose name has a space, a quote, brackets and a `$`, with the session file named by a `C:\` path as Windows reports it.
A session file counts as saved when it is absolute in either system's spelling (`path.posix.isAbsolute` or `path.win32.isAbsolute`, the check Herdr's own Pi integration makes), so the same string is judged alike on every system; a relative path is an unsaved session.
A copy of Pi or omp (`based_on`, [ADR 0018](../adr/0018-agent-definition-files.md)) that loads the extension reports as `pi` or `omp`, and the copy's pane takes that report as its own session; the extension is written into the folder a copy of Pi names as its own (`home`), and into none for any other copy.
The agent's own folder (`~/.pi/agent`, `~/.omp/agent`) is never created; besides those default folders, an account a Hide profile or a copy of Pi names gets the file in its own extensions folder ([Profile accounts](installing.md#profile-accounts)), and an omp profile or a `PI_CODING_AGENT_DIR` folder no Hide profile names gets none.

The extension does nothing outside a pane Hide manages (no `HIDE_PANE_ID`) and a Hide Bot seat (`HIDE_CAP_REF` with no pane, the helper's `pane::in_seat` rule; [ADR 0068](../adr/0068-hide-bot-seat-hooks.md)), in an agent started from another such host's shell (`PI_SESSION_ID`, `OMPCODE=1` and Gajae-Code's `GJCCODE=1`, which those hosts set for every shell they start), or with no helper at its path; it does not ask whether a Hide daemon owns that pane, and the helper answers `{}` when none does.
Its guidance and letters go only to the pane's own agent, the host's TUI (`ctx.mode` `tui`, or in [a host that gives no `ctx.mode`](#a-host-that-gives-no-ctxmode) the session its terminal screen draws), or to a seat's agent, which runs in its host's RPC mode under the seat's adapter with no other program beside it: in a pane both hosts' RPC modes report a UI too but draw nothing there, and another program may start one, so they, print runs, unsaved sessions and omp's subagents, which run in the same process with their own binding of the module, get none.
The opener guard holds for every session in the pane; Pi and omp question tools keep their native behavior.
It names the session by its file, as Herdr's integration did, which a deep checkout makes longer than 250 bytes; the helper, the CLI and the daemon take a session of up to 4096 bytes for a letter pull (`hide_agent_hooks::delivery::SESSION_LIMIT`), and an agent registration keeps the same ([delivery.md: Agent registration and spawning](../delivery.md#agent-registration-and-spawning)).
Each handler calls `hide-agent-hooks <pi|omp> <start|prompt|confirm|tool|subagents>` with one JSON object on stdin, which carries the extension's version, and one answered on stdout; the helper always exits 0, a failure answers `{}`, and a version the helper cannot answer also answers `{}` ([An agent kept open through an update](#an-agent-kept-open-through-an-update)).

- `session_start` and `session_switch` read the session guidance once (the same text the `SessionStart` hook gives); a read that failed is asked again by the next prompt.
- `before_agent_start` returns one custom message for the prompt, wrapped in `<system-reminder>`: the guidance until a message that carried it has been written, then Project Memory under Claude Code's rules (a session-start index, asked for on each prompt until one is given and the message carrying it is written, tracked apart from the guidance so it is neither repeated nor held back by it, then the prompt's cards on each later prompt; unlike Claude Code's one `SessionStart`, a session whose first prompt found Memory off or busy gets its index once Memory answers), then the pane's waiting letters ([docs/delivery.md](../delivery.md)).
  Letters know the session by its file and Memory by the host's own session id (`sessionManager.getSessionId()`), which is what Pi's and omp's session reader keys a receipt by; the extension sends both.
  The message is `display: false`, so the host keeps it off the screen and out of the title while the model reads it, and a letter cannot close Hide's reminder tags.
  Its `details` carry a fresh id per attempt, because omp can prepare one submission more than once and keeps only the attempt it delivers.
- `message_end` confirms the letters once the host has written Hide's message and then the reply after it, and only for the attempt it wrote; a turn that ends before any reply leaves them pending for the next prompt or `hide inbox`, and a confirmation Hide did not take is made again when the letter rides the next prompt.
  A tool result's letters (`toolCallId`) join the written list when the host finishes that message with Hide's text still in its `content` and are confirmed by the reply that follows, since a later `message_end` handler may replace the result; a result finished without the text leaves them pending in Hide for the next ask.
- `tool_result` asks, for the pane's own agent at the result of every call its model made except while letters it handed over wait for their receipt, for the letters due while it works (`letters`, the letter pull at the `tool` point, with the session file) and adds them to the result's `content` as one more text block inside `<system-reminder>`, keeping a tool's `structuredContent` ([docs/delivery.md: Letters while the agent works](../delivery.md#letters-while-the-agent-works)); nothing due, a failed or late helper, a print run, an unsaved session and a subagent leave the result as it is.
  The calls the model made are the ones its last message names (`message_end`), which came before each of their results in Pi 1.9.1, omo 5.1.193 and omp 19.4.11 (28 of 28 results of two omp panes, 2026-12-26); a result that came first would take no letter, and the letter would wait for the next one.
  omp runs the calls a continued session still owes with no new message, so their results take none either.
  The event's own `parentToolCallId`, which Pi and omp set on a call another tool made, is not enough: omo leaves it off.
  A script tool that calls other tools, as the `eval` of omo, a program built on Pi, calls `bash`, brings their results to the same event under ids of their own; such a result goes to the script and is never a message, so it carries no letter and the script's own result does (measured with omo 5.1.193 on 2026-12-26: a letter added to the inner result was never confirmed, held every later letter for ten minutes and came again with the next prompt).
- `tool_call` sends a `bash` call that can hand a result to the system opener to the [opener guard](guards.md#the-opener-guard), and returns `{block: true, reason}`, which the host hands to the model as the tool's result.
  While some project of the machine has a protection on, every shell, read and write tool of the guards' list goes to the helper too, for the [project guardrails](guards.md#project-guardrails), and while the pane's plan waits for review or a mission binds the agent, every shell and write tool ([the pane's plan record](guards.md#the-panes-plan-record)); the extension reads the policy file and the plan's record again only when they change, so with neither it starts no helper for them (PRD agent-guardrails B27).
- `ui_prompt_start` and `ui_prompt_end`, which Pi sends around a dialog or a panel an extension opens (`ctx.ui.select`, `confirm`, `input`, `editor` and `custom`; 1.0.4 has them, omp does not), report the pane's turn as waiting for the person and then as it is by the time it closes: a run that settled meanwhile as done, and a turn that had finished as finished still.
  A panel drawn over the screen takes the keys while the empty prompt stays on show under it, so no read of the screen can tell a letter's bell to stay out; this report does.
  Pi sends the panel's end itself, so neither the session file's end of the turn under it nor the screen ends the wait (`Hooks::ends_waits`); a report Hide did not take is made up to three times, since no later event would say it.
  A run that starts under an open panel is reported working, and waiting again once it ends, so an extension that keeps a panel open for good holds the pane at waiting whenever it rests.
- `tool_approval_requested` and `tool_approval_resolved`, which omp sends around its own question whether a call may run (18.7.0 and 19.4.11, allowed and refused alike), and `plan_review_requested` and `plan_review_resolved` around its review of a plan (19.4.11), report the turn as waiting in the same way until the last of them, each known by its id, is answered; the end of the run ends a call's question whose answer was lost.
  omp 18.9.0 and later also say on the terminal how they stand (OSC 7501), which the engine reads, so the row there needs neither; an omp from 18.7.0 to 18.8.9 tells its approvals here alone and its plan's review nowhere ([systems.md](../install/systems.md)).
- In omp, `before_subagent_spawn` counts a subagent as working from its dispatch (its spawn key is the subagent's id), and that subagent's own `agent_start` and `agent_end` move it between working and done; the counts go to the core as the other hooks report theirs, zero when the session starts and again at each turn's end.

### A host that gives no ctx.mode

A program of Pi's family that is added by a definition file ([ADR 0018](../adr/0018-agent-definition-files.md), `based_on`) loads Pi's file from its own folder, and may say who asks in other words than Pi and omp.
The extension goes by what the context says, never by the program's name; what follows was captured from Gajae-Code 0.24.1 on macOS on 2026-12-29 and 2026-12-30 (`tests/fixtures/pi-extension/gjc-0.24.1.json`).
Captured are the pane's own context and a subagent's, the `session_switch` and `session_context_clear` events, and the `agent_end` of four runs: answered, refused by the provider, failed by it, and stopped with Escape. Written from that program's text and not captured are the print run's and the ACP mode's contexts, `session_branch`, and a cancelled run's `agent_end`.
An agent already open when Hide is updated keeps the extension it loaded, which knows no such host, so it gets none of this until it is started again ([An agent kept open through an update](#an-agent-kept-open-through-an-update)).

- A context with no `mode` is the pane's own agent when `ctx.hasUI` is true and `ctx.sessionMetadata.kind` is `main`, which is that host's terminal screen alone; its print run and a session its ACP mode hosts have no UI, and a subagent's context says `kind` `sub`, so they get the guards and nothing else.
- Such a host sends no `agent_settled`, so its turn ends at `agent_end`, as omp's does: done, done with the provider's words when its last answer's `stopReason` is `error`, and at rest unannounced when it is `aborted` or when the event's own `stopReason` is `cancelled`, which that host sends with no message at all or with an answer that had ended well.
- `session_branch`, which it sends for a fork made in the pane, is told as a session start, so the pane goes on with the forked file; omp sends an event of that name too, and for a host that gives a `mode` nothing is told, as before there was a handler.
- `session_context_clear`, which it sends when the person empties what the model knows and keeps the session (`/clear`), forgets that the guidance and Memory's index were given, so the next prompt carries both again; for a host that gives a `mode` an event of that name changes nothing.
- Not done for such a host: its subagents are not counted, a session moved to another folder is told only by its next start, a run that ends to make room in the context (`stopReason` `maintenance` on the event) and one that fails before it starts (`agent_failed`) are not read, and its own tools are judged only where they have Pi's names and arguments ([systems.md](../install/systems.md)).

### The tools the guards judge

The built-in tools of Pi 1.9.1 and omp 19.4.11; what being judged means and what no guard sees is [one rule for every agent](guards.md#what-the-guards-judge).

| Tool | Judged as |
| --- | --- |
| `bash`; Pi's `powershell`, off unless a start names it | a shell command, the second read as PowerShell |
| `eval` of omp and omo | code run inline, by its language's `python3 -c`, `node -e`, `ruby -e` or `julia -e` |
| `edit`, `write` | a write of the files it names |
| omp's `ast_edit`; its `lsp` where it renames, applies a code action or sends a request of its own | a change to files it does not name one by one: under a waiting plan refused, with Guard files on refused unless it names one file, and for the other two protections judged by the folder it names |
| `read` | a read of that file |
| Pi's `find`, `grep`, `ls`; omp's other tools (`OMP_UNJUDGED`), a tool of omo's own names | not judged; `github` and `gitlab`, off by default, can push |
| omp's `task` and `debug` | not judged: the first starts an agent whose own calls are, the second runs a program as a script a shell runs does |

### An agent kept open through an update

An agent runs the script it loaded until it is started again, and Hermes's background process longer than any pane, so an update of Hide finds older scripts at work.
The helper answers every version from the oldest answered to its own (`PluginFile::oldest_answered`: 15 for Pi and omp, the extension of Hide 1.2.0, 2 for Hermes and 1 for OpenCode, which loads a changed plugin again by itself): the guards, the letters, the guidance, Memory, the counts and the turns go on as before the update.

- What an older script does not say is taken as not said, so some things come only once the agent is started again (19 was never released):

  | In an agent kept open | Extension 15 to 18 (Hide 1.2.0 to 1.5.4) | Extension 20 and later; Hermes's plugin |
  | --- | --- | --- |
  | The project's protections, the global instruction | hold for `bash`, `read`, `write` and `edit`; not asked about: `powershell`, omp's `ast_edit`, `lsp` and `eval` | hold for every tool the guards judge |
  | An omp `edit` of several files or by a patch, with a protection on | refused, since these hand on none of its names; one file in each call goes on | judged by its files |
  | The opener guard | holds | holds |
  | Letters while it works, guidance, Memory | go on | go on |
  | A letter at rest | with the next prompt, not rung: these never say whether something covers the prompt | rung; Hermes by plugin 4 and later |
  | What a Hermes model call spends | | counted from plugin 3; one process of plugin 2 counts none of its panes' |
  | Writes while its plan waits for review | held only while some project of the machine has a protection on, since these never look at the pane's plan record | held |

  The sender of a letter that waits so reads `pending` in `hide letter show`, never `undelivered` while the agent lives.
  omo 5.1.193 loads the new extension by itself while it is open, so it is as one started again.

- The oldest answered version is raised only when a request such a script sends, or an answer it reads, means something else; a word added beside them is no reason.
  `hide-agent-hooks/tests/it/kept_open.rs` runs earlier scripts, in the bytes Hide wrote then (`tests/fixtures/kept-open/`), against the helper, so a change that breaks one fails there; raising a script's version takes a copy of the one before it, or a line in that test that says why it needs none.
- A script older than that, of a newer Hide than the helper's, or that names no version gets nothing: no guard, no letter, no bell; what a Hermes model call spent is counted all the same.
  Each of its turns leaves a hook failure that says to start the agent again, for Hermes under the pane that shows the conversation, and Settings and `hide-agent-hooks doctor` show it until the next report of any pane's hook that succeeds; `hide inbox` still reads its letters.

Each handler has a budget: 1.85 seconds for a prompt (the Claude Code prompt hook's), 2.5 seconds for a tool call (the opener guard's), 1.5 seconds for a tool result's letters, 2 seconds for a confirmation or a count and 8 seconds for the guidance read at a session's start.
Both hosts wait on a handler far longer (omp blocks the tool call after 30 seconds), so the extension enforces them: past the budget the helper is killed, the prompt goes on unchanged and the tool call runs.
At most sixteen helpers run at once; a call skipped at that cap or given up on is counted and passed on the next call, which records it in the private delivery diagnostic (cause `plugin`), since the extension has no log of its own and a handler's output reaches nobody who could act on it; the `plugin` cause also records a prompt whose host gave no usable session id for Memory.
Every callback catches its own error, since a throw from a timer callback ends an omp session.
A letter to a resting Pi or omp rings as it does for the other agents: the doorbell types one line into its empty prompt, and the turn that line opens brings the letter in Hide's hidden message ([What Pi's and omp's screens do with the line](../delivery/intake.md#what-pis-and-omps-screens-do-with-the-line)).
The helper names each prompt by its digest, so the core gives the letters to the bell's own turn and tells the operator's prompt only how many wait ([Recognizing the bell](../delivery/bell-and-composer.md#recognizing-the-bell)); a prompt the core had no time to answer is asked for again at the turn's next tool result ([A letter its prompt hook did not bring](../delivery/letters-while-working.md#a-letter-its-prompt-hook-did-not-bring)).
The host stores Hide's message in the session file as a `custom_message` entry of `customType` `hide`; the shared Pi and omp reader reads that entry, and no other extension's, as provider-injected context, so the Memory pass finds the receipt in it as it finds the Claude and Codex transcripts' (PRD pi-omp-extension D-09).
The kit row reads the file as Claude Code's hook part is read: Installed when it is this build's and unedited; Outdated with the reason when it is another build's, names a helper that is gone, is an older version or was edited; Removed when it was installed and taken out; Off when the agent is switched off.
An older or another build's unedited file is replaced by the next pass, an edited one stays until Reinstall, and a switch-off removes an unedited one; a file without Hide's marker at that path is not Hide's and is never replaced or removed.
Settings names the piece Extension.
