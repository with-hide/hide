# The operator's choice and process ownership

- Code: `hide-ai/src/settings.rs`, `hide-ai/src/process.rs`, `hide-ai/src/item.rs`, `web/src/settings/HideAiTab.tsx`, `web/src/hideAi.ts`, `hide-core/src/model.rs`, `hided/src/demand.rs`
- Index: [AI_PROVIDERS.md](../AI_PROVIDERS.md)

## The operator's choice

Which agent answers, and which of its models, is a setting.
It lives in `~/Library/Application Support/hide/ai.json`, a sibling of Hide's own `state.json`, and `hide-ai/src/settings.rs` owns the path, the schema and the rule that turns a choice into a `RouterConfig`.
The file belongs to the machine that runs the core.

Hide writes it: the Settings Hide AI tab (`web/src/settings/HideAiTab.tsx`, rules in `web/src/hideAi.ts`) dispatches one `ai_settings` event per intent, the core applies it to the snapshot at once and queues the write, and the session-sync coordinator performs the write off the runtime mutex.
The core reads the file once, when this Mac's session-sync coordinator starts, and from then on holds the choice in the runtime, so a file edited by hand while `hided` runs is read at the next start.
The core's label analyzer reads the runtime's choice before each analysis, so a choice made in Settings reaches the next label without restarting anything, and an analysis already running finishes on the choice it started with.
A changed choice rebuilds the router, because a backend is constructed with its model; an unchanged one leaves the router and its sticky failover state alone.

The file names a provider, a model per provider, whether Hide AI is on, an ordered fallback list, the device each agent placed on one runs on, and whether agent labels are made at all:

```json
{
  "provider": "claude",
  "models": { "claude": "opus" },
  "models_version": 2,
  "enabled": true,
  "fallback": [{ "provider": "codex", "model": "gpt-5.6-luna" }],
  "agent_summary": true,
  "usage_limit": 95
}
```

`usage_limit` is a percent from 1 to 100 or `"none"`, written only when it is not the default 90; a file without it reads 90, and any other value makes the file malformed, which is reported and not guessed around.

`machines` maps an agent's id to the connected device it runs on, such as `{ "claude": "wsl-ubuntu" }` (PRD wsl-device B11); an agent with no entry runs on the core's own machine, and the field is written only when an agent runs on a device, so an older file runs everything on the core's machine.
A paired machine runs its own Hide and keeps its own Settings, so it is never such a device: its agents are not read or offered for this core's Hide AI, an event that names it is refused (`ai_settings.device_keeps_its_own`), and an entry that names a device which has since been paired is taken off, with the file written again (PRD device-connect-iroh, Settings per machine).
One item runs on one machine, so Runs on and a fallback entry never name the same item twice; `set_runs_on` keeps the place of an item that moves from the fallback list to Runs on, and `place` sets or clears it.
`routes_like` compares the places too, so moving an item to another machine rebuilds a held router.

### Agent items

Runs on and each fallback entry name an item, an agent and the profile it runs as (`hide_ai::Item`, PRD agent-profiles-phase2 D-07), so two profiles of one agent are two places a request can go.
The built-in default profile is the agent alone, and it is what every file written before profiles reads as.
A profile item is written as its agent with a `profile` field beside it, and its model and machine go in maps keyed by agent, then profile:

```json
{
  "provider": "claude",
  "profile": "p-work",
  "models": { "claude": "sonnet" },
  "profile_models": { "claude": { "p-work": "opus" } },
  "fallback": [{ "provider": "claude", "profile": "p-gw", "model": "glm-4.6" }, { "provider": "codex" }]
}
```

A file of default items alone is written byte for byte as before: `profile`, `profile_models` and `profile_machines` are left out when empty.
A Hide that predates items ignores those fields, so it reads Runs on as its agent's default and drops a fallback entry of the Runs on agent or of an agent already listed, and its next write drops the profiles; [INSTALL.md](../INSTALL.md#what-each-system-supports) records that limit.
`models` holds only what the operator picked, and `models_version` says so.
An earlier Hide wrote each provider's default model there itself, so in a file without that field an entry equal to its provider's default is no pick; an entry that differs, such as `haiku`, was and stays.
`ai_settings` with `model_auto` takes an item's pick away (`알아서` in Settings), and the snapshot's `model_picked` says whether Runs on has one.
An item nobody picked a model for is asked for its provider's default, except by Memory, whose reading of every conversation asks the provider's light model where the registry names one (`light_model`, `haiku` for claude; `AiSettings::for_memory`): nobody waits for that answer, so the cheaper token matters more than its seconds.
Measured 2026-12-29 on Memory's own system prompt over invented conversations of 6 and 24 turns, 8 runs a model with thinking off: haiku answered in 6.9 to 9.1 s and sonnet in 4.8 to 7.4 s, both found all four things to remember, and haiku cost about a tenth.
`hide memory add` has its caller waiting and asks the model the rest of Hide AI uses.

A profile item with no model of its own takes its agent's registry default, never the default item's choice, because a profile can run another provider's models.
Another item of the Runs on agent may be a fallback; `add_fallback` refuses only the Runs on item itself and an item already listed.
`models_by_item()` and `machines_by_item()` are what backends are built with: every agent's default item, and each profile item of the order.

A profile item runs on its machine as that profile: the core builds its `NodeBackend` with the profile in `BackendSpec::profile`, and the node resolves it as a start would (see [A profile's model list](#a-profiles-model-list)), so the request goes to that profile's account.
Codex keeps Hide's private `CODEX_HOME` and links the `auth.json` of the item's account, or runs in that account's folder where the link needs a privilege the account lacks (see the codex bullet under [Providers](providers.md#providers)), so the request is that account's and never appears in its conversation list (B19).
A profile item is asked only while its machine lists the profile (`ItemProfiles`, what each machine's profile list says, kept by the runtime): one its machine no longer lists, or a machine that lists no profiles, as an older node that would read no profile field and run the agent's default account, is answered `profile_missing` without asking the machine, and a delete that lands between the list and the call is refused by the node with `NotFound`, which the core reads the same way: the item cannot answer, the router passes over it, and the refusal says so (B6, B21).
Any other refusal keeps the machine's own sentence, as a node at its cap of backends (`Unsupported`): the profile is there and the node is full.
Such an item stays in the file and in the snapshot with `profile_missing`, dimmed on the screen as a missing profile, until the operator removes it; Hide never takes it out of the file.
Each connected device's items are its own profiles, read with its own logins; a device whose Hide keeps no profiles offers its agents' default items alone (B6).

`enabled` is the Settings › Hide AI switch and is on when the field is absent.
Off, `AiRouter::execute` returns `AiError::Disabled` at once and asks no provider anything, and a feature treats it as nothing to do, never as a failure.
`fallback` is the list of providers a request may move to, in order, each with the model it is asked with (absent means that provider's own default); it is empty when the field is absent.
A provider the registry does not know is ignored wherever it appears, so a file written by a newer Hide still reads, and `models` keeps the keys it does not know.
This includes retired `gemini-cli`, `gemini` and `cursor` ids: a saved retired choice becomes unchosen, with the internal default `claude` but request routing disabled until a supported agent is selected through the existing first-run or operator choice.
Retired fallback entries are ignored, their raw per-provider model entries survive rewrites, and neither their program nor a replacement provider is asked a model request before that selection.
`AiSettings` is the one owner of the rules: `set_runs_on` removes the chosen item from `fallback` and adopts the model it had there, `add_fallback` refuses the chosen item and a duplicate (`FallbackRefusal`), `remove_fallback` and `set_fallback_model` edit one entry, and `models_by_item()` is the model of every item for building backends.

`agent_summary` is the Settings › Hide AI › Features Agent summaries switch (PRD overview-request-view D-11), on when the field is absent.
Off, the label analyzer asks nothing and cancels the request it is running, and no surface shows a label; worktree naming and Project Memory keep their own switches.
Turning it does not rebuild the router, because it is not part of the router's choice.

`memory` is the Settings › Hide AI › Memory switch for every project, on when the field is absent and written only when off.
`memory_told` is the version of Memory's disclosure the operator answered, from the one-time notice, the Hide AI tool or Settings; until it is the version this build's Memory sends under (`hide_memory::MEMORY_DISCLOSURE_VERSION`), the snapshot's `memory_notice` asks for the answer and no project's Memory is turned on by itself.
`memory_since_unix_ms` is when Memory was last turned back on for every project, so what was said while it was off is not read; it is written only once that happened.

The defaults are the registry's own constants: `claude` with `sonnet`, `codex` with `gpt-5.6-luna`, and the CLI's own model for every other agent.
`provider` is in the file only once it was chosen (`AiSettings.chosen`), so a file that only turned a switch makes no choice for the operator, and a settings value with nothing chosen asks no model anything (`router_config().enabled` is `enabled && chosen`).
`AiSettings::provider_for_first_run(availability)` is the one rule for what a first run chooses: the first provider in the fixed order that is `Ready`, and none when none is, which leaves the feature off until the operator chooses.
The core applies it, not the settings crate: while nothing is chosen and Use Hide AI is on, the coordinator asks only the agents that are switched on in this Mac's kit and installed whether they are signed in (`AiRequest.selecting`, availability only, no model list, every five minutes while the tab is closed and at once while it is open), and the first of the fixed order that answers `ready` is chosen with its default model and the choice is stored (D-18, D-27).
Each connected device's switched-on agents are asked the same way (`AiRequest.devices`), and only once every agent switched on here has answered and none is signed in is the first agent signed in on a device chosen, in the devices' registered order, and stored with its device (PRD wsl-device B11).
A stored choice is never replaced by that rule, an agent that is not switched on in the kit is never chosen by it, and with none signed in nothing is chosen and Hide features run without a model; signing in later is noticed without any setting being touched (B45, B47, B48).
A file Hide wrote while `haiku` was claude's default names it like any other choice, so it keeps haiku until the operator picks a model or `알아서` in Settings.
A file that is not there means nobody has chosen, so the defaults stand and nothing is reported.
A field that is missing takes its default and a field the crate does not know is ignored, so an older Hide reads a file a newer one wrote.
A file that exists and cannot be read is never taken as the defaults in silence: Hide states the reason on the Hide AI tab and writes an `ai_settings` `settings.unreadable` record to its diagnostic log, and only then do the defaults apply.
A write that fails says so on the same tab, because a choice the operator made and the file on disk must not silently disagree.
A write that succeeds marks the choice as chosen at once, so the tab stops calling it the default without waiting for the next launch to read the file back.
A session with no home directory to write to reports that on the tab for the same reason: the choice has already left the runtime, so it cannot be dropped quietly.

Choosing a provider changes which provider is asked first and nothing else.
Every feature, Project Memory included, asks the chosen provider and then the fallback list under the policy below, while the router's retry, cooldown, cancellation, duplicate-suppression, process, and budget rules apply to all of them.

The Hide AI tab reads `status.background_ai`, one section the core publishes (`hide-core/src/model.rs`, `BackgroundAiSnapshot`): `enabled`, `provider` (null until one is chosen) with its `profile`, `profile_missing`, `model` with `model_picked`, and `device` (null on the core's own machine), `chosen`, `agent_summary`, `memory` and `memory_notice`, one `providers` row per registered agent in the fixed order (`agent` is the shared agent adapter id; `state` one of `ready`, `needs_login`, `usage_limited`, `not_installed`, `unavailable`, `unsupported`, `unread`, `installed`, `login_checked`, `selectable`, `retry_at_ms`, `model`, `models`, `models_fixed`, `cli_default`, and `models_unavailable_reason`), then the rows of each connected device's agents with its `device_id`, the ordered `fallback` list with each entry's `profile`, `profile_missing` and `device`, and `refusal`.
A row's `profile_models` carry each profile item's own `state`, `message`, `selectable`, `weekly` and `past_limit` beside its list, read with the profile's account, which is what Runs on and Add agent offer.
An agent placed on a device that is not connected keeps a row whose state is `unavailable` with the code `device_not_connected`, and is not selectable until its device is back; a device's rows carry no weekly figure, since the usage reads are this machine's accounts.
Every reason in it is a code the shell turns into words, never prose, an account, a path or a conversation, and the cause of a failed model-list read stays in the diagnostic log (B68) as an `ai.models.unavailable` record with the agent and a `reason=` code, written when the reason first appears or changes and not on every read.
`ai_settings` carries `enabled`, `provider` (Runs on), `model` (for Runs on, or for an item in the fallback list, which keeps its own), `fallback_add`, `fallback_remove`, `profile` (the profile of whichever item the event names, absent for the built-in default), `device` (the connected device the `provider` or `fallback_add` agent runs on, absent or null for the core's own machine), `model_auto` (with `provider`), `memory`, `agent_summary` and the two observation hints; the core refuses an agent that the last read did not find selectable on that machine, or on a device that is not connected (`ai_settings.provider_not_selectable`), an unknown one (`ai_settings.unknown_provider`), a device Hide does not know (`ai_settings.unknown_device`), the Runs on agent as its own fallback (`ai_settings.fallback_is_runs_on`) and a listed one twice (`ai_settings.fallback_listed`).
`refusal` is how the label analyzer last found the chosen item (`AiStanding`, written on the analyzer's thread after each job): its `profile`, its reason class (`profile_missing` among them), the end of a usage limit when the agent said, and the listed item a request made now would run on (`using` with `using_profile`), or none when no listed item can answer, which is the Runs on row's reason (B41, B42; PRD agent-profiles-phase2 B18).
It is absent while the chosen agent answers and while Hide AI is off.

With Hide AI off or no agent chosen, the label analyzer answers every job as stopped without asking anything and the runtime says `agent_summary()` is false, so rows show the session's own text and a turn is made once it is on again; worktree naming returns the dialog's own name; Project Memory analysis waits (the project stays enabled, its saved Memory and Sessions keep working).
A request already running when the switch turns off finishes or is cancelled by the analyzer's own check, and `AiError::Disabled` reaching a turn is a wait (`AnalysisFailure::retry_after`), not a parked failure.

Project Memory's disclosure is version 3: analysis may go to the agent Hide AI runs on or one added under fallback, and with it the repository files a card cites and the instruction files the checks read (the repository's `AGENTS.md` and `CLAUDE.md`, the documents they link, and the operator's global instruction files).
Moving from version 2 to 3 turns every enabled Project off once; its stored Memory stays, and enabling it again accepts the new text.
A Memory analysis builds its router once, so one already running is stopped when Use Hide AI turns off or Runs on, its model or the fallback list changes (`Runtime::stop_memory_analysis_if_ai_moved`); the stored Memory stays and Retry starts a run on the new choice.
Opening a Memory store from the earlier version disables the projects that accepted version 1 until the operator accepts again; their stored Memory, search and Sessions stay.

Settings shows each provider's availability and the models it offers.
Both come from asking the provider, so no model list is written into the core or the shell; `AiRouter::availability()`, `AiRouter::models()` and `AiRouter::statuses()` are the source, and they cover every registered provider whether or not it is chosen.
`statuses()` answers each as a `ProviderStatus { provider, availability, selectable, parked_for }`: `selectable` is true for `Ready` and for a provider parked by a usage limit (it will answer again), and false for `NotInstalled`, `NeedsLogin` and `Unsupported`, whose `availability` carries the reason the screen shows.
An agent that is installed and not selectable is shown with that reason, never hidden.
Asking costs child processes, so the probe is a capability reader like the project panel's: the session-sync coordinator drives it, the work runs on a worker thread, the runtime mutex is never held across it, and it asks nothing at all once every model list was read and no screen that chooses a model shows.
The core reads each list once by itself: an agent's own and each profile's at its version now, on its own machine and on every connected device (`Runtime::model_lists_unread`), so a surface that names a model or marks a default never has to ask for the read, and one drawn right after Hide starts shows the default as soon as that read lands.
That read starts every agent's program, so it waits while the install kit has a pass queued or running on a machine or the first run's choice of agents is open (`Runtime::kit_holds_agent_files`): agy started then writes its own copy of `settings.json` back over what the kit added, and its setup stays failed or outdated.
A screen that shows the agents or chooses a model, the first run's own among them, and `hide agent catalog` read at once, so those can still meet a pass (with-hide/hide#4001).
A list that could not be read counts as read and keeps its reason; a surface that chooses a model asks again while it shows.
In the web shell the daemon holds that flag for every connected page: each page reports only its own demand, and a page that closes or disconnects releases it (`hided/src/demand.rs`).
With no window attached and no list left unread, or no engine to read for, the coordinator asks the probe for nothing on every wake (`provider_probe_reads` in `hide-core/src/session_sync/coordinator.rs`), so its worker drops every router and profile backend and their app-servers end with the reader, not at the ten-minute idle exit; that answer is not published, so `hide agent catalog` keeps the lists last read.
A read covers the core's own machine and every connected device this core runs, each with its own logins and settings, and `hide agent catalog --device` answers from that device's rows: its models and, as `cli_default_model`, the one each agent runs there when a start names none (`Runtime::provider_on`), null until the list is read and where the CLI does not say or runs one it does not list, never the model Hide AI asks its own requests of (with-hide/hide#3846).
A read while a window is attached but no screen reads model lists answers each agent's availability with no list (`ai::NOT_OBSERVED`), and the runtime keeps that agent's earlier lists (`kept_lists` in `hide-core/src/runtime/agents.rs`), so a phone's mission card and the core's texts name a model the same whether or not a screen reads lists now; after Hide starts, until the first read lands, they name the model by its id as launched.
A read under way when the window leaves stops at the next profile or device it would start: those are not asked.
The agents' own availability and model lists it is already asking, for this machine or for a device, are asked to the end, each call within its own limit; the next read then releases every backend.
`scripts/check-capability-readers-off-lock.sh` asserts that structurally, by name.

### A profile's model list

An agent's profiles (PRD agent-profiles-phase2 D-09) each have a model list of their own, read the way a start of the profile runs, because a profile's account, variables or wrapper can point the agent at another provider: a gateway wrapper around Claude Code names the gateway's models.
The core asks for it beside its agent's list, once by itself and again while a screen reads model lists (Settings, a start surface, or a drawn mission map), for every profile of the machine a start may take (`AiRequest::items`, `Runtime::ai_items`).
Each profile is read on a backend of its own (`NodeBackend` with the profile's id in `BackendSpec::profile`), kept per machine and profile while the screen reads and built again when the profile's version moves, at most 16 a machine; past that a list is answered `model_reads_full`, never with another backend.
The node resolves the profile from its own profile file as a start would (`hide_host::profiles::ai_run`): the account's variables, then the profile's own, and its wrapper, found on the account's search; the core never names an account's folder.
A profile the node cannot run is refused before it takes a backend's place.
Every backend reads with that `ItemRun` (`hide-ai/src/program.rs`): a child gets its variables on top of its usual environment, and a wrapper is started in the agent's program's place with the agent's own arguments, a Windows batch file through `cmd.exe` as any found batch program.
Codex still runs under Hide's private `CODEX_HOME`, linking the `auth.json` of the profile's own account, so a profile's `config.toml` is not read there, except on an account that may not make that link, where it runs in the profile's folder with that file's servers, hooks and instructions switched off (see the codex bullet under [Providers](providers.md#providers)); omp refuses a profile with a wrapper (see [Oh My Pi](providers.md#oh-my-pi)).
A read starts the agent's CLI, so the state that CLI updates on its own at every start may change: Claude Code's `.claude.json`, its plugin cache and its telemetry queue in the account's folder.
What the operator edits (`settings.json`, the sign-in, `CLAUDE.md`, the hooks) and the conversations do not.
A list that cannot be read is answered with its reason, which the core logs once per change (`ai.models.unavailable` with the provider, profile and machine), and the screens and `hide agent catalog` offer the agent's own list in its place (`models_from_default`); nothing is shown as a banner.
What was logged of an item goes with it: when the screen closes, the profile is removed or its device is gone; a profile past the cap stays logged once while it is asked.
Each list says the profile version it was read for, and a list counts only at the profile's version now: after an edit, the list read before is no list of it until the next read lands.
Which agents list a custom or gateway model a profile configures is the support table's ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
The snapshot carries each list beside its agent's row (`BackgroundAiProviderSnapshot::profile_models`, with `model_labels` for the names Claude Code shows), and the web shell reads an item's list with `catalogFor(ai, kind, { id, version })` of the chosen machine's profile.
The web shell keeps no profile's list of its own: the snapshot keeps the last read until the next lands, and only an agent's own list is kept for the page's life.
The connection protocol moved to 94 with `BackendSpec::profile`, so a device helper that predates it never answers a profile's read as the default account: a device's helper is replaced by this build's on its next connection.

### What leaves the machine

Hide AI sends redacted conversation summaries, Project Memory batches, a pull request's title, body start, file names and check names (for a card's summary), and a suggestion investigation's record index, notebook and the redacted session excerpts, CI log ends and repository files its reads open to the agent the operator chose in Settings (Runs on) and to the agents the operator added under fallback, and to no other.
A registered agent that is neither chosen nor in the fallback list is never asked a request: its program may be installed and logged in, and it is only inspected, for the Settings screen, which starts no model turn.
Because the list is the operator's, adding an agent to it is the consent for that agent, and Project Memory's disclosure names it (its version moves when this description changes, so earlier opt-ins are asked again).

## Process ownership and budgets

A background feature asks a resident process for an answer, so `hide-ai` owns that process the way `oh-my-principle`'s resident-process practice requires: one spawn helper, one shutdown path, a child that dies with its owner, and caps that turn a leak into a reported failure rather than a larger number.
This exists because on 2026-09-17 a single label watcher (the retired plugin's process) held 1,699 `codex app-server` descendants and 11.6 GB for two idle days with no signal at all.

`hide stop`, and `hide connect` replacing a daemon of another build, send `hided` SIGTERM, then SIGKILL after five seconds if it has not exited (`hided/src/cli.rs`); `hided` turns SIGTERM and SIGINT into its graceful stop (`hided/src/lib.rs`), and dropping the core cancels the running label analysis, which ends its provider child, and joins the analyzer thread (`Core::drop`), so on that path no label request outlives the daemon.
On the SIGKILL path, and for a child no explicit shutdown reaches, a background AI child's end relies on the OS closing the inherited stdin pipe when the owning process exits.

Every child the crate starts goes through one spawn helper (`hide-ai/src/process.rs`), and the one-shot CLIs through the runner on top of it (`hide-ai/src/runner.rs`).
The codex app-server is owned through the stdin pipe it inherits: when the owner dies, the pipe closes and the whole tree ends, which is what makes a `kill -9` of the owner leave no survivors.
The claude backend and the text-mode CLIs start one child per request and kill it on every path.

The caps live in `RouterConfig` as measured constants, not settings (a setting with no value is unlimited, which is what a cap removes):

| Cap | Default | Measured against |
| --- | --- | --- |
| `max_in_flight` | 1 | requests running at once across the router |
| `max_per_minute` | 30 | requests admitted in any 60-second window |
| `max_app_server_descendants` | 4 | processes under the child the crate started, transitively, after a turn |
| `max_app_server_rss_bytes` | 1 GiB | resident size of that child and everything under it |
| `max_consecutive_restarts` | 3 | over-budget restarts before the provider is failed |

The two request-rate caps are checked before a request is submitted; crossing one returns `AiError::OverBudget { cap, measured }` at once and logs `ai.budget.exceeded`.
`OverBudget` is a refusal: it is safe to retry and it does not move to another provider, because the cap is the account's, not the provider's.
An in-flight request and any other provider are untouched.

The two process caps are measured after each codex turn (macOS `libproc`: `proc_listchildpids` and `proc_pidinfo`, no subprocess).
Crossing one logs `ai.app_server.over_budget` with the measured value and the cap, ends the app-server through the graceful shutdown path, fails the request with `OverBudget`, and lets the next request start a fresh app-server.
A request that completes under the cap clears the restart count; three consecutive restarts that do not clear it fail with `ProviderUnavailable(app_server_restart_cap)`.
On a platform without the kernel query the measurement is `Unavailable`: the process caps are not enforced and the log line says `measurement=unavailable` rather than a zero.
The label worker treats `OverBudget` as an environmental failure: it keeps the goal, drops the turn's line and end, and asks again after ten minutes, the same as any other environmental failure (`AnalysisFailure::retry_after`).
