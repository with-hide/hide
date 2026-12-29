# Folder trust and MCP servers

- Code: `hide-agent-hooks/src/folder_trust.rs`, `hide-agent-hooks/src/folder_trust/`, `hide-core/src/agent_start.rs`, `hide-kit/src/store.rs`, `hide-kit/src/store/mcp.rs`
- Index: [agent-hooks.md](../agent-hooks.md)

## Folder trust for the folders Hide starts agents in

Claude Code, Codex, agy, Grok, Pi and Qwen Code each ask, the first time they start interactively in a folder they have not been told to trust, whether to trust it, and a delegated child stopped at that question waits for an answer nobody is there to give.
Which agents ask, and where each keeps its answer, is said by its definition file alone (`hide-agent-adapter/agents/<id>.toml`): `[account.paths] folder_trust` names the file and `folder_trust_format` the writer in `hide_agent_hooks::folder_trust` that records a folder in it, one writer per format (`Agent::of_kind`), while `folder_trust = false` says the agent never asks (omp).
A file and its format come together or not at all, the definition reader refuses one without the other, and every format a definition can name has its writer, which the compiler holds.
An agent whose definition's screen rules draw the question says which rule it is (`asks = "folder_trust"` on that `[[screen.rules]]`, a key of Hide's own that the evaluator never reads and a pane's holder is never handed, so a holder of an earlier build reads the same rules; a captured screen of the question must be read by that rule, `hide-agent-adapter`'s `screens` tests), and declares its trust file, or is named in the support table's row for [Agents whose folder trust Hide does not record](#agents-whose-folder-trust-hide-does-not-record) with the reason; `folder_trust_contract` in `hide-agent-hooks`' tests holds both, and also that each writer writes the file its definition names.
Pi 1.0.4 asks only in a folder whose project files it would load: a `.pi/` resource of the folder (`settings.json`, `mcp.json`, `extensions`, `skills`, `prompts`, `themes`, `SYSTEM.md`, `APPEND_SYSTEM.md`), or `.agents/skills` in the folder or one above it other than the account's own (`hasTrustRequiringProjectResources` in its `dist/core/trust-manager.js`); Hide records its trust for every worktree it makes for Pi, since the files can arrive with any commit.
So before Hide starts one of them in a folder Hide keeps, it records that agent's own trust of the folder on the machine that will run it:

- `hide agent spawn` into a linked worktree of a repository, as Git on the pane's machine reads it (its Git directory is not the one the repository's worktrees share), never the repository's main checkout by whatever path names it: one the spawn makes, or one an earlier spawn or the operator made, so a checker of another kind started in a worker's worktree does not stop at the question (#2888);
- an automation's run in the folder Hide made for that automation (`~/hide/automations/<name>-<id>`, `hide_kit::layout::automations_home`), which is no worktree;
- a task's agent in the worktree its task made.

The core sends `agent_trust` to the node of the machine that runs the folder's pane, this Mac's or a connected device's, and the node writes it there (`hide_agent_hooks::folder_trust`).
The node trusts only a Git worktree or a folder directly inside the automations folder, both judged by their resolved paths, never the filesystem root, the home folder or a folder above it, whoever asks.
That node is the pane's, not the one the agent's PATH is checked on (none for a device, whose own helper answers for its PATH), so a worktree made on a device from the screen or the phone gets its trust like one made here; a pane whose machine cannot be reached refuses the start with `agent_trust_unavailable`.
A start in the repository's own folder, or in any other folder, records nothing: that trust stays the operator's, and the agent asks there as it would outside Hide.
A first input such a start brings, a spawn's brief or a task's first prompt, reaches the agent only after its question is answered, whoever answers it (the operator in the pane or the phone, or an agent with `hide pane send`): it rides the start only for an agent measured to hold its start argument through the question, and is typed once the question has left the screen for every other; a task's first prompt still behind the question after the start's 30-second wait waits in the pane's waiting line, with its ✕, and goes once the agent rests ([The input ladder](../delivery/input-ladder.md#the-input-ladder)).
agy 1.5.19 runs its `-i` argument behind the question, and a conversation started before agy trusted its folder keeps no folder Hide could prove the pane's (2026-11-29), so agy's first input is typed.

| Agent | Where its trust is kept | What Hide adds |
| --- | --- | --- |
| Claude Code | `~/.claude.json`, or `~/.claude/.config.json` while Claude Code still keeps that older file and it is not empty | `projects["<worktree>"].hasTrustDialogAccepted: true` |
| Codex | `~/.codex/config.toml`, written by Codex's own app-server | `[projects."<worktree>"] trust_level = "trusted"` |
| agy | `~/.gemini/antigravity-cli/settings.json` | the worktree in `trustedWorkspaces` |
| Grok | `~/.grok/trusted_folders.toml` | `[folders."<main checkout>"] trusted = true` and `decided_at`, for the repository the worktree was made from; for an automation's folder, which is in no repository, the folder itself |
| Pi | `~/.pi/agent/trust.json` | `"<worktree>": true` |
| Qwen Code | `~/.qwen/trustedFolders.json` | `"<worktree>": "TRUST_FOLDER"` |

Claude Code's and Codex's files are found from the same folder as their hook files (`AgentRuntime::trust_path` beside `config_path`), so the trust and the hooks always land in one place.
Like the hooks, they are the places of the agent's default account for a node that honours no variable (`AgentAdapter::account_in`, [ARCHITECTURE.md, Agent profiles and accounts](../ARCHITECTURE.md#agent-profiles-and-accounts)): an agent run by hand with `CLAUDE_CONFIG_DIR`, `CODEX_HOME` or `GROK_HOME` pointing elsewhere reads neither Hide's hooks nor its trust, and asks.
A start with a profile whose account is not the default has its trust written in that account's file instead: `agent_trust` names the profile, and the node resolves its account from the profile file as the start does, once the kit has judged the account's trust file Hide's to write (`hide_kit::trust_writable`, [Profile accounts](installing.md#profile-accounts)); a profile that is gone, being removed or whose file is refused refuses the start with that reason.
What Hide reads as the operator runs the agent (Codex's sign-in for usage, Hide AI and Desk) is the same default account with the process's `CODEX_HOME` handed in, so it follows a set `CODEX_HOME`.

The worktree is named by its resolved path, spelled as the agent compares it: with `/` between names for Claude Code on Windows, and in lower case for Codex on Windows, which compares folders there without case.
For Claude Code, Codex, agy, Pi and Qwen Code the entry names the worktree itself and never the repository it was made from.
Answering an agent's own question in a linked worktree trusts the repository's main checkout, which is the operator's and would trust every worktree of that repository with it; Claude Code 2.1.302 and Codex 0.163.0 read an entry for the exact folder before the repository's, and trust given to a folder above a repository does not reach into it (measured on 2026-10-17).

Grok is the exception: Grok 1.0.67 keeps the trust of every worktree of a repository under the repository's main checkout and reads no other entry for it, so an entry for the worktree itself, or for a folder above the repository, leaves Grok asking (measured on 2026-10-23 in an isolated `GROK_HOME`; `workspace_key` in Grok's published folder trust source says the same).
Hide's Grok entry therefore names the main checkout, by its resolved path as Grok spells it (`dunce::canonicalize`: no `\\?\` prefix on Windows), and while it is there Grok also starts in the main checkout and the repository's other worktrees without asking.
Hide keeps it only while a worktree it made for Grok in that repository is there: the record holds each worktree with the entry it needed, and the entry leaves with the last of them.
A worktree whose repository has no main checkout (a bare repository's) is refused, since Grok keeps its trust under no folder Hide can name.

Pi 1.0.4 keeps one JSON object of resolved folders, each `true`, `false` or `null`, and reads the nearest decision from the folder up: the folder's own entry, else the nearest folder above it that has one, `null` being none (`findNearestTrustEntry`, measured 2026-11-02 by reading its source and answering its question in an isolated HOME).
So Hide's entry names the worktree by its resolved path as Pi resolves it (`realpath`), a folder above it the operator already answered for in Pi leaves Hide nothing to add, "Do not trust" included: Pi asks nothing once a decision is saved, so Hide writes nothing and the start goes on as it would without Hide.
Switching Pi off, like removing Hide from the machine, takes Hide's entries out of the file with Pi's extension (`Plugin::trust`), and leaves the operator's.
Hide writes the file under Pi's own lock, proper-lockfile's `trust.json.lock` folder beside the file as spelled, which Pi takes around every read and write and gives up on after ten tries 20 ms apart, so Hide holds it only across its own read and write and Pi's start does not meet it; a lock left more than ten seconds is taken over as Claude Code's is.
Hide writes the folder the agent folder would be if Pi has not made it yet, as Pi does, so a Pi started there for the first time finds the trust.

Qwen Code keeps one JSON object of folders, each `TRUST_FOLDER`, `TRUST_PARENT` (the folder above the one it names) or `DO_NOT_TRUST`; a rule decides its folder and every folder below it, the deepest rule wins, and a folder is compared both by its resolved path and as written (`packages/cli/src/config/trustedFolders.ts`, `trust-precedence.ts` and `path-comparison.ts` in Qwen Code v0.28.4, read from its source on 2026-11-25).
So Hide's entry names the worktree by its resolved path, and a rule the operator already has for the worktree or a folder above it, "Don't trust" included, leaves Hide nothing to add, as Pi's does; Hide reads a rule as Qwen Code does, as written and resolved, and on Windows without case, so a rule for a link to a folder above counts too.
Qwen Code asks only while its `security.folderTrust.enabled` setting is on, which is off unless the operator turns it on; Hide records the trust either way, so a Qwen Code with the setting turned on later finds Hide's folders trusted.
Hide writes the file under Qwen Code's own lock, proper-lockfile's `trustedFolders.json.lock` folder beside the file as spelled, which Qwen Code takes around each of its writes and takes over after ten seconds, as Pi's.
`QWEN_HOME` and `QWEN_CODE_TRUSTED_FOLDERS_PATH` move the file for a Qwen Code run with them, which then reads no trust of Hide's and asks; Hide keeps no profile of Qwen Code, so its definition names the default account alone.
Qwen Code is known only by its definition file, so nothing switches it off: its entries leave with their worktrees and when Hide is removed from the machine.
No real Qwen Code run has measured its question in a worktree Hide trusted; the support table says what closes that.

Hide keeps which entries it added in its own record, `~/.hide/agent-hooks/<agent>-trust.json` (`claude-trust.json`, `codex-trust.json`, `antigravity-trust.json`, `grok-trust.json`, `pi-trust.json`, `qwen-trust.json`), by the worktree each was added for and, for a profile account, the account it was added in, at most 4096 folders that exist per agent; a trust past that is refused with the cap in its reason.
An entry in a profile account is written in a form an earlier build reads as the default account's, so an earlier build that removes the worktree takes the default account's entry out and leaves the profile account's.
The record is written before the entry and taken back when the entry could not be written, so Hide never leaves an entry its record does not name.
An entry that is already there is the operator's: Hide writes nothing and records nothing, so removing the worktree leaves it.
Removing a worktree through Hide takes out the entries Hide added for it, for each agent and in every account it was added in, unless another worktree Hide trusted still needs the same entry in that account (Grok's main checkout), and switching an agent off, or removing the machine from Hide, takes out every entry Hide added for that agent (removing the machine goes through every writer, `folder_trust::Agent::ALL`, so an agent with no hook or plugin of its own, Qwen Code, is included), the default account's with its hook and each profile account's with that account's pieces; an entry the operator added, before Hide or after it, stays, and so does what else the agent keeps under the same folder (Claude Code's project settings, a Codex project's other keys).
The removal runs once the folder is gone, so it finds the entry by the key Hide recorded, compared as the system compares folders: the folder's parent resolved, and on Windows without case and with either separator, so Git's `C:/x` finds Codex's `c:\x`.
A worktree removed outside Hide (by hand) leaves its entries until the next trust Hide records for that agent, which takes out every entry of Hide's whose folder is gone in the same write.
Codex's entries are taken out through its app-server too; with no Codex left to ask, they and Hide's record of them stay until a pass that finds one, and nothing reads them meanwhile.

Every change holds one account lock per agent, and a change waits for it as long as the change holding it can take: one Codex app-server session's whole bound (`codex_trust::SESSION_BOUND`, 36 s) and a second, so a second start while Codex records the first one's trust waits instead of failing.
The core gives the node twice that and five seconds for the call (`folder_trust::Agent::longest_change`); a Codex that answers, as it does in well under a second, takes about a second.
The JSON files are rewritten through the same lossless read and compare-before-replace as the hook files, so their other keys and the operator's formatting keep their bytes.
Claude Code rewrites `~/.claude.json` while it holds its own lock on it, the `.lock` folder beside the file's real path (proper-lockfile resolves a link, so a linked `~/.claude.json` is locked beside its target), and reads the file again under that lock, so Hide changes the file only while it holds the same lock and neither overwrites the other.
Hide waits up to two seconds for it and takes over a lock older than ten seconds, which Claude Code treats as left by a process that ended, removing only the folder it saw stale; it removes its own lock only while the folder there is still the one it made, and does not write once Claude Code has taken the lock over.
Hide's own changes never meet at Claude Code's lock, since each holds Hide's lock first; between Hide and Claude Code, a takeover of a stale lock has the moment between the look and the removal that Claude Code's own takeover has.
Grok replaces `trusted_folders.toml` whole while it holds an exclusive lock on `trusted_folders.toml.lock` beside it (`fs2`: `flock` on Unix, `LockFileEx` on Windows) and reads the file again under it, so Hide reads and replaces the file only while it holds the same lock, waiting up to two seconds for it; Grok rewrites the file from its `folders` alone, and Hide changes only the entries it adds or takes out.
Codex's file is never written by Hide: `hide_agent_hooks::codex_trust` starts `codex app-server`, reads the user layer's `projects` with `config/read`, writes the one key with `config/batchWrite` against the version it read, and reads it back, as it does for [Hide's own hooks](native-agent-hooks.md#codex-trusts-hides-own-hooks).

A trust that cannot be recorded refuses the start before the agent runs, with `agent_trust_failed: <agent>'s trust of <worktree> could not be recorded (<reason>)`, so no agent waits unseen on its question (PRD antigravity-first-class B20).
The node refuses to trust a folder that is not a Git worktree, a path written with `.` or `..`, the filesystem root, the home folder or a folder above it, whoever asks.
When the operator marked the worktree, or the repository's main checkout it was made from, `untrusted` in Codex, or answered Grok's question for that main checkout with No (`trusted = false`), Hide does not override that answer: the reason names that folder and says to trust it in that agent or to start the agent there by hand.
A Codex configuration the operator's organization manages that decides the folder's trust instead, a machine with no Codex Hide can find, a Claude Code or Grok lock held past two seconds and a settings file that does not parse refuse the start too, each with its reason; a machine that is not connected refuses it with `agent_trust_unavailable`.

`hide-agent-hooks/src/folder_trust/tests.rs` checks each agent's format, spelling, ownership and removal in a fixture home on every pull request, on Linux in `rust` and on Windows in `windows check`, and `tests/it/codex_folder_trust.rs` runs Codex's through a stand-in app-server on Linux.
The nightly `agent trust contract` (`.github/workflows/agent-trust-contract.yml`) installs the pinned Claude Code and Codex on all three systems and checks that the real ones read what Hide wrote: Codex's app-server loads a worktree's own settings once Hide trusted it and stops once Hide took the trust out (`tests/it/codex_binary.rs`), and Claude Code in a pane of the core's own engine starts at its prompt in the worktree Hide trusted and asks its question in the repository's other worktree (`hide-core/src/agent_start/real_agent_trust_tests.rs`).
Grok's real reading is measured by the agent journey's `start_untrusted` cell ([VERIFICATION.md](../VERIFICATION.md)), on macOS only so far; no nightly lane installs Grok.
Pi's is measured by the same cell on Linux, macOS and Windows: the never-trusted repository holds `.pi/settings.json`, so the untrusted start reaches its prompt only through the trust Hide recorded.
Qwen Code's real reading is not measured: no lane installs it, and its writer is checked by the `folder_trust` tests alone (`qwen_code_*`), with the core's start in `agent_start` (`qwen_code_has_a_worktree_trusted_from_its_definition_before_it_starts`).
The pull request runs no registry install, so a failure that is not Hide's never holds one; a change to the trust writer is proven on all three systems with `gh workflow run nightly.yml --ref <branch> -f lane=agy`.

### Agents whose folder trust Hide does not record

Devin and Muse Code draw a folder trust question too (`workspace_trust_prompt` in `devin.toml`, `workspace_trust_blocked` in `muse.toml`), so a start Hide makes in a worktree waits on it, and the spawn reports that its agent waits on that question (`error.spawn.cause: folder_trust`, read from the rule its screen matched).
Their rules say so (`asks = "folder_trust"`), but neither declares a trust file, because neither CLI's own source or documentation says where its answer is kept, and Hide writes no file of an agent's from a third party's reading of it:

- Devin's CLI is closed source and its documentation names no trust file. Its binary (`@cognition-ai/cli-darwin-arm64` 3000.6.11) names `trusted_workspaces.json` and `trusted_paths`, and other tools write `{"trusted_paths": [...]}` in `~/.local/share/devin/cli/trusted_workspaces.json`, but which entry its "Yes, trust" answer writes, how it compares a folder and its Windows place are unconfirmed.
- Muse Code is Meta's proprietary CLI. Its documentation and its published SDK name no trust file; other tools report `{"schema_version": 1, "projects": {"<folder>": {"decision": "trusted"}}}` in `~/.config/muse/trust.json`, measured once by a third party, with its Windows place reported two ways.

What closes each: one run of the CLI in an isolated HOME that answers its question in a worktree and reads back the file it wrote, on each system, then `folder_trust` and `folder_trust_format` in its definition with the writer for that format.
Each CLI also documents a start option that skips the question for one run (Devin's `--respect-workspace-trust false`, Muse Code's `--trust-workspace`), which would trust any folder the start names rather than the folders Hide keeps, so Hide does not add it.
Gemini CLI, GitHub Copilot CLI, Cursor and the other agents known only by their definition files have no screen rule for such a question, so whether they ask is unknown and their spawn cannot say it waits on one; a rule for it, from a real run, would bring each into this rule.

## MCP servers

The operator adds an MCP server once, in Settings › Skills and MCP or with `hide mcp`, and Hide writes it into the MCP file of every agent and profile account its switches reach (PRD skill-mcp-manager B11 to B16, D-27, D-28, D-32).
`hide_agent_hooks::mcp` is the only code that writes those files; which servers go where, and which entries are Hide's, is the store's (`hide_kit::store`).

Each agent's definition names its file and its shape in `[account.paths]`: `mcp`, with the account's variables like every other place, and `mcp_format`, the converter that reads and writes it.
There is one converter per shape, not per agent, and omp's file has Claude Code's shape; an agent whose file has a shape Hide already reads is added with those two lines.
A server is local (a command, its arguments and its variables) or remote (an address and its headers), and a remote one speaks Streamable HTTP or the older Server-Sent Events.

| Agent | File | Profile account's file | Shape (`mcp_format`) | Transports |
| --- | --- | --- | --- | --- |
| Claude Code | `~/.claude.json`, `mcpServers`, or `~/.claude/.config.json` while that older file has content, as for [folder trust](#folder-trust-for-the-folders-hide-starts-agents-in) | `$CLAUDE_CONFIG_DIR/.claude.json` | `claude`: `type` is `stdio`, `http` or `sse` | stdio, HTTP, SSE |
| Codex | `~/.codex/config.toml`, `[mcp_servers.<name>]` | `$CODEX_HOME/config.toml` | `codex`: `command`, `args`, `env`, or `url` and `http_headers` | stdio, HTTP; Codex reads a `transport = "sse"` entry as Streamable HTTP, so an SSE server is not written |
| Pi | `~/.pi/agent/mcp.json`, `mcpServers` | `$PI_CODING_AGENT_DIR/mcp.json` | `pi`: no `type`; `command`, `args`, `env`, or `url` and `headers` | stdio, HTTP; Pi refuses SSE ("legacy SSE transport is not supported") |
| omp | `~/.omp/agent/mcp.json`, `mcpServers` | `~/.omp/profiles/<name>/agent/mcp.json` | `claude` | stdio, HTTP, SSE |
| Gajae-Code | `~/.gjc/agent/mcp.json`, `mcpServers` | `$GJC_CODING_AGENT_DIR/mcp.json` | `claude` | stdio, HTTP, SSE, by gjc 0.24.1's own schema (`config/mcp-schema.json`); no server was started from it yet |
| Grok | `~/.grok/config.toml`, `[mcp_servers.<name>]` | `$GROK_HOME/config.toml` | `grok`: no `type` for a local server or Streamable HTTP, `type = "sse"` for SSE, `headers` | stdio, HTTP, SSE |
| Antigravity | `~/.gemini/config/mcp_config.json`, `mcpServers` | none: agy has no profile of its own account | `agy`: `command`, `args`, `env`, or `serverUrl` and `headers` | stdio, HTTP; `agy mcp add -t sse` fails |

The shapes are each agent's own `mcp add` output in a scratch home and its documentation: Claude Code 2.1.328, Codex 0.169.0, Pi 1.0.4, Grok 1.0.77 and agy 1.5.12, and omp 18.7.0's `docs/mcp-config.md`, since omp has no `mcp` command (measured 2026-11-19).
A cell whose agent does not take the server's transport reads unsupported, and its tooltip says why (B14).
Hermes and OpenCode are no columns, since Hide writes neither one's MCP servers: add them in the agent itself.
The copies of a server a build before 1.3.0 wrote into OpenCode's `opencode.json` stay there as the operator's, and the store's first pass after the update lets go of its record of them (`Applier::retired`, logged as `store.place_retired`), so no pass reads a file whose shape Hide no longer knows.
On Windows each file is under the account's profile folder (`%USERPROFILE%`) at the same place: Claude Code, Codex and Grok document it, Pi builds it from the home folder in its source, and omp and agy keep it in the folder Hide already writes their extension and hooks into on Windows.

A write puts one entry in, under the server's name, and a removal takes one out; every other byte of the file stays, and a table of servers the removal leaves empty goes, with each table above it that it was the last of, so a file Hide added the table to is as it was (an empty table the operator kept there goes too, which every agent reads as no server).
A JSON file goes through the same lossless reader and compare-before-replace as the hook files ([What is written, and where](installing.md#what-is-written-and-where)), a TOML file through `toml_edit`, which keeps the rest of the document as written, and both replace the file atomically, keeping its permissions, or 0600 for a file Hide makes.
Claude Code rewrites `~/.claude.json` while it runs, so Hide holds Claude Code's own lock on it across its read and write, as folder trust does.
A file Hide cannot read (broken JSON or TOML, an unexpected shape) is left as it is, and only that agent's cell fails; the failure names the file and the line, never the line's text, which can hold a key.
Writing the same server again changes no byte (B27).

Whose an entry is, is the store's record: for each file, the entries Hide wrote with the digest of each (`Server::digest`), the server's name, how it is reached and the names of its variables and headers, never a value, and a fingerprint of the key values written with it (`Written::keys`), an HMAC-SHA256 under the store's own secret, 32 random bytes in the owner-only `~/.hide/store/keys.secret`, so the record tells nothing of a value, a short one included, to one who reads it without the secret.
The secret is made with the first fingerprint; once the record holds one, a secret that is gone or cannot be read stops every store pass and keeps the store when the machine leaves Hide, since a new secret, or none, would read every server Hide wrote with keys as the operator's and Hide would never take them out.
An entry is Hide's only while its server and its keys are both what Hide wrote: a key the operator typed into the file by hand makes the entry theirs, so a later switch off, key edit or delete leaves it as it is (B22).
A key edited in Hide is still Hide's to rewrite where the file holds the key Hide wrote before, and a place whose rewrite failed is retried with the record saying which key it holds.
An entry with no record, or whose digest no longer matches, is the operator's: Hide neither writes over it nor takes it out, and the cell says it is already there and offers to take it in (B22, D-16).
An entry with a field of a type its agent does not take (a number among the arguments, a variable that is no string) is one Hide cannot read, never one read as if that field were absent.
An entry is whole only while every field it holds is one its shape's reader reads (`Found::whole`): a `timeout`, an `enabled` or `disabled` switch or a tool list is a field Hide's copy leaves out, so an entry holding one is never Hide's to replace or take out, even when its server is the same.
An agent's entry is the item only with the item's keys too: the same server with another key is the operator's other server, so copies that differ only in a key are listed as different, a take-over with no copy picked is refused until the operator picks one (B21), and taking one over sets the others aside with their keys.
The values travel inside the store only as `KeyValues`, which compares them and fingerprints them with the store's secret and gives none out (`Entry::keys`, `Applier::keys`).
Taking a name over moves each copy that differs, or is not whole, out of its file into the undo list (`hide_agent_hooks::mcp::set_aside`): the entry as the file spelled it, every field kept, goes into the copy's `keys.json` before the file is rewritten, so an entry that cannot be kept stays where it is, and Hide's copy goes in its place.
A machine leaving Hide puts each such entry back as it was (`put_back`), unless the file holds another entry of that name by then, and leaves an entry taken over where it was, since Hide did not put it there, writing it back with its keys when a switch took it out since (`leave_copy`) (B21, B30).
An entry taken over is named, like one set aside, by its file and its name in it (`Source::Copy`), and the item keeps the place's key, which names the file's agent.
Codex's `config.toml` was a file only Codex wrote (its trust of Hide's hooks and of worktrees goes through `codex app-server`); Hide now writes its own `[mcp_servers.<name>]` tables there and nothing else.

### MCP keys

A variable's or header's value, an API key or anything the operator typed there, is kept in `keys.json` in the store's folder of the item it belongs to (`hide_kit::mcp_keys`), owner-only on every system (0600 on macOS and Linux, an access list naming only the account on Windows), and a key file anyone else could read or change is refused rather than read (B10, D-11).
The file goes where its item's folder goes: a delete moves it to the undo list with the item and a restore brings it back, so the agents' files lose the server at once while Hide alone keeps the key, and a permanent delete removes it (B18, D-39).
Two items of one name, one in the store and one in the undo list, therefore never share a key.
A copy set aside from an agent's file keeps that entry's text in the same file, since it holds the entry's keys, until it is put back or the folder's keys are next written.
It is the only place Hide keeps a key: the store's record, its report, the snapshot and the logs carry a server with the names of its keys and never a value, and a key reaches an agent's file only when the converter writes it.
A value travels only from the screen to a machine's store, inside the change that carries it (`ReadMcp`'s paste, `AddMcp` and `SetMcp`'s keys), and from one machine's store to another's inside a copy (`Receive`), each as `hide_kit::store::Sealed`, which prints as `••••`; a change's outcome, `status.store_answers` and every log line hold it emptied (`StoreChange::redacted`).
What a paste gave stays staged in the store's folder, owner-only, until an add takes it (the staged copy goes then, and the paste's answer once every server in it is added), the operator closes the answer (`CancelMcp`), or, answered by no one, it passes its hour or four newer pastes; the screen learns only which keys it gave.
A pasted command line whose program is neither a path nor found on the account's search, as a sentence pasted into the field is, reads as no server, as an unreadable paste does (`mcp::paste::read` asks the kit's agent search); a JSON snippet's servers stay whatever they run, as a README gives them.
A key edit rewrites every file Hide wrote the server to, profile accounts included, and a file that could not be written then gets the new key on a later pass (B12, B26); a settings copy from another computer brings no key value, so the server keeps its own value for each key name it already had and a new key stays empty until it is typed there.
A value prints as `••••` wherever a key is formatted, and a failure of the key file never quotes it, since a parser's message can quote the value it stopped at (B13).
A key that starts with `!` is refused for every agent: Pi and omp run such a value as a shell command in place of the value, and `${NAME}` in a value is expanded by them too.
The key stays in the agent's file as plain text, as it would if the operator had put it there by hand (PRD skill-mcp-manager Non-goals).

### When the MCP keys' secret is lost

A store whose record holds a key fingerprint, and whose `keys.secret` is gone or can no longer be read, refuses every pass, so no agent's file changes; Settings › Skills and MCP says so on that machine's section (`keys_secret_gone`), with a link here, and every switch there is read only.
Hide never makes a new secret on its own, since a new one would read every server it wrote with keys as the operator's and Hide would never take them out; bringing the store back is the operator's step, by hand.

1. Move the store's folder aside, keeping it: `mv ~/.hide/store ~/.hide/store-lost-secret` (on Windows `%USERPROFILE%\.hide\store`).
   Each item's `keys.json` under it still holds the keys typed for it, owner-only, and its `store.json` names, for each agent's file, the servers and skills Hide wrote there.
2. The next pass, within a few seconds, starts an empty store, and every server and skill Hide had written is now an entry the operator has: Settings lists each under the agents that have it, to take in (B22).
   Taking a server in keeps its keys as the agent's file has them.
   A skill taken in is a copy with no updates, so a skill that came from a repository is better removed from the agents' folders and added again from that repository, which follows its updates again.
3. Take Hide's servers out of the agents' files by hand instead, when they should go: each agent's file is in the table under [MCP servers](#mcp-servers), and an entry is one server's name in it.
4. Delete `~/.hide/store-lost-secret` once nothing in it is needed.
