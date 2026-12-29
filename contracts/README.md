# Snapshot types

`snapshot-types.schema.json` is the JSON Schema of the shell snapshot and of what the core answers a window about Hide Bot's threads, as serde writes them: a field that is always written is required, `null` included, and one that can be left out is optional and never `null`.
`hide-core/src/schema/snapshot.rs` is the writer, and its `snapshot_parts` lists the parts.
`web/scripts/gen-types.mjs` writes `web/src/generated/snapshot.ts` from it, and `web/src/snapshot.ts` exports those names beside the shapes the screen makes of them.
Never edit either file; after a change to a Rust type they reach, write both again, and commit them with it:

```sh
bash scripts/verify-cargo.sh nextest -p hide-core --lib --run-ignored only write_the_snapshot_types
pnpm --dir web gen:types
```

`the_committed_snapshot_types_are_what_the_core_writes` (hide-core) fails while the contract is not what the types say, and `web/scripts/gen-types.test.mjs` while the TypeScript is not what the contract says.
A merge conflict in either file is settled by writing both again, never by hand.

To add a part:

1. Derive `JsonSchema` on the Rust types the part serializes, with `schemars(rename = "...")` where the name the screen imports is another; two types of one name are refused.
   In hide-core write both under `cfg_attr(test, ...)`: only tests read them, and in every build they took a tenth of the crate's check.
   A type an answer of the `hide` command describes (`answer_schema`) and one of another crate, which `cfg(test)` does not reach, derive it plainly.
   A derive describes a derived `Serialize` only: a type that writes itself (`impl Serialize`) or a field with `serialize_with` needs its schema by hand, its own `JsonSchema` or `schemars(with = "...")`.
   An `Option` that can be left out uses `skip_serializing_if = "Option::is_none"` and no other rule, since the contract says it is never `null`.
   A field whose words the core decides is an enum, so the contract names them; a `String` is one the core passes on as it read it, from a store, a program or the screen, and the screen reads it as any text.
2. Name the part's outermost types in `snapshot_parts`, give a filled value of each in the part's file under `hide-core/src/schema/snapshot/written_parts/`, and write both files again.
   `every_value_is_what_the_contract_describes` in each file holds the contract to those values: a field that is written and not described, or described and not written, fails.
   `a_value_of_these_files_holds_every_type_of_the_contract` fails for a type no value holds.
   Every file has that test of its own, since CI repeats every test of the crate for a changed test file without one (`scripts/ci-repeat.py`, `rust_plan`).
3. Export the generated names from `web/src/snapshot.ts`; a type the screen needs beside them is made from them (`Pick`, `Omit`, `Extract`), never written again.
   What the shell sends (an event's payload) is no part of the snapshot: its type stands beside the code that sends it, in `web/src/actions.ts`.

A new part of the snapshot is described and generated from the start, in the change that adds it.
A web test that walks an enum's words reads them with `wireWords` (`web/test/wireWords.ts`); none keeps a list of its own.

Nothing checks a value that arrives: the screen's types are read by its compiler only, so a word a later core sends is not refused at runtime.

# Agent adapters

`agent-adapters.json` is the web projection of `hide-agent-adapter`'s static declarations: support order, canonical ids and aliases, labels, `agent_cli` names, Docs and Install links, logo ids and start/resume eligibility.
`web/src/agentAdapters.ts` is the shell's normalized reader; Settings, onboarding, desktop and phone pickers, resume requests and logo lookup derive their answers from it.
The Rust contract test compares the committed file with the current projection and checks its source links, logo manifest entries and support fixtures.
Do not maintain another web support table or edit this generated file by hand.
Build the exporter through the repository's verification entrypoint, then write its output:

```sh
bash scripts/verify-cargo.sh build -p hide-agent-adapter --example export_web_contract
target/debug/examples/export_web_contract > contracts/agent-adapters.json
```

# Agent journey

`agent-journey.json` is the agent journey's projection of the same declarations ([docs/VERIFICATION.md](../docs/VERIFICATION.md#agent-journey)): for each adapter its `agent_cli`, its own folder in its HOME (`home_folder`, and `windows_home_folder` on Windows, both always there, which the kit reads as the agent being set up), the flag that separates a spawn's first prompt, the model flag, the name a row shows for it while it has no task title (`untitled`), which journey cells it declares (`composer` for an agent whose adapter declares a composer, which the journey reads with `journey_composer`; `profile` for an agent a profile moves to an account of its own; one `scene_<name>` for each scene it has through a door the journey opens itself), all fourteen scenes of its declaration with their door and finding (`scenes`, [VERIFICATION.md](../docs/VERIFICATION.md#agent-scenes)), the variables a start with a profile sets to name its account (`account_vars`, which the journey's wrapper keeps as the start set them), how a letter reaches it (`letter`: `bell` wakes the pane, `next_prompt` rides the next prompt's hook, `tool` waits until the agent reads its inbox), how it wakes from sleep (`wake`: `pane` wakes the pane it sleeps in, `sleeping_session` reopens a closed session in a new pane), where the native title its `title` cell reads comes from (`title`: `automatic` when the agent titles its session itself, `{"named": "/name"}` when only the name the operator gives it with that command is one, as Pi's), the most model requests a signed-in CI run may make for it (`request_budget`, three per turn the declared cells start, four for Grok, whose CLI makes four for every turn), and the oldest CLI version Hide puts its hook, plugin or extension in place for (`minimum_version`, [agent-hooks.md](../docs/agent-hooks.md#the-oldest-version-of-each-agent)), which every pin in `agent-clis.json` must meet (`scripts/tests/test_agent_journey_contract.py`).
`scripts/agent_journey` reads only this file for what an agent supports, so a cell an adapter does not declare reads N/A rather than a failure.
The `fake_home` declaration also carries a private-HOME API-key route and auto-update disable policy with its source evidence, or a named exception.
These policies are for the keyless journey only and never authorize changing HOME for a real login.
The Rust contract test fails when the file differs from the current projection; regenerate it, never edit it:

```sh
bash scripts/verify-cargo.sh build -p hide-agent-adapter --example export_journey_contract
target/debug/examples/export_journey_contract > contracts/agent-journey.json
```

# Agent CLI pins

`agent-clis.json` is the one place a CI agent CLI version is written: for each agent, by its `agent_cli`, the version every CI lane installs, the installer (`npm` with its package, the vendor's own installer for Grok and Hermes, or the release files of omp, agy and Gajae-Code), for an npm package whose program is not its `.bin` shim the program's path in the package, and for an npm package that needs its install scripts why (`install_scripts`; every other package installs with `--ignore-scripts`).
`scripts/install-agent-clis.py` reads it to install each CLI on a runner and fails when a CLI answers another version, and the agent journey reads it to say in its report whether the CLI it measured answered that version, which fails its lane otherwise.
omp's and Gajae-Code's binaries are checked against their releases' own SHA-256 lists, and Grok's vendor installer publishes no checksum, so only the version it answers is checked.
agy's installer serves only its latest release, so agy's row also records, for each system CI installs it on (`darwin-arm64`, `linux-x64`, `windows-x64`), the `url` and `sha512` of that release's file from agy's manifest, and the install downloads that file and checks it; a test refuses a row without both for each system.
Hermes is installed by its own scripts, whose row records the commit of its release and the sha256 of `install.sh` and `install.ps1` there; the install checks the script, runs it at that commit in a home of its own, and asks the installed Hermes for every name Hide's plugin leans on (`scripts/agent_journey/hermes_words.py`), so a pin that renames a hook or adds a tool nobody decided on fails there.
Every file the install downloads - omp's, agy's and Gajae-Code's release files and Grok's and Hermes's installers - comes through one helper that runs curl to the file it is wanted at.
curl is what knows which failures are worth another ask: it asks again on a 408, a 429, a 5xx and a timeout, never on a 403 or a 404.
A body that ended short of its declared length (exit 18), an empty reply (52) and a reset mid-transfer (56) are not among those, so the helper asks again itself for those three exits; `--retry-all-errors` is not used, because it would also ask again on a 403, a 404 and a certificate that will answer the same way.
One deadline in Python bounds the whole download: no curl run starts without time left, each is given `--max-time` of the time left, and Python kills it at that same second.
`--retry-max-time` is not used, since curl's manual says a request started before it ends may run on past it.
A failed download ends the step with curl's exit code and its last error, and what the file must be is still checked in Python: a file that does not match its pin is refused there, since no retry can repair it.
Grok's installer is downloaded to a file and run from that file, so a failed download ends the step with the download's own error rather than as a missing program later.
The weekly `agent pins` job moves agy's row with the others, from the release the canary measured; by hand, copy agy's row from the table `python3 scripts/agent-cli-latest.py <out.json>` writes: it reads the same manifests the daily agent canary installs agy's latest release from.
Move a pin in a pull request: a change to this file or an installer plans the `agent CLIs` lane, which installs every pinned CLI on Linux and Windows, and a moved pin the `agent journey fake model` lane, which runs that agent's cells on all three systems; no workflow restates a version.
The daily agent canary measures each CLI's latest release in place of these pins and keeps the result in the "Agent CLI support record" issue ([VERIFICATION.md: The agent canary](../docs/VERIFICATION.md#the-agent-canary)); once a week the `agent pins` job (`.github/workflows/agent-pins.yml`) opens a pull request that moves each pin to the latest release that passed there on every system, and a pin also moves when a change needs it, such as the fix for a release the canary found failing.

# hide CLI contract

`hide-cli.json` is what `hide contract --json` exports: the commands other tools call (`hide agent`, `request`, `inbox`, `watch`), their options, and the JSON Schema of each answer ([docs/delivery.md](../docs/delivery.md#the-contract-a-calling-tool-checks)).
The build is the writer; `hided/src/cli_contract.rs`'s `the_committed_contract_is_the_exported_one` fails until this file matches what it exports.
A command marked `"hidden": true` is one the CLI admits but no person types, the `hide device` verbs one Hide runs on another machine's account while they pair or connect (`look-ssh`, `accept-ssh`, `projects-ssh`, `carry`); `hide device --help` does not list them and a calling tool does not offer them either.
Regenerate it after a change to those commands, and review the diff as the change callers see:

```sh
target/debug/hide contract --json | python3 -m json.tool > contracts/hide-cli.json
```

A merge of main into a branch merges this file command by command through a git merge driver a clone registers once; [docs/BUILD.md](../docs/BUILD.md#merging-contractshide-clijson) says how, and when it leaves a conflict.

# Device kits

`device-kits.json` names every platform a device kit is made for, and is the only place those platforms are named ([docs/BUILD.md](../docs/BUILD.md#device-helper-release-bundles)).
It gives the release manifest's format and name, the archive name, the four programs every kit carries, and for each platform its Rust target, the job that produces it, its program suffix, the executable header its programs must have and any runtime files beside them (`true` for an executable one); `refused` gives the reason a device of a platform Hide does not ship for is turned away.
It is written by hand, and its readers are the core, which compiles it in (`hide-node/src/ssh/kit/contract.rs`), and the packaging scripts (`desktop/scripts/device-helpers.mjs`), each with its own tests over it.
`scripts/check-device-kits-single-source.py` fails when a platform name appears anywhere else in that code.
A new platform is one entry here, a runner that builds it, and its row in [docs/INSTALL.md](../docs/INSTALL.md#what-each-system-supports); raising `format` makes every core of an earlier build refuse the new manifest by its number.

# Peer link

`peer-link.json` is what two machines that each run Hide say to each other on their one connection ([docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md#the-peer-connection)): the ALPN, the spelling of a key, the hello and the link versions this build speaks, every stream kind with its tag, its priority and whether it needs a grant, the close codes, the pairing, revoke and management messages, the messages of the two cores' own stream and the fields, kinds and limits of the work list a machine tells (`told`), the event a core hands another and the limits of the box that keeps it, the limits of a build a guest sends and the programs a host runs its node with, a guest node's launch contract (its arguments, its folder and socket names with the longest socket tail they make, its ready and idle lines and exit codes, how many guests a host has at work at once, and how a guest's installation is named in the host account's agent settings, where the guest's build writes its hook entries and the host's build takes them out), the tap's frames and its cap, and the list of panes a guest keeps.
`hide-peer-protocol` is the writer: `contract::shape` builds the file's content from the crate's own constants and types, and its test `the_committed_contract_is_what_the_code_speaks` fails until this file matches.
The crate also includes the file in its source, and a build that is not a release sends the file's hash in its hello, so two development builds of different contracts refuse each other instead of misreading one another.
A change to it is a change to what a peer of another build reads: add a field or a message type an older reader skips, and raise the link version (`hello::NEWEST_LINK`) for anything an older reader would misread.
Six fields of `told` the file lists as `{}` are carried whole in a shape of hide-core's: an agent row's `line` (`tally::phone::Line`), `turn` (`AgentTurnSnapshot`) and `ask` (`agent_state::turn::Ask`), a mission line's `mission` (`PhoneMission`), a thread line's `reply` (the `summary` and `preview` of `DeskThreadRow`) and an automation line's `run` (`PhoneRun`); a change to one of those types is a change to this wire too, which `PHONE_PROTOCOL` does not guard, and a reader of another build draws a row whose shape it cannot read as from a build that told none (`withoutToldShapes`, `web/src/guestWork.ts`).
`fixtures/peer-link/event-box.jsonl` is a guest node's box as recorded: its first line as this build writes one, its second with fields a later build of the same guest might add.
A `letter` event's body is the guest's own build's on both ends (`pane`, the `terminal` the node proved its sender in, and the `command`), so the peer contract names only the line around it.
The node's tests read it as the box an earlier node left (`hided/src/guest_node/event_box.rs`, `hided/tests/it/guest_node.rs`): every line goes to the guest's core as it was written, and this build's own line matches the first field for field, so the build before and the build after read the same box.
Add a line when a build starts writing a field; never change a recorded one.
Regenerate `peer-link.json` from that crate alone, so the keys come out in one order whatever else the build selects, and never edit it by hand:

```sh
bash scripts/verify-cargo.sh build -p hide-peer-protocol --example export_contract
target/debug/examples/export_contract > contracts/peer-link.json
```

# Notice surfaces

`notice-surfaces.json` is the notice table: every kind of item the operator can be shown (an agent's turn, a mission's ask, an automation stopped for a person, a Hide Bot thread's question, a paired machine's line, and the rest) against every surface that shows one (the sidebar's 내 차례 and 읽을 것, the task list, a row's mark, a bot's tile, the automation line's number, the Missions screen, the phone's lists and 알림 tab, a notice, the app's number, the device tile, the lists of a computer that opens this one, the desktop's screen mini, and Hide & Peek's desk Hide and its menu bar or tray face), and the cells where a surface does not show an item as its row says yet (`known_gaps`), each with its number on the notice map of 2026-12-05 and whether a list of the core's or a screen's own derivation decides it.
A kind its machine's tile counts and does not tell another computer says why (`kept_here`).
`hide-core/src/agent_state/notice_table.rs` is the writer: `row` is a `match` over the kinds, so a new kind does not compile until its row says where it shows, and `contract` builds this file, which its test `the_committed_contract_is_what_the_table_says` holds equal.
The core keeps one list of notice items that names each item's kind (`navigator.notices`, `hide-core/src/agent_state/notices.rs`), which the desktop's screens draw: the build refuses a kind without a row, and the core test refuses a new kind of own line (`OwnGroups`) without one; a new state of an existing list is held by review (`docs/CODE_REVIEW.md`, Fragmentation).
`hide-core/src/runtime/tests/notice_table.rs` checks the core's own lists against it, one fixture per kind, and `web/src/noticeSurfaces.test.ts` reads this file to check what the screens draw of that list; a known gap is held to what it shows today until it closes and is struck, and a gap not pinned in `notice_table.rs` fails, so the list only shrinks.
Regenerate it from that crate alone and never edit it by hand:

```sh
bash scripts/verify-cargo.sh build -p hide-core --example export_notice_surfaces
target/debug/examples/export_notice_surfaces > contracts/notice-surfaces.json
```

# App identity

`app-identity.json` states the Mac app's identity as macOS's consent knows it: its bundle identifier, the name a consent window shows, every `NS…UsageDescription` sentence of its `Info.plist`, and the code requirement its consent is kept under (the designated requirement of a program signed with the Developer ID certificate under that identifier).
`hide_kit::app_identity` compiles it into the programs, which write an identity file from it beside a core and a pane holder that run with no app above them ([docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md#the-platform-layer)).
`desktop/scripts/app-identity.mjs` reads it for the package: `package.mjs` takes the local network, microphone and speech recognition sentences from it, embeds the speech recognition sentence in `Contents/MacOS/hide-live-speech` as well as the app's `Info.plist`, signs `hided`, `hide-holder`, `hide-notification-status` and `hide-live-speech` under the identifier in a Developer ID build, and fails when the app it built says anything else or a program does not meet the requirement.
The usage sentences other than local network, microphone and speech recognition are Electron's own; the microphone's says why Hide listens (dictation) and that a program run in its terminals asks under the same permission, since hide.app is that program's responsible process; the speech recognition's says Hide uses on-device speech recognition to show live words while dictating or talking; `desktop/scripts/app-identity.test.mjs` compares the Electron-owned ones with the installed Electron on a Mac, so an Electron that changes them fails there, and the file is then edited by hand to say what the app says.

# Mission step card

`fixtures/mission-card.json` is the table of cases that holds the phone's copy of the desktop card's rules equal to the desktop's: a mission step (`node`) and the machine's profiles and model lists in, the worker row (`run`) and the steps bar (`step_bar`) the card draws out, and for a case with a plan's `gate` (`when`, `after`) the cells before its 👤 pin (`pin`), which the core decides (`gate_pin`) and both screens draw.
The core reads it in `a_steps_card_facts_are_the_ones_the_desktop_decides` (`hide-core/src/agent_state/tally/phone/missions.rs`), which builds the phone frame from each case, and the web shell in `web/src/missionCard.test.ts`, which runs the desktop's own `nodeRun` and `nodeSteps` on it; both compare with the same expected values, so a rule changed on one side fails the other's test.
Add a case when either side's rule gains a branch; the expected values are the card's, written by hand, never copied from either side's output.

# Answers to a session's questions

`fixtures/session-answer.json` holds the form a message that answers a session's questions by name takes ([Questions, A question still waiting](../docs/status-model/questions.md#a-question-still-waiting)): `written` is what the web types for each set of answers and how it is read back, and `read` is messages that came another way, with the answers they hold or none.
`web/src/deskQuote.test.ts` writes and reads the cases (`sessionAnswers`, `splitSessionAnswers`), and `hide-core/src/session_answer.rs` reads the questions they name (`named_questions`), so neither side moves the form alone.
Add a case when either side's rule gains a branch; the expected text is written by hand, never copied from either side's output.

# Changed rows

`fixtures/rest-patch.json` holds the core's writer of changed rows and the window's reader equal ([ADR 0009](../docs/adr/0009-hided-websocket-boundary.md), Changed rows): `states` is one chain of states, each a few random edits after the last (rows added, removed, moved and changed at every depth, fields that come and go, a list that loses its row ids), and `steps` is the patch from each to the next.
The core's `each_step_of_the_shared_states_is_the_one_the_file_names` (`hide-core/src/model/rest_patch_tests.rs`) writes each step again, and `web/src/restPatch.test.ts` lays the steps one after another and compares with each whole state.
Add a state when either side's rule gains a branch, and write the steps again, never by hand:

```sh
bash scripts/verify-cargo.sh build -p hide-core --example export_rest_patch_steps
target/debug/examples/export_rest_patch_steps contracts/fixtures/rest-patch.json > /tmp/steps.json && mv /tmp/steps.json contracts/fixtures/rest-patch.json
```

# Outside reads

`outside-reads.json` is the most of an outside file one read asks for, of hided's own reader (`hided/src/outside_files.rs`) or of a desktop window (`max_read_bytes`): the window refuses a larger ask (`desktop/src/main/browserCdp.ts` reads the file), and hided never asks more (`MAX_EXTERNAL_READ_BYTES` in `hided/src/browser_control.rs`, which its test holds equal to the file, with every caller's ask inside it).
Another computer's screen reads an outside page's files and an outside image, PDF or text file up to it ([docs/browser-displays/other-computer.md](../docs/browser-displays/other-computer.md#a-page-in-another-computers-screen), Its outside files); the phone asks less.

# Outside judgement

`outside-kinds.json` is the one table of what an outside file's name and size decide: the extensions that are an image, a video, audio or an installer, and the largest file any viewer opens.
Both judges read it, the desktop window (`desktop/src/main/externalFiles.ts`) and hided (`hided/src/outside_files.rs`), and neither keeps a list of its own; the HTML extensions are the ones every page has (`HTML_EXTENSIONS` in `web/src/address.ts` and `hide_platform::path`), which each side's test holds equal to the table's.
`outside-judgement.json` is the table of cases that holds the rest of the two judgements equal: where an agent's first open of a file goes, as a file or as its page, or why it is refused (`opens`), names that are in no list and open as text (`text_extensions`), and whether a file granted in a viewer still opens in it (`cases`), by its name and its first bytes.
The desktop window judges a file it grants or wakes (`externalRoute` and `agentOpen`, `desktop/src/main/externalFiles.test.ts`), and hided judges one it grants with no window open and every read it makes for a phone or another computer's screen (`viewer_of` and `judge_first`, `hided/src/outside_files.rs`); each test runs every case, so a rule changed on one side fails the other's.
Add a case when either side's rule gains a branch.

# Bot answer style

`bot-answer-style.json` is the default every bot answers by, to which its operator's own words are added and win where they differ, one sentence an entry, the same sentences in each interface language ([docs/ui-behavior/hide-bot/bots-and-notices.md](../docs/ui-behavior/hide-bot/bots-and-notices.md#the-bot-settings)).
`hide-desk` compiles the English into what every bot is told, and the bot settings show the operator's language under `기본 스타일 보기` (`web/src/i18n/resources/deskBots.ts`), so the two never say different things.
It is written by hand: change a sentence in every language together; `web/src/components/desk/bot-settings.test.tsx` refuses a language with another number of sentences.
A changed English sentence is told once to every open bot session with its next message.

# Local network hosts

`local-network-hosts.json` is the table of cases that holds two judges of a host equal: which hosts are this machine's or a private network's (`local`) and which are the internet's (`public`), each spelled as in an address.
The desktop decides by it what a page may reach (`isLocalNetworkHost`, `web/src/loopbackHost.ts`), and hided which page a phone is offered to open itself (`opens_on_the_internet`, `hided/src/mobile/public_page.rs`, which also refuses a tailnet's name); each side's test runs every case.
Add a case when either side's rule gains a branch.
