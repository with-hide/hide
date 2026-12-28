# Selection, fallback, retries, logging and known gaps

- Code: `hide-ai/src/router.rs`, `hide-ai/src/usage_limit.rs`, `hide-ai/src/log.rs`
- Index: [AI_PROVIDERS.md](../AI_PROVIDERS.md)

## Selection and fallback

A request is asked of the chosen item and then of each item in the `fallback` list, in that order, once each, and of nothing else (`RouterConfig::priority` is exactly that list of items).
Everything the router keeps about who answered (availability, cooldown, the usage limit's readings, the degraded record, the last answer) is keyed by item, so another item of the same agent can answer when one cannot; a log record names a profile item's profile beside its agent.
A provider that is registered and not on it is inspected for Settings and never asked, so a login the operator never meant to use is not spent.
While nobody has chosen, the internal default is `claude` and request routing is disabled until the existing selection rule or the operator chooses a supported provider.

One request has one overall deadline: its own deadline times `overall_deadline_factor` (2), capped at `overall_deadline_cap` (90 seconds) and never less than its own deadline.
Every provider and every retry gets what remains of it, and once nothing remains the request ends with the refusal it last saw (`ai.fallback` is not logged for a hop that was never taken).
A fixed 30 second request therefore spends at most 60 seconds across all providers, where the old one-deadline-per-provider rule could spend that many times over.

`AiRouter::provider_state()` answers the standing question a result alone cannot: the `selected` provider is the one the priority puts first, `active` is the provider a request made now would run on, and `degraded` says why `selected` stepped aside and what remains of its wait.
`active` is `None` when every provider on the list is degraded, which is a reachable state, and is reported rather than filled in with a provider that cannot answer.
`AiRouter::last_answered()` names the provider that most recently produced an answer, which is the only way to say "answered by the fallback" after the request that did so has returned.
`provider_state()` is a query: it never logs and never runs a request, though it may refresh a stale availability answer, which is what makes a return to the selected provider visible.
`availability()` still reports each provider's own reason next to it.

Every failure is one of two families.
A refusal (`ProviderUnavailable`, `NotAuthenticated`, `UsageLimited`, `Unsupported`, `Transient`) means the provider never took the request, so asking again repeats nothing.
A `Rejected` request is a refusal that is retried like an `InvalidOutput` and reported to callers as the same `invalid_output` class.
An `InvalidOutput` from a backend is not a refusal: the backend had the prompt and its answer was unusable, so a model turn may have run, and the usage ledger counts it as an unknown call (see Counting Hide AI's own usage).
A completion-unknown outcome (`Timeout`, `Cancelled`, `CompletionUnknown`) means the request was submitted and its fate is not known: the deadline passed, the caller cancelled, or the connection or child was lost after `turn/start` went out.
The codex backend draws that line at the `turn/start` write: a lost child before it is `ProviderUnavailable`, a lost or unanswered `turn/start` and anything after it is `CompletionUnknown`.

A request moves to the next provider only on `ProviderUnavailable`, `NotAuthenticated`, `UsageLimited` or `Unsupported`, and the move is written to the log as `ai.fallback` with `from` and `to`.
`Unsupported` is what agy answers while its read-only folder is not ready, so a fallback list naming it moves on to the next entry.
A text-mode CLI's failure it cannot classify is `CompletionUnknown` and ends the request: moving it on could ask two agents the same question.
`Disabled` is neither a refusal nor a completion-unknown outcome; nothing was asked.

That move is sticky, so the reason outlives the request that found it.
A provider under an account-wide cooldown is not asked for an answer and is not asked whether it is logged in either: the cooldown already answers, and probing a provider that cannot answer for hours is the poke stickiness exists to stop.
A cooldown is the account's: items whose profiles run in one account on one machine share it (`RouterConfig::accounts`, a `SharedAccount` of the machine and the account, filled from each machine's profile list through `ItemProfiles`), since an account folder or name says which account only on the machine that keeps it, so the same path on two machines is two accounts; an item whose profile is in its agent's default account, which a wrapper or variables alone may point at another provider, is parked alone.
An outage or a missing login is remembered by the availability cache for its window instead.
When the cooldown expires the router drops that provider's cached availability with it, asks the provider once, and returns to it when it can answer; nobody has to tell the router the limit reset.
Because a sticky failover has no second provider to try, `ai.fallback` never fires again, so entering and leaving failover each get their own event: `ai.provider.degraded` names the selected provider, its reason and the provider now active, and `ai.provider.recovered` names the return.
Each is logged once per transition, not once per request.
A completion-unknown outcome is final: one call, no second attempt on the same provider, no attempt on another, because a duplicated completion is worse than a missing label.
An answer the schema refused is retried on the same provider only.
There is no silent fallback: the result names the provider that answered, the log names it too, and a failure says why none did.

## The usage limit

One setting, `usage_limit` (`hide-ai/src/usage_limit.rs`), says how much of an agent's week Hide AI may use for what it starts on its own: agent labels, Memory analysis, the card recheck and the pre-promotion check.
An agent whose weekly figure is at or past the limit cannot answer such a request, so the router moves on to the next agent of the same priority list as for any agent that cannot, and logs the move as `ai.usage_limit` with `reason=usage_limit`, the agent, its usage, the limit and `action=fallback` or `action=paused`, never any content.
It is not a second order and not a second list.
The judgment is a request-time check against a shared `UsageLimits` cell, not a flag on `AiRequest` (which crosses to the node): the core writes the limit and each agent's reading when either moves, a router reads them on its own worker thread, and a router built without the cell, or a request that names its agent with `pick`, is never judged.
The routers for what the operator waits on (worktree names, issue intake review), `hide memory add` are built without the cell, so the limit never delays them (PRD hide-ai-usage-limit D-03).
`statuses()` and `availability()` stay ungated, so Settings still lists a past-limit agent as signed in; only `active` in `provider_state()` skips it.

The figures are the weekly rows the toolbar's usage read already produces (`usage` through `weekly_reading()`, the seven-day account window with a percent and a future reset); no new read command exists.
Each item is judged by its own account's figure: a default item by its agent's row, a profile item by its account's row (the same `profile_weekly` the catalog reads), and a profile in the agent's default account has no figure, so the limit never holds it back (PRD agent-profiles-phase2 D-07).
Those rows are the core machine's accounts, so an agent placed on a device has no figure and is never held back by them: its usage counts on the device's account (PRD wsl-device B12).
With no window attached the same reader also runs while a limit is set and Hide AI is on and either the order is paused (only a fresh figure can lift it) or an agent worked in the last 30 minutes, so labels are not judged by a figure that is days old; that is at most one read per agent every five minutes and none while nothing runs.
Until the first read lands (one second after launch) an agent has no figure and is not limited.
An agent with no figure, or whose reading belongs to a window that has already reset, is never past the limit, and No limit judges nothing.
When every agent of the list is past the limit, or the list is empty because Hide AI is off, nothing is sent: Memory analysis reports `AiNotReady` and the pass builds no router, the label worker asks nothing (`Runtime::labels_paused`), and all of it resumes on the next usage read, settings change or coordinator wake after the limit is raised or the week turns.
A pause stops the asking only and takes no label already made off a row: a turn that ends during the pause loses its line and end as any new turn does, keeps the session's goal, and is asked once the pause ends.
So a row the operator read stays read through a pause and its end while its agent does nothing; before 2026-11-26 the pause took every label off the rows, so a read row whose block lay over an open question turned into that question and back, and turned unread, on each pause and resume ([status-model.md](../status-model.md#completion-is-separate-from-stopped)).
Entering and leaving the pause is one `usage_limit.paused` or `usage_limit.resumed` diagnostic each.
`hide agent catalog` answers a row's `past_usage_limit` by this same limit, so a Conductor holds back where Hide AI would; the operator's `사용 한도 무시` for an agent (Settings › Agents, [agents.md](../ui-behavior/settings-language-devices-agents/agents.md#agents)) makes it false on that agent's rows, says `usage_limit_ignored: true` there and leaves the figures as read, and Hide AI never reads that choice.
The limit belongs to the core machine like the rest of `ai.json`, so a window on another device shows the core's value and its choice is applied there.
The snapshot carries `status.background_ai.usage_limit`, each agent row's `weekly` and `past_limit`, and the refusal's `past_limit` reason with `used_percent` and `limit`; they change only when a figure, the limit or the refusal changes, so an unchanged usage read publishes nothing.

## Retry policy

- `Transient`: exponential backoff, at most four attempts on the same provider.
- `InvalidOutput`, `Rejected`: at most two attempts, because the input is deterministic; a backend-side `InvalidOutput` may have spent tokens and is counted as an unknown call, while an answer rejected by schema validation keeps its reported usage.
- `Timeout`, `Cancelled`, `CompletionUnknown`: no retry anywhere; the caller decides what to do with the turn.
- `Internal`: the request's leader thread panicked; every caller waiting on the same intent receives this error, the intent's key is freed, and the next call starts fresh.
- `NotAuthenticated`: no retry; availability is re-read after its cache window.
- `UsageLimited`: an account-wide cooldown on that provider, the provider's reset time when it reports one and ten minutes otherwise; every subject waits together.
  `codex` reports its reset time from `account/rateLimits/read`; `claude` reports none, so it takes the default (see Known gaps).
- Duplicate suppression: a second request with the same feature id, subject id and input hash joins the in-flight one instead of starting a new call.
  The in-flight entry is owned by a guard, so a leader that panics still wakes its joiners and releases the key.

What the caller does after the router gives up is the caller's decision.
The label worker parks a turn for good on a settled failure and asks again after ten minutes on an environmental one (after the provider's reset time when a usage limit reports one); a turn end that timed out is asked once more before it is parked (PRD overview-request-view D-33), so a turn costs at most three requests.

## Logging

The suggestion investigation's own line is described under [The suggestion investigation](boundary.md#the-suggestion-investigation).
The router emits `ai.attempt`, `ai.request.finished`, `ai.request.joined`, `ai.fallback`, `ai.usage_limit`, `ai.provider.degraded`, `ai.provider.recovered`, `ai.budget.exceeded`, `ai.app_server.over_budget` and, once per UTC day, `ai.daily_rollup`; the codex backend emits `ai.app_server.idle_exit`, `ai.codex_home.account`, `ai.codex_home.swept` and `ai.codex_home.sweep_failed`.
A line carries the request id, feature id, provider, outcome class, attempt, duration, input length, output tokens and schema version; an `ai.attempt` line also carries `thinking_tokens` when the provider reported some above zero, and `effort` when the attempt asked its provider for one.
Every `ai.request.finished` of a provider that declares itself measurable (`AiBackend::measurable()`, today only codex, whose app-server is resident) also carries the app-server pid and the process measurement (`app_server_pid`, `descendants`, `rss_bytes`), or `measurement=unavailable` where the platform cannot measure it.
It never carries the prompt, the input, the generated text, a token, a file path from a transcript, or a provider thread id.
Hide's core writes the events of its own routers and backends (the label analyzer, the Settings probe and Project Memory) to its diagnostic log, `Logs/core.jsonl` beside `state.json`, as records with `component` `ai` and the event name as `kind`.
A backend's events are produced on the node; the node holds at most 256 of them per backend and returns them with the next answer to that backend, where the core writes them, and a held overflow arrives as one `ai.log.dropped` event with its count.

## Known gaps

- A Claude usage limit carries no reset time the code can read.
  The 429 result frame names the window only inside a localised sentence in `result` ("You've hit your session limit, resets 6:42pm (Asia/Seoul)"), so the backend reports `UsageLimited { retry_after: None }` and the router's ten minute default cooldown applies to a window that is really five hours or seven days.
  Keeping the shared default is a decision taken on 2026-09-10, not an oversight: a 429 result frame reports `usage` zeros and `total_cost_usd` 0, so the park is self-correcting at the cost of about a second of latency and one log line every ten minutes, and it is what notices the reset soonest.
  Closing this properly needs a structured reset field in the result frame, not a parser for that sentence.
- The Claude backend does not check that the configured model is one the account offers; the codex backend checks `model/list`.
  A model the account cannot use is therefore discovered as a request failure rather than as an availability state.
  The list `models()` offers is the CLI's own, read through `initialize`, so no model list is written into the code.
  The Settings model control always offers the configured model even when it is not on the provider's list, so reaching the screen never silently changes the operator's choice.
- While nobody has chosen a Hide AI agent, each agent switched on in the kit is asked whether it is signed in every five minutes (see [The operator's choice](choice-and-process.md#the-operators-choice)), and one that answers `needs_login` is asked again on the same timer, though nothing on that timer says its login changed.
  For an agent whose check starts its CLI (`claude auth status`, Codex's app-server, `grok models`, `pi auth check` or `pi --list-models`, and `agy models`, which starts agy's runtime for about 5.5 s) that is one process every five minutes for as long as it stays signed out.
  It has not been seen on a machine where an agent is chosen, since the timer asks nothing then.
  It closes when a `needs_login` answer is asked again only on a sign of a new login (Settings opened, or that agent's own login files changing), which needs each agent's login files measured, and Grok and Pi have not been run on the machine that would measure them.
- Grok and Pi have not been run live by this repository's checks; see the proof level under [The text-mode CLIs](providers.md#the-text-mode-clis).
- Antigravity's read-only rule rests on Hide's own folder and its trust in the operator's agy settings, not on a flag of agy's: if the operator takes that trust out, the provider dims until the kit's next pass puts it back, and a future agy that loads a folder's hooks differently would show as tool steps refused by the second check rather than as a silent tool run.
  Each request also leaves a conversation in agy's history under that folder; this closes when agy offers a print mode without tools or without history.
- A Claude usage limit has not been observed against the live account.
  The mapping was measured end to end instead, by answering the CLI's own API request with each HTTP status and reading the frame it printed; the run that measured it is local evidence, not a tracked file.
- Hide AI's counting is partial by design.
  An `InvalidOutput` or `Cancelled` attempt that did spend tokens (for example a result with no structured output or `error_max_structured_output_retries`, a Codex turn that completed with no JSON message) is counted as an unknown call, not with its tokens, because the error path carries no usage; an error frame's usage is not read.
  A `PlainJson` answer that holds no JSON (`claude_result_not_json`) is the same case, and the router's two attempts for it are two full-price processes where `Schema` mode retried inside one.
  Pi and Grok report no usage the code reads, so their calls are only counts of unknown calls.
  Unreleased experimental rows written before the separate `attempts` field keep their original per-model call count when read or extended; the original attempt boundaries cannot be reconstructed, so their historical count can exceed actual attempts.
  New attempts add exactly one known call regardless of model count; no migration guesses a correction to older experiment data, and a downgrade to that experimental writer can discard this new count when it rewrites a row.
  Calls before this feature are not backfilled.
- Weekly usage in the toolbar reads Codex's usage endpoint, with Codex session JSONL as an offline fallback only, and Claude Code's `/usage` text; the router's daily rollup is a log line, not a popover value.
