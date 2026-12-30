# Gajae-Code: Hide's extension

- Code: `hide-agent-hooks/src/pi_extension.rs`, `hide-agent-hooks/src/pi_extension/gjc_host.js`, `hide-session/src/gjc.rs`, `hide-agent-adapter/agents/gjc.toml`
- Index: [agent-hooks.md](../agent-hooks.md)

## Gajae-Code: Hide's extension

Gajae-Code ([`gjc`](https://github.com/Yeachan-Heo/gajae-code)) descends from omp and loads an extension of the same shape, so Hide writes it the [Pi and omp extension](pi-omp.md#pi-and-omp-hides-extension) as `~/.gjc/agent/extensions/hide.ts`; that guide says what the extension does, and this one only what differs.
Every fact here was measured on gjc 0.24.1 on macOS on 2026-12-29, in an empty home against a scripted model, unless a sentence says otherwise.

The two hosts' files are the ones they were: what differs for gjc stands in placeholders of the shared source (`pi_extension.rs`) and in `pi_extension/gjc_host.js`, which gives the shared source each context, event and call in omp's words.
The file has a version of its own, starting at 1.

## What gjc does otherwise

- **Who asks.** A context has no `mode` and no `agent`: `ctx.hasUI` is true only in gjc's own terminal screen, and `ctx.sessionMetadata.kind` is `sub` in a subagent, with its id (`0-Alpha`) and its agent.
- **Subagents.** They run in the pane's process, but each loads the extension's module anew, so what the sessions share is kept on the process (`globalThis`), not in the module.
  gjc has no `before_subagent_spawn`: a subagent counts from its `session_start` to its `session_shutdown`.
- **A conversation that changes in the pane.** `/new` and `/resume` say so by `session_switch`, `/fork` by `session_branch`.
  `/clear` keeps the session and empties what the model knows (`session_context_clear`), so the guidance and Memory's index are given again with the next prompt.
  `move_session` and `/move` put the session's file into another folder and say nothing: the first message after it does, and Hide is told the new file.
  Hide proves a session by the folder its pane started in, so a moved one keeps its state and loses its title and Sleep ([systems.md](../install/systems.md)).
- **A turn's end.** `agent_end` ends it, as in omp, and gjc sends no `agent_settled`. A run the provider refused or failed ends, after gjc's own retries, with `stopReason` `error` and the provider's words in its last answer's `errorMessage`, which the extension tells as why the turn stopped; one Escape stopped ends `aborted` and rests without being announced (0.24.1, a scripted model answering 429 and 500, macOS, 2026-12-30: `tests/fixtures/pi-extension/gjc-0.24.1-stops.json`).
  One with `stopReason` `maintenance` is gjc making room in the context, and the same run goes on; a run that failed first says `agent_failed` alone.
- **Questions.** gjc says nothing when a dialog opens.
  Its `ask` tool's question is read from the session file, where the call stands open until it is answered, and from the screen; an extension's dialog is seen on the screen alone, in the prompt's place.
- **Approvals.** gjc asks before no tool call, so there is none to report and no full-access option.
- **The start text again.** A resumed or forked session is given the guidance and Memory's index with its next prompt, as Pi's and omp's are and Claude Code's by its `SessionStart`: they may have changed, and the copy in its history may be compacted away.
  `/fork` in the pane is such a start with no new process, so the model can see both the inherited copy and the new one.
- **Its shells** carry `GJCCODE=1`, by which an agent started there is known not to be the pane's own; they carry `CLAUDECODE=1` too.
  The helper itself reads it (`pane::stands_outside_in_a_gjc_shell`), so a Pi, an omp, a Claude Code or a Codex started there with an older script of Hide's reports nothing, takes no letter and gets no context, and is still guarded.
  gjc's own extension stands back the same way in Claude Code's and Codex's shells; Pi and omp do not yet.
- **A helper that fails.** One that cannot be run, crashes, hangs, exits with a failure or answers no JSON leaves gjc as it was: the prompt goes as typed and each tool runs, after a hang once its budget is over (0.24.1 with one helper of each of the five kinds, macOS, 2026-12-29).
- **Whose folder.** Pi, omp and gjc each load the `hide.ts` of their account's folder, so a folder is one agent's: a profile on another's is refused with its owner's name (`hide_kit::targets`, `script_owners`), and a script that finds itself in another agent only guards.
- **Its background process.** A `gjc sdk broker-internal` process starts with the first `gjc` of an account and ends by itself some time after the last (`sdk.brokerAbandonedGraceMs`); it runs no extension, and each pane's conversation runs in that pane's own process.
- **ACP.** `gjc --mode acp` hands each session to a process of its own that descends from neither the pane nor the seat and has none of its variables, so the extension there takes the session for no pane's and no bot's: it keeps the project's protections and gives neither guidance nor Memory.
  A Hide Bot on gjc answers so ([systems.md](../install/systems.md)).

- **Skills.** Its prompt lists none: the model finds a skill of `~/.gjc/agent/skills` by the `skill_discovery` tool and reads it by `skill`, and both gave it Hide's.
- **An older phone app.** The phone's own tests of release 1.4.3 (tag `v1.4.3`, eight files that name an agent) were run with `gjc` in place of `codex`: 171 of 178 pass (2026-12-29).
  The seven others look for Codex's name where the app writes the word it does not know as it came, or are the bot screen on an agent outside its six, which the computer never sends that app ([systems.md](../install/systems.md)).
  Whether an older app is still in use, and the app itself on a phone, were not looked at; closes with the same run at the tag of the oldest app the stores still count.
- **A question of several answers** is marked `multi` in the `ask` call, and a choice then only toggles.
  The answer stands in the call's result (`selectedOptions`, `customInput`, and `results` for several questions), which the conversation shows under the question; one gjc took by itself at the end of its time (`ask.timeout`) reads as not answered, but among several questions gjc does not mark it, so there it reads as chosen.

### The tools the guards judge

The built-in tools of gjc 0.24.1; what being judged means and what no guard sees is [one rule for every agent](guards.md#what-the-guards-judge).

| Tool | Judged as |
| --- | --- |
| `bash`, `monitor` (its command), `bisect` (the command it runs at each commit) | a shell command |
| `python`, the cells of `eval` | code run inline, by its language's `python3 -c` or `node -e`: one question for each language, however many cells |
| `edit`, `write`, `vim` | a write of the files it names, a patch's new name among them |
| `ast_edit`; `lsp` where it renames, applies a code action or sends a request of its own | as omp's |
| `read` | a read of the file gjc opens: without the lines asked for (`.env:1-50`, `:raw`), and behind an `@` or a `file:` address (`guardrails/gjc_path.rs`) |
| `generate_image` | a read of the pictures it starts from; what it makes goes to a temporary folder |
| the others (`GJC_UNJUDGED`) | not judged; `github` can push, `ssh` runs a command on another machine, and `recipe` and `debug` run a project's own program |

## Its sessions

`hide-session/src/gjc.rs` reads them; the records are Pi's, and three things are gjc's own.

- The folder of a checkout's sessions is `v2-` and a digest of the checkout's path, not the path.
  On Windows gjc takes the path by its volume's name (`hide_platform::fs::identity::volume_path`), read from its source and not yet measured there.
- A title given later stands in a `header_patch` record; the header is not written over.
- gjc puts a new file in the old one's place with each record it adds, so every reader knows the file by its header rather than by the filesystem's name for it (`Store::replaces_file`).
  A reader's place carries a digest of the 4 KiB before it and the file's length (`source::window::Witness`), made of what the step read anyway and counted in its allowance, so a file written anew under the same header is read from its start; a change of older bytes alone is not seen.
  A file that ends before the place has changed too, whether it was found shorter or cut after its length was looked at, and is never one that cannot be read: a conversation open on it starts over from its newest page (`thread_cursor_stale`), on the computer and on the phone.

A conversation is not carried to another profile of gjc (`hide agent switch`): its definition leaves out `[session] carries`, since whether gjc opens one that was put into another account's folder was not measured, while Pi's and omp's were; it closes when a conversation copied alone is resumed in a second account.
Its definition states no `[account.new]` either, since what gjc shows in a folder nobody signed in to was not measured: an account of gjc is added by naming its folder, not from the `새로 로그인` tile.

A session is written by one process at a time.
`--resume` of a session open elsewhere asks whether to fork it, or ends in a pane too narrow for the question; `--fork` works beside the open source, and a `--resume` right after its process ended opens it.

## Its first start

In an account that never ran gjc a start without a first prompt asks for a language and then offers its onboarding, which `Later` brings back at every start; the screen rules of `gjc.toml` read both as waiting for the operator.
A start that carries its first prompt is asked neither.

gjc also looks for the sign-ins of other agents at its first start, Claude Code's keychain entry on macOS among them, and offers to import what it finds.
A check runs it with that declined (`credential-auto-import-state.json`, `scripts/agent_journey/fake_lane.py`).

Hide reads no list of gjc's models, as for every agent Hide AI does not run (`models_not_read_by_hide_ai` in `hide agent catalog`), so a mission's plan names one itself: `gjc --list-models` prints them.
A start with a model name gjc does not know says so (`Warning: Model "…" not found`), opens its model picker, and drops the first prompt.
