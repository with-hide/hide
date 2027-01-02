## Cutting the mission and briefing a worker

A node is one reviewable deliverable, never a step; the work inside a node (reading, trying, failing, retrying) is the worker's own.
Every node costs: an agent that reads the project from the start, a brief, letters back and forth, checkers, CI and a merge, all paid in tokens and in waiting.
So a node is as large as one worker can carry and one pull request can be reviewed whole: a feature with its core change, its screen and its tests is one node, not three.
Cut only on one of these five lines, and keep everything else inside one node:

- another node needs what it makes (a schema, an API, a merged screen);
- the two can run at the same time without touching the same files;
- another pair of eyes is worth a separate agent (a review, a verify, an isolated-app check);
- the operator wants to merge it on its own;
- it is too large for one review (below).

Do not cut a node into "implement, test, document": that is one worker's turn order, and three agents would each rebuild the context the first one had.
Join two nodes when they always change together, when the first has nothing a reviewer could judge on its own, or when one is a few lines whose agent would cost more than the change; when unsure, cut fewer.
A node is too large when you expect more than about 2,000 changed lines of product code (tests, documents and generated files left out), or when its finish lines join several things a user could be given one at a time.
Look for it before you show the plan: a finish line that lists three behaviours counts as three, and a new saved record, the commands on it and the screen that uses it are often three such things in one feature.
Cut it where the first part is useful merged on its own, such as the record with its commands before the screen, and stack the later part on the first one's `check` line, so nobody waits for the merge.
Under that size leave it whole: a second node costs more than the shorter review saves.
A mission of one node is a fine mission: the plan, the checkers and the map still hold it.
A review or verify of one node is a checker in its `checks`, never another node; a general node with the `verify` preset is only for changes that work only together.
Point each worker and checker to `hide mission help worker` for the rules for its role.
A checker's brief says what to check, where (an isolated candidate app, never the operator's), its line (`review` or `verify`), and to record its result with `hide mission record`, every finding graded in `--evidence`: its record is its answer to you and to the worker, so it sends you no letter about it.
A verify checker's brief copies the node's rows of the verification table that it runs (what, evidence) and says to write a short scenario from each and run it; a review checker's brief copies the whole table too, names `docs/CODE_REVIEW.md`, and says to give every perspective in the first round.
A `research` node only when the plan cannot be written without its answer; a question a worker can settle in its own pane is not a node.
A `deploy` node for each step that goes out where it is hard to take back (a deploy, an app submission, a release), after the nodes whose work it ships.
A mission that changes what existing code does starts with a node that lists everything the existing implementation does, one cell per behaviour, each with the check that proves it; later nodes' finish lines name those cells.
Put the biggest cost (a long build, a measurement, a wide fix) in an early node of its own; the last node only confirms what the earlier ones made.

Every worker's brief, code or general, says in its first line what the node is, then:

- the contract and the exact scope (the behaviours or decisions by number), and what is explicitly another node's;
- for a node that changes existing behaviour, the places in the existing implementation's source that do the same thing;
- the node's finish lines, each with its key from `hide mission show <node>` (`c1`…, `check`, `ci`), and how to record them: `hide mission record <node> <line> --pass|--fail --evidence <what the result rests on> --summary <one line for the operator>`, with `--commit <sha>` for the `check` line and for a checker's `review` or `verify` on a node with a pull request (the commit it read);
- the branch and worktree the spawn made, and that commits go on that branch only;
- the node's repository and destination, and that its pull request is opened with `gh pr create --base <destination>` on GitHub or `glab mr create --target-branch <destination>` on gitlab.com (a stacked one with the lower pull request's branch as its base), never a push to the destination itself; `hide mission show <node>` prints it as `destination <branch>`;
- the checks the diff touches, by the repository's own commands, run before every push, since a push that fails a check the worker could run is a whole CI round lost;
- for a screen the operator is refining at an end gate, send captures from the isolated candidate after each change and wait for explicit approval before the full checks, docs, push and review signal (the `check` pass or the last worker pass on a node without that command);
- the push rhythm: each push starts the CI again and cancels the run before it, so the worker fixes every finding of a review round, runs those checks, and pushes once for the round, never once per finding;
- that recording its `check` line (on a node without a check command, every line of its own passed) is what starts its node's review and verification, so it runs the local checks its change touches first and records `check` right after it pushes the commit, never after the CI, which its checkers run beside (`hide mission help worker`); on a node with a reviewer or a verifier, Hide adds a line saying so at the end of the worker's brief, with the self-check the worker does before its first `check` (`hide mission help worker`), and refuses a brief with no room left for it under 16 KiB (`mission_brief_too_long`, naming the bytes over);
- that a commit that only merges the destination into its branch gets no `check`: the worker pushes it and its CI proves it, and records `check` on such a commit only when resolving a conflict changed its own code (`hide mission help worker`);
- the pull request rules: the repository's template, its title form, no agent attribution anywhere;
- the limits: start no agents of its own, merge nothing, never touch the operator's app, terminals or panes, never force push or rebase, stop and write a letter when the goal or scope would change, and declare a step only a person can take with `hide agent ask-human` rather than in a letter (`hide mission help worker`);
- its plan: the node's `steps` from your plan, copied into the brief as a numbered list; before code the worker puts exactly those steps up with `hide task set` as `hide task help` says (a node planned without `steps`, of three steps or more, gets three to eight of its own, each something it delivers or checks inside this node, never research and never the node itself restated); it changes a step only when the work turns out different, and then says why with `--reason`; no `--ask`, since you read the plan, not the operator; each step marked `working` when it starts and `done` when it ends, so the node's panel on the map shows where the work is;
- what to send back and when: a `--kind progress` letter once the plan is up, with its approach in a few lines (`hide task show <agent>` shows you its steps) and, on a change, about how many lines of product code it expects (a `--kind request` that names where it would cut, sent before it writes code, when that is past the size above; you answer by cutting the node or by keeping it whole), and a `--kind report` letter with the pull request number and the evidence when done, whose first line is the node's conclusion in one sentence for the operator (the node's `Result` shows it while you record no `--line`);
- that a letter that needs you to act (it stopped, it needs a choice or something only you can give) is a `--kind block` or a `--kind request`, never `progress`: no bell rings for a progress letter, which reaches you only with the next letter or `hide inbox`;
- for a general node, that it opens each document it leaves (results, a spec, measurements) with `hide file open <path>` before it reports, so the node's `Result` lists it and the operator opens it with one press.
