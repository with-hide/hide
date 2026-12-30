# What a definition says of an account

- Code: `hide-agent-adapter/src/account.rs`, `hide-agent-adapter/src/definition/file.rs`, `scripts/check-agent-folders.sh`
- Index: [0019-agent-profiles-and-accounts.md](../0019-agent-profiles-and-accounts.md)

## Decision

### Agent profiles and accounts

An operator can run one agent in several accounts or connection setups: another `CLAUDE_CONFIG_DIR`, a gateway wrapper, a shell alias (PRD agent-profiles).
A profile is one way of running one agent: its account (a folder, or omp's own profile name), a program to run instead (a wrapper), and extra variables, none of them secret.
Where an account keeps its folders is computed in one place, from data in the agent's definition, and every reader and installer of an agent's folders uses only that answer.

The data model lives in `hide-agent-adapter/src/account.rs`:

| Type | What it is |
| --- | --- |
| `Profile` | `id` (a stable `ProfileId`, kept across a rename), `kind` (the definition id), `name` (unique within the agent), `account` (`AccountRef::Folder` or `AccountRef::Name`, fixed when added, `None` for the agent's default account), `program`, `env`, `version` (raised by every change) |
| `ProfileId` | `default` is the built-in default profile every agent has: no account, no program, no variable |
| `LaunchTarget` | `kind` and `profile`: what a start carries and an agent's record keeps |
| `AccountKey` | the account's identity: the value set into the agent's account variable, exactly as set, or `Default` |
| `Account` | what `resolve` answers: `key`, `env` (the account's variables, then the profile's own) and each place, read with `Account::path(AccountPath)` |

#### `[account]` in a definition file

A definition's `[account]` table says how its accounts are told apart and where each place is:

- `by`: `folder` (variables name a folder), `name` (omp's `OMP_PROFILE`), or `none` with a `reason` (Qwen Code, known by its definition file alone).
- `[account.vars]`: each variable that moves the account, with `default` (where the agent puts the folder when the variable is unset, `~/…`) and `profile` (`{account}`, or a folder below it; the name itself for `by = "name"`).
  `windows_default` is that default on Windows for an agent that puts the folder elsewhere there (Hermes, `~/AppData/Local/hermes`).
  `isolated_home = true` marks a variable a node with a home of its own sets to its default below that home (`hide_host::serve::agent_home_variables`; today `CODEX_HOME`).
- `[account.paths]`: every place of the closed list `AccountPath::ALL` (`hooks`, `hook_trust`, `plugins`, `skills`, `folder_trust`, `sessions`, `login`, `state`, `usage`, `mcp`, and `process`, the file of the one process that runs the account's conversations, which an agent without one leaves out), each a template (`~/…` or `{VARIABLE}/…`), a `{ default, profile }` pair, `false` for a place the agent does not have, or `"shared"` for skills every agent reads (`~/.agents/skills`), which no profile owns.
  `state` is the agent's own folder, whose presence says the agent is set up.
- `[account.set]`: variables every start in an account of its own sets to one value, and `arguments`: the words its program starts with there, before any other, for an agent no variable moves; a word may end in `{account}`.
  Both are for `by = "folder"`, and the default account gets neither.
  Such an account always runs with a program (`hide_host::profiles::account_program`): the agent's own, or the profile's, with those words first.
- `[account.new]`: how an agent that signs in on its own screen alone begins a new account ([An account signed in on the agent's own screen](sign-in-and-sharing.md#an-account-signed-in-on-the-agents-own-screen)).
- `[account.forbid] vars`: variables that would move a place behind the account's back, which a profile may not set.

The definition reader checks it with every other field (`src/definition/file.rs`), so a built-in file with a missing, unknown or malformed place fails the build: every place is named, a template names only declared variables and plain folder names, `{account}` appears only on a profile's side, and no variable is `HOME`, `USERPROFILE` or `HIDE_*`.
An operator's file for a new agent may carry its own `[account]`; a `based_on` copy keeps the copied agent's, whose folder its `home` may move ([A copy's own account](#a-copys-own-account)), and a file that replaces a built-in agent's screen rules cannot set one.

The nine agents' accounts (Cursor is retired and keeps none):

| Agent | by | Variables, default to profile | Forbidden |
| --- | --- | --- | --- |
| Claude Code | folder | `CLAUDE_CONFIG_DIR`: `~/.claude` to `{account}`; its global config (`folder_trust`, `login`) is `~/.claude.json` for the default and moves into the folder for another account | none |
| Codex | folder | `CODEX_HOME`: `~/.codex` to `{account}` | `CODEX_SQLITE_HOME` |
| pi | folder | `PI_CODING_AGENT_DIR`: `~/.pi/agent` to `{account}` | `PI_CODING_AGENT_SESSION_DIR` |
| omp | name | `OMP_PROFILE`: unset to the name; its places move from `~/.omp/agent` to `~/.omp/profiles/<name>/agent` | `PI_CODING_AGENT_DIR`, `PI_PROFILE`, `PI_CONFIG_DIR` |
| Grok | folder | `GROK_HOME`: `~/.grok` to `{account}` | none |
| Hermes | folder | `HERMES_HOME`: `~/.hermes` (`~/AppData/Local/hermes` on Windows) to `{account}`; best a folder below its own `profiles/`, since any other holds a copy of Hermes's packages | none |
| OpenCode | folder | `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME` together: `~/.config`, `~/.local/share` and `~/.local/state` on every system to `config`, `data` and `state` in `{account}`; two accounts at once need a port each for OpenCode's server, which an account Hide makes gets ([systems.md](../../install/systems.md)) | `OPENCODE_CONFIG_DIR`, `OPENCODE_DB` |
| Gajae-Code | folder | `GJC_CODING_AGENT_DIR`: `~/.gjc/agent` to `{account}` | `PI_CODING_AGENT_DIR`, `GJC_CONFIG_DIR`, `PI_CONFIG_DIR`, which gjc reads for the same folders |
| agy | folder | `AGY_ACCOUNT_DIR`: `~/.gemini` to `{account}`, a name of Hide's that agy does not read, and which its hooks report from the argument agy was started with (`hide_agent_hooks::antigravity::variable`); `--gemini_dir={account}` moves the folder and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` keeps the sign-in in it instead of the computer's one keychain item (measured on 1.6.5, 2026-12-30) | `AGY_CLI_FORCE_FILE_TOKEN_STORAGE` |

An optional `[account.login]` names the account path (`at = "login"` or `"usage"`) and `any`, 1 to 16 JSON pointers to nonblank credential strings.
An initial `/*/` visits each provider or scope in a JSON object; a pointer has at most eight parts and 256 bytes, and no other wildcard.
The shared reader (`hide_host::credentials`) applies these rules to bounded files for every agent, and the usage readers use its same JSON and credential-string interpretation.
Only Claude Code's macOS keychain presence needs agent-specific code (`hide_host::login::claude`); no token or file contents leave the node's readers.

#### `resolve`

`hide_agent_adapter::resolve(definition, profile, node)` is a pure function: no file, no process, no network.
`NodeEnv` is what the node captured: the account's home, the agent variables that node honours, and its system.
The default account sets no account variable: a place follows the node's own value of a variable when the caller handed one in (a relative value is refused as `NodeVariable`), and the definition's default otherwise.
Claude Code depends on this: naming `~/.claude` in `CLAUDE_CONFIG_DIR` is another login.
For omp, whose variable holds a name, the node's `OMP_PROFILE` is the account the default reads: its places are `~/.omp/profiles/<name>/agent`, as omp itself reads them, and a value that is not one path part is refused as `NodeVariable`.
Another account sets each variable from the account as stored: `~` is expanded once, when the profile is added, and a final separator is kept, because Claude keys its keychain item by the exact spelling.
It refuses an empty account, a folder that is not absolute on the node's system (Windows' `C:x` and `\x` forms included), the default folder itself (use the default profile), a name that is not one path part, an account for an agent of `by = "none"`, and a profile variable that is the account's, a forbidden one, `HOME`, `USERPROFILE` or `HIDE_*`, repeated, not a name, longer than 256 bytes, or whose value holds a NUL or exceeds 32 KiB; a profile adds at most 64 variables.
Windows compares variable names regardless of case.
A refusal names a variable only by a name that passed the name check, never a value.
Checking that a folder exists, whom it belongs to, and making it is the node's, when a profile is added.

A built-in agent's account is asked through its adapter (`AgentAdapter::resolve`, `account_in`, `place_in`), which reads that file's `[account]` tables alone (`definition::builtin_account`): an account is asked inside reads with a time budget, such as a usage step's 10 ms, which cannot wait for every definition to be read and its screen rules compiled.

#### Who does what

| Module | Does | Does not |
| --- | --- | --- |
| `hide-agent-adapter` | the `[account]` schema and its checks, `Profile`, `LaunchTarget`, `resolve`, `Account` | any I/O or check of a path on disk |
| `hide-agent-hooks`, `hide-kit` | each agent's file formats and approval keys, installed at the account's places; the profile file's place (`layout::agent_profiles`), the install record by target and each target's install and removal ([agent-hooks.md](../../agent-hooks.md#profile-accounts)) | compute a place |
| `hide-host` (the node) | owns its machine's profile file, checks a profile when it is added and makes its account's folder ([The node's profile file](profile-file.md#the-nodes-profile-file)) | judge whether an agent runs with a profile |
| `hide-session`, `hide-host`, `hide-ai`, `hide-desk`, `hide-core` | read sessions, sign-ins and usage at the account's places; an agent's own module handles what only that agent does there | compute a place |

Installs ask the account of a node that honours no variable, so hooks, plugins, skills and folder trust go to each agent's default folders whatever the launching shell exported (`AgentAdapter::account_in`), and to the account of each profile the node's profile file holds ([agent-hooks.md](../../agent-hooks.md#profile-accounts)); the readers that followed a variable before still do, by handing it in: Codex's sign-in for usage, Hide AI and Desk follows `CODEX_HOME`.
A session reader reads only in the accounts its node registered (`hide_session::Accounts`): each agent's default account under the node's home and the account of every profile the node's profile file holds, one being removed included, which `hide_host::profiles::session_accounts` answers and keeps until the file's stamp moves, so a read costs one stat of the file and of each agent definition file (PRD agent-profiles D-36).
A path a hook, a request or another machine names is read only when it lies in one of those accounts' `sessions` places, and belongs to the innermost account that holds it (`Accounts::account_of`); a request that names an account the node did not register is refused as `ACCOUNT_UNREGISTERED`, and a path never becomes a root of its own (B31).
A path in a profile's account is proven down from the account's folder with no link and no `..` on the way, as Pi's, omp's and Grok's readers prove every account's (`hide_session::inside_session_root`), and a listing walks a profile's `sessions` place only once it is proven so (`session_roots`): a link under a profile's folder never makes an account the node did not register readable.
The reader relates native prefixes with `hide_platform::path::strip_prefix`, so a long Windows session whose resolved spelling keeps `\\?\` remains in the same account as its shorter home; the remainder is not permission to read it, and every component below that home is still checked for `..` and links.
Claude Code's and Codex's default account keeps following every link, as it did before profiles (B29): an operator's `~/.claude/projects` or `~/.codex/sessions` may be a link, and is read and listed through it.
A read of one agent's session names the account its start ran in (`LabelTranscriptRequest::account`, `SessionActivityRequest`, a session thread's reference), and the node reads in that account alone (`Accounts::reading`): the core takes it from the one pure decision over its hook-reported account and matching launch record (`runtime::agent_choice::pane_run`, used by `Runtime::pane_account`, the label reads and the phone's conversation), and the label worker gets those records with its switch only when they changed (`missions.launches_edit`), so a publish adds a counter compare (B19).
A listing that has no one session to name (the session links a resume list reads, usage, the catalog) walks each registered account on its own reader thread.
The phone's conversation asks the core for its pane's account and opens the session in that account alone, for both paths and ids (`hided/src/mobile/conversation.rs`).
A resume whose record kept the profile it ran with (an archive's, a feedback opener's) runs with it, and a record kept before profiles with the built-in default (D-27).
A resume of a session line or record names no account, so before its tab is made the start asks the machine that holds the session which of its registered accounts holds it (`Call::SessionAccount`, `hide_session::session_account::read`, by the file its line names, or for agy and Hermes the account that keeps the id) and runs with that account's profile (`Runtime::settle_session_profile`): the built-in default for the default account, else that agent's profile of the account, its default among several first, then the list's order (B19).
An account no profile names now, an id two accounts' databases hold, or a machine that keeps profiles and does not answer starts nothing, never the default account in its place; a node on the older protocol the core still admits keeps no profile, so its sessions are the default account's.
A mission keeps the profile its Conductor started with (`Conductor::profile`), and a take-over that names the Conductor's session by id alone resumes with it: no profile kept, as a mission recorded before profiles is read, is the built-in default, and two missions that name the session with different profiles start nothing.
A Conductor no launch record describes (one started by hand) keeps its profile as unknown (`Conductor::profile_unknown`), and its take-over asks the session's machine as a resume by id alone does.
A Claude Code or Codex resume that names its session by id alone, with no file and no recorded profile, is the start these agents always had, whose own command finds the session and resumes it; as a policy of compatibility, not a proof of the session, its machine answers the default account only while its profile file, read, keeps no other account of that agent, a profile being removed included and a wrapper in the default account adding none (`Accounts::default_alone`).
Another account of the agent refuses it (`session_account_unproven`), as does a profile file the machine could not read or a profile whose account it could not register (`session_accounts_unsettled`), and the core never puts the default account in its place.
Before a delegated start, its one picked request names the account whose hook is judged: another account's hook from its profile report, or the ordinary agent hook for the default account, including a wrapper profile of that account (`runtime::start_hook`).
An unread or missing account hook is never treated as installed; the same pass and refusal policy applies as to the default account.
The judgment keeps that profile's account and version, and the node's launch answer must match both before anything is typed; node calls remain outside the runtime lock.
The start panel reads the final automatic choice from `status.start_profiles`, by project and agent, made by `Runtime::new_start_profile` and the same `launch::pick` as an actual start, to preselect an item (PRD agent-profiles-phase2 D-03); the item the panel then shows is sent as the start's `profile`, the built-in `default` included, so the start is always the item chosen (D-02) and `launch::chosen_id` takes it before the project's choice, the parent's or the agent's default can.
Profile lists, project profile settings and project identity, root or device changes refresh this nonpersistent projection; ordinary pane catalog updates keep it without running the picker again.
An explicit start still validates its chosen profile when it starts.
A profile agent keeps the title its agent has on the built-in default; its row carries the profile's name (`SidebarAgentSnapshot::profile`, absent for the default profile), which the screens show as a mark beside its logo, and `hide agent list` and `show` name it after its agent, `Claude · a` (`AgentView::profile`, `null` for the default profile, `launch::shown`).
agy's module keeps only what lies inside an account's `sessions` place and beside it, the transcript's form and the index's name.

`scripts/check-agent-folders.sh` keeps it that way: production Rust that names an account folder of a supported agent, as the definition files give it for each system, outside that agent's own modules and the files it lists with a reason fails `verify`, whether one literal names it or a `.join("…")` chain or an array of literals builds it.
`hide-agent-adapter/tests/it/account.rs` holds `resolve`'s contract for the nine agents: the default account, an account of its own, and the inputs refused, with the expected places written by hand from the agents' own documentation and source, on the macOS, Linux and Windows lanes.

Decided in #2271.

#### A copy's own account

A copy of a built-in agent whose definition file names a folder of its own (`based_on` and `home`, [ADR 0018](../0018-agent-definition-files.md#agent-definition-files)) runs as one profile of the copied agent: the folder is its account and its first program runs in the agent's place (`Definition::profile`; mission-187).
From there it takes the way every profile takes: its folder's variable and program on a start, its sessions, its sign-in, its model list, its usage and Hide's pieces are the profile's, so nothing beside the definition describes it.
The node makes that profile from the machine's own `~/.hide/agents` each time it answers for profiles (`copies` in `hide-host/src/profiles.rs`) and writes it nowhere, so it cannot fall behind the file: its `version` is a digest of what it says, and a start whose file was edited while it started is refused as any changed profile's is.
A folder that cannot be read takes away its copies alone: the machine's own profiles are listed, changed and installed as ever, a kit pass leaves the copies' accounts as they are, a call that names a copy says why, and the log has the reason (`copies_read`).
Its id names the copy (`ProfileId::of_copy`, `file-<id>`; one the operator adds is `p-…`), which is how every reader tells it: the core lists it under the copy's kind, never among the copied agent's profiles, their defaults, a project's choice, Hide AI's order, Settings › Agents or a settings copy.
A start of the copy names that profile whatever else it names, and a profile that is a copy's starts the copy, so a session the lists show as the copied agent's comes back as the copy it ran in (`launch::Request::new`).
It has no permission to choose in Settings › Agents, so it starts asking, as an agent a definition file adds does (`agent_permission::of`).
It is the account's before any profile an operator keeps in the same folder (`ProfilesSnapshot::in_account`), such as a profile made for the same program before its file.

Past sessions and token usage are kept by the agent whose format they are in, so a copy's read as the copied agent's there (`Pi`), each session read in the copy's folder; a session's live row and what comes back from it are the copy's.

Its hook and skills are put in by the copy's own program and folder, whatever the copied agent's switch, presence and version say ([Profile accounts](../../agent-hooks/installing.md#profile-accounts)).

Each machine reads its own folder, so the copy is on the machines that hold its file:

| The file is on | This computer | The device |
| --- | --- | --- |
| both | started by name | started by name |
| this computer only | started by name | not in the start list there; `hide agent spawn --kind <id> --device` is refused and says the file is not there; a pane where its program was typed is still named by this computer's file, but its conversation is looked for in the copied agent's own folder on the device, so it is not read until the file is there too |
| the device only | not known | not in the start list, since this computer's files name the agents; its program typed in a pane there reads as the copied agent, whose hook in its folder reports it |

A file taken away while its agent runs ends nothing (checked on omo, 2026-12-26): the program goes on in its pane under the name it had, Hide's hook leaves its folder on the pass the next read of the folder queues, and from then Hide reads nothing of that pane's session.
A sleeping one keeps its row, which offers no Wake and says that its file is not there, and it wakes into its own conversation once the file is back.
