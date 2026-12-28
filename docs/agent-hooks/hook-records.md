# The global instruction and where a hook keeps its records

- Code: `hide-agent-hooks/src/delivery.rs`, `hide-agent-hooks/src/owed.rs`, `hide-agent-hooks/src/memory.rs`, `hided/src/hook_request.rs`, `scripts/agent_journey/hook_records.py`
- Index: [agent-hooks.md](../agent-hooks.md)

## The Hide global instruction

A session start also carries the Hide global instruction (PRD memory-self-improve D-23, D-29, D-31): `global-instruction.md` in the core's state folder (`hide_kit::layout::global_instruction`), Hide's own file of instructions the operator approved for every Project and every agent, never one of an agent's own global files.
The core reads it on the same `Memory` answer at `SessionStart` as Memory, in its own `global` field, whether Memory is on, off, unresolved for the checkout or unreachable, so a session in any Project and on any connected device gets it (`hide_core::global_instruction`, `hided/src/hook_request.rs`).
It goes in Hide's own `<hide-global-instruction trust="operator-approved">` block, before Memory's untrusted block, and under its own cap of 4 KiB and 1,600 estimated tokens, kept apart from Memory's 1,200, so it never shortens Memory's index or bodies (B4).
A file over the cap or not UTF-8 is given to no session, never cut, and each start it would have reached leaves a `global_instruction.not_given` diagnostic (B5); an empty file gives nothing.
The read is one bounded file read on hided's request task, outside Memory's one-second deadline, and the hook's own 1,250 ms Memory wait is unchanged (B31).
Claude Code, Codex and Antigravity get it at `SessionStart`; Pi and omp get it with their session's first prompt, beside the start guidance, once a session.
There the extension puts the start text and the Workspace note before the core's answer, so those two read them, then the global instruction, the Memory index and the open sessions: the same text in another order, and their open sessions give way by the same limit (`open_sessions_within_limit`); those hosts show the model the whole context, so the note is not counted there.
Grok's `SessionStart` cannot add context and an Antigravity session's own child sessions run no Hide hook, so neither gets it ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
A session on a device whose link is down gets no answer from the core, so it starts without the instruction and the hook records `memory.unavailable`, as it does for Memory; its first prompt after the link returns gets it, with the rest of what the start owed ([hook-report.md](hook-report.md#what-the-hook-returns-and-reports-back)), and so does the next session (B3).
A session started outside a Hide pane and outside a Hide Bot seat has no Hide hook identity and gets nothing; a seat's agent is answered as a pane's agent of its bot's default project, with its bot's own Memory beside its project's ([ADR 0068](../adr/0068-hide-bot-seat-hooks.md#a-seat-is-a-hook-caller)).

Because every session takes the file as the operator's own instruction, no agent writes it (D-07): the pre-tool hook refuses a file tool's write to it, a shell call with a word or redirection naming it, and a shell call that names it by its bare name beside a state folder or runs in one (`cd ~/.hide/state && ... >> global-instruction.md`, a `bash -c` script, an `eval`), in every session and Project and whatever the project's guardrails say (`hide_agent_hooks::global_guard`).
It looks for the file in every state folder the account's core can have, the folder the kit installed the hook for, `HIDE_STATE_DIR`, `$XDG_STATE_HOME/hide` and `~/.hide/state` (`STATE_FOLDERS`), and for the file a link at any of them points to; names are compared without case, as macOS and Windows find files.
Only a payload that names `global-instruction.md`, or the name of the file a link there points to, is parsed, so other calls cost a byte search and a link read per state folder; a payload that names it but was cut at the hook's read limit before Hide could read what the call does is refused rather than guessed.
The Pi and omp extension sends the helper the same calls, with no protection on as with one, through a prefilter the guard writes into it (`global_guard::prefilter_constants`: the file's name, the state folders from `STATE_FOLDERS`, and `namesGlobal` from `src/global_guard/names_global.js`), so it keeps no list of its own.
One corpus (`tests/fixtures/global-guard-corpus.json`) is run by the guard and by the extension's own tool hook: the guard refuses exactly the calls it marks refused, and every call it marks named, a refused one always among them, reaches the helper from the extension.
A file tool's read passes; a shell call cannot be told apart from a write, so one naming the file is refused, read or not.
Each refusal writes one `global_instruction` `guard.refused` line to `spawn-guard.log` with the runtime and the pane, never the command or its paths.
Pi and omp take the same refusal through the plugin helper: their extension sends a call naming the file to the helper whether or not a project guardrail is on.
It reads a shell call in the [syntax of the shell that runs it](guards.md#which-shell-reads-a-call), so in a PowerShell call `state\global-instruction.md` run in `~/.hide` names the file, as PowerShell runs it, where Git Bash would run `stateglobal-instruction.md`.
Like the guardrails it is a guard, not a security boundary: a script that spells the name another way is not seen, and the file stays a plain file the operator's own processes can change; a confirm before a hand edit counts is a follow-up, not this change.
The core follows a link at the file only to an existing regular `.md` or `.txt` file: through a link it never makes a file or a folder, and a link to anything else is read as an unreadable file, given to no session.

## Where the hooks keep their records

The hooks' records are the pane counts and turns, with what a session's start still owes it (`panes/`), the pane's plan (`plans/`), the failed reports (`last-report-failure.json`, `spawn-guard.log`) and what a hook could not deliver (`delivery-diagnostics.json`).
They live in the folder of the daemon whose state folder the hook asks, so a daemon reads what its own hooks wrote and no other Hide's:

| The daemon's state folder | Records folder |
| --- | --- |
| The account's own, `~/.hide/state` | `~/.hide/agent-hooks`, where every build so far wrote them |
| Any other, chosen by `HIDE_STATE_DIR` or `XDG_STATE_HOME`, as a test or a QA candidate's is | `<state folder>/agent-hooks` |

The choice is made by the folder and not by which variable named it: a daemon `hide connect` starts is handed its state folder through `HIDE_STATE_DIR`, and one naming the account's own moves nothing.
A folder `XDG_STATE_HOME` chose counts as a move, and is judged from the resolved state folder, so a hook that lost Hide's environment and one that kept it agree.
Hook, node, core and `doctor` all resolve it the same way, and the folder a daemon uses is the one its `hook-facts.json` first-run seed, its pane sweep and its diagnosis read (`route::records_in`).

One rule composes that folder with an installation (`route::records_of_state`, `route::pane_records_at`): the desktop app's panes, and the panes that name none, keep them in the folder itself as every build so far did, and a pane another installation started keeps them under `installs/<mark>` inside it, a short sha256 of the installation's name (`app` for the desktop package, `root:<helper root>` for a device helper's or a build Hide placed there).
Every record under that composition is the installation's, the failure record and the log too: a helper's refused pane record and its `spawn-guard.log` line sit beside the counts that helper wrote under its mark, so an installation's failure never overwrites another's current state, and the pane a start waits on is the pane `doctor`, its node and the journey find.
A helper an earlier build installed wrote every installation's records under `installs/<mark>/panes`; this build composes the same folder, so an upgrade reads them and nothing is lost.
A hook reads the installation from its pane (`HIDE_INSTALL`), a node from the installation whose panes it starts, and a core, the engine and the node's diagnosis are handed it by the process that owns the machine, never read from the environment they run in: a core, a node or `doctor` is told its daemon's state folder and its installation, so it reads the folder that daemon's panes' hooks wrote even where its own environment names another.
That composition is `records_of_state(home, state, install)`, and it is the one place that decides where a record lives: a hook calls it through `pane_records`, a node, the core and `doctor` call it with the state folder and installation they own, and a function that is already handed a records folder (`owed::folder_in`) only decides the name below it, never applying the installation a second time.

A record whose folder is not the one a reader resolves is read by no one, and a reader names the folder it read rather than the record it did not find.
`doctor` and the node's diagnosis are the readers that name a failure: they read the folder of the daemon whose state folder and installation they serve, so a helper's record under another mark is not theirs to read, and the operator's `doctor` on the account's own state folder is the one that reads the app's.
A helper whose installation the reader cannot know - a pane that named none but whose records an earlier build kept under a mark - is read by the pane's own hook and by no node: the pane record it writes next lands in the folder the reader resolves, and what the earlier helper wrote stays where it is, unread rather than guessed at.
Falling back to the account's own folder when the records folder does not read is never done: a refusal is the reader's answer, since a record read past a refusal would be attributed to a daemon that never wrote it.

A state folder that cannot be read is an answer of its own and never the account's folder: a folder that is missing, one this process may not read and one that is not a folder each keep their kind and a sentence that names the folder (`route::records_folder_of`), so every reader answers `io::Result` and none falls back to `~/.hide/agent-hooks`.
The route asks for the one records folder it names and never for a listing of the state folder: a hook may run where the state folder is searchable and its records folder is granted while the state folder's own contents are not readable, which is how the agent journey's write sandbox hands a pane's hook exactly the folder its records live in.
Listing the state folder refused every hook in such a run, so a state folder that denies its contents is met at `<state folder>/agent-hooks`, which that mode cannot stat either, and a records folder nothing has made yet is absence rather than a failure.
A hook whose route does not read writes nothing at all there - no pane record, no failure record, no log line and no delivery diagnostic - and creates no folder of another daemon's; the failure reaches the agent on standard error, and `doctor` and the journey name the same folder through `Diagnosis.records_error`.
An older build wrote a moved daemon's records under the account's `~/.hide/agent-hooks`, since it had no other place; they stay there and nothing deletes them.
The daemon reads none of them after the update and writes its own from its panes' next events, so what they held is read once more by no one: a pane's counts still come back from the state folder's `hook-facts.json`, its plan record is written again by its next letter pull or `hide task`, and a confirmation it owed ends at its deadline unsent as it would have anyway.
The one reading that is lost is the turn the older build last recorded, so a restore after the update may not name a cut-off turn once.

The guardrails policy (`guardrails.json`) and the folder-trust records are not among them: they hold what the operator chose for a machine, and stay at `~/.hide/agent-hooks/guardrails.json` (`guardrails::policy_path`) and each agent's own `-trust.json`.

## What a hook records when it fails

A hook that cannot get its answer goes on without it and records why in the hooks' `delivery-diagnostics.json`, private to the account, at most once per cause every ten minutes, with one JSON line on its standard error when it records.
The causes are a fixed list (`CAUSES` in `hide-agent-hooks/src/delivery.rs`), so the file stays small and holds no path or text.
A hook's request to its daemon (the letter pull, Memory) answers a reason for the step it stopped at, and each step has a cause of its own:

| Step | `hide` reason | Cause |
| --- | --- | --- |
| No daemon published its bootstrap socket for the state folder, and no device's node answers | `hide_unavailable` | `unavailable` |
| The record naming that socket is not the account's own and private, or names a folder that is gone | `invalid_bootstrap_socket_record` | `record` |
| Nothing took the connection at the socket the record or the pane's reference names | `hide_unreachable` | `connect` |
| The request was not written whole, because its time ran out or the stream broke; nothing ran | `request_unsent` | `unsent` |
| No answer came before the deadline; the command may have run | `request_timeout` | `timeout` |
| The answer ended, broke off, or was not one bounded JSON line for this request | `invalid_response` | `answer` |
| An answer came, but it does not name the pane's installation (an earlier build's, or another installation's); it is dropped ([More than one Hide on an account](installing.md#more-than-one-hide-on-an-account)) | `install_unconfirmed` | `unconfirmed` |
| Only a daemon or node of another installation answered, refusing the pane before anything ran | `other_install` | `other_install` |

The daemon's own refusals keep the causes a hook acts on (`ledger`, `capacity`, `identity`), and any other reason is `refused`; an answer with no reason is `format`, and `cli` means the helper could not form its request.
A letter confirmation the hook owes its pane's next turn end and could not keep is recorded as `owed_record` (its file could not be written, or would pass 64 KiB) or `owed_capacity` (64 panes already owe one) ([delivery.md](../delivery.md#a-confirmation-that-missed-its-hook)).
A model call Hermes's hook told that said less than a call must is `usage_call`, calls that could not be written yet and will be told again are `usage_record`, and calls that left at the size limit before their 45 days are `usage_capacity` ([hermes.md](hermes.md#what-its-model-calls-spent)).
The time an agent's one background process was last heard in, or the failure it ends, that could not be written or read is `shared_process_record`.
The `hide` whose request failed also writes `hook.request_failed` on its standard error, with the request id, the reason and the system's error kind.
Memory's request records an answer that did not come in time (the hook's deadline or the request's `timeout`) as `memory_deadline` and every other failure as `memory_unavailable`, with the step's cause kept beside it under `step`, so the file says where it stopped; a file an earlier helper wrote has no `step` and is read as it is.
A pane record that could not keep what a session's start owes it is `memory_owed_record`: the session goes on without what its start missed.
One that could not keep or give up the prompt a turn is still owed the letters of is `prompt_owed_record`: the letters wait for the next bell, and Grok's come at its next tool call or turn end, since the core noted that turn at the prompt ([delivery.md](../delivery/letters-while-working.md#a-letter-its-prompt-hook-did-not-bring)).
A Hide Bot seat keeps the same record under a name of its own, `hide-bot-seat-<reference>.json` from its capability reference (`pane::record_key`), so a start it owes is given with its next prompt as a pane's is, and no seat reads or evicts another's; a seat's record goes once its reference is gone, swept whenever a seat writes one (`counters::forget_ended_seats`).
Beside either it keeps under `stages` when each stage of that request ended, in milliseconds from the start of Memory's budget: `asked_ms` (the hook's input read), `connected_ms` (the stream to the daemon), `answered_ms` (the answer line) and `ended_ms`, a stage the request did not reach left out, so the next failure names the stage its time went to; the same object is on the standard-error line.
Each step has its own reason because they used to share one: every step answered `hide_unavailable`, recorded as `cli`, so a Windows hook that never wrote a byte to its daemon read like a missing `hide`.

## What the report records when it fails

The helper always exits zero and reads no more than its bounded standard-input prefix before writing applicable context.
A producer that never closes stdin is released after the 500 ms payload wait.
A hook that fails must never be what breaks the operator's agent.

Exiting zero is not the same as saying nothing.
The outcome of every report is recorded in the hooks' `last-report-failure.json`, in the records folder of the pane's daemon and installation ([Where the hooks keep their records](#where-the-hooks-keep-their-records)), so a helper's failure and the app's are two files in two folders rather than one overwriting the other: a failure writes the pane, the agent, the event and the cause `hide` answered (the causes of [What a hook records when it fails](#what-a-hook-records-when-it-fails)), and the next success removes the file, so it describes the hook's current state rather than its history.
One kept under the event `shared process` says how an agent's one background process stands rather than how a report went, so only Hide's script answering in that process ends it (`report::shared_process_answers`).
A report whose pane record could not be written is that same failure: the report still goes to the core with the session it names, and the refused write is the pane's recorded cause, so a start waiting for the session's identity is not left without both the identity and the reason.
One event's two steps are kept apart in that record: `kind` names which failed (`record`, `report`, or `record_and_report`), and `record_error` and `report_error` hold each step's own sentence, so a reader names the cause from `kind` and never from the words.
A record an earlier build wrote has no `kind`; it is an unknown kind with its original sentence kept, since the old plugin's turn path wrote refused records there too and guessing from the words would read one as a report.
Every failure is also a `report.failed` line in the hooks' bounded log, `spawn-guard.log`, with the pane, the agent, the event, the cause and the same `failure` kind, so a report that did not arrive stays on record after a later one clears the file (engineering rule 10).
A failure record and the log line it writes are both written, and one that cannot be is printed on the hook's standard error rather than dropped, since a failure record that is lost is the one `doctor` and Settings exist to show; when the record itself cannot be kept, both sentences are printed, the step that failed and the record that could not hold it.
The agent journey reads `kind` for its `hook_records` cause (`hook_record_refused`, `hook_report_failed`, `hook_record_and_report_failed`, and `hook_failure_unknown_kind` for a record with none), so a refused pane record inside a journey run is a named cause in the run's report rather than an exit zero with no identity.
It reads that record from the candidate's own installation folder by the route's rule and answers absence when nothing is there, never another installation's record: a pane id is reused across installations, so a name match under some other mark says nothing about the run's panes (`records_route::another_installations_failure_record_is_not_this_daemons` proves the same answer at the Rust reader).
When the hooks' records folder itself does not read, `Diagnosis.records_error` keeps that failure instead of an empty `last_report_failure`, `doctor` draws it as `Hook records unreadable: <cause>`, and the core logs it once as `agent_hooks` `records.unreadable` with the node and the cause, so a read that could not happen is never a clean bill.
A report the core refuses is also written to hided's diagnostic log as `agent_hooks` `status.refused` with the pane, the device, the agent and the reason.
A status report from a hook that named its pane is also logged when it does not reach the core as that pane's: `pane_auth` `hook.pane_unproved` with the pane and why its proof failed, when hided bound the caller by its folder instead (whose report the core then refuses as `agent_pane_required`), and `pane_auth` `hook.refused` with the pane and the reason, when hided refused it before the core.
Only the status report is logged, so a hook event adds at most one such line; the hook's own record of the failure stays as above.
`Diagnosis` reads it back as `last_report_failure`, `doctor` prints it as a `Last report failed:` line, and the Settings group shows it as an error note above the restart advice, because with a refused report on record a restart is not the fix.
The Settings screen learns of it through the existing kit worker, with the next diagnosis due one second after the previous read finishes while a window observes Settings (`settings_observed`, the same flag the Hide AI tab sets).
The same worker reads once at startup and after a successful install; ordinary refreshes stop when Settings is unobserved.
Diagnosis and installation are serialized, so a pre-install answer cannot overtake a later install, and neither read makes the session coordinator wait.
Shutdown stops admission, closes the fixed node to end its current call and joins the worker; a retiring answer is not published.
