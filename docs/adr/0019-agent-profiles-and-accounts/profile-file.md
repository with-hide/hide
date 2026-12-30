# A machine's profiles and their changes

- Code: `hide-host/src/profiles.rs`, `hide-node-link/src/profiles.rs`, `hide-core/src/agent_profiles.rs`, `hide-core/src/agent_profiles/`, `hide-core/src/runtime/agent_profiles.rs`
- Index: [0019-agent-profiles-and-accounts.md](../0019-agent-profiles-and-accounts.md)

## The node's profile file

Each machine's profiles are its node's, in one file in that node's state folder (`agent-profiles.json`, `hide_kit::layout::agent_profiles`), so a device's profiles name the device's own folders and stay with it (PRD agent-profiles D-04).
Only `hide-host/src/profiles.rs` reads or writes it, one call at a time, replacing it whole with the private access every state file has.
It holds each profile (`Profile`, with `removing` while it is being removed), each agent's default profile where that is not the built-in one, and the file's `version`, which every change raises.
At most 64 profiles, besides the built-in ones, and a file of at most 4 MiB are kept, and no more than that is ever read of it; a profile's own caps are `resolve`'s.
A file written by a newer Hide, or one that cannot be read, is refused and left as it is, and a kit pass then leaves every profile account as it is.

The core asks the node through four calls (`hide-node-link/src/profiles.rs`, protocol 86 for the first three and 88 for `ProfileLaunch`):

| Call | Answers | Does |
| --- | --- | --- |
| `ProfileList { values }` | the list, each profile with its variables' names (their values only with `values`, for the screen that edits it) its pieces as the kit judges them, and whose each account is | nothing |
| `ProfileApply { change, expected_version }` | the list after the change, the id an `add` made, or a refusal under the field it is about (`kind`, `name`, `account`, `program`, `env` with the variable's name, or `profile`) with nothing saved | `add`, `edit` (name, program and variables only: an account is fixed once added, D-24), `default`, `remove`; a list that moved since `expected_version` is refused as `conflict` and read again |
| `ProfileInstall { profile }` | the list | Reinstall of that profile's pieces, even those the operator took out |
| `ProfileLaunch { kind, profile }` | `ready` with how a start of the profile runs now (its name, account, version, the account's variables then its own, its program as the machine finds it, and the `hide` beside the node), `gone`, or `refused` with a sentence that names the profile and, when it is the cause, its program | nothing; asked when a start is planned and again when its executor asks for the profile ([Starting an agent with a profile](starts.md#starting-an-agent-with-a-profile)) |

Adding a profile expands a `~` at the start of its folder once, keeping a final separator, has `resolve` check it, then makes the folder it names and the agent's own folder in it private when they are missing and checks that each folder between them is a real folder of this account that no other can change (`hide_kit::prepare_account`, D-20, D-28); only then is it saved and its pieces installed.
A name is unique among the agent's profiles regardless of case, and no profile takes the built-in one's name.
Removing one marks it `removing`, which the list carries so a start can refuse it, and drops it as the agent's default; the kit takes Hide's pieces out of its account once no other profile runs there, and the profile leaves the file when the kit reports that, in the same call or in a later kit pass.
Every kit pass of the node hands the kit the file to read once the pass holds the account's lock (`profiles::source`), so the agent's switch, a Reinstall, an update and the device's removal reach every profile account as the file holds it then ([agent-hooks.md](../../agent-hooks.md#profile-accounts)); the module never holds the file while it waits on the kit, so the two locks are always taken in that order.

The core reads the list after each kit pass and after a kit read until it has one, with the runtime lock released (`crate::kit::read_profiles`), and keeps it on the machine's kit snapshot (`KitSnapshot::profiles`): names, accounts, programs and variable names, never a value.
The list carries the node-resolved `AccountKey` beside each profile (`ListedProfile::account_key`, node protocol 92); the core never reconstructs it from the account reference or folder.
Protocol 91 and other unaudited versions are refused at Hello, while the audited protocol 24 transition remains the built-in-default-only boundary.
`ProfilesSnapshot::in_account` owns the profiles of an account in automatic preference order, and `startable` owns whether an automatic default is usable; an explicitly selected or recorded profile is still refused by name when unavailable.
Each later kit read carries the kit's judgment of every profile, which the snapshot takes only for the version it holds, so a late answer about an earlier version is dropped (D-30).
A node that knows the calls and keeps no profiles (one without a state folder) refuses them as `unsupported`, a node on an older protocol the core still admits cannot read them, and either reads as `unsupported`: that machine offers only each agent's built-in default profile.
A list that cannot be read keeps the last one, marked `unreadable`, and why goes to the log.

## Changing a machine's profiles

Settings › Agents and `hide agent profile` change a machine's profiles through one path, `hide-core/src/agent_profiles.rs` (PRD agent-profiles D-05, D-33, B11).
The runtime plans the change under its lock from the list the machine last gave and the agents that run with each profile (`runtime/agent_profiles.rs`), then the node's calls run with the lock released, and the outcome is settled under the lock again: the new list goes into the machine's kit snapshot and a removal takes the profile out of every project that chose it.
A command runs those calls on the CLI request's own thread and prints the answer; the screen's `agent_profile_change` runs them on a thread of its own and answers in `status.agent_profile_answer`, which carries the screen's request id and, for an edit form, the variables' values the list never carries.
One change runs at a time on the whole core; another meanwhile is refused as `profile_busy`.
Both make the same checks and refuse by the same codes: `profile_invalid` (a malformed name, an agent Hide keeps no profiles for, an account for one that keeps none apart, a variable that is not `KEY=VALUE`), `profile_builtin` (the built-in default is never edited or removed), `profile_gone`, `profile_in_use` (an agent runs with it, a sleeping or dormant one included, listed with where it is, or starts with it, listed as starting with no pane yet), `profile_refused` (the node's refusal, with the field, a `profile_reason` code and bound the screen words in its language, and the English sentence the CLI prints), `profiles_unsupported`, `profiles_unread` and `profile_unanswered`.
An edit is made against the values the node lists then, so a field it does not name keeps its value; a list that moved since the plan was made is read again and the change made once more on it.
A start and a removal of one profile see each other under the runtime lock (`hide-core/src/launch/holds.rs`).
A start with a profile takes a hold when it is planned, before its machine is asked for the profile: a spawn, a task's or the start panel's start, a closed pane's reopen and a fork do, while a wake, a dormant start and a restore bring back an agent whose sleep, dormant or pane record already counts as using it.
A definite non-start releases the hold immediately, even when another copy of the request remains.
A start that ran or may have run hands its launch record through the same bounded hold table; completion wakes the existing session coordinator, and removal planning, removal rechecks, new start admission and publication take pending results under the runtime lock.
That transfer writes the record before releasing the reserved slot, with no protection gap; an unwind after submission transfers an unknown result too.
The record's `pending` flag protects an account before its agent is observed and ends when a matching agent is observed or its pane is authoritatively gone; it is the observed account that counts when a wrapper runs elsewhere, so the original profile is free.
It is deletion protection, never execution evidence: after `ready`, an unknown result with no observed agent conservatively protects its profile until the pane is removed.
Completion incorporates a session already observed while the worker returned, so it cannot restore `pending` or lose that session.
An in-process start sequence prevents an older completion replacing a newer record or its bound conversation, and successful callers write only the built-in default's record, leaving profiled records to the transfer.
Removing a device forgets its outstanding starts and removals.
A removal is refused while a hold stands, listing each as starting; a removal whose job is prepared marks the profile being removed with the list version it names, and a start of a marked profile is refused as `profile_gone`.
The mark goes when the node definitely refused the removal, or when a list at a version newer than the one the removal named shows the profile gone or not being removed, since a change applies only against its version; a list no newer than that, which may predate the profile or a late apply, or an answer that never came, ends nothing.
A removal made again on a list that moved is checked again under the runtime lock as its plan was (`Runtime::recheck_removal`: agents running, sleeping or starting with the profile refuse it) and marked at the new version, with the node's calls still outside the lock.
A hold also keeps a launch record's slot from its plan until its record is written, so starts planned together never take more than `PANE_LAUNCH_LIMIT`: a start with a profile past it is refused as `launch_records_full` before it runs, and a start on the built-in default takes only a slot no hold keeps, else it is recorded nowhere.
