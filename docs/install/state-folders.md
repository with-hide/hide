# Hide state folder layout

- Code: `hide-kit/src/layout.rs`, `hide-kit/src/holders.rs`, `hided/src/attachments.rs`, `hide-agent-hooks/`, `hide-core/src/latest_file.rs`, `hide-core/src/stored_state_tests.rs`
- Index: [INSTALL.md](../INSTALL.md)

## Where Hide keeps its files

Everything Hide owns on a machine is under `~/.hide`:

| Folder | What it holds |
| --- | --- |
| `~/.hide/state` | The daemon's state: registered projects, screen layout, labels, phone pairing, the retired session search index (`session-search.sqlite3`, read only for each project's record retention and never written), the link record (`links.sqlite3`), the delivery ledger of letters, watches, agent registrations and spawns (`delivery.sqlite3`; `delivery-ledger.json` beside it is where builds before it kept the ledger, read once by the first start that imports it and never written by this build or a later one, so an older build started on the folder still reads it, [delivery.md](../delivery.md#persistence-clocks-and-limits)), Project Memory (`project-memory.sqlite3`, which only the core opens; the agent hooks ask the core for it), the Hide global instruction every session in a Hide pane receives at its start (`global-instruction.md`, at most 4 KiB, which you may edit; a file over that or not UTF-8 is given to no session), this machine's agent profiles, which its node keeps and never a secret (`agent-profiles.json`, [ARCHITECTURE.md](../ARCHITECTURE.md#the-nodes-profile-file)), what the node last measured of each repository's worktrees (`worktree-facts/`), Desk's conversation, choices and settings, its process's working folder and its Codex folder, whose sign-in is a link to yours (`desk/`), the core's own engine's saved session and the record of moving or importing this machine's Herdr session into it (`engine/session.json`, `engine/herdr-import.json`), and the same for each dialed device with the save its node read while its move waits for the next start (`engine/devices/<device>/`, `herdr-save.json`), the rooms that keep a Hide Bot's agent through a restart, each one's record, log and, only while its turn is under way, what was said in it (`bot-rooms/`, [0073](../adr/0073-bot-room.md)), logs (`HIDE_STATE_DIR` or a set `XDG_STATE_HOME` choose another folder) |
| `~/.hide/kit` | The kit record and one-release retirement receipt |
| `~/.hide/store` | The skills and MCP servers you added in Settings: each one's files, its switches and version, an MCP server's keys in an owner-only `keys.json` beside it and the owner-only `keys.secret` that keys the record's fingerprints of them, the last twenty you deleted, and fetches and pastes in progress; made the first time you add one ([ARCHITECTURE.md](../ARCHITECTURE.md#the-store-of-skills-and-mcp-items)) |
| `~/.hide/accounts` | The accounts `계정 추가` made by an agent's own sign-in, one folder each under the agent (`claude-code/`, `codex/`): the agent's sign-in, settings and conversations there, as its own folder in your home holds them. Hide removes one only while no profile was ever named for it |
| `~/.hide/agent-hooks` | The hook helper's per-pane counters, each with the hook version, agent and session that wrote it (hided reads them to put a pane's tokens back after a restart), the turn its last report said, the last report, the hooks' refusal log (`spawn-guard.log`, capped, one older copy) and the lock beside it, and the project guardrails' policy (`guardrails.json`), which the core writes for this machine and the hooks read. A daemon started with a state folder of its own, as a QA candidate is, keeps the counters, the reports and the log in that folder's `agent-hooks` instead, beside the state its own daemon reads, while the policy stays here ([agent-hooks.md](../agent-hooks.md#where-the-hooks-keep-their-records)) |
| `~/.hide/usage` | The model calls Hide writes down itself, for an agent whose own records hold no day (`hermes/`): each call's time, model, tokens, conversation id and folder and none of its words, for 45 days and at most 64 MiB, which the usage ledger of every Hide on the account reads ([hermes.md](../agent-hooks/hermes.md#what-its-model-calls-spent)) |
| `~/.hide/host-helper` | On a device: the `hided` builds that serve it as a node, and `current`, which leads to the build that serves now (a link on macOS and Linux, a folder of that build's `hide` and `hide-agent-hooks` on Windows). Once another computer took the device over as a server of its own, the builds placed for that computer's node: each folder carries the programs a node runs with, `hide` among them, and its `.build` lists its files, so one missing a file is placed again on that computer's next connection, and neither the build `current` leads to nor one a process on this computer runs is removed ([0043](../adr/0043-guest-node-on-the-host.md#a-guests-build-on-the-host)) |
| `~/.hide/desk-adapters` | Desk's ACP adapters, one folder per agent, version and pinned lock (`claude-0.99.1-<digest>`); one no build used for a week goes, once the one in use is as old ([Desk's agents](first-launch.md#desks-agents)) |
| `~/.hide/ai` | Hide AI's folder for agy: `antigravity-read-only`, the tool-free folder a request runs in, and `antigravity-logs`, the logs of the last agy children of each kind Hide started ([AI_PROVIDERS.md](../AI_PROVIDERS.md#antigravity)) |
| `~/.hide/cache/voice-models` | The speech model dictation uses (`ggml-large-v3-turbo-q5_0.bin`, about 550 MB), downloaded the first time a window asks for it and used only once its SHA-256 matched; while it downloads, the part that arrived (`.part`), which the next download resumes, and the lock that keeps one download at a time. Delete the folder to take the model back; the next dictation asks for it again. No recording is ever written here or anywhere ([0069](../adr/0069-dictation-on-this-machine.md#the-model)) |
| `~/.hide/shell-integration` | The zsh and bash startup files a tab Hide makes for an agent starts its shell with, which read your own startup files and then mark the first prompt; one folder per build, another build's removed once unused for an hour |

Files dropped, pasted or picked into a window's terminal or composer are staged in `~/.hide/state/attachments`, which `hided` empties at each start and keeps under 512 files and 256 MiB.
On Windows a name another system gave a file is stored with each character Windows refuses in its full-width form (`a:b?.png` as `a：b？.png`), and a conversation read again after a reload shows that spelling (`hide_platform::path::storable_name`).
The files of a message to Desk's agent are moved on send to `~/.hide/state/desk-attachments`, so the stored message's paths outlive a restart; `hided` keeps the newest 64 files and 256 MiB there, removing the oldest first but never a file a waiting message or the reply under way still names, and refuses a message those alone leave no room for; a message sent again whose file is gone stays in the conversation, unsent, with a line saying so (`hide_kit::layout::desk_attachments`, `hided/src/attachments.rs`).
The files of words waiting in a pane's line for its agent to rest are moved to `~/.hide/state/input-attachments`, and the lines themselves are kept in `~/.hide/state/input-queue.json`, so both outlive a restart; `hided` keeps that folder under 512 files and 256 MiB, removing the oldest first but never a file a waiting line names, and refuses a new waiting line's files when only those remain.

Missions are kept in `~/.hide/state/missions/<id>.json`, one schema-5 mission per file, beside `missions/index.json` with the next id and the metadata the list needs (`hide_kit::layout`).
Their histories belong to the same book, in `missions/events/<id>.json`.
The pictures of mission nodes' pages are in `~/.hide/state/page-stills/<name>.jpg`, one JPEG per picture a node's link keeps, at most 200 together; hided deletes any file there that no link keeps and no mission file on disk still names (`hide_kit::layout::page_stills_dir`, [missions.md](../ui-behavior/missions.md#the-mission-screen), Node pictures).
The first migration copies legacy `mission-events/` histories before installing the index, preserving the old directory for a downgrade.
After the index exists, the new build never reads or sweeps the legacy histories; later downgraded-build writes stay isolated there.
On the first launch without an index, the current `missions.json` is read, all mission files are written, then the index is installed last; a partial failure leaves the old file read as before on the next launch.
The old file stays byte-for-byte as it was and is never written again by the new store.
A downgrade reads that migration snapshot and sees none of the later missions; on upgrading again the index remains authoritative, so missions created or changed by the downgraded build in `missions.json` are not imported.
Keep the old file if a downgrade may be needed; removing the index alone is not a way to combine the two histories.
The older `missions.v1.json`, `missions.v2.json` and `missions.v3.json` copies retain their existing schema-conversion role.
A mission node of kind `research` or `verify`, from a build before general nodes, reads as a general node with that preset and is written so at its mission's next save; the schema stays 4, so there is no copy for it.
A build before general nodes cannot read a mission file holding one: it leaves the file as it is and does not show that mission, which the newer build reads again with every change; it reads a start gate on a code node as a gate at the node's end (with-hide/hide-private `docs/missions.md`, Finish lines).
A phone app built before general nodes draws a research or verify step as before, and a working general step with the deploy preset or none as `Code`, since the frame keeps the old kind names only for research and verify.
A mission made in a project that is a plain folder, not a Git repository, writes `plain_folder`, which a build before it drops; once its plan holds general nodes, that build cannot read its file at all, as above.
A spawn that started an agent in such a folder keeps `folder` on its record in the delivery ledger and repeats the folder as its branch, so a build before folder spawns still reads the whole ledger; it never starts that record again.

A saved file a start cannot use (damaged, written by a newer build, or locked by another program) is never saved over:

- A damaged or newer file that stands alone (`core-state.json`, `automations.json`, `desk/desk.json`, a mission's history, the bot connections and `input-queue.json`) is moved beside itself as `<name>.unreadable-<time>`, and that part of Hide starts empty (`latest_file::read_or_set_aside`).
- One that only could not be opened (locked, or no permission) may be whole, so it stays in its place and the next start reads it, as does one that could not be moved.
  Until then nothing is saved over it, so what changes in that part meanwhile lasts only as long as the run; automations take no change.
  On Windows a file another program holds is tried again for up to a second first (`hide_platform::fs::atomic::open_when_free`).
  A locked `core-state.json` or `engine/session.json` stops the daemon's start instead, and the app names the file; for a connected device's saved panes only that device's connection is refused.
- A folder with an index (`missions/`, and `desk/threads/` with `desk/bots.json`) stays as it is and is not written in that run, since a new index would drop what the folder still holds.
  A bot list that cannot be read closes the threads with it, whose lines name its bots.
  A conversation whose own file is gone gets a card back for each question that still waits on its line, however many (`ThreadLine::earlier_asks`, `ThreadLine::settle_ask`); an older Hide keeps the newest of several and closes the rest.
- The pairing records (`peers/grants.json`, `peers/known.json`) refuse to open, so nothing connects on them and nothing is saved over them.

The daemon's log names the file and where the original is.
A `core-state.json` that was set aside is also told once, by a notice in the window that opens on that start, and automations say it on their own screen.
To go back to one, stop Hide and put it in place of the file with its old name; one a newer build wrote needs that build.
A file saved whole is replaced in one step, so a full disk or a stop in the middle of a save leaves the last one as it was; what could not be saved is saved with the next change, and every file but `core-state.json` is tried once more as Hide stops.
Lists Hide makes again by itself (pull requests, agents' commands, which panes held a draft) are simply made again.

Every folder Hide makes there is private to your account (0700; on Windows an access list naming only your account, which owns the folder also when Hide ran as administrator).
When a build has product statistics configured, the state folder also holds `product-analytics-id`, a private random installation UUID unrelated to account or hardware identity.
Settings > Privacy turns usage statistics off; [product usage statistics](../ARCHITECTURE.md#product-usage-statistics) lists the exact fields sent to PostHog US and the shutdown boundary.
Creating `~/.hide/product-analytics-disabled` before startup prevents the external worker from starting, independently of the saved setting; test fixtures use the same disable-only switch.
The daemon makes its state folder private each time it starts: a folder of your account that an earlier build left open, as a device's helper left `~/.hide/state` at 0755, is closed and the log records `state.made_private`; a state folder that is a link or belongs to another account is refused, no daemon starts on it, and `hide connect` answers `start_failed` naming the folder.
On Windows a state folder that Hide 1.5.6 or earlier made while it ran as administrator is refused to a Hide that does not, `made_as_administrator`, with the command that gives it back ([Troubleshooting](update-uninstall.md#the-window-shows-a-connection-failure-instead-of-the-app)).

Outside it stay only what another program reads at a place it chose: each agent's hook entry, extension and skill stub ([agent-hooks.md](../agent-hooks.md#what-is-written-and-where)), the `hide` link in `~/.local/bin` (on Windows `hide.exe` and its `hide.shim`), and on Windows the Start menu entry and notification registration.
macOS's own places (`~/Library/Application Support/hide-desktop`, `~/Library/Application Support/hide` with the AI settings), are not moved.

A build from before this layout kept the same files in `~/.local/state/hide`, `~/.local/share/hide`; the retired coordination folders are handled by the stage above.
The first launch of a newer app moves them once:

- the state folder is renamed to `~/.hide/state` as a whole after the daemon running from it is stopped; a `~/.hide/state` that already exists is used, the old folder is left untouched, and the daemon's log records `state.legacy_left` with both paths;
- `~/.local/state/hide-plugin-upgrade`, `~/.local/share/hide/agent-context-labels`, and then `~/.local/share/hide` if it is empty, are removed; `~/.local/state` and `~/.local/share` stay.

A build that names this machine by its own id rather than `local` converts the state folder once, when its daemon first starts (see [ARCHITECTURE.md](../ARCHITECTURE.md#the-cores-node-id)).
The files it rewrites are copied first to `~/.hide/state/node-migration-backup/<time>/`, the Project Memory among them, except the session search index, which is rebuilt from the session files; `~/.hide/state/node.json` records the machine the folder belongs to.
A start that rewrites nothing copies nothing, and the folder keeps the three newest backups, the oldest removed first.
An older app started on a converted folder reads this Mac's projects as another device's; to go back, stop the daemon and copy the backup's files over the converted ones.
A state folder whose `node.json` names another machine is not started, nor is one with a store that cannot be converted: the daemon stops, the app's window names the file, and the log records the reason with both machines.
A Mac whose machine id changed (a new Mac set up from this one, or a reinstall that changes it) reads its own old folder as another machine's; until a core can read another node's state, start it with a fresh state folder and keep the old one.


Settings > Devices shows each of these on This Mac's row, with where it is or why it is not.
A part you remove by hand stays removed; Reinstall on that row puts it back.
Each agent Hide knows also has a switch on that row, and Claude Code and Codex are on until you turn them off.
An agent that is on gets the `hide` skill stub in the folder it reads skills from, and, where its documentation supports one, a `SessionStart` hook entry; every other agent is off until you switch it on, and an agent that is not installed on the machine has no switch there.
An agent is installed when Hide finds its program where your terminal would: on your login shell's `PATH` (on Windows, your account's `Path`, read again each time) and in the usual install folders; a folder the agent creates does not count.
Switching an agent off takes out only the entries and stubs Hide wrote, and [agent-hooks.md](../agent-hooks.md#other-agents-skill-and-guidance-hook) lists every agent, its skill folder, and why a hook is or is not written for it.
A `hided` run from neither the installed app nor a build Hide placed in `~/.hide/core` (which a login item's core runs from, on a machine connected as a server too) or `~/.hide/host-helper`, such as a development build, installs nothing on this Mac and says so there.
Agent labels are made by hide's own daemon, so there is no labels part to install.
A machine that still has files of the old agent labels Herdr plugin, `hide.agent-context-labels`, loses the folders it left on the first kit pass after an update: `~/.local/state/hide-plugin-upgrade`, `~/.local/share/hide/agent-context-labels`, and `~/.local/share/hide` once nothing else is in it.
On this Mac the first launch reads the plugin's state folder `~/.local/state/hide.agent-context-labels` once, so a pane whose session the plugin had already labeled keeps that label; Hide does not remove that state folder.
Herdr itself, your agent sessions, Herdr's own plugin configuration folder and your `config.toml` are not touched.
If a folder cannot be removed, it stays, the diagnostic log records why, and the next kit pass tries again.
