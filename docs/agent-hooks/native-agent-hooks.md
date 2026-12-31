# Grok, Antigravity and Codex: their own hooks

- Code: `hide-agent-hooks/src/antigravity.rs`, `hide-agent-hooks/src/codex_trust.rs`, `hide-agent-hooks/tests/it/grok_cursor_hooks.rs`, `hide-agent-hooks/tests/it/agy_hooks.rs`, `hide-agent-hooks/tests/it/codex_trust.rs`
- Index: [agent-hooks.md](../agent-hooks.md)

## Grok's own hooks

Grok's native hooks carry the opener guard, subagent count and letter routes.
Its events follow the hook guide Grok ships; retired Cursor layouts are retained only for ownership cleanup.
Grok's `SessionStart` does not fire for a subagent, so it is where the pane's count starts over and the pane first reports itself instrumented.
Its `UserPromptSubmit` and `Stop` of the main session name the session too, so a session start whose input came past the helper's read leaves the session to the first prompt rather than unknown ([Which session is the pane's](hook-report.md#which-session-is-the-panes)).

Grok's file is Hide's own, `~/.grok/hooks/hide.json`, beside other tools' files in that folder (`{"hooks": {"<Event>": [{"matcher"?, "hooks": [{"type": "command", "command", "timeout"}]}]}}`, seconds); a switch-off deletes the file and nothing else there.
The folder `~/.grok/hooks` is created when `~/.grok` exists, and nothing is created when it does not: the row says Grok has not made its folder yet.
An older build's entries are replaced by the next pass; entries the operator edited read Outdated and stay until Reinstall, as an edited Pi or omp extension does.

The helper (`src/bin/hide-agent-hooks.rs`, `run_basic_hook`; the payload and answer shapes in `src/basic.rs`) reads Grok's documented payload:

| | Grok |
| --- | --- |
| Shell call | `toolName` `run_terminal_command`, `toolInput.command`, `cwd` |
| Refusal | Claude Code's envelope, `hookSpecificOutput.permissionDecision = "deny"`, which Grok takes |
| Nothing to refuse | no output |
| Letters due while the agent works | `{"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": <letters>}}`, which Grok's guide says the model reads with the batch's tool results (`sessionId` names the session) |
| Prompt submission | `UserPromptSubmit`: `prompt`, `sessionId` and/or `session_id`; observe only, no output |
| Turn end | `Stop`: `subagentType` marks a subagent's own stop, `backgroundTasks` lists what still runs, `stopHookActive` prevents another letter pull; due letters go in `{"decision":"block","reason":<letters>}` |

The refusal's reason and every rule of what is refused are the opener guard's above, through the same `guard_refusal`.
A call that runs, in a pane and with a session in its payload, then asks for the letters due while the agent works (the letter pull at the `tool` point) and answers them as the row above shows, confirming them once the answer is printed ([docs/delivery.md: Letters while the agent works](../delivery.md#letters-while-the-agent-works)); a refused call carries none, and the Pre entry has no matcher so every tool reaches that path.
Grok's `UserPromptSubmit` reads `prompt` and the native session, sends only the trimmed prompt's digest and session to the core, and prints and confirms nothing, because Grok discards its stdout; the prompt stays owed to its turn, whose first tool or `Stop` hook names it and gets a bell's letters ([docs/delivery.md](../delivery/letters-while-working.md#a-letter-its-prompt-hook-did-not-bring)).
Its `Stop` reads the payload once for both the subagent count and turn-end letters; a child stop, missing session or malformed payload takes none.
It asks for them with the letter pull at the `turn_end` point, prints `{"decision":"block","reason":<letters>}` when something is due, and confirms after the flush.
A Stop with `stopHookActive: true` makes no letter pull and allows the turn to end even if confirmation failed; it still updates the subagent count.
Prompt, tool and Stop intake share the session parser: either `sessionId` or `session_id` is accepted, equal pairs are accepted, and conflicting pairs take no letters and record `session_conflict` without either value.
The core recognizes a bell's turn and keeps the normal five-minute wait for letters arriving during an operator's turn ([delivery.md](../delivery.md#safe-intake-and-manual-fallback)).
`GuidanceAgent::version()` is per agent: Grok writes `hide-guidance@10` and Antigravity `hide-guidance@11`, both raised when their Windows check stopped using a cmdlet, retired Cursor layouts stay at 7 and the other retired layouts at 6 for removal only.
An older active entry reads Outdated until the kit replaces it with the captured state route.
The bell line names `hide inbox` for a session still running older hook entries.
Grok 1.0.62 keeps the loaded entries after the file changes; `/hooks`, then `r`, reloads them without restarting the session (measured with separate command tags before and after reload in an isolated session).

An old Cursor entry reaches no active adapter and exits successfully without output, daemon calls or pane reports.
Its recorded layout stays only so retirement can remove Hide-owned entries without changing operator entries.
Grok fails open on everything but a refusal, so its hook prints nothing on those paths, as Claude Code's does.
A failure goes to the guard's log, never to the agent (B5).

The count is the same per-pane record and the same report to the core as Claude Code's (above), changed under an exclusive lock on `panes.lock` in the hooks' records folder (private to the account), so subagents started in parallel are all counted, and a lock not taken within one second is written down as the pane's last report failure.
An update never empties the record before it writes it: ext4 sends such a file to the disk as it is closed and the next update waits for that, so on a machine whose disk was busy parallel starts ran out of that second and were not counted (with-hide/hide#3292).
A subagent start adds one working, a subagent stop moves one from working to done.
A Grok event from inside a subagent, its prompt and tool calls among them, which run after the main turn ended too (1.0.116), reports nothing of the pane but the subagent's own start and stop; the main session's `Stop` sets working to the number of `subagent` entries in `backgroundTasks`, so a background subagent stays counted past the turn and its own `SubagentStop` ends it (D-06); a payload that is cut off or unreadable leaves the count alone.
The core judges a Grok pane instrumented by that agent's hook piece in the kit (`hide_core::agent_hooks::kit_hook_status` for the agent's `HookDialect`, as for Pi's and omp's extension), not by a Claude Code or Codex component.


`hide-agent-hooks/tests/it/grok_cursor_hooks.rs` runs the built helper with Grok's documented payloads and historical Cursor payloads beside a stand-in daemon that keeps the status reports.
`web/e2e/grok-cursor-hooks.spec.ts` runs Grok's hooks from inside a Grok stand-in's own process in its pane (`agentRunner` in `web/e2e/agent-pane.ts`), because hided takes a status report only from a process it proves runs in the pane.
It asserts Grok's answers and counts, retired Cursor's silence and lack of daemon calls or counts, and a single count when Grok runs all three of Hide's hooks for one subagent.

The record `~/.hide/kit/installed.json` keeps the operator's choice per agent (`agents`) and the pieces Hide installed (`hook:<agent>`, `skill:<folder>`, and `herdr:<agent>` from a build that put in Herdr's integration, until [its retirement](agent-support.md#herdrs-integration-an-earlier-hide-installed) takes it out), and an older build ignores them.
With no choice on record Claude Code and Codex are on, as they have been since their hooks became part of the kit, and every other agent is off.
A piece that was installed and is gone stays gone until Reinstall, and an agent switched off keeps nothing of Hide's and gets nothing back from a later pass.
Whether the agent is installed only decides whether a switch can work: an agent that is not installed on a machine has no switch there, and switching it on is not recorded.
A guidance hook also needs the agent's own settings folder, which Hide does not create: an installed agent that has not made it yet reads that, and its hook goes in on the pass after it has.

## Antigravity: Hide's hook block

agy reads every named block of `~/.gemini/config/hooks.json` beside the others, so Hide writes one block of its own, `hide`, and touches no other (other tools' blocks and the operator's stay byte for byte; PRD antigravity-first-class D-04).
The block holds four events in agy's own format (`{"hide": {"<Event>": [{"type": "command", "command", "timeout"}]}}`, seconds, and a group with a `matcher` for `PreToolUse`), with the behavior read from agy 1.4.0 and measured live on 2026-10-16:

| Event | What Hide answers |
| --- | --- |
| `SessionStart` (a conversation's first prompt, never a resume) | the guidance and the Memory index, as an injected system message (`injectSteps`) |
| `PreInvocation` (every model call; `invocationNum` 0 is a prompt's first) | on the prompt's first call the prompt's Memory cards and the pane's letters, the same way; on a later call of the turn, the gap after a tool, the letters due while the agent works ([docs/delivery.md: Letters while the agent works](../delivery.md#letters-while-the-agent-works)), the same way, confirmed once printed |
| `PreToolUse` (matcher `run_command\|view_file\|write_to_file\|replace_file_content\|multi_replace_file_content`) | `{"decision":"deny","reason"}` for a refused call, `{"decision":"ask"}` on every other path |
| `Stop` (one per turn of each conversation) | nothing, or, in a turn that finished by itself and whose prompt hook had no time for its letter, that letter as `{"decision":"continue","reason"}`, which agy 1.4.8 and 1.6.4 go on with, the reason read as a system message ([docs/delivery.md](../delivery/letters-while-working.md#a-letter-its-prompt-hook-did-not-bring)); a subagent's own stop counts it done |

A subagent's `PreInvocation` counts it working, under the pane's own conversation, from the first call that finds its parent.
agy refuses a tool call whose `PreToolUse` hook fails (a nonzero exit, output that is not its JSON, a timeout, a missing program), unlike every other agent Hide supports; empty output with exit 0 lets the call run (agy 1.4.0, measured 2026-10-17).
In agy 1.4.0 only `deny` changes what agy does: `allow`, `ask` and an empty answer each leave agy's own permission question exactly as with no hook, asking before a command (`hide inbox` included) or a file write and not before a read (measured 2026-10-17 with no other block installed).
Hide answers `ask` because agy's hook contract documents `allow` as running the call without its question, and Hide never makes agy ask less than agy's own rules; for the same reason a hook cannot spare the operator agy's question before Hide's own commands, and agy 1.4.0's settings hold no command allow list (only `trustedWorkspaces`), so an agy pane asks before each `hide` command until the operator answers agy's own "always allow".
So the helper prints one of the two answers on every path, and the installed command prints the ask answer itself when the helper is gone or ends without answering (a binary that cannot run, a crash): `if [ -x <helper> ]; then <helper> ... || printf '%s\n' '{"decision":"ask"}'; else ...; fi`, and on Windows a PowerShell guard sent through `powershell.exe -NoProfile -NonInteractive -EncodedCommand` (D-05).
agy 1.4.2 starts Windows hooks through `cmd /c` with Go's argument escaping: embedded double quotes arrive as backslash-quote, which cmd does not unescape.
The earlier `if exist "<helper>"` guard therefore found no file and ran nothing, even though the hook block loaded; a direct cmd test without that escaping missed the defect.
Hide encodes the PowerShell script as UTF-16LE Base64, so paths and JSON answers cross that boundary without embedded quotes, and decodes it when checking ownership and the helper path.
The guard leaves stdin attached to the helper and prints the ask answer with exit 0 if the helper is absent, cannot start or exits unsuccessfully.
It adds no PowerShell input pipeline, so it does not add the BOM that Windows PowerShell 5.1 puts on a pipe.
The helper's existing ASCII JSON serializer escapes non-ASCII text before PowerShell sees stdout; JSON decoding restores Korean titles and non-BMP characters.
Only agy uses this Go-to-cmd boundary: Grok uses its PowerShell form directly, Claude Code uses the exec form and Codex its session shell, and the JavaScript plugins start the helper directly.
The Windows crate-boundary tests reproduce agy's escaping and assert guidance injection and conversation parsing from a real helper, Korean and non-BMP JSON answers, the missing and failed helper answers, and migration from the old block; the fake-model journey checks Memory and confirmed letters through the real agy CLI.
The helper's own waits end far inside the block's eight-second timeout: half a second for the payload, two and a half for the daemon's answer to a start or a question, two for `git status` before a discarding command, and a daemon that never answers lets the call run (`a_hide_that_never_answers_lets_the_call_run_well_inside_the_blocks_timeout` in `hide-agent-hooks/tests/it/agy_hooks.rs`).
agy is on by default like Claude Code and Codex, so these guarantees, not the operator's switch, are what keep Hide from ever being what blocks an agy tool call.
A subagent is a conversation of its own in the same process and pane, with its own `SessionStart`, `PreInvocation` and `Stop` and no parent field; its transcript opens with the message its parent sent it, after the steps hooks injected at its start, and that is how the helper tells a subagent's events from the pane's own conversation.
agy 1.4.0 wrote that message as the subagent's `SessionStart` ran, which waits up to 300 ms for it; agy 1.5.9 writes it only after the subagent's first model call, and gives every event of a conversation its operator never prompted an empty `lastUserInput`, while the pane's own conversation's carry the operator's latest prompt (measured live on 2026-11-15).
So an event with an empty `lastUserInput` whose parent is not written yet is a subagent's, and the helper answers it nothing: no guidance, no Memory, no letter, and it never stands as the pane's session; its next model call, which finds the parent, counts it; a subagent a subagent started is counted under the pane's own conversation too, found by following those first messages up at most eight levels (`hide_agent_hooks::antigravity::root_of`).
An agy process can also run a model call of an earlier conversation of the account that it never opened, with that conversation's id and its last prompt: in the agent canary of 2026-11-27 a new agy, started 1.1 s after the earlier agy's pane closed, called the model once with the earlier conversation before its own first call, and its hook named the earlier conversation from the new pane, so `hide agent spawn` answered with the earlier agent's session (with-hide/hide#3124).
agy adds the folder it works in to a conversation's `workspacePaths` when it starts the conversation (a new one names only that folder) or opens it (`--conversation` or `/resume` from another folder names both), measured on agy 1.5.18 on 2026-11-28; agy 1.4.8, the version `contracts/agent-clis.json` pins, names the folder a new conversation starts in on its `SessionStart`, `PreInvocation` and `Stop` the same way, measured the same day.
So an event whose `workspacePaths` holds none of the folders the processes above the helper work in, agy itself among them, its parent on macOS and Linux and three up on Windows through `cmd /c` and PowerShell, is of a conversation this agy did not open: the helper answers it nothing, it never stands as the pane's session, and the helper's log records the pane, the event and the conversation's id (`antigravity.conversation_opened_elsewhere`, `hide_agent_hooks::antigravity::opened_elsewhere`).
Folders are compared by identity, so another spelling of one still counts.
An event is set aside only when every comparison could be made: one that names no folders, one whose processes above the helper cannot be read up to agy's own (a wrapper's folder alone tells nothing), and one naming a folder that cannot be looked up any more (renamed or removed since agy opened it) is taken as the pane's, as before.
Two agy started one after the other in the same folder are not told apart this way, since the earlier conversation names that folder too.
An entry the operator edited reads Outdated and stays until Reinstall, and a `hooks.json` that is not JSON fails agy's row alone and is left as it is.
`hide-agent-hooks/src/antigravity.rs` and `src/guidance.rs` test the answers and the block's install and removal in a fixture home, and the `agy contract` CI lane (`.github/workflows/agy-contract.yml`) also runs the agy `contracts/agent-clis.json` pins against the block in the runner's throwaway home.

agy 1.4.0 loads a workspace's own `.agents/hooks.json` only for a folder in `trustedWorkspaces` of `~/.gemini/antigravity-cli/settings.json` (1.3.6 also loaded it in print mode without trust), trust is per exact path and is not inherited from a parent folder, and the first interactive start in a folder it has not been told to trust asks, which would leave a delegated child stopped at that question.
Hide therefore adds the exact path of a folder it starts agy in to that list before it starts agy there, as it records Claude Code's and Codex's trust ([Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in); D-08).
Hide AI's own folder for agy is trusted the same way ([AI_PROVIDERS.md](../AI_PROVIDERS.md#antigravity)), and switching agy off removes it too.

agy's tool-permission question reaches Needs You as an approval: the engine reads its dialog `blocked`, and since agy's hook reports no wait, that reading decides the row even while the hook says the turn works (agy 1.5.19, 2026-11-29; before, the row read working).
agy's own `ask_question` tool is read from its transcript as a native question with its words and choices, so the row reads asking and the question card shows ([status-model.md](../status-model.md#where-each-axis-comes-from)); the session read holds the pane's letters the way it does for Claude Code, Codex and Grok, until it lands.
agy is rung at rest since with-hide/hide#2580 (the operator's decision of 2026-11-19): the bell types only once the composer read right before it shows agy's empty prompt, its composer between the rules with nothing under them but the status line, which no question, picker or dialog of agy's leaves on screen ([delivery.md](../delivery.md#a-screen-that-must-read-as-agys-empty-prompt)).
Its `PreInvocation` hook names the prompt by the digest of the event's `lastUserInput`, so the core tells the bell's turn, which takes the letters, from the operator's own prompt, which is told only how many wait; while it works, a letter goes on the turn's next model call through the same hook.
Claude Code's hook needs no silencing inside agy, because agy reads neither `CLAUDE.md` nor `~/.claude` hooks (D-22).

## Codex trusts Hide's own hooks

Codex keeps a content hash for every entry of `~/.codex/hooks.json` in `~/.codex/config.toml` (`hooks.state`) and starts no entry whose hash it does not hold.
A new or changed entry opens a "Hooks need review" screen at the next start, and until the operator approves it Hide hears nothing from that Codex: no session, no letters, no subagents, and no mark on the pane saying so.
That happened on a machine's first install, whenever Hide's hook changed, and whenever another tool put a hook in front of Hide's and moved its position, which is part of the key.

Installing Hide is the operator's agreement to Hide's hooks, so Hide records Codex's trust for them itself (PRD codex-hook-trust D-01).
It does it through Codex's own interface and never by hand: `hide_agent_hooks::codex_trust` starts `codex app-server` over stdio for one short check, reads the entries with `hooks/list` (each entry's key, its hash and its status) and stores `trusted_hash` for the ones that need it with one `config/batchWrite` to `hooks.state`, then reads the list again and counts a write Codex did not keep as a failure.
A listing that shows Codex could not use the file Hide wrote is a failure too, not "nothing to record": codex-cli 0.160.0 reports a `hooks.json` it cannot parse as a `failed to parse hooks config <path>` warning with an empty list, and a broken `config.toml` as an error naming the Codex home; a warning about another tool's hook is not Hide's to fail on.
Hide computes no hash and writes no `config.toml`, so a change in how Codex hashes is followed, and every other setting in that file stays as Codex wrote it; the folder trust for Hide's worktrees goes through the same interface ([Folder trust for the folders Hide starts agents in](folder-trust-and-mcp.md#folder-trust-for-the-folders-hide-starts-agents-in)).

The kit runs the check in every pass that finds the Codex hook part in place, whether the pass wrote it or found it current: at launch, when a device connects, and on Reinstall.
It runs once, after the pass has put in every agent's pieces, so one `codex app-server` session trusts every entry Hide wrote and a first install is trusted before the operator's first Codex start.
A pass that finds every entry trusted writes nothing, so a repeat leaves `config.toml` as it was.
An entry another tool's hook displaced is trusted at its new position by the next pass; a Codex started before that pass can still show the screen for Hide's entry.
A Codex without hook trust (its app-server does not know `hooks/list`, which codex-cli 0.160.0 shows as a `-32600` "unknown variant" error rather than JSON-RPC's `-32601`; both are read as unknown), a Codex that ends before it answers the handshake (no `app-server` command, or a program that is not a Codex) and a machine with no Codex are left alone and show nothing new; a Codex that answers the handshake and then ends, hangs or refuses is a failure.
Starting the app-server also makes Codex do its own bookkeeping in `~/.codex` (its databases, `installation_id`, `skills/`), which is Codex's and not Hide's.

What is trusted is exactly the entry Hide wrote, and nothing else (`select_targets`):

- Codex lists it from this account's `~/.codex/hooks.json` as a user hook that is not managed, so a project's hook, a plugin's and a managed one with the same command are not it;
- its event, handler type, `command` and matcher are, byte for byte, those of one of Hide's runtime-specific entries (the command Hide writes for that event with this kit's helper, a command hook, and `install::hook_matcher` for that runtime/event; the writer and this check read it from one function, so a matcher that changed is a `modified` entry trusted again, never one trusted blind);
- Codex does not trust it yet (`untrusted`, or `modified` after a change).

Another tool's hook, an entry that carries Hide's marker over a different command, and any entry that is not like this are neither read nor changed: Codex still shows the review screen for them, and lists only them; approving that screen once covers them only, and the review screen lists no entry for Hide's opener guard.
Hide writes `trusted_hash` and never `enabled`, so a hook the operator switched off in Codex's hook list stays off, and switching Hide's hook off there is how the operator opts out of one; switching Codex off in Settings, Agents takes Hide's entries out and Hide asks Codex for nothing.
Removing Hide's hooks leaves its trust records in `config.toml`; each one matches only the same command and starts nothing by itself.
Codex's `--dangerously-bypass-hook-trust` and `bypass_hook_trust` skip the review for every hook and are not used.

The app-server is one child per check, started through the one spawn helper, bounded by 30 seconds for the whole check and 5 seconds for each request after the handshake, by caps on what it may print, and by the kit's stop flag, and ended with its whole process tree on success, failure and timeout alike (a process that left that tree and holds its output open is not waited for: the reader thread ends when it lets go); it runs on the kit worker or the device helper, never under the runtime lock.
The handshake may take the whole 30 seconds, because its answer waits for the program to start, which a busy machine slows while a running Codex answers in milliseconds: on the Mac mini's signed-in journey (2026-11-28) the `codex` script took 3.2 seconds to start Codex itself and a new app-server was still starting 7 seconds after it was run, the kit had stopped each at 5 seconds and recorded a Codex that never refused as one that had not trusted Hide's hooks, and the next start in the same pass took 70 ms (issue 3128).
That bound is one start's, `hide_ai::CODEX_START_TIMEOUT`: Hide AI's `initialize` to the same `codex app-server` reads it too, and so does each `codex features` or `codex app-server daemon version` run the kit makes (`codex_daemon`), since each is a start and its answer.
When Codex is there and the trust cannot be recorded, the Codex hook part reads Failed with one line, "Codex has not trusted Hide's hook yet. Review it in Codex." (the `codex_untrusted` cause; the kit's own sentence with the cause class stays in its report for the `hide` CLI), the cause class goes to the diagnostic log with the pass's record (`kit apply.completed` names each part's reason), Codex's own words go to the kit's standard error as `codex_trust_failed` (seen where the kit runs in a terminal, and in a device helper's log, but not from the packaged app's detached daemon), the other parts are installed as usual, and the next pass tries again.
`status` runs every few seconds while Settings is open and starts no process, so it repeats what the last pass in this process found, with the `codex_untrusted` cause that pass gave; a failure the operator fixed by approving the hook in Codex clears at the next pass or Reinstall, which Failed offers.
Check again on a machine whose last report holds that cause runs a pass instead of a read, so it clears there too (`Runtime::request_kit_check`), and a spawn of Codex onto that machine runs one before it starts anything ([delivery.md](../delivery.md)).
`hide-agent-hooks/tests/it/codex_trust.rs` runs the module against a stand-in app-server (`tests/fixtures/fake-codex.py`), and `hide-kit`'s `codex_trust_cases` runs the passes.
Codex's app-server interface is marked experimental; a method or field that changes ends as the Failed line above, and Codex shows its screen, never a wrong trust.
