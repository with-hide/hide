# 0067. A mission runs a workflow blueprint

- Status: Accepted
- Date: 2026-12-03
- Code: `hide-core/src/workflow/`, `hide-core/src/missions.rs`, `hide-core/src/mission_record.rs`

## Context

A Conductor's mission ([ADR 0030](0030-conductor-missions.md)) kept what its plan said and what its run recorded in one node record, and `apply_plan` merged a plan into that record while it judged it, so the rules a plan is judged by could only be read against a running mission.
Workflows (PRD workflows, phase 1) make a mission one run of a blueprint, so that a later phase can save a blueprint and run it again from the screen, a Conductor or an automation on the same mission engine.
Phase 1 changes nothing the operator sees: missions plan, run, show and save as before, and the mission file keeps its shape (book schema 5, index schema 1), so no migration runs and a build before it reads every mission (D-16).

## Decision

### The workflow module owns the blueprint and the plan rules

`hide-core/src/workflow/` holds the blueprint (`Blueprint`: the title, scope, destination, cap, strength, GitHub account, check command and merge order a plan names, the table of repositories its nodes name besides the mission's home (`repos`, each `RepoPlan` a key with the main worktree its path named, and its own destination and check command; PRD mission-multi-repo), and its nodes as `NodePlan`s in plan order, each with the keys of the repositories it works in) and every rule a plan is judged by.
The module judges the keys and their shape only (`PlanContext::repositories`, the home first and each already read on the mission's machine); reading a path as a repository is the mission's, off the runtime's lock before the plan is judged (`Runtime::plan_repository_asks`), as a wait target or a profile is.
A node's plan is what the plan says of it: its key, title, kind and preset, its dependencies, delivery and worker, the words of its own finish lines, its reviews and verifications, its gate, its steps, its wait's target and deadline, its issues and paths, the change line and the operator's merge.
What appears or is recorded during the run is not the blueprint's: a node's state, agent, pull requests, verdicts, evidence and checkers' answers, and the lines Hide adds (`ci` and defects) are the run's (D-19).

`workflow::plan` takes the blueprint before, a short summary of the run (`RunSummary`: per node in the run's order, whether it started or is done, the key and kind of each line it holds, and whether its wait ran out) and the plan (`PlanInput`, whose shape does not change), and answers the new blueprint and what changed (`Changes`: the nodes left out, the nodes whose gate it set anew, the waits that start over, and whether the destination or the check command moved), or the refusal.
Its checks run in the order `apply_plan` ran them, so a plan that breaks several rules is refused with the same first code as before.
The graph checks are `dag.rs`'s; the code-path rules (`path_key`, `shared_code_paths`, `waits_whole_on`) live in `workflow/paths.rs`, and the path order inside one plan (`mission_paths_unordered`) is the module's.

The module is given values only: it knows no runtime, no other mission and no device.
The checks that need those stay with the mission: paths another open mission is changing (`check_paths_across`, `overlaps`), wait targets (`Runtime::check_planned_waits`), the size budget (`missions::fits`), the profiles a plan keeps (`Runtime::plan_profiles`) and a node on another machine (`mission_machine_node_refused`).

### A mission works in its repositories

A mission lives in its home, the folder it was made in (`Mission::project`, a Git repository or a plain folder), and each node works in one repository (PRD mission-multi-repo): the home, or one the plan names by a key, a folder below the home or a path in the plan's `repos` table, registered as a project or not.
`Mission::repositories` is that table with the home first, and every read of a node's (its pull requests and CI, its destination and check command, its landing, waits, overlaps, cleanup and the close's pull of the operator's folders) goes to the repository it works in; a mission with one repository is the table with the home alone, with no path of its own.
A node holds one repository in this build, its work in the record's node fields; the record spells another repository's work in `more` and names a pull request of another repository with `repo`, so a mission in its home alone writes the bytes it wrote before, and a mission whose plan names a repository besides its home is written in schema 6, which a build before it leaves on the shelf (`missions::schema_of`).
A node of a plain-folder home that names none works in its worker's repository, which Hide writes into the plan copy when the worker is bound (`Runtime::bind_worker_repository`).

### A mission is its blueprint copy and its run

A `Mission` keeps its context (id, project, machine, Conductor), its own copy of the blueprint (`blueprint`), its state, and each node's run (`NodeState`, in `nodes`), in the blueprint's node order.
A node's run is what appears or is recorded while it runs: its status, agent, pull requests, verdicts, evidence and checkers' answers, its finish lines, and the `ci` and defect lines Hide adds.
A finish line's definition (its words, rule, gate and checkers' workers) is the blueprint's; the run's line copies it when a plan is applied (`mission_criteria::planned_lines`) and holds it whole beside what was recorded on it.
The line is not split in two: every projection copies a line whole (`Criterion`, to the snapshot, the phone and letters), so a split line would be joined again for each node at every snapshot, under the runtime lock.
The plan is the one writer of a definition, so the two never drift; the runtime mission tests read each mission back from its file after every command and hold its blueprint equal to the one kept.
Code reads a node as both halves together (`Node`), joined by place, and changes its run through `nodes`; only `apply_plan` and a book being read make the two lists, and a patch that edits the plan writes both at one place, so they always hold the same keys in the same order.
`hide mission node --worker` and `--change` write the run's blueprint copy (`NodePatch::edit_plan`), and a waiting node from before deadlines is given its deadline there too; everything else a patch names is the run's.

### The mission applies what changed

`missions::apply_plan` takes the mission's blueprint copy and a run summary, asks the module, and keeps the answer as the new copy and the run: a node keeps what its worker did while its key stays, a node the plan adds starts planned, and its finish lines are the plan's definitions joined by key with what the run recorded on them (`mission_criteria::planned_lines`); the module reads which lines a node will hold through the same function, so a dependency on a line is judged by the lines the run will have.
The resets a change makes are the mission's: a changed gate clears its raise and the question it asked, a wait node loses any hold, a wait that starts over loses its outcome, and a new destination drops what Hide read of each branch in the old one.

### The file keeps its shape

The mission file is written and read as before; the blueprint is not a field of it.
`mission_record.rs` owns that shape: writing borrows a node's plan and its run into the one flat record every build before wrote, field for field in the same order (`MissionOut`), with no copy made under the runtime lock, and reading takes the record apart (`StoredMission`), reading a node's own lines' words, its reviews and verifications and its gate back from its lines.
A mission whose run and blueprint do not join node for node cannot be written: the change that made it is refused (`missions::may_keep`), and a save that still meets one keeps that mission's last file and its line in the index, so the index never names a close or a mission no file holds, writes every other mission and its line, and fails to be tried again.
A plan's reviews and verifications are kept review first, the order the lines read back, so a mission read from its file is the mission the core kept.
A test re-encodes every mission book of the released state folders (1.2.1 to 1.2.10) and one this build plans, and holds each to the SHA-256 the build before the split wrote (`hide-core/tests/fixtures/mission-books-reencoded.txt`), so a change to a key's place fails it.

## Consequences

A rule about plans has one home, which a saved blueprint can be judged by without a mission around it.
A later phase that saves or reuses a workflow reads the blueprint alone, never a run's lines.
`apply_plan` builds a run summary of the mission before judging a plan, and works out each node's lines once however many nodes wait on them; a 64-node plan is measured in the pull requests that made it, and it runs only on `hide mission plan`.
A node's key is in both halves, which the record writes once; a test that builds a mission by hand sets both, or writes records (`Mission::set_node_records`).
The plan vocabulary (`NodeKind`, `Preset`, `PlanInput`, `Worker` and the rest) stays in `missions.rs`, which the snapshot, the command line and the settings read as well.
