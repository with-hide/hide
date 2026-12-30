# OpenCode: Hide's plugin

- Code: `hide-agent-hooks/src/opencode_plugin.rs`, `hide-agent-hooks/src/opencode_plugin/server.js`, `hide-agent-hooks/src/opencode_plugin/tui.js`, `hide-agent-hooks/src/plugin/guard_look.js`, `hide-agent-hooks/src/plugin/helper_call.js`, `hide-host/src/shared_process.rs`, `scripts/agent_journey/opencode_words.py`
- Index: [agent-hooks.md](../agent-hooks.md)

OpenCode 2 runs every conversation of an account in one background server, whichever terminal shows it, and loads a plugin in two halves: `server.js` in that server, once for each project folder, and `tui.js` in every terminal.
The server half has the variables of the pane that started the server first, which say nothing of a conversation; the terminal half always has its own pane's.
Hide supports OpenCode 2 from 2.1.0 on and no OpenCode 1 ([ADR 0076](../adr/0076-opencode-2-alone.md)).
Every fact here was measured on OpenCode 2.6.7 on macOS on 2026-12-28 unless it says otherwise.

## What is written

- `$XDG_CONFIG_HOME/opencode/plugins/hide/server.js` and `tui.js` (`~/.config` on every system).
  OpenCode loads the folder unasked, so nothing goes into a settings file of the operator's.
  Both carry the owned script file's first line (`// hide-opencode-2-plugin@<version> sha256=<hash of the rest>`) and are written, judged and removed by the code Pi's and omp's extension is ([Pi and omp: Hide's extension](pi-omp.md)); `tui.js` takes the helper and all it shares from `server.js`.
  A second installation of Hide has a folder of its own (`hide-<mark>`).
- With no `~/.config/opencode` the row reads not installed yet, as it does for an agent that never ran; Hide never makes that folder.
- What a build before 1.3.0 wrote for OpenCode (`hide.js` and `hide-opencode/`) would run beside these, so writing this plugin takes it out (`Plugin::replaces`): while it is there the row reads Outdated and a pass puts these in its place; an edit in it reads as an edit of this plugin does, and Reinstall answers it.
  The operator's own plugins stay.

OpenCode loads a changed file again within 4 seconds, in open terminals too, so an update of Hide and a switch-off reach a running OpenCode without a restart.

## Which pane a conversation is in

The rule is the one every agent with a shared process has (`hide-host/src/shared_process.rs`, [ADR 0009](../adr/0009-hided-websocket-boundary.md)): the server half asks its helper for a conversation (`HIDE_SESSION`), the caller must descend from the account's own server, which names itself in `$XDG_STATE_HOME/opencode/service.json`, and the pane is the one whose own terminal last said that it shows that conversation.

- The terminal half looks ten times a second at the conversation on the screen (`api.ui.router`), a subagent's taken as the one that started it, and says each one it comes to: by `/new`, a tab, `/fork`, `/sessions` or a start with `--session`.
  It says it until Hide took it, at once and then after half a second doubling to 15 seconds.
- **A conversation no pane shows is no pane's.**
  It gets the project's guardrails and the guard of the Hide global instruction, and nothing else; nothing is told of it, and its commands name no pane.
  That holds for `opencode run`, an automation, a conversation in a terminal outside Hide and one every pane has left.
  OpenCode's start screen shows none, so a pane there stays with the conversation it showed last, until the next prompt makes another.
- **Of two panes that show one conversation, the one that came to it last speaks for it**: its letters and its name for the `hide` commands, also for a prompt typed in the other.
  OpenCode does the same with the variables it hands a command, and nothing says which terminal a prompt was typed in.
  Both panes read as at work while it works, since each shows it.
- The first prompt of a new conversation can reach the server before Hide took the pane's word.
  So the terminal half tells the server half at once, on OpenCode's plugin calls (`hide.shows`), that its pane is coming to a conversation, with the guidance it read when the terminal opened, and again once Hide took it; the prompt's hook waits for that, inside its own limit.
  Past that limit, on a machine too loaded for Hide to answer, the prompt still carries the guidance; its letters come with the first tool's result, and the Memory index with the next prompt.
  The server half keeps the terminals that show a conversation, each with its pane, its guidance and whether Hide took its word, and reads who speaks, whether one is on its way and whose guidance holds from them alone.
  Hide can know the pane before the server half heard its terminal, as on a server that just started: the prompt then waits for the terminal's guidance too, once.
  What a terminal said ends as it leaves, for another conversation or as it quits, so a pane that only passed over one on its way through the tabs leaves nothing there and no prompt waits for it.
  One that was killed says nothing (two ctrl+c, `/exit` and a closed pane's hangup do): a word still on its way serves one prompt, and Hide's answer that no pane shows the conversation ends the rest.
  Where two panes show one, the guidance is the pane's that Hide names.
  A conversation that moved to another folder is another server half's, which the terminal tells the same at its next look; its calls come with the new folder.
  A terminal no server half answers says its word again after 0.2 seconds, doubling to 15.
  A conversation nothing was said of waits 0.3 seconds, once, and only in a server a pane's terminal ever spoke to; a machine whose OpenCode runs outside Hide waits for nothing.
  Ten panes started one after another with `--prompt=` beside an open one each had their guidance in the first request, with the real daemon.

The commands a conversation runs, a subagent's too, get the pane that shows it and its name (`HIDE_PANE_ID`, `HIDE_SESSION`), so a `hide` in them is proved by the same rule.
OpenCode's shell hook does not say whose command it starts, so the server half remembers each call from the hook before it, by its command line; the same line of two conversations at once is told apart by the variables the terminal left, and where they do not tell, the command names no pane.
A command the person types with `!` keeps the terminal's own variables, and proves its pane only where the server runs under it.
The server's own `HIDE_` variables are taken out of its process, so nothing it starts for no terminal carries the first pane's.

## A start with a model, and a fork

OpenCode 2 takes a model and an effort neither on its command line nor in a variable of its own, so a start with either is the terminal half's to make.
The definition file says so in place of an option: `[launch] model = ["HIDE_OPENCODE_MODEL={}"]`, and the same for the effort.
The start line then goes through `hide agent exec`, as a profile's does, which hands the two variables to OpenCode's process alone: no shell, no history and no later `opencode` in the pane has them ([ARCHITECTURE.md, Starting an agent with a profile](../ARCHITECTURE.md#starting-an-agent-with-a-profile)).
The terminal half takes them out of its environment as it loads, and the server half out of the server's and out of every command's, since OpenCode keeps the variables a terminal started with for its conversations.

- **OpenCode shows nothing and sends nothing before each plugin is set up** ("Loading plugins…", 2.1.0 and 2.6.7), so in that time the terminal half makes the conversation with the model and the effort, goes to it, and sends the start's first prompt itself.
  No prompt can reach another model first, however slow the machine.
- That prompt is not on the command line, where OpenCode would send it a second time, to its default model: it keeps one from there until its start screen first shows, which in such a pane is the person's first `/new` (2.6.7, 2026-12-29).
  `[launch] prompt_file` names the variable that hands the terminal half the private file the first prompt is in, and the file goes as it is read.
- With no first prompt the pane opens on an empty conversation that already names the model under its prompt; closed unused, it stays in OpenCode's list.
- An effort alone goes with OpenCode's default model, which a server that just started learns within a second.
- **No first prompt goes before the server read the folder's settings**, with no model chosen either: until every plugin is set up OpenCode offers the models of any provider whose key is in the environment, and sent a start line's prompt to one of those (2.6.7, a Windows runner, 2026-12-29; every time beside a plugin that took 1.5 s).
  The terminal half waits while the server's list of plugins is empty, for 20 seconds at most.
- A model or an effort OpenCode does not have is said by the pane, at once under the prompt (`nope (unavailable)`) and as the first turn's error (`Model unavailable: …`, `Variant unavailable for …`), and nothing goes to another model.
  A name with no provider, or a server that does not answer for 20 seconds, ends the program with the reason in the pane, and nothing was sent.
- A prompt sent this way is words: one that begins with `/` is no command, as it is when the start names no model.
- A resume hands nothing over, and a fork hands over only the conversation: OpenCode keeps the model and the effort with it.
- A start with a model or an effort, and a fork, is refused where the plugin is not in place, by the codes a spawn without its hook has (`runtime::start_hook`), since it would run on another model or open an empty conversation and say nothing.

A fork goes the same way: `[launch] fork = ["HIDE_OPENCODE_FORK={session}"]`, and in that same moment before the first screen the terminal half copies the whole conversation (`session.fork`) and opens the pane on the copy.
Nothing is typed, the pane never shows the original, and the original is not written to, also while it works: a fork made then holds the words so far and not the answer under way (2.6.7, 2026-12-28).
OpenCode's own `/fork` opens a list and waits for a second choice, so it is not used.

## What each half does

| Half | OpenCode calls | The helper is asked | What comes of it |
| --- | --- | --- | --- |
| server | the session's `prompt` hook, for a person's own conversation | `prompt` | the guidance and the Memory index while the conversation holds none, the prompt's Memory cards and the letters due, as one `<system-reminder>` in a message of its own ahead of the prompt (`session.synthetic`), which the screen does not draw |
| server | `execute.before`, for a tool the guards judge, from inside `execute` too | `tool`, only when a guard could refuse the call | the refusal, thrown, whose words the model reads |
| server | `execute.after` of a completed call the model made | `letters` | the letters due while it works, after the tool's own result |
| server | the events `session.inbox.delivered`, `session.tool.success` | `confirm` | letters are confirmed once OpenCode stored the message, or the result with Hide's text still in it |
| server | the shell's `create.before` | nothing | the command's variables, above |
| terminal | the screen comes to a conversation | `session` | the pane's session, before its first turn |
| terminal | the conversation's state | `turn` | at work, done, idle after an interruption, or waiting for the person |
| terminal | its subagents' states | `subagents` | how many run, each with its agent and its task |

- OpenCode keeps Hide's message as a `synthetic` one with no source, which the session reader reads as context the provider injected, where the Memory pass finds its receipt.
- The guidance and the index are given while the conversation's own messages do not hold them, so a compaction brings them again, and a plain next prompt and a server that started anew do not.
  A resume or a fork in another pane does not either while that pane's guidance is the same text; a pane in another checkout, whose guidance names that one, gives its own.
- A script's inner call (`execute`) carries no letter: its result goes to the script, and the script's own result carries it.
- The terminal half reads the state OpenCode holds now rather than adding events up, so what was missed while a server started again is told at the next look.
  It also looks at each start and end of a turn it hears of, since a turn that fails at once is over before the next look.
  A turn that stopped with no word of its end counts as going on for 2 seconds, since a server that starts again takes an unfinished turn up by itself.

### What covers the prompt

Sixteen windows of OpenCode leave the empty prompt on the screen unchanged under them and take its keys, so no read of the screen can tell a letter's bell to stay out.
The terminal half tells them (`tells_cover`), as a waiting turn, at rest: the prompt is free only while OpenCode's input mode is `base`, no key waits for its second, and the element with the focus has text of its own (`plainText`) that is empty.
It asks for that text and never for a class name, which differs from build to build.

- A draft is on the screen to read, so it is no cover, and neither is the list under a `/` or `@` being typed; a draft of blanks alone, which the screen does not show, is one.
- A question and a permission OpenCode asks, a subagent's too, are a waiting turn at any time, until each is answered or withdrawn.
- Shell mode (`!` on an empty prompt) looks free to the plugin and says `Shell` on the screen, so the read of the screen finds no prompt there (`Region::Bar`, `elsewhere`).
- An editor the person opened with `/editor` or `ctrl+x e` takes the whole terminal and OpenCode says nothing of it: the prompt is not on the screen, so none is found.
- `ctrl+x` waits up to 2 seconds for its second key, and OpenCode names it as pending for as long.
- Where OpenCode does not say one of these, the plugin claims nothing (`tells_cover` false), and letters come with the next prompt instead of a bell.

## The tools the guards judge

The tools of OpenCode 2.6.7, and `handoff` of 2.7.0; what being judged means and what no guard sees is [one rule for every agent](guards.md#what-the-guards-judge).

| OpenCode's tool | Judged as |
| --- | --- |
| `shell` | a shell command, in its `workdir` below the conversation's folder |
| `write`, `edit`, `patch` | a write of the files it names |
| `opencode_worktree_remove` | a change to the files of the worktree's folder, which go with it: another agent's checkout is refused by Guard working folders, and any by Guard files, which cannot see what is in it |
| `read` | a read of that file |
| `execute` | not judged itself: its JavaScript reaches a file or a program only through the other tools, and each call it makes is judged as one |
| `subagent`, `opencode_session_create`, `_prompt`, `_interrupt`, `_move` | not judged: they start, prompt, stop or move a conversation, whose own calls are judged in the folder it runs in |
| `handoff` | not judged: from a `/btw` side thread, the only place it works, it queues a message for the main conversation once the person allows it, and what the main conversation then does is judged (2.7.0's source, 2026-12-30) |
| `automation_*` | not judged: a prompt kept for later runs in the same server, and its calls are judged then; no pane shows it, so a pane's plan does not hold for it |
| `opencode_worktree_create` | not judged: it makes a new folder and changes no file, as `git worktree add` does |
| every other one (`OPENCODE_UNJUDGED`) | not judged |

`scripts/agent_journey/opencode_words.py` asks an installed OpenCode for its tools, with a plugin of its own in a server of its own, and its program for the names both halves lean on; `scripts/install-agent-clis.py` fails the install with a tool nobody decided on.

## When something fails

OpenCode gives a prompt back unsent when a prompt's hook throws, hands the model the error of a tool's hook in place of the result, and waits for a hook as long as it takes.
So nothing throws but a refusal, and each question has the limit every script of Hide's keeps (`hide_agent_hooks::plugin::BUDGETS`): 1.85 seconds for a prompt, 2.5 for a tool, 1.5 for a result's letters, 8 for the guidance and 2 for a report.
Past it the helper is ended and the turn goes on as if Hide were not there.

- A helper that is missing, cannot run, crashed, hangs, exits with a failure or answers something else than an object, or too much, is the same: the prompt goes as typed and the tool runs, and the next question tells Hide how many were lost (cause `plugin` of the private delivery diagnostic).
- A report no helper answered is told again up to four times, after half a second to ten, unless a newer one of its kind took its place, by Hermes's rule; a newer one does not wait for it.
- With Hide closed, or too slow to answer, a prompt waits once, for at most about a second, for the pane's word to be heard, and goes with the guidance alone; the pane goes on saying its word until Hide takes it.
- A server that ends takes its half along: the next one finds the conversation's messages holding the guidance, the terminal half says its pane again as soon as the server is up, and letters not confirmed are given again by Hide.
- A hook, an event or a call OpenCode no longer has costs what leaned on it and nothing else.
- At most 16 helpers run at once in each half, and a question past them goes unasked and is counted as lost; the server half keeps 256 conversations, 16 terminals of each, 256 calls and the last 512 letters each had confirmed, and past each the oldest goes, one with letters on their way last.

`hide-agent-hooks/tests/it/opencode_plugin.rs` runs both halves in Node on a stand-in for the server and its terminals (`tests/opencode-plugin/`), each failure above among them, and once on macOS, Linux and Windows with the real helper.

## When OpenCode's new screen becomes the default

OpenCode ships previews of another terminal program for the same server and database (`opencode-native`, 0.1.0-preview.10 of 2026-12-26), which its own page says does not ship yet.
Measured on macOS on 2026-12-28 with a probe of the terminal half in two panes; what has to change here before Hide starts it:

| What Hide leans on | There | What to do |
| --- | --- | --- |
| The terminal half has its pane's variables (`HIDE_PANE_ID`) | no: it runs in a program beside the screen that is given a fixed list, and only names that begin with `OPENCODE_` pass | hand the pane's id over under such a name beside `HIDE_PANE_ID`, and read either in `managed` (`tui.js`) |
| The three variables of a start reach the terminal half | unmeasured, and `HIDE_` names do not pass | give them a name that passes in `[launch]`, and see that the server and the commands still have none |
| OpenCode sends nothing before the plugin is set up | unmeasured | measure it again: without it a first prompt can go to another model |
| `api.keymap.mode`, `pending` and the focused element say what covers the prompt | no: the mode stayed `base` with the model list open, and the focused element is always empty | the terminal half then reads the prompt as covered, so no bell rings and letters come with the next prompt: a loss, no fault. It needs another way to know |
| The screen's prompt (`┃`, `╹`, `Shell`) and the rules of its definition file | unmeasured | capture the fourteen scenes and the six composer steps again |
| `session.fork` in the terminal half's setup | unmeasured | run the journey's `fork` cell on it |
| A plugin in the person's own folder loads unasked | yes; one inside a project asks the person first | nothing |
| The server half, the database, the state words (OSC 7501) | the same | nothing |

Until then a pane that runs it shows OpenCode's own state words and no conversation, guidance or letters ([What each system supports](../install/systems.md)).
