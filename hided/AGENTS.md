# Command line conventions

This file covers the `hide` command under `hided/src/`: its words, shape, options and help (`cli.rs`, the `*_cli.rs` modules, `cli_contract.rs`, `guide.rs`), and the retired-words table every reader of a `hide` command shares (`hide-shell/src/retired.rs`).
Read [hide-core/AGENTS.md](../hide-core/AGENTS.md), Runtime Architecture, for architecture and [docs/delivery.md](../docs/delivery.md#the-contract-a-calling-tool-checks) for the contract a calling tool checks.
Do not copy those contracts here.

## One name per thing

- Before adding a word, look for the thing in the table below and in [docs/LOCALIZATION.md](../docs/LOCALIZATION.md#glossary); a second name for a thing that has one is a review finding.
- A new thing adds its row here in the same pull request.
- This table rules command words and options; what the command line prints follows it.
  An answer field, a refusal code or a variable moves only in a release that changes the contract's format, never before it, and only at the command line's edge (`cli_answer.rs`), whose one table renames the core's old words as they are printed and writes the contract's `renamed` section: format 2 moved `machine` to `device_id` and `access_*` to `bot_*` there, while the core, the screen and the link between two Hides keep the old words.

| Thing | Word | Not, for a new command or option |
| --- | --- | --- |
| A machine that runs panes | topic `device`, option `--device <device id>`, printed as `device_id` | `--machine`, retired on every command that took it; `device accept-ssh --device` is the asking machine's id, a key another Hide sends |
| What a Hide app that once ran on a machine left on its account | topic `device leftover` (`show`, `remove`), its `<device>` left out for the machine that runs Hide | `device remove`, which forgets the device; topic `app`, which is another program's window |
| The position returned for the next search page | `--cursor <cursor>` on `thread search` | `--after`, which names an item on a thread read |
| Direct talk with Hide Bot or a connection made in a bot overview | topic `bot` (`hide bot list\|send\|reply\|read` and the connection's own `join\|status\|leave`), variable `HIDE_BOT` | `access` and `HIDE_ACCESS` still work. The old `bot request` prints guidance. `connection` is no topic. |
| A program name shown beside the operator on a local post or reply | `--from <name>` on `bot send` and `bot reply`, with the same naming rules as a new bot connection | `--name`. On `session read`, `--from` is a position and keeps its existing type. |
| Moving an agent to another profile of its agent, its conversation with it | `hide agent switch <id> --profile <name>`, verb `switch`, as `device switch` moves a device to another connection | `move`, which moves a View; `wake`: any letter but a `progress` wakes a sleeping agent |
| An agent family | `--kind <kind>` | `--agent`, retired on `skill` and `mcp` `on`/`off` |
| The operator's sidebar group a new agent's tab goes in, by its name | `--group <name>` on `agent spawn`, made when missing | `--tab-group`; `--beside`, which gives the agent no tab of its own |
| The text an agent starts with | `--brief <text>` | `--task`, retired on `automation add` and `edit` |
| A text given in a file, for the option that takes it on the line | that option with `-file`: `--brief-file <path>`, `--body-file <path>` on `letter send` and `reply` | `--file`, which names a plan document or a file a post carries; standard input, which Windows PowerShell 5.1 hands on without its Korean |
| A message one agent sends another, kept with its answer | topic `letter` (`hide letter send\|reply\|show\|cancel\|ack`) | `request`, which names a letter's kind (`--kind request`) and the verb of `device request` and `bot request`; the topic word `request` is the letters' retired spelling |
| The checkout a pane works in | topic `checkout` (`show`, `purpose`, `remove`) | `workspace`, the engine's word, which only a program's own command keeps (`workspace bootstrap`) |
| The project a command works in | `--repo <path>`, cleared by `--no-repo` | `--folder` and `--own-folder`, retired on `automation add` and `edit` |
| An answer a command offers the operator to pick (`mission decide`, `thread ask`) | `--option <answer>`, given once per answer | `--choice` |
| A plan document given on the command line | `--inline <plan>` | `--json <plan>`, retired on `mission plan` and `task set` |
| A session's own plan and its steps | topic `task`, `node`, option `--plan-node` | a second topic for it; the glossary's `task` is the sidebar's unit of work, and this topic keeps the word it has |
| The operator's own to-do on the task board | topic `todo` (`hide todo list\|show\|add\|edit\|start\|stop\|tell\|criterion\|done\|reopen`, `stop` taking an open one back from its agent, which goes on as its own, and `reopen` opening an ended one), its id as `list` prints it (`shop:L-3`, `own:L-3`); the words for one run alone are `--brief`, where it is `--repo` or `--no-repo` | `task`, which is an agent's own plan; `issue`, which reports a bug in Hide |
| A Hide Bot conversation or work thread | topic `thread` (`hide thread list\|search\|read\|open\|stop\|ask\|answer\|call`), its number bare or as `#12`; an outside connection reads the same with `hide bot list <bot>` and `hide bot read`, the one core command under each side's topic, with the same answer (PRD external-connections D-20, B32) | `thread` for an agent's session or its record, which is `session` |
| A Hide Bot bot, whose room a post goes to | option `--bot <id\|name>` on `thread search`, `automation add`, `edit` and `bot request`, cleared on an automation by `--no-bot`, and the subject `<bot>` of `bot list` and `bot send`, its id or name as `hide bot list` lists them | a second option word for the same Hide Bot bot |
| A question whose turn finished nothing, so what the bot writes beside its card is no result | `--no-result` on `thread ask`, a switch of a work thread's | `--only`, `--quiet` |
| The operator's own words passed to a question another thread asks them | `hide thread answer <#thread:item>`, verb `answer`, the question by the name Hide gave the bot with the operator's message; the words are never an option, since Hide reads them from that message; `hide thread ask` takes the same name in place of a question for one of the bot's own that already asks it, with `--thread <n>`, elsewhere the thread a new question stands in, for the thread whose result asks the same, and no other option | `reply`, which writes words of the caller's own; `send` and `call` |
| One bot waking another with a message in a thread, counted in that thread's talk (PRD bot-to-bot-talk) | `hide thread call <bot> --body <text> --intent <key>`, verb `call`, the bot by its id as `hide bot list` lists it, one of another device with that device's `--device <device id>`; `--thread <n>` the thread a room conversation speaks in, `--expect <line>` what ends the talk (`받으면 끝`) | `--until`, which is an automation's last day on `automation add` and `edit`; `send` or `reply`, which post a message no bot is woken by |
| The bots at work, whose agents work on in their rooms when the daemon ends (ADR 0073) | option `--bots` on `stop`, which ends them too | `--all`; `room`, which is a bot's conversation on every screen |
| Another desktop app window read or acted on through Hide's desktop host | topic `app` (`hide app read\|fill\|click\|scroll\|type\|press\|submit`, `screenshot` for a picture of the window, and `note` for a line about how the app works), options `--app <name>` and `--window <id>`; a place in that picture is `click --xy <x> <y> --screenshot <id>`, the word `browser click` uses for a place, and what the press is for is `--why <words>` | `browser`, which drives Hide's own browser Views; `act` as a topic |

## Shape

- A command is `hide <topic> <verb> [<subject>] [options]`: the topic is a noun and the verb comes second (`agent profile` and `device leftover` are topics inside a topic, `SUBTOPICS` in `cli_contract.rs`).
  A bare top-level word is for a person at a terminal (`status`, `stop`, `version`, `ps`, `guide`).
- Every new top-level word hides a folder of the same name from `hide <path>`, so add one only for a new topic, and say it in the pull request.
- A verb comes from the verb registry `VERBS` in `cli_contract.rs`, one line of meaning each.
  Reach first for `list`, `show`, `add`, `edit`, `remove` and the pairs `start`/`stop`, `pause`/`resume`, `on`/`off`, `join`/`leave`; a new command that changes a thing's fields is `edit`, and `update` fetches a newer version of it.
  A new verb adds its line to the registry, with what none of the existing ones says.
- An option is never a verb for a new command: `ask-human --clear` predates the rule, and `inbox --ack` is retired for `inbox ack`.
  `--clear` unsets what the command sets, and `--no-<option>` unsets one field.
- A command lives under the topic of the thing it changes, and its code in that topic's module; `hide agent read` in the pane module is the shape to avoid.

## Options

- An option name takes one value type across the contract table.
  The exceptions are a list in the test (`VALUE_TYPE_EXCEPTIONS`), each with its reason; a new exception needs a reason a reviewer accepts, and an exception that no longer differs is taken out.
- `--json` prints the answer as JSON and means nothing else on a new command; the plan document of `mission plan` and `task set` is `--inline`.
  Those two keep `--json <plan>` as the retired option with its `json` value, and take a bare `--json` as the switch every other command has (format 2): the contract lists both under the one name, and a reader takes the entry whose `value` matches what it types.
- `--intent <key>` is the retry key: the same key converges on the first result.
- The table says each form a parser reads, and grows by the least that says a new one: an option whose value is more than one word gives its count (`several("--xy", Number, 2)`); an option that stands for a positional argument conflicts with it by the argument's name (`hide browser click <display> (@ref | --text <label> | --xy <x> <y>)`); a value that may start with `--` is a `Word`, and free text to the end of the line is `Words` (`hide memory add <text>`); a command whose `--` ends its own options has the rest `Rest::Arguments` (`hide browser type <display> -- --x`).
- An option a command no longer takes, and that became no other option, is a row of `REMOVED` in `cli_contract.rs` with the refusal that says how to run the command without it (`--beside` on `file open`, `diff open` and `browser open`); the contract does not list it.
- A spelling a parser took by accident still runs: the table lists it as exactly what was taken and the usage leaves it out, with its reason in the usage test's `UNTAUGHT` (`--verify 300` on `browser`'s commands that read a page, `KEPT_VERIFY`).
- A new command that answers data takes `--json`; one that always prints JSON takes it too and changes nothing.
  Many existing commands that always print JSON (`inbox`, `letter send`, `task show`, `mission list`) do not take it, and `admit` refuses it there.

## Help

- `hide --help` (also `hide help` and `hide -h`) is one screen of 80 columns and 40 lines: the topics by group, each on one row with what it is for, and no command's syntax but `hide [open] [<path>]`.
  Every topic a person or an agent types is on it once, as a row or, for `open` and `guide`, in its first or last lines (`Shown::Around`); a hook's and the host's own commands are not topics, and a topic left off it says why (`Shown::Off`).
- `TOPICS` in `cli_contract.rs` names the topics whose every command, argument and option is in the contract table, which `admit` reads before the topic's parser: every topic an agent or a calling tool types, `browser`, `file`, `diff`, `view`, `links`, `session` and `memory` among them (`checkout` only for `purpose` and `remove`); the words a person types at a terminal and the hooks' and the host's own commands stay outside it.
- `TOPICS` in `cli.rs` is the one list of topics: the first screen, `hide <topic> --help`, `hide help <topic>` and the guide's test of what an agent is taught all read it, so a new topic, or a change of the screen's wording or grouping, is an edit of that list.
- A topic's help is its own: `hide <topic> --help` prints that topic's commands and no other topic's, and a wrong command prints its reason, then that topic's usage.
- `--help` is a topic's commands and its `help` verb is its guide: `hide mission --help` lists the mission commands and ends with the line naming `hide mission help`; only `hide agent spawn --help` prints a guide.
  `hide mission help` gives the role and stage index, `hide mission help <topic>` one part and `hide mission help all` the full guide. Keep the index and the compiled topics in `src/mission_help.rs` together.
- `hide help <topic> …` is read as `hide <topic> … --help` by the same parser, so the two print the same text; a retired topic word prints the help of the topic it is now, and a word that names no topic is refused with `hide --help`.
- Usage text and the contract table hold each other: every command and option of the table is in its topic's `--help`, and every `hide` line and `--option` in a usage is in the table.
  A test fails either way, so change both in the same commit.
- `hide <topic> <verb> --help` prints the usage of the parser that reads the command (`command_usage` in `cli.rs`), which for `agent profile` is not the `agent` topic's own.
- The site's CLI reference reads the topics and their groups from the first screen (a topic its last lines name, `guide`, joins the last group) and each topic's commands from its `--help` (`scripts/docs/cli-reference.mjs`), so a command added to a topic's help needs its note in `site/src/data/cli-notes.json`.

## Commands a program calls

- The verbs one Hide runs on another machine's account are marked hidden in the contract (`BETWEEN_HIDES`) and not printed by `hide device --help`.
- A command a program calls that the usage leaves out is listed, with its caller, in the usage test's `PROGRAM_ONLY`.
- Before adding one, look for a caller of the ones that exist; a command nothing calls is deleted, not kept.

## Renaming

- A renamed command or option keeps its old spelling for good.
  No runtime notice is printed and no removal date is set: session files, an operator's edited skill and their own notes keep the old spelling past any build.
- The old spelling goes in the retired-words table (`hide-shell/src/retired.rs`), keyed by command (a row names the words a command starts with, from its topic, and the longest row wins), with an option's arity and whether it is renamed only when a value follows.
  Write a row per command that moved (`workspace info` to `checkout show`) and a kept row for a longer spelling that stays, never a topic's row for a topic whose commands did not all move.
  A retired option never stays a current option of its command, unless the retired spelling is the one with a value and the current one the switch of the same name (`--json <plan>` beside a bare `--json` on `mission plan` and `task set`): the contract keeps it as the retired option with the value type it had.
  `hided`'s parser, `hide-session`'s thread reader and `hide-desk`'s step reader all read a command line through `hide_shell::retired::current`, and none keeps its own copy.
- The contract only grows: the retired command stays an entry marked with the command it is now (`retired_for`), a retired option stays in its command's options, and a retired topic's envelope key stays, because a calling tool looks them up by the word it types and refuses a build where they are gone (`docs/delivery.md`).
  The following exceptions preserve the spelling callers already use.
  Format 2 dropped the unreleased `retired_words` row for `workspace info --hook` and changed `bot list` and `access list` to list bots, moving the old connection list to `bot status --all`.
  `bot.modes` retains the values an earlier build could return and `bot.current_modes` lists the kinds that can be joined now.
  `bot request` and `access request` still take `--name` and `--no-wait`, but the name is optional and the successful answer is now guidance only.
  Keep both entries, both mode switches and the older refusal codes even though neither command makes a request.
  `cli_contract.rs` writes those entries from the table, each right after the command it is now, and the table's rows as `retired_words`, so a rename changes no entry by hand.
  An argument's name or a value's type does not change outside a release that changes the contract's format.
- A retired (command, word) is never used again for something else.
- Text that must keep the spelling of its day (an earlier build's skill stub in `RETIRED_SKILLS`, which a kit pass recognises byte for byte) sits between `retired-spellings: kept from here: <why>` and `retired-spellings: kept to here`, and only that region is left out of the retired-spelling check.
- A printed name (a refusal code, an answer field or name, a variable) is renamed by a row of the edge table in `cli_answer.rs`, never at its source, so what the core and an older Hide write prints in the new spelling too.
  The contract table in `cli_contract.rs` writes a command's refusals and answer names in the core's words, and the contract prints them through the same edge table, so the two cannot name different spellings.
- The same pull request changes what teaches the word: the guide, the help texts, the skill stubs and their versions, the session-start note, Desk's instructions, the core's `next_action` texts and answer values that are commands, `site/src/data/cli-notes.json`, and the documents that name it.

## What fails when this drifts

| Rule | Check |
| --- | --- |
| An old spelling reads as the command it is now, in the parser and in both readers; a retired (command, word) is not used by a current command | `each_retired_spelling_parses_as_the_command_it_is_now` (`cli_contract.rs`), `a_retired_spelling_is_read_as_the_command_it_is_now` (`hide-session/src/thread/hide_call.rs`), `a_retired_spelling_counts_as_the_command_it_is_now` (`hide-desk/src/permission/tests.rs`) |
| A retired command keeps its contract entry and its envelope | `a_retired_command_keeps_its_entry_and_its_envelope` |
| Every old code, field and answer name prints in its new spelling, a field only at its command's listed paths, each listed path is in the answer it names, and the contract names only printed spellings, written from the edge table | the tests of `cli_answer.rs`, `the_contract_names_only_what_the_command_line_prints`, `each_command_renames_exactly_the_paths_its_answer_has`; for a mission's and an automation's answers, the real answers in `web/e2e/mission-letters.spec.ts` and `hided/tests/it/automations.rs` |
| One value type per option name | `an_option_name_takes_one_value_type_across_the_table` |
| Every verb has its line | `every_verb_of_the_table_is_in_the_registry` |
| Usage and table agree both ways | `the_usage_and_the_table_name_the_same_commands_and_options` |
| The first screen is the topics by group on one screen, a topic's help is its own, `hide help <topic>` is the same text, and every topic of the table is in `TOPICS` | `the_first_screen_is_the_topics_by_group_on_one_screen`, `a_topics_help_names_only_its_own_commands`, `hide_help_topic_is_the_topics_help` (`cli.rs`), `every_topic_of_the_table_is_a_help_topic` (`cli_contract.rs`) |
| Every form of `browser`, `file`, `diff`, `view`, `links`, `session` and `memory` parses to what it did before the table admitted them | `each_form_of_the_seven_topics_parses_as_it_did` (`cli_forms_tests.rs`) |
| What an agent is taught names contract commands and no retired spelling | `every_contract_command_an_agent_is_taught_is_in_the_contract` (`guide.rs`) |
| No retired spelling in any other tracked text file: the core's texts, the other crates, `docs/`, `site/`, `web/src`, the root documents, `.claude/skills`, the scripts | `python3 scripts/check-retired-spellings.py` |

## Before a pull request

- `contracts/hide-cli.json` is regenerated, and its diff only adds, but for the printed names a release that changes the format renames, which are exactly its `renamed` section's.
- A new word has its row in "One name per thing", a new verb its line in the registry.
