# Hermes Agent: Hide's plugin

- Code: `hide-agent-hooks/src/hermes_plugin.rs`, `hide-agent-hooks/src/hermes_plugin/plugin.py`, `hide-agent-hooks/src/yaml_list.rs`, `hide-agent-hooks/src/plugin/helper.rs`, `hide-host/src/shared_process.rs`, `hide-session/src/usage/hermes.rs`, `hide-session/src/usage/kept.rs`
- Index: [agent-hooks.md](../agent-hooks.md)

Hermes Agent runs every conversation of an account in one background gateway, whichever terminal shows it, and its Python plugins run there too.
So Hide's plugin is one module for all of the account's panes, and each thing it does names the conversation it does it for.
Every fact here was measured on Hermes Agent 1.1.1 on macOS on 2026-12-26 unless it says otherwise.
Hide starts `hermes chat`, whatever `display.interface` says, since `hermes --tui` loads no plugin.

## What is written

- `$HERMES_HOME/plugins/hide/__init__.py`, the module, which needs nothing Hermes does not ship, and `plugin.yaml` beside it, the manifest Hermes loads it by.
  Both carry the owned script file's first line (`# hide-hermes-plugin@<version> sha256=<hash of the rest>`) and are written, judged and removed by the code Pi's and omp's extension is ([Pi and omp: Hide's extension](pi-omp.md)).
  A background process kept running through an update of Hide goes on with the plugin it loaded, which the helper still answers ([An agent kept open through an update](pi-omp.md#an-agent-kept-open-through-an-update)).
- One name, `hide`, in the `plugins.enabled` list of `$HERMES_HOME/config.yaml`, which is what turns a user's plugin on.
  A second installation of Hide has a folder and a name of its own (`hide-<mark>`), as it has a file of its own for every agent.

`config.yaml` is the operator's.
Hide edits it as lines of text (`yaml_list`): the name goes in as the last of the list and comes out alone, and every other byte, comment and order stays.
Where the file had no `enabled` list or no `plugins` section, the line Hide makes says so in a comment (`# added by Hide`), and only a line that says it goes with the name.
A section written in a way a line edit cannot follow (braces, an anchor, a list or an item over several lines, a key in quotes, a tab) is refused with its reason, and nothing is written.
A list the removal empties stays as `[]`, since Hermes reads a key with no value as never set.
The settings are read again right before they are replaced, and an edit made meanwhile stops the write; one saved in the instant between the two is lost, since nothing locks the file for both.
A link to them stays a link.
With no `config.yaml` the row reads not installed yet, as it does for an agent that never ran; Hide never makes the file.

Settings names the piece Plugin.
`hermes plugins disable hide` moves the name to `plugins.disabled`: the row reads edited, a pass leaves it, and Reinstall puts it back.
A switch-off takes the name out and then the two files; with an edited file both files stay and the name alone goes, so Hermes loads the plugin no more.
A name `hide` with none of Hide's files stays as well: it is another plugin's.

A running gateway reads its plugins once, when it starts, and an edit of the file reaches it at its next start.
The chat in a pane loads the plugin itself, so it asks the helper about a gateway older than the plugin's file, six seconds after the chat opened.
After an update of Hide that gateway still answers with the plugin before it, which asks for each conversation it opens; the helper keeps when one last did (`hermes-shared-process.heard` in the hooks' records), so nothing is said then.
Where none did since the gateway started, the hook's failure in Settings and `hide-agent-hooks doctor` names `hermes gateway restart`; it stands through other reports, whichever agent's, until a plugin asks from the gateway.
Hide never ends a gateway of the operator's, which may run other conversations and jobs.
A gateway ends itself when no conversation is open for a while, `hermes gateway restart` ends it at once, and Hermes's own `hermes plugins enable` or `disable` makes it read them again.
A switch-off reaches a running gateway at once: the module asks before each callback whether its own file and its helper are still there, and does nothing when either is gone.

## Which pane a conversation is in

The gateway's environment is that of the pane that started it first, and it is started through launchd, so it is a child of no pane.
Neither its variables nor its place under a shell says whose conversation a callback is about, and Hermes's own per-session variables (`client_env_passthrough`) keep the pane a conversation was made in after another pane resumed it.
The plugin uses neither: it takes every `HIDE_` variable of the gateway out, and gives its helper one word, the conversation's id (`HIDE_SESSION`).

Hide finds the pane (`hide-host/src/shared_process.rs`, the rule of [ADR 0009](../adr/0009-hided-websocket-boundary.md)): the caller must descend from the account's own gateway, and the pane is the one whose own chat last said that it shows that conversation.
Hermes loads the plugin in the chat's process too, and there it does this one thing (`say_what_it_shows`).
It names the conversation it opened with from Hermes's record of the terminal, the one `hermes -c` continues from, and only when that was written since the chat started.
On Windows a terminal has no name of its own and Hermes would keep no record, so a pane there has `TERM_SESSION_ID`, its own id; one opened before Hide gave it says nothing until its chat moves.
After `/new`, `/resume` and `/branch` the chat's process names the one it went to in `HERMES_SESSION_ID`, which the plugin looks at four times a second.
It tells Hide once for each, with the pane's own environment and that conversation's id, and again until Hide took it.
Hide keeps the word in a record of its own, so nothing of Hermes's is written; the pane's session is right by it before the conversation's next turn.
For at most a quarter of a second and that call after a move, Hide still takes the pane for the one it left.

A chat opened with a first prompt sends it before it has loaded the plugin, so a gateway that already runs, for another pane, has the prompt tenths of a second before the pane's word.
Hide then answers `opening` in place of no pane, while a Hermes that started in one of its panes within the last minute has said nothing yet (`Caller::Opening`), and the plugin asks for the same prompt again until the word is there, 6 seconds at most (`OPENING_WAIT`).
A chat outside Hide's panes waits for nothing unless such a pane opens at that very moment.
A gateway, a run for one question (`-z`, `--oneshot`, `-Q`, `--format`), a Hermes a conversation's own command started and a chat outside Hide's panes say nothing; a chat opened with a first prompt (`--query`) is an ordinary one.

Hermes promises a plugin neither its record's reader nor that variable.
When the reader is gone the chat says so once in Hermes's log and to Hide, which shows it in Settings and `doctor` as the hook's failure, and what the chat moves to is still told.
A chat that opened before Hide was turned on for Hermes never loads the plugin, so its pane is given nothing until it is opened again.
On a loaded machine Hermes can load the plugin in the chat well after the chat takes prompts (34 seconds, seen once): a prompt sent before that goes as typed once the wait is over, and the turn's first tool result, else the next prompt, brings the guidance and the letters that waited, so they are late and never lost.
A chat that ends or is killed says nothing; Hide sees that its program is no longer in front, so the word it left counts for nothing and the pane's row has no agent.
A conversation the chat runs itself, with no gateway, is the pane's by the chat's own place under the pane's shell, and nothing of the above is asked for it.

A conversation no pane shows gets nothing, and Hermes's log says once that Hide found no pane for it; it is asked again at its next event.
That holds for a conversation of Hermes outside Hide, one of the gateway's own (a chat platform, a scheduled job), one whose pane went on to another, one shown by `hermes --tui`, which loads no plugin, and one whose chat loaded none.
With `session.terminal_continue: false` Hermes keeps no record, so a chat says nothing until its first `/new`, `/resume` or `/branch`.
Its next prompt asks again, and a conversation of a terminal, whose chat may not have told Hide yet, at its turn's first guarded call or tool result, then once in 15 seconds at most, and at every call that would open a result; nothing else of it starts a program meanwhile.
A pane found that way has its guards from that call on, and the guidance its prompt went without with the next tool result.
The project guardrails and the guard of the Hide global instruction are the exception: they hold in every session, so they judge every conversation's tools.
What a model call spent is the other: it belongs to the account and is counted for every conversation ([What its model calls spent](#what-its-model-calls-spent)).

A conversation's own commands get the pane's `HIDE_PANE_ID` and the conversation's id (`register_session_env`), so a `hide` command the model runs speaks for the pane it is in, by the same proof.
What the gateway's environment has of the pane that started it, its installation and its credential among them, is taken out of them.
Hermes takes a variable's name from one plugin alone, so where two installations of Hide are on for one account the commands in the panes of the one whose plugin loaded second are judged by their folder.

## What each callback does

| Hermes calls | The helper is asked | What the conversation gets |
| --- | --- | --- |
| `on_session_open` | `start`, on a thread of the plugin's own, for a conversation of a terminal: half a second later and again a second and a half after that while no pane shows it | the guidance is read ahead; Hermes holds the first turn for this callback, so it never waits |
| `pre_llm_call` | `prompt`, and `turn` working | the guidance and the Memory index when its history holds none, the prompt's Memory cards, the waiting letters and the open questions, as one `<system-reminder>` beside the prompt |
| `pre_tool_call` for a tool the guards judge ([below](#the-tools-the-guards-judge)) | `tool`, only when a guard could refuse the call | the refusal of the [opener guard](guards.md#the-opener-guard), a [project guardrail](guards.md#project-guardrails) or the pane's plan, as the tool's result; a write's content is not sent, and a patch goes by the lines that name its files |
| `transform_tool_result` | `letters` | the letters due while it works, after the tool's own result |
| `pre_api_request`, `post_api_request` | `confirm` | nothing: letters are confirmed once the model answered a request that carried their text |
| `post_api_request`, `post_auxiliary_call` | `usage`, on a thread of the plugin's own | nothing: what the call spent is written down |
| `subagent_start`, `subagent_stop`, a subagent's `on_session_end` | `subagents` | nothing: how many of the pane's subagents run |
| `on_session_end` | `turn` done, or idle after an interruption | nothing |

- Hermes keeps what a prompt hook adds apart from the person's words, in the message as it was sent (`messages.api_content`), so the screen, the title and the next turn's prompt never show it.
  The session reader reads it as context the provider injected, where the Memory pass finds its receipt.
- A guard could refuse a call that names the Hide global instruction, any call while some project has a protection on, a write or a command while the pane's plan waits for review or a mission bounds it, by [the pane's plan record](guards.md#the-panes-plan-record) as it stands at that call, and a command that can hand a result to the system opener.
  Every other call, a text of code that names no global instruction among them, starts no program and costs Hermes 0.1 to 0.2 milliseconds, the module's own part of it 6 to 7 microseconds; one the helper judges costs about 27 milliseconds.
  In a pane each tool's result costs about 27 more for the letters that are due, and a prompt about 40; outside every pane a result costs nothing to speak of unless it asks again, and a prompt about 28 (measured on macOS on 2026-12-27, one chat at a time).
- The guidance and the Memory index are given while the conversation's history does not hold them, so a compaction that dropped them or a message taken back brings them again, and a plain next prompt, a resume in another pane or a gateway that started anew does not.
- A subagent is a conversation of its own that belongs to the pane of the one that asked for it: its tools are judged and its end is counted there, and it is given no letters.
  Work Hermes runs beside a turn (`fork_origin`) is given nothing.
- A bell rings at the empty prompt alone, which the screen read right before it tells by four marks together: the `❯`, an italic hint or nothing after it, the status line under it, and no panel's border above it.
  The model picker, the command palette, the list Esc Esc opens and the one of set-aside drafts take the keys while that prompt stays on show, and nothing in Hermes says so, so the plugin does not claim to (`tells_cover`); each lacks one of the four, and a letter waits for the next prompt under them.
  With the status line switched off (`display.status_bar`) or another prompt mark (a skin's `prompt_symbol`) no bell rings, and letters come with the next prompt.

## The tools the guards judge

The tools of Hermes 1.1.1 and of its own plugins; what being judged means and what no guard sees is [one rule for every agent](guards.md#what-the-guards-judge).

| Hermes's tool | Judged as |
| --- | --- |
| `terminal` | a shell command |
| `execute_code`, `browser_exec` | code run inline, `python3 -c <code>` |
| `process_manage`, its `write` and `submit` | the typed text as a shell command of its own, in the folder the session is in |
| `write_file`, `patch` | a write of the files it names |
| `text_to_speech` with an `output_path` | a write of that file |
| `read_file`; `vision_analyze` and `video_analyze` of a file | a read of that file |
| every other one (`HERMES_UNJUDGED`), other programs' windows and Hermes's board among them | not judged |

A text typed into a running program is read as a shell command whatever that program is, and one typed in pieces is judged piece by piece.

## What its model calls spent

Hermes's own database keeps one running total per session and model and no day, and Hide counts usage by day, so Hide writes each model call down as Hermes's hook tells it.
Usage is therefore counted from the day the plugin is on, and nothing before it, nor a call made while it was off, can be counted later.

- `post_api_request` comes once for each answered call of a turn, a subagent's and a branch's own among them; `post_auxiliary_call` for each answered attempt of a call beside it: a title, a compaction, an approval, a picture.
  On 2026-12-27 a fake model answered 11 calls and the hooks told 11 (two panes, a title each, a branch, `/compress`, and one question by `-z`).
- The helper (`usage`) writes one line a call to `~/.hide/usage/hermes/<days since 1970>-<number>.jsonl` on the machine Hermes runs on, and the usage ledger lists and reads those files as it does another agent's session files, on a connected device too ([usage readers](../ai-providers/usage.md#local-historical-usage-readers)).
  Hide need not be running: what was written while it was closed is counted when it is open again.
- A line is the ledger's normalized call and nothing else: its key, time, model, provider, tokens, conversation and working folder; no word of a conversation.
  Its folder is the one Hermes names for the conversation as the hook runs (`session_cwd`), which is how it is found for a project; a call with none, or with a path past 4 KiB, counts in the totals and in no project.
  A call Hermes makes in no turn, as `/compress` does, names no conversation and counts under `unnamed`; its folder is the one Hermes names then, the conversation's where it knows it and else the folder its terminal runs in.
- The key is made of the conversation, Hermes's id of the request and the moment it began, so a call counts once however often it is written: by a hook told twice, by two accounts or two installations of Hide, or again after a helper gave no answer.
  A branch or a resume holds an earlier conversation's messages and makes no call by that, so nothing of it is counted again.
- The files belong to the account, not to one Hide, and are written by whichever build a running gateway loaded.
  What a line says is a promise between builds: a field may be added that older lines read without; none is removed or changes its meaning, and the key is always made the same way.
  So files two versions of Hide write at once read alike, and a plugin an update found open is heard, whatever its version.
- It has no price: the hook gives none, and the public price table is read for one provider an agent, while Hermes goes through any, most often a router whose prices the table does not have.
  Hermes estimates a call's price for a plugin written with its SDK, and not for this kind; that estimate can ask the network and wait for it, so Hide does not take it from inside a turn.
  The line keeps the provider, so a price by it can be added later without another format.
- A call whose provider did not say the whole prompt (`prompt_reported` false, or no usage at all) is marked incomplete, never as zero; 0.23.4 has no such word, and there a call with no prompt tokens at all is.
  A cache counter unsaid beside a prompt that was said is zero, as for every agent: the whole is right, and most providers name no cache-write counter.
- A day's file goes on in another past 4 MiB, a file stays for 45 whole days, as long as the ledger still takes a call, and all of them take 64 MiB at most: past it whole files go, the oldest first, and one that cannot be removed then gives way to the next oldest and is tried again at the next write.
  A file that goes before its 45 days is recorded (cause `usage_capacity`), and calls in it are lost only if Hide had not read them by then.

Not counted, since no hook tells it: the one summary Hermes asks for after a turn reached its limit of steps, and a call that failed.

## When something fails

Hermes takes an exception in `pre_tool_call` for a refusal, and one that outlives 30 seconds for a refusal too, after which it refuses every tool of every conversation for a minute.
So nothing the module does raises, and each question has a limit of its own, far inside Hermes's: 1.85 seconds for a prompt, 2.5 for a tool, 1.5 for a result's letters, 8 for the guidance and 2 for a report, which runs on a thread of its own and is told again up to four times, after half a second to ten, unless a newer one of its kind took its place: a turn's end is told once, and a pane that missed it would read as at work until the next turn.
Past it the helper is killed and the turn goes on as if Hide were not there.
A helper that is missing, cannot run, crashed, exits with a failure, answers something else than an object or answers too much is the same: the tool runs, the prompt goes as typed, and the next question tells Hide how many were lost (cause `plugin` of the private delivery diagnostic).
At most 16 helpers run at once, for every conversation together; a question past that is dropped and counted as lost, and a tool call then runs without being judged.
The module keeps 256 conversations and as many of their subagents, 64 subagents and 16 unanswered hand-overs of one conversation, and the last 512 letters it had confirmed; past each the oldest goes, a conversation or a subagent at work last.
A model call to count waits in the module until the helper says it is written, at most 1,024 of them, and is told again after a quarter of a second, doubling to 15 seconds; one past the limit is lost and counted with the lost questions.
A process that ends gives the last of them one second, and one that is killed loses what it had not told yet.
A gateway that restarts between two turns starts the module anew: letters not confirmed are given again by Hide.
