# Providers and the text-mode CLIs

- Code: `hide-ai/src/registry.rs`, `hide-ai/src/program.rs`, `hide-ai/src/runner.rs`, `hide-ai/src/claude.rs`, `hide-ai/src/codex_home.rs`, `hide-ai/src/omp.rs`, `hide-ai/src/antigravity.rs`, `hide-ai/src/text_cli.rs`, `hide-ai/tests/it/text_clis.rs`
- Index: [AI_PROVIDERS.md](../AI_PROVIDERS.md)

## Providers

The user's installed and logged-in CLIs are the only credentials for background AI requests.
Hide's integration code reads no token file: the codex backend references the user's `auth.json` only through a symlink in the private `CODEX_HOME` it sets, or, where the account may not make that link, by running the app-server in the account's own Codex folder, and OMP delegates credential discovery and use to its public SDK (see [Oh My Pi](#oh-my-pi)).
It sets three environment variables: that `CODEX_HOME`, pointing the app-server at the private directory or the account's folder, and `MAX_THINKING_TOKENS=0` and `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` on a claude model turn (see the claude bullet and [Where the tokens go](usage.md#where-the-tokens-go)).
`hide-ai` is also the only code that starts a background AI child of any agent: the Weekly Usage reader below asks the same `ClaudeCliBackend` for its `/usage` text rather than running the CLI itself.

Every child runs in one empty folder, `hide-ai-empty-<account id>` in the system's temporary folder, unless its caller names another (`runner::folder`, `hide_platform::fs::private::own_temp_dir`).
It is not under the account's home or a project, because Claude Code and Codex read the instruction files of the working folder and of every folder above it.
It is not the temporary folder itself, because Claude Code lists every file below its working folder at each model turn: on claude 2.1.358 (2026-12-30) a turn took 0.3 to 0.4 s of CPU in an empty folder and 3.4 to 4.3 s in a temporary folder of 67,000 files (with-hide/hide#4675).
It is the same folder every time, because a CLI may file a session or a trust answer under each folder it ran in, as Grok does under `~/.grok/sessions/<folder>/`, and a new folder per request would leave one entry per request there.
It is asked for again at every start and every Codex thread, because the system may remove a temporary folder nothing used for days; a folder that cannot be made, or that is a link or another account's, fails the request with `<provider>_folder_unavailable:<kind>` before anything starts.
Three children run elsewhere: Antigravity's in its read-only folder (see [Antigravity](#antigravity)), Oh My Pi's in the private folder of its request file, and the `/usage` reads in Hide's state folder ([Weekly Usage](usage.md)), where Claude Code lists no files (2.1.358, 2026-12-30: the same CPU in all three kinds of folder).

Which agents are providers is each agent's declaration (`hide_agent_adapter::AgentAdapter::ai`): a provider id, or the reason the agent is not one, as retired Cursor's is.
Hermes, OpenCode and Gajae-Code are the three supported agents that are no providers.
Hermes's run for one question (`chat -Q`) goes through its background process with the account's own tools, plugins and memory and is kept among the person's conversations, and no option of 1.1.1 holds it to reading and keeps nothing.
OpenCode's (`opencode run`) goes the same way, through the server every conversation of the account shares, and no option of 2.6.7 does either.
Gajae-Code's (`gjc -p --no-tools --no-session`) starts its background process, which outlives the call, and loads the account's extensions.
The registry (`hide-ai/src/registry.rs`) lists the declared providers in the declarations' order: `claude`, `codex`, `antigravity`, `grok`, `pi`, `omp`, which is also the order it looks in for the first signed-in one while nobody chose.
`ProviderId` is a copyable name for one entry, written in `ai.json` as its id; `PROVIDERS` lists them, and each one's label, its `agent` (the id of the same agent in the install kit: `claude-code`, `codex`, `antigravity`, `grok`, `pi`, `omp`) and the reasoning efforts a request may pick are its declaration's (`label`, `id`, `efforts()`, the one effort menu every start of the agent offers too).
What only Hide AI decides is bound in the registry (`BINDINGS`): each declared provider's default model and its backend; `build_backend` makes the backend of one entry from that binding and has no arm by provider id.
A provider declared without its binding fails `every_declared_provider_is_bound_and_nothing_else_is`.
An empty model means the CLI's own default: no `--model` flag is sent.
There is one place that finds a CLI and says what it is run with (`hide-ai/src/program.rs`): a program is looked for on the account's search (`hide_platform::programs`: the login shell's folders, the daemon's own `PATH`, the usual install folders), and the child is started with that same value as its `PATH`.
That covers every child, the availability and model-list probes and the Weekly Usage read as much as a request, and the Codex app-server, because a CLI installed as a script (pnpm's `codex`, a Node CLI under nvm) starts its interpreter by name from its environment, and a CLI found on the shell's folders and run with the daemon's would be reported ready and then fail.
A backend's config can carry a `search_path` of its own, which is how a test gives a stand-in script an interpreter only that value reaches without starting the developer's login shell (`hide-ai/tests/it/search_path.rs`); a CLI named by file with no `search_path` is run with the process's `PATH`, since nothing searched for it.
The tests that need a missing CLI name an absolute path that does not exist, because a bare name is looked up on the account's search, which asks the login shell.
A new agent is its declaration's `ai` row, one binding and one backend; the router, the settings and the core iterate `PROVIDERS` and name no provider.
The backends run on a node, never inside the core: the core's routers hold a `NodeBackend` per provider (`hide-core/src/ai.rs`), which carries each probe, model list, request and measurement to the node of the machine the agent runs on as a call and reads the answer back.
That machine is the core's own unless the operator placed the agent on a connected device (`AiMachines`, PRD wsl-device B11), whose node answers the same calls with the device's own logins, so no credential is copied between machines and usage counts on the device's account.
A device's link is looked up each time its agent is asked (`Runtime::linked_node`, which never wakes a device): a device that is not connected answers `Unavailable` and is not woken, and once it connects again the same backend asks it through its next link (B13).
A router holds what an agent answered for its availability window (30 s), so the label analyzer, which keeps its router across jobs, builds it again when the link of a device its agents are placed on changes, told by the link's host generation rather than by whether one is up (`AiMachines::facts`), so a drop and a reconnect between two jobs rebuild it too: the next label after the device is back runs there; suggestions and Memory build a router for each run.
The same facts carry the version of each profile item the order asks, as its machine lists it: when one is deleted or edited, the runtime tells the analyzer, which lets its router go at once on its own thread, even with no job to come (word that waits is not sent again, and the thread reads the profiles as they are when it takes it, so edits during a long request queue one word, not one each), so the old backends are released off the runtime's lock, and the next job asks the profile as it is now; a Memory pass that asks it stops, as a settings change stops it, and a profile no router asks changes nothing (B21).
The release goes to the link the backend last asked, without a lookup, because a router can be dropped under the runtime's lock.
The node keeps one real backend per core instance in a registry capped at 64 per link (a few routers, each with one backend per registered provider) (`hide-host/src/ai.rs`), refuses the next, and drops an instance when the core's `NodeBackend` is dropped or the link that asked for it ends, so a router rebuilt for a changed model choice ends the old child.
GitHub reads stay on the core's own node: a device still refuses `Gh` and the usage reads (PRD wsl-device D-18).
A request reports progress once a second while it runs, and a cancel in the core stops the node's request through that report.

- `codex`: `codex app-server --listen stdio://`, the official JSON-RPC surface of the Codex CLI, driven with an ephemeral read-only thread, the feature's system prompt as the base instructions, every optional feature disabled, and the feature's output schema attached to the turn as `outputSchema` in `Schema` mode or named in the base instructions in `PlainJson` mode (see the answer modes below).
  The default model is `gpt-5.6-luna`.
  Availability is read from `account/read`; the thread leaves nothing in `~/.codex/sessions`.
  `codex exec` is not used.

  `hide-ai` owns this process (see [Process ownership and budgets](choice-and-process.md#process-ownership-and-budgets)).
  It runs the app-server under a private, owner-only (`0700`) `CODEX_HOME` in a temporary directory (`$TMPDIR/hide-ai-codex-home-<pid>-<nanos>`) that is created holding nothing but a symlink to the user's `auth.json` (in Codex's own folder as its default account reads it, `hide_agent_adapter::resolve` with the process's `CODEX_HOME`: a set `CODEX_HOME`, else `~/.codex`; an empty one is unset, as Codex reads it, and a relative one leaves the provider unavailable), and no `config.toml`.
  The app-server then writes its own state beside the symlink (`installation_id`, `models_cache.json`, its sqlite databases, `shell_snapshots/`, `skills/`, `tmp/`; 2 to 5 MB a session, measured 2026-09-20), but no `sessions/` rollout, so the ephemeral thread leaves no transcript.
  A model list therefore reads the model and the effort the account is configured with from that file itself, starting no second app-server (`codex_home::configured`): its `model`, else the entry `model/list` marks `isDefault`, is the list's default (`Model::default`), and its `model_reasoning_effort` is every model's default effort, else each entry's own `defaultReasoningEffort` (`Model::effort`).
  A file that cannot be read, or whose selected `profile` names either, leaves the list with neither, since what a session runs is then not known: codex-cli 0.179.0 refuses a file that selects a `profile` (measured 2026-12-24).
  Each entry's `supportedReasoningEfforts` are the efforts it takes (`Model::efforts`).
  With no config the app-server starts none of the MCP servers the user's real config declares, which measurement (2026-09-17) showed `-c mcp_servers={}` and a per-thread `config` override both failed to prevent.
  The directory is removed when the session ends; if the account's folder cannot be named, the directory cannot be made, or the symlink fails for any reason but a missing privilege, the request fails with `ProviderUnavailable(codex_home_unavailable:<stage>:<kind>)` (stage `account`, `mkdir` or `symlink`) rather than falling back to `~/.codex`.
  An owner that ends without running `Drop` (a `kill -9`, or a process exit while a session is open) leaves its directory behind, so every `CodexAppServerBackend` sweeps them when it is built, on a thread of its own (`hide-ai/src/codex_home.rs`).
  The sweep removes a `hide-ai-codex-home-<pid>-<nanos>` directory under `$TMPDIR` only when it is a plain directory the current user owns and no process has that pid; a pid that is alive keeps its directories even if it was reused by an unrelated process, because a dead owner's leftover costs disk while deleting a live owner's breaks its app-server.
  A name that does not parse is never touched, symlinks are never followed, so the user's `auth.json` stays, and one sweep removes at most 32 directories so a backlog (344 dead owners' homes on one machine on 2026-09-28, counted by checking each name's pid with `kill -0`) is cleared over several starts.
  A sweep that removed, failed to remove or could not read anything logs `ai.codex_home.swept` with `removed`, `bytes`, `failed`, `unreadable` and `capped`, plus `first_error=<kind>` when a removal or the directory listing failed (a listing error ends the sweep early); a temporary directory it could not read, or a sweep thread that could not be started, logs `ai.codex_home.sweep_failed` with the stage and the error kind.
  The credential file is referenced through the symlink and never read.
  codex's own token refresh writes through it to the real file: from `rust-v0.167.2` the default `file` credential store resolves the link chain to the real file and renames a temporary file over it, holding the lock `auth.lock` in that real folder, and `rust-v0.155.1` opens `CODEX_HOME/auth.json` for truncating write; either way the symlink is followed and survives, and the refreshed token lands in the user's file (read from `codex-rs/login/src/auth/storage.rs` at both tags).
  A copy of `auth.json` is no alternative: a refresh token is good for one use (`refresh_token_reused`), so a copy that refreshed and could not write back would sign the user's own Codex out.

  An account that may not make a file link (Windows without Developer Mode or the link privilege, `ERROR_PRIVILEGE_NOT_HELD`, with-hide/hide#2531) runs the app-server in its own Codex folder instead, decided by that failure, not by the system's name (`hide_platform::fs::link::needs_privilege`); the empty private directory is removed, and `ai.codex_home.account` is logged with the app-server's pid.
  The folder holds the user's `config.toml`, so what it would add is switched off, each measured on codex-cli 0.155.1 and 0.167.2 on macOS (2026-11-13) and on 0.166.0 on Windows through `codex.cmd` (2026-11-14):
  every MCP server it declares, thread by thread, because Codex reads `config.toml` again at every `thread/start`, starts a thread's servers there and not at its own start, and merges an override into the user's table name by name, with no switch that turns every server off (`codex app-server` loads with no loader overrides, so `ignore_user_config` cannot be reached); so each request reads the declared servers with `config/read` from the thread's folder, project layers included, right before its `thread/start`, and switches each off in that thread's own `config`, `{"mcp_servers":{"<name>":{"enabled":false},…}}`, which keeps a name holding a `.` or a `"` whole; `config/read` lists the configuration's servers, not a plugin's, which the app-server does not start under `--disable plugins` (measured on Windows, codex-cli 0.166.0);
  every hook, Hide's own included (`--disable hooks`, also passed in the private home); its `notify` command (`-c notify=[]`); its developer instructions (`-c developer_instructions=""`); its skills catalog (`-c skills.include_instructions=false`); and its provider (`-c model_provider="openai"`), so the request goes to OpenAI on the user's sign-in on both paths.
  A turn whose request names no effort is sent the model's default effort, read once per session from `model/list` (`defaultReasoningEffort`), because the folder's `model_reasoning_effort` would apply otherwise.
  The thread is ephemeral there too, so the request leaves no rollout in `sessions/`, no line in `history.jsonl` or `session_index.jsonl`, and no entry in the conversation list (`thread/list`); the folder's sqlite databases, `models_cache.json` and `shell_snapshots/` are written as a Codex start writes them.
  A name the configuration no longer holds makes Codex refuse the thread (`invalid transport`), so a refused `thread/start` reads the servers again and, when they changed, is tried once more; a configuration `config/read` cannot answer refuses the request before any thread starts, since then no server could be switched off.
  One window stays open: a server the user adds between that `config/read` and the thread's own read of the file starts for that thread, a gap of 5 to 32 ms measured on macOS (codex-cli 0.155.1 and 0.167.2, 2026-11-14); closing it needs Codex to read a sign-in from outside its folder or a switch that turns every MCP server off, and [INSTALL.md](../INSTALL.md#what-each-system-supports) records it.
  Two things the private home keeps out reach a request there, with no switch to stop them: the folder's `AGENTS.md`, which Codex reads from its folder on every turn (`CodexHomeUserInstructionsProvider`, read at `rust-v0.167.2`), and a `config.toml` Codex cannot load, which fails every request while `model/list` still answers; [INSTALL.md](../INSTALL.md#what-each-system-supports) records both.
  Every key the start does not override reaches the request, so this path follows Codex's config keys as a deny-list; the settings Hide passes on both paths keep the two requests alike everywhere else.
  A `keyring` or `auto` credential store keys the entry by the canonical `CODEX_HOME` path, so a private home has no entry and the provider reports `needs_login`; that mode is not supported here.
  Shutdown is one graceful path on every exit (`Session::drop`, a session swap, an over-budget restart): close stdin (its EOF is the app-server's own shutdown signal and ends the whole tree), then SIGTERM, then SIGKILL, each after a three-second grace.
  After ten idle minutes with no completed request the app-server is shut down and `ai.app_server.idle_exit` is logged; the next request starts a fresh one.
- `claude`: `claude -p --output-format json`, print mode, one child process per request.
  Print mode is Claude Code's only official structured-output surface; there is no `app-server` equivalent in `claude --help`.
  It was excluded by decision until 2026-09-10, when that exclusion was withdrawn; terminal scraping and token reuse remain excluded, and the background AI boundary reads no credential file.
  The default model is `sonnet`.
  Availability is read from `claude auth status --json`: `loggedIn` decides `Ready` against `NeedsLogin`, a binary that is not on `PATH` is `NotInstalled`, and a probe that answers nothing readable is `Unavailable` rather than either guess.
  In `Schema` mode the answer is the result frame's `structured_output`, the field the CLI validated against the feature's `--json-schema`, and the `result` string is never parsed.
  In `PlainJson` mode (see below) the `result` text is parsed, which print mode prints as the object inside a fenced code block or plain, and the router's check against the feature's schema is what stands in for the CLI's.
  The prompt body travels on stdin, so no transcript reaches an argument vector or a process listing.
  Whatever the account's config says, the result frame is found in stdout as one object or as an array of events: with `verbose` on in `~/.claude.json` (the `/config` "Verbose output" toggle, which `--setting-sources ''` does not drop and no flag turns off) `--output-format json` prints `system/init`, the messages and then `result` as one array, and only the last `result` element is read (`result_frame` in `hide-ai/src/claude.rs`).
  Reading the object alone ended every request of such an account as `claude_no_result_frame:exit=0` and every `/usage` read as `no_result_frame` (with-hide/hide#1942); stdout with no `result` frame at all is still that failure.

  The child's argument vector is not a preference.
  Measured on claude 2.1.267, a bare `claude -p` carries the whole agent harness into the system prompt, 32,903 cached input tokens, and answers the wrong question: it reviews the transcript instead of classifying it.
  Adding `--system-prompt` with `--tools ''` and `--setting-sources ''` takes the same request to 1,188 input tokens and returns a schema-validated answer.
  Dropping any of those three is not a cost regression, it is a wrong answer, so `hide-ai/tests/it/claude_cli.rs` asserts the vector the child actually received.

  A model turn runs with thinking off where the model honours it: the child gets `MAX_THINKING_TOKENS=0` whatever the operator's environment says, and the same test file asserts the value the child received.
  Every model turn, with thinking on or off, also gets `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` whatever the operator's environment says, which writes its prompt cache for five minutes instead of an hour (see [Where the tokens go](usage.md#where-the-tokens-go)); the same test file asserts that value too.
  Print mode thinks by default, and a background answer is a short JSON object; on 2026-10-02 the context label spent a median 2,656 output tokens (at most 9,425) to return about 100, which put its median at 28 seconds and 43 of 252 requests past the 60-second deadline.
  No flag turns it off: `--settings '{"alwaysThinkingEnabled":false}'` left the thinking in place, and the variable removed it.
  Measured on claude 2.1.287 with the same label-style prompt, haiku with thinking answered in 56 to 81 seconds, haiku without it in 5 to 8 seconds but broke the prompt's rules (step verbs, listed items), and sonnet without it in 3.6 to 7 seconds with about 165 output tokens and the best answers, which is why `sonnet` is the default.
  That measurement does not hold for `claude-haiku-5-5`.
  Measured 2026-10-16 on claude 2.1.301 with a label-style answer of about 60 tokens, `claude-haiku-5-5` ignored the variable and `--effort low` alike and reported 384 to 403 `thinking_tokens` inside 460 to 739 output tokens, while `claude-sonnet-5-5` reported 0 and answered in 84 to 184.
  The result frame's `usage.output_tokens_details.thinking_tokens` is read for every Claude turn, and the attempt line carries it when it is above zero (see [Logging](selection-and-gaps.md#logging)), so a model that thinks anyway shows in the log instead of in the usage.
  A Hide AI setting that names a haiku therefore buys a cheaper token and several times as many of them; which of the two the subscription's limit counts is not documented, so compare the limit, not the token count, before choosing it.
  The rest of the vector keeps the turn from reaching anything else or outliving itself: `--strict-mcp-config`, `--disable-slash-commands`, `--no-session-persistence`, `--permission-prompts none`.
  `--bare` cannot be used: it reads `ANTHROPIC_API_KEY` only and never the OAuth keychain, so it is incompatible with the subscription login that is the user's own credential.

  A request asks for its answer one of two ways (`AiRequest.answer`, `AnswerMode`).
  `Schema` is `--json-schema`: Claude Code answers it with a synthetic tool call, which is a second model turn and a larger prompt, and the answer is the frame's `structured_output`.
  `PlainJson` drops the flag, names the schema in the system prompt and reads the one object from the `result` text (plain, in a code fence, or the span from the first `{` to the last `}`, the same reader as the text-mode CLIs); a `result` that holds no JSON is `InvalidOutput`, retried like any other, and the router validates the object against the schema either way.
  Measured on claude 2.1.301 with the same label-style input, `Schema` made two API turns, wrote 2,826 cache tokens and printed 184 output tokens on sonnet, and `PlainJson` made one turn, wrote 2,264 and printed 84.
  The schema rides in the system prompt, which is an argument of the child, so `PlainJson` is for short schemas only.
  Agent summaries, pull request summaries and worktree names ask `PlainJson`, because their answers are a few short fields; Project Memory keeps `Schema`, whose answers are long and strictly shaped.
  The mode is one contract for every provider that has a schema surface, not a Claude setting: Codex honours it the same way.
  In `Schema` mode Codex attaches the schema to the turn as `outputSchema`, which the Responses API enforces in strict mode; in `PlainJson` mode it names the schema in the thread's base instructions, sends no `outputSchema`, and reads the object from the agent message with the same reader.
  Strict mode is why: measured on codex-cli 0.163.0, a schema that uses `oneOf` or `uniqueItems` (the agent summary's turn-end schema uses both) fails every turn with HTTP 400 `invalid_json_schema`, so a `PlainJson` feature that sent its schema there never got an answer from Codex.
  The router's validation of the answer against the full schema is what stands in for strict mode, and an answer that fails it is `InvalidOutput`, never drawn.
  The text-mode CLIs have no schema surface, so the mode changes nothing for them.

  A feature may also name the reasoning effort it asks of a provider (`AiRequest.provider_efforts`, one entry per provider), which applies whenever that provider answers, first or as a fallback, unless the caller picked an agent and effort of its own (`AiPick`), which replaces it; a provider with no entry runs at its default (`AiRequest::effort`).
  Agent summaries ask Codex for `medium` and Claude for nothing, so Claude's thinking stays off: measured 2026-10-18 by re-asking real label turns on gpt-5.6-luna, `medium` turned none of 104 label answers from a question into done, while Codex's default turned one of 31 and `low` turned a done into a question.

  One child per request, never a persistent one: a second request to a live child reuses its `session_id` and the conversation accumulates.
  A cancelled or expired request kills the child, which is safe because print mode holds no state worth draining.

  The model list is the CLI's own.
  `ClaudeCliBackend::models()` starts `claude -p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --tools '' --setting-sources user --settings '{"disableAllHooks":true}' --strict-mcp-config --disable-slash-commands` in the same empty folder, writes one `initialize` control request to stdin, reads the `control_response`, and ends the child; no model turn is made.
  Each entry of `response.response.models[]` gives its `value`, the model a start passes, and its `displayName`, the name a menu shows where it differs from the value: a gateway's `ANTHROPIC_DEFAULT_OPUS_MODEL` leaves the value `opus` and names the gateway's model (`Model::label`).
  Each entry's `resolvedModel`, where it differs from the value, is the model a session started with it records (`opus` runs as `claude-opus-5-5`, claude 2.1.340 on 2026-12-09, `Model::runs`), by which a session's bar finds the entry its records name ([ADR 0026, What a reply ran with](../adr/0026-session-threads.md#what-a-reply-ran-with)).
  Entries that show one name are one choice, so the first is kept; `default` is left out because it is the empty choice every menu already has.
  The same response carries the logged-in account, which the parser never reads and nothing logs, stores or snapshots.
  The same child reads a second line, one `get_settings` control request, whose `applied.model` is the model a session runs with when a start names none, as the CLI resolved it from the settings, the variables and the account.
  It therefore reads the account's own settings, as a session there does, with their hooks off (`--setting-sources user --settings '{"disableAllHooks":true}'`; measured on claude 2.1.356, 2026-12-23: a settings file naming `haiku` answers `claude-haiku-5-5`, none answers the account's default, and no hook of the account runs), so a gateway the settings name moves the list as it moves a session.
  That entry of the list is marked (`Model::default`), by its value or by the model it runs as; one the list does not hold, or a CLI that does not answer, marks none.
  The same answer's `applied.effort` is the effort of the model the child is on, so once the list and its default are in hand the child is switched to each listed model in turn (`set_model`) and asked again (`ModelsRead`, `Model::effort`): the settings' own effort, or that model's where they name none.
  Each request waits for the last one's answer, since the CLI reads a second request before a switch is done.
  Measured on claude 2.1.357 on 2026-12-24 in temporary account folders: about 10 ms a model, no model turn, no request to the service for a listed model (one to an unlisted model asks it, so none is made), a settings file naming `model` and a `modelSettings` effort for two models left byte for byte as it was, each model answered with its own effort, and a gateway's model `high` where the CLI's own were `medium`.
  The input stays open for those questions for two seconds (`LIST_PATIENCE`; the CLI lists in about 0.1 s); past them it closes, so a wrapper that reads its whole input before it starts the CLI, and a slow CLI, still give the list and its default, with no effort.
  Everything after the list has one second in all (`EFFORTS_TIMEOUT`); a CLI that refuses a request, ends or does not answer leaves the list and its default as they were, those models with no effort.
  An entry's `supportedEffortLevels`, none where `supportsEffort` is false, are the efforts it takes (`Model::efforts`).
  The answer carries the account's whole settings, their variables among them, and only the model's name and its effort are read from it.
  The list is held for ten minutes (a menu opening is not a child start) and the child is bounded at twenty seconds; a list the CLI could not give is `ModelCatalog::Unknown` with `claude_models_unreadable:<stage>`, never a guess.
  The shape was observed on 2026-10-06 against the installed, logged-in CLI; the observed values (`opus`, `fable`, `sonnet`, `haiku` and full names) are the account's, not a contract, which is why they are read each time.
- `grok`, `pi` and `antigravity` answer in text through one shared one-shot runner (`hide-ai/src/runner.rs`, `text_cli.rs`).
  See [The text-mode CLIs](#the-text-mode-clis).

## The text-mode CLIs

Grok, Pi and Antigravity have no output-schema surface the way Claude Code and Codex do (agy's `--json-schema` cannot be used; see [Antigravity](#antigravity)).
Each is asked, in its system prompt, for exactly one JSON object matching the feature's schema, and the object is read back from the text it printed: the whole text, the body of a code fence, or the span from the first `{` to the last `}`, in that order.
The router validates every answer against the feature's schema, so a wrong shape is `InvalidOutput` whatever the CLI said.
A failure is classified from the CLI's documented exit codes and what it printed to stderr: an authentication word or HTTP 401 or 403 is `NotAuthenticated`, a rate or quota word or 429 is `UsageLimited`, an overload word or 5xx is `Transient`, and anything else is `CompletionUnknown`, because the child ran and the prompt may have been submitted.
Nothing the CLI printed on failure is kept; the error carries the provider and the exit status.

The shared runner starts every child through `hide_platform::process::OwnedChild`, so it dies with its owner and on every exit path.
It bounds standard output at 8 MiB and standard error at 64 KiB (more is `InvalidOutput`, never a larger buffer), ends the child at the deadline or when the caller cancels, and gives it either the process environment or the login variables plus the few it names.
A prompt or system prompt that must be a file is written by `PrivateFile` into a `0700` folder of its own as a `0600` file, removed on every path; a folder whose owner died is swept at the next start by pid, the same rule as the codex home.
The transcript never reaches an argument vector.

| Agent | Command | Prompt, system prompt | Read-only by | Models | Login |
| --- | --- | --- | --- | --- | --- |
| `grok` | `grok --prompt-file <f> --output-format json --json-schema <s> --system-prompt-override <sys> --tools "" --no-subagents --disable-web-search --max-turns 1 [--model <m>]` with `GROK_MEMORY=0` and `GROK_DISABLE_AUTOUPDATER=1` | transcript in a `0600` prompt file | no tool, no sub-agent, no web search, one turn | `grok models`: the `* <id>` line, which is the default (`Model::default`), and `- <id>` lines | `grok models` printing "not authenticated" is `NeedsLogin` |
| `pi` | `pi -p --no-tools --no-session --no-extensions --no-mcp --no-skills --no-prompt-templates --no-context-files --thinking off --system-prompt <sys+schema> [--model <m>] <instruction>` | transcript on stdin | no tool, no extension, no MCP, no session | `pi --list-models`, read tolerantly | `pi auth check --provider <p>` when the model is `provider/id` (exit 0 ready, 1 or 2 not), otherwise a non-empty model list |

Grok's answer is `structured_output` when present and its `text` otherwise.
Each CLI's own flags are the contract; a flag one of them stops accepting is a failed request that names the exit status, not a silent change of behaviour.

### Oh My Pi

`omp` background AI requires the user's **npm SDK installation** of `@oh-my-pi/pi-coding-agent` and a compatible Bun on the account's PATH.
Hide neither installs nor bundles either dependency.
Homebrew and official standalone binaries alone are not supported: they contain no importable SDK, and the CLI's prompt flags do not disable every ambient instruction, MCP and executable extension path.
That gap closes with an upstream CLI contract that guarantees complete isolation, or an officially supported importable SDK distribution beside those binaries.
An existing interactive OMP installation is not evidence that background AI can run.

The supported exact SDK versions are `18.7.0` and `18.12.2`; an unverified version fails before authentication or inference.
Each official package declares `engines.bun >=1.3.14`; the bridge checks the installed manifest's requirement against the running Bun, rather than inferring compatibility from a successful probe.
The bounded locator follows Unix npm executable symlinks and Windows npm's sibling `node_modules`; an SDK or Bun installed elsewhere must be made visible beside `omp` or on PATH respectively.
The Rust API also accepts explicit package and runtime paths.
Missing SDK/runtime, package identity, mismatched dependency versions, inaccessible public exports and incompatible runtime all return actionable `ProviderUnavailable` reasons.

`hide-ai/src/omp.rs` starts the private `omp_bridge.mjs` through the existing owned runner for each probe or turn.
It imports the installation's public `@oh-my-pi/pi-ai`, `@oh-my-pi/pi-ai/auth-broker/discover`, `@oh-my-pi/pi-catalog/models` and `@oh-my-pi/pi-utils/{logger,env,dirs}` exports after checking their package identities and matching versions.
It never imports the coding-agent harness, a user model module, settings loader or extension registry.
`discoverAuthStorage` and `storage.keys.getWithCredential` own login discovery, refresh and authorization; Hide does not parse, export, copy or log credentials.
The child receives the platform's restricted login environment and the variables of the agent item it reads for, so a profile's `OMP_PROFILE` selects that omp profile's own stored login; inherited API-key variables are not logins to it.
The model list is omp's bundled providers that have a stored login there, never a `models.yml` provider ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
A profile that runs omp through a wrapper is refused before anything starts, its list, availability and requests alike, with `omp_wrapper_not_supported`: the SDK runs no program, so the environment the wrapper makes would not reach it, and a list read without it would be another account's.
Auth config values beginning with `!` are refused rather than executed; custom credential commands, model aliases, extension providers and `models.yml` overrides are outside this contract.
The public SDK's native addon loader remains part of the trusted user installation, not an operating-system sandbox.
Compiled-mode and native-directory dotenv overrides are refused before the eager native root import; normal official native loading and its platform cache remain SDK-owned.
SDK usage/ranking probes and file/console logging are disabled.
Raw SDK request debugging is forced off before imports, including when home/profile dotenv files enable it.
After the SDK resolves the initial opaque credential, its public directory API moves diagnostic state to an existing private file root, so the OS refuses request-dump writes, including HTTP 200 streams containing 400/413 errors.
The opened auth store retains its own source; no credential is repacked or exported.
The private root makes the SDK's installation-ID lookup use its in-memory random fallback; ordinary protocol session identifiers and OS/CPU headers remain SDK-owned.
Synthetic fixtures do not establish paid-service acceptance of those changing installation identifiers or broker-backed refresh behavior.
The bridge fails before inference if the private SDK root cannot resolve to that file, for example when Windows home and temporary files are on different volumes.
The SDK may maintain its own credential state; Hide writes no OMP conversation or session.

Model discovery uses the bundled chat/tiny catalog for providers with a concrete configured credential source, filtered to `anthropic-messages`, `openai-completions`, `openai-responses` and `openai-codex-responses`.
Other transports are excluded because the single-request fetch boundary does not cover them.
The list is `Fixed`, not an assertion of the account's model entitlements; `Ready` means usable SDK/runtime and configured credentials, with service authentication checked only on a turn.
No credential means `NeedsLogin` and no model request.
The default model is `anthropic/claude-haiku-4-5`; choose a listed model for a different provider's login.

The feature supplies its system prompt and input unchanged, with only the shared JSON-schema instruction added to the system prompt.
The official transport's fixed protocol framing is preserved; it is not an agent harness or permission to add ambient instructions.
For Anthropic OAuth, upstream `buildAnthropicSystemBlocks` prepends the fixed Claude Code identity and a billing header before the feature system block.
The billing version fingerprint uses SDK constants and characters of the already supplied user input, and its attestation hashes the outgoing request body.
The bridge removes the ambient version override before inference and never overrides the catalog's `injectClaudeCodeInstruction` compatibility setting.
The sources are the pinned [Anthropic transport](https://github.com/can1357/oh-my-pi/blob/v18.12.2/packages/ai/src/providers/anthropic.ts) and [fingerprint constants](https://github.com/can1357/oh-my-pi/blob/v18.12.2/packages/ai/src/providers/claude-code-fingerprint.ts); the contract permits only this transport framing and unchanged feature content, with no user/project instructions, context, personal data or tools added.
The bridge submits one message and an empty tool list directly to `completeSimple`, with no project/personal context discovery, MCP, tools, session harness or auxiliary model work.
WebSocket transport and hidden inference retries are disabled; the fetch boundary aborts after the first HTTP refusal or transport error and refuses a second send.
HTTP 401/403, 429, other 4xx and 5xx become the existing authentication, quota, rejection and transient variants; a lost response after submission is `CompletionUnknown`, never silently replayed.
The existing router alone owns any visible retry/fallback and validates the JSON against the feature's schema.
Usage remains one unknown call, never totals counted from duplicate stream events.

System and input travel in a private temporary request file, never process arguments.
The runner owns cancellation, deadline, process-tree cleanup and bounded stdout/stderr; request files are removed on every return.
Bun's Unix parent-death watch and the platform's Windows kill-on-close job end the bridge if its owner crashes.
An abrupt owner exit skips temporary-file destructors; private files can remain until the system cleans its temporary directory.
Requests are capped at 1 MiB and inference response bytes at 8 MiB.
The `omp-contract` CI lane runs both real SDK versions, synthetic stored credentials and a substituted localhost catalog on macOS, Linux and Windows; it proves the SDK boundary, not a paid service login or the operator's installation.

### Antigravity

agy (`hide-ai/src/antigravity.rs`) has no switch that turns its tools off, so a request runs in a folder Hide keeps for it, `~/.hide/ai/antigravity-read-only`, whose own `.agents/hooks.json` refuses every tool call: one `PreToolUse` hook with matcher `.*` whose command is `exit 1` (PRD antigravity-first-class D-09).
agy refuses a tool call whose `PreToolUse` hook exits nonzero, prints what agy cannot read, times out or is missing, so that hook is fail-closed, and agy 1.4.0 loads a folder's own hooks only when the folder is in `trustedWorkspaces` of `~/.gemini/antigravity-cli/settings.json`.
The install kit makes the folder, writes the hook file and adds the folder's exact path to that list when it installs agy's hook, and a pass repairs any of the three that went missing or changed; switching agy off removes the folder and that trust entry ([agent-hooks.md](../agent-hooks.md#antigravity-hides-hook-block)).
The backend refuses a request unless the folder, its hook file byte for byte and its trust are all as the kit wrote them, and availability says why while they are not (`Unsupported`, with `antigravity_read_only_missing`, `antigravity_read_only_hook_changed`, `antigravity_read_only_untrusted` or `antigravity_settings_unreadable`), so the provider stays dimmed rather than running with tools.
An answer whose stream shows a tool step that finished (`step_update` with `step_type` `tool` and state `DONE`) is refused as `InvalidOutput("antigravity_tool_ran")` as a second line.
Measured against agy 1.4.0 on 2026-10-16 with a real account and the real home: in that trusted folder every tool call the model tried (`view_file`, `run_command`, `write_to_file`, `manage_task`) ended refused and the proof file was never written, and in an untrusted folder the folder's hook was not loaded.

The command is `agy --log-file <log> --input-format stream-json --output-format stream-json --disable-slash-commands --print-timeout <deadline>s [--model <m>] -p ""`, run in that folder.
The transcript and the schema request go on stdin as agy's one input message, `{"event":"user","message":{"content":...}}`; plain `-p` ignores stdin, and the transcript never reaches an argument vector.
`--json-schema` is not used: agy ends such a turn through a `finish` tool, which the folder's hook refuses, so the schema is asked for in the prompt as for the other text CLIs and the object is read from the `result` event's `response`.
A `result` whose `status` is not `SUCCESS` is classified from its `error` text by the shared rules.
Every child gets the login variables, `AGY_CLI_DISABLE_AUTO_UPDATE=true`, and a `PATH` naming a folder that does not exist, so every hook, the operator's global ones included, fails to start its shell, which agy also reads as a refused tool.
agy turns its update check off only for the exact value `true` (`hide_agent_adapter::ANTIGRAVITY_UPDATE_OFF`): with `1`, `TRUE` or `yes` agy 1.5.27 still started `agy --bg-updater` (measured 2026-12-10 in a scratch HOME), whose `agy --version` child, started from a process without a console, opened a terminal window on Windows (#3795).

A signed-out agy in print mode (`-p`, a request or `/usage`) starts its interactive Google sign-in: it opens the default browser on the sign-in page and waits for a one-time code that nobody can paste, because Hide's child is ended at its deadline (B32).
agy 1.5.20 has no switch that keeps print mode from doing so: `--help` names none, and `NO_BROWSER`, `AGY_CLI_NONINTERACTIVE_HEADLESS`, `AGY_CLI_INTERACTIVE_HEADLESS`, `CI` and a child with no controlling terminal all still started it (measured 2026-12-01 in a scratch HOME against a stand-in `open` that only recorded its call).
`agy models` is agy's own answer to whether it is signed in that starts none: signed out it prints `Please sign in to view available models` and exits within seconds, and `agy acp` answers `session/new` with `Authentication required`.
Signed in, it prints a line per model, the id a start passes and the name agy shows split by a tab (`gemini-4-neon-high`, `Gemini 4 Neon (High)`), and the list keeps both, so a menu shows agy's name (`Model::label`).
So Hide starts agy in print mode only after `agy models` listed a model: the `/usage` read asks it first, and a request runs only on the router's `Ready`, which is the same read; a missing opener on `PATH` (`open`, `xdg-open`, `rundll32`, which differ per system) is not what keeps a check from signing in.
An agy the operator starts in a pane signs in as it always does.

Every agy child Hide starts (a request, `agy models` and the `/usage` read below) writes its log to one file per kind in `~/.hide/ai/antigravity-logs/` (`request.log`, `models.log`, `usage.log`), which Hide empties before the child starts, so the folder holds the last runs of each kind and never more.
Two children of one kind can overlap (a label request and a Memory request, or two model-list probes), and the later one's emptying can then drop lines the earlier one wrote; nothing reads these logs, so they are not serialized for it.
Without `--log-file` agy leaves a log of about 20 KB in `~/.gemini/antigravity-cli/log/` for every process and never removes one: measured on agy 1.4.0 from 2026-10-16 to 10-18, the five-minute `/usage` read alone left 226 there.
agy appends to a file it is given, which is why Hide empties it rather than only naming it; it is emptied in place, so a child of the same kind still running keeps writing to it.
`--log-file` has been run against agy 1.4.0 on macOS only (`agy models` and `-p /usage`, 2026-10-18); on Windows and Linux it is unverified ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
A log file that cannot be made the account's own empty file starts no child: a request is `ProviderUnavailable` with `antigravity_log_unavailable:<error>`, the model list `Unavailable` with `antigravity_models_log_unavailable:<error>`, and the usage read fails with `antigravity_models_log_unavailable:<error>` at the model list it asks first (`antigravity_usage_log_unavailable:<error>` when only the usage log cannot be made).

Availability is `NotInstalled` when no `agy` is found, `NeedsLogin` while `~/.gemini/antigravity-cli` does not exist (agy has never been signed in there), `Unsupported` while the read-only folder is not ready, and otherwise what `agy models` answers: its `id<TAB>label` lines are the model list and make the provider `Ready`, a sign-in answer (agy 1.5.20's `Please sign in`, read by the shared sign-in words) is `NeedsLogin`, and anything else is `Unavailable` with the reason.
The default model is the CLI's own, so no `--model` is sent until the operator picks one.
The result's `usage.input_tokens` and `output_tokens` are the call's counts; no model is attributed here, because the request's conversation is also in agy's history, where the session usage reader counts it under no project.
Each request leaves a conversation in agy's history, because agy has no flag that skips it; it is filed under the read-only folder, which no checkout reads, so no project's Sessions, labels or usage page shows it.

Proof level, as of 2026-10-16: Claude, Codex and Antigravity have been run live (Antigravity's tool-free turn, above, and its `/usage` read); Grok and Pi are proven by scripted stand-ins (`hide-ai/tests/it/text_clis.rs`, which records the argument vector, the standard input, the working directory, the environment and the file contents the child received) because none is installed on the machine that built this, so their flags, exit codes, output shapes and login probes follow the CLIs' published documentation and are not yet observed.
Grok's `--tools ""` giving a tool-free run, where the validated object sits in Grok's JSON output, and the format of `pi --list-models` are the unobserved parts; the parsers accept more than one shape and an unreadable list is `Unknown`, not empty.
