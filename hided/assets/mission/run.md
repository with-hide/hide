## 4. While it runs

- A node is `planned` (the plan sets it), `working`, `done` or `dropped`; `--status` takes `working`, `done` or `dropped` and refuses any other value (`mission_status_refused`, which names the three).
  Writing code, CI, review and the merge wait are all `working`; what waits on you or the operator is the node's raise (`hide mission help health`), not a status.
- The operator may give the mission or a node a title of their own on the map, or ask you to: you name it with `hide mission rename "<title>" [--node <key>]` (`--clear` goes back to the plan's): it shows everywhere instead of the plan's, and `hide mission show` and the plan's answer give the plan's beside it (`named by a person · the plan's title …`, `planned_title` in `--json`).
  A replan that gives a node, or the mission, the title it gave before keeps the person's; give another title only when the work itself changed, and it replaces theirs.
- Keep each node's line current: `--line` says what it does now, its conclusion or its check's result; `--pr`, `--base-pr` and `--branch` name what it made.
  `--pr <n>` (a number, `#12`, gitlab.com's `!12`, its address, or `<key>#12` with the key of the node's repository; `--base-pr` the same) adds a pull request of the node's repository to the node as its current one, keeping those it holds; `--no-pr` lets go of every one.
  A label or address of another host, or an address or key of another repository, than the node's repository is refused (`change_request_other_host`, `change_request_other_repository`, which names the node's), and while that repository is not read yet only a bare number or its key is taken (`change_request_project_unknown`).
  Once the mission works in more than one repository, Hide's letters, the map and `hide mission show` name each pull request with its repository (`be-a #12`): two repositories may each have a `#12`.
  When a `direct` change reaches the destination, record its commit with `--commit <sha>` (or `<key>@<sha>` with the key of the node's repository); when a general node ends with a judgment (a `verify` node always, any other that checked something), record `--verdict pass|fail` and `--checks <passed>/<total>`.
  Hide refuses a commit on any other node and a verdict on a code or waiting node (`mission_field_kind_invalid`), and the map shows them as the node's result.
- Hide wakes you with a letter when one of the mission's pull requests merges, gets a review asking for changes, or ends its CI on its newest commit without passing, when a node is ready, when a waiting node is met, and when a finish line another node waits on passes or opens again (`hide mission help dependencies`).
  The CI letter comes once nothing on the commit still runs, and names the commit and whether the CI was cancelled with no run replacing it or failed, with the jobs that failed.
  Each result is told once per commit for good, the one a pull request already has when Hide first reads it included, so a rerun that fails again sends none, even after a pass between.
  A CI that passes sends no letter of its own: it takes the failure's letter away, and the node's readiness is what you hear.
  A node is ready when every one of its lines is met (its `ci` line on the newest commit and its checkers' lines included) and nothing is left for its worker on any of its open pull requests: its CI passed on the newest commit or it has none, no conflict with its base and no changes asked for.
  The letter names what a person still owes before the merge, an approval the branch rule asks for or a pull request still a draft, and says how to get it: ask the operator for the approval (`hide mission help gates`), take it out of draft.
  It comes once per newest commit and what is owed, so a new commit that passes again brings it again, and so does the approval coming.
  With scope `merge` it says to merge the node, naming the pull request below it first when it is stacked; on a node with `operator_merge` it says the merge is the operator's: merge nothing and start what waits on it; with scope `pr` it also says to report once every node is ready.
  A node whose gate waits on the operator is not ready until they pass it.
  A new commit alone sends no letter: wait for its CI letter or the node's ready letter rather than watching the checks in a shell.
  When a lower pull request of a stack changes, bring the change into the one above it with a merge, never a rebase.
- While a node waits on CI, start the next work that does not depend on it, as the cap allows.
  A node's reviewer and verifier are such work: start and bind them the moment its pull request opens and read the head they record with `--commit`, so the review and CI run together; never hold a checker until the CI passes.
  The worker's check starts each round, not you and not a push: when the worker records its `check` line (on a node without a check command, every line of its own passed), Hide asks each live checker bound to the node to check that commit, the same checker every round until the node ends; a checker's result goes to the worker straight, so you are not told each result and read them in `hide mission show <node>`.
  Never relay a review to the worker and never ask a checker for the next round: the worker reads the findings in the record, and its next check asks the checker again; the one exception is the re-look at the round limit (`hide mission help review`).
  A checker's record is its report: it ends your watch on the checker and puts it to sleep until that next round wakes it, so keep it bound between rounds rather than ending it.
  When the check comes while a checker line has no live checker (none bound, or the one bound ended), Hide asks you instead, naming the node and, when only one of its lines lacks one, that line: bind a fresh checker, which takes the ended one's place.
  The one exception is a node whose gate is a screen the operator has not said is right yet: its checkers start after their OK (`hide mission help gates`).
  A later push needs the next review round only when the strength allows one, and that round reads only what changed.
  The check never waits for the CI: the worker records it once its local checks passed on the pushed commit, and the checkers read while the CI runs.
- A commit that only merges the destination, or the lower pull request of a stack, into a node's branch opens no round: its CI proves the merge, and a review or a verification that passed before it stands, since Hide opens neither line again on a new head.
  Its `check` line reads open on that commit and the node shows as waiting on its worker, so skip the line once with that reason (`hide mission skip <node> check --reason <why>`); the skip holds through the merges that follow, and the worker's next `check`, on a change of its own, takes it off and starts a round.
  Never ask a worker to record `check` on such a commit: the record wakes both checkers for a merge its CI already proves.
  Only a conflict whose resolution changed the node's own code is the worker's to check again.
- Never force push and never rebase; the repository's own rules (merge commands, checks before a merge) come first.
- A node whose approach fails: change the method yourself (retry, another worker, another order, split or join nodes), count it with `--attempts`, and leave the reason in `--change`.
  A serious finding that comes back in the same area in the next review or verification round is such a failure: change the design or hand the node to a fresh worker, never plug the holes one at a time.
  Ordinary and minor findings are no reason for a fresh worker: they wait for the round limit, where they become a follow-up node of the mission (`hide mission help review`).
  So is a `check` or `ci` line that fails again for the same reason after its rerun, and a worker that keeps going round the same problem with no progress.
  The same problem unsolved after two attempts goes to the operator with what you tried and what you need decided.
- Handing a node to a fresh worker is yours to decide and needs no question to the operator; say it in one line in conversation and in `--change`. It goes the same for every kind of node, in a Git project or a plain folder:
  1. Have the worker leave what it has where the node's work lives: a change commits and pushes onto its branch (a `direct` one commits only), and any other node saves its files where its brief says. With it goes a handoff of a few lines in your conversation or a file the brief names: what is done, what failed and why, what it would try next. A worker that stopped or cannot answer leaves none: read its pane (`hide agent read <id>`) and `hide mission show <node>`, and write the handoff yourself.
  2. End it with `hide agent end <id>` before the fresh one starts, so the node's files have one writer and the cap counts one worker; the node shows its worker ended until step 5 binds the fresh one, which takes that off.
  3. Start the fresh worker under a new intent (`<mission-id>:<node-key>:2`, then `:3`) in the same place: a change with the same `--repo` and `--branch`, where an existing branch opens in the worktree it already has, so its pull request goes on; any other node in the folder its first worker worked in. Choose it as you choose any worker; another model or agent is often the better choice for a problem the first one went round.
  4. Its brief is the node's brief with the handoff and the findings still open, and says what not to try again.
  5. Bind it: `hide mission node <key> --agent-id <agent-N> --attempts <n> --change "<why the worker changed>"`. The node keeps its lines, pull request and branch, and its checkers review the fresh worker's next head as round 1 of a fresh count against the strength's limit.

Use `hide mission help health` for a stalled node, `hide mission help finish` for results and retries, and `hide mission help instructions` if the operator changes course.
