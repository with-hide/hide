## 2. The plan

Write the plan as JSON and set it with `hide mission plan --file plan.json`:

```json
{
  "scope": "pr",
  "cap": 4,
  "github": "octocat",
  "check": "cargo test && pnpm test",
  "strength": "thorough",
  "strength_why": "the parser's stored format changes",
  "merge_order": ["api", "screen"],
  "repos": {"lib": {"path": "../shared-lib", "check": "go test ./..."}},
  "nodes": [
    {"key": "parser", "title": "parser (outside)", "kind": "wait", "repos": ["lib"], "wait": {"pr": 1232}},
    {"key": "cause", "title": "find the cause", "kind": "general", "preset": "research", "issues": [1487],
     "criteria": ["the cause is named with the line that shows it"],
     "steps": ["Reproduce it on the real screen", "Find the line that loses the filter", "Write the cause down"],
     "worker": {"agent": "claude", "model": "opus", "effort": "high", "effort_auto": true}},
    {"key": "fix-1487", "title": "keep the lens filter", "kind": "change", "delivery": "pr", "depends_on": ["cause", "parser"],
     "issues": [1487, "acme/ui#12"], "paths": ["web/src/TaskLens.tsx"],
     "criteria": ["the lens keeps its filter after a reload", "a test fails without the fix"],
     "steps": ["Choose where the filter is kept", "Keep it in the core", "Restore it on the screen after a reload", "A test that fails without the fix, then the PR"],
     "checks": [{"as": "review", "by": [{"agent": "claude", "model": "opus", "effort": "high"}]}],
     "gate": "the task lens after a reload",
     "worker": {"agent": "codex", "profile": "work", "model": "gpt-6-astra", "effort": "medium"}},
    {"key": "together", "title": "check together", "kind": "general", "preset": "verify", "depends_on": ["fix-1487"],
     "criteria": ["both screens load with the new API"]}
  ]
}
```

- A node that works is one of two kinds, chosen by one question, whether it leaves code; a third, the waiting node, has no worker:
  - `change`, a code node, changes code and has a `delivery`: `pr` (a pull request into the destination) or `direct` (a branch merged into the destination by you).
  - `general`, a general node, leaves a line and no code: it runs in the project checkout without a worktree, on the project's machine, and its result is its `--line`, with a verdict when it judged something.
    Its worker opens each document it leaves with `hide file open <path>` before it reports, and its report's first line is its conclusion: once the node is done, its panel's `Result` shows that line while you have recorded no `--line`, and the documents it opened, each opening with one press.
    Its `preset` says what kind of work it is and what it starts with; leave it out for any other work that leaves no code.

    | `preset` | Use it when | It leaves | It starts with |
    | --- | --- | --- | --- |
    | `research` | the plan cannot be written without its answer | its conclusion in one line, which goes in the plan | nothing; a conclusion that changes the goal or the scope is asked about before it is applied |
    | `verify` | changes that only work together are checked merged in one place, with the check command | `--verdict pass\|fail` and `--checks <passed>/<total>` | nothing |
    | `deploy` | a deploy, an app submission or a release: work that is hard to undo | what went out, in one line (a version, an address) | a start gate asking whether to deploy: the operator looks before its worker starts (`hide mission help checks`) |
    | none | anything else that leaves no code, such as a setting changed on a site | its line | nothing |

    A plan written with the old kinds, `"kind": "research"` or `"kind": "verify"`, reads as a general node with that preset; a preset on a code or waiting node, or another preset beside an old kind, is refused (`mission_preset_invalid`).
  - `wait`, a waiting node, is something outside the node's own work that the nodes after it wait on, with no worker, delivery, criteria or checks. Its `wait` names one target and an optional deadline `for` (minutes, hours or days such as `90m`, `2h` or `3d`, between 1h and 30d; 7 days when left out):
    `{"pr": 1232}` a pull request merges; `{"pr": 1232, "ci": true}` every check on its newest commit ends; `{"branch": "feat/x"}` the branch's own work is in main; `{"mission": "mission-91"}` that mission closes as `done`; `{"mission": "mission-91", "node": "gitlab-write"}` that node is done (a code node once its pull request is ready, not when it reaches main); `{"memory": true}` the mission's machine says its memory is fine, its memory pressure normal, and `{"memory": "4GB"}` that and at least that much memory available (GB of 2^30 bytes, at most two decimals), for a heavy step such as a build or a test run (put it in that node's `depends_on`; the waiting node starts waiting only once the nodes it depends on are done, and the memory waits of one machine, agents' and nodes' alike, go one a minute, oldest first); `{"run": "<command>"}` a command exits with code 0, run on the mission's machine in its checkout, at once and then `every` after the last run ended (`"every": "1m"` by default, 10s to 1h), each run ended with all it started after `timeout` (`"5m"` by default, 1s to 1h): one line of at most 4 KiB, `/bin/sh -c` on macOS and Linux and Windows PowerShell on Windows, with the environment a pane's program gets there, such as `{"run": "test -f build/done", "every": "30s"}`; only its exit code counts, a non-zero one, a timeout or a run that could not start keeps it waiting, and a machine runs at most 4 at once. The operator approves the plan with its commands: `hide mission show <node>` and the node's panel show the command whole.
    Hide checks it again on its own (a pull request, CI or branch within a minute for the project on screen and five otherwise, with or without Hide's window; a mission or node the moment its record changes; free memory at the machine's reading every 15 seconds; a run as often as its `every`), marks the node done when it is met, and wakes you to start the nodes that waited.
    When it fails or passes its deadline the node stays in progress and is raised to you with the reason: `pr_closed` (closed without a merge), `ci_failed` (the line names the checks that failed), `mission_cancelled`, `node_dropped` or `wait_expired`. Drop the node or plan it again (a new target, or a new `for` once its deadline passed, starts it over; a plan sent again keeps the deadline); ask the operator with `hide mission decide` when you cannot settle it.
    The branch counts only once Hide has seen a commit of its own on it and that commit is in main, or its host merged a pull request from it: a branch just cut from main waits for its commits, and one merged before you added the node, with no pull request, waits until its deadline.
    A mission or node must be on this machine, and neither this mission nor one that waits on it (`mission_wait_unknown`, `mission_wait_self`); a project whose code host cannot read a pull request by its number refuses `pr` and `ci` (`mission_wait_unsupported`); a machine that cannot give what a `memory` wait needs (Linux without PSI, or an older Hide there for a size) refuses it (`mission_wait_memory_unread`), and so does a machine not read yet in the first 15 seconds after Hide or the device starts, the same way, and a size above its memory (`mission_wait_memory_above_total`); a `run` that is not one line of at most 4 KiB or a span out of its bounds is refused (`mission_wait_run_invalid`), and so is one whose mission's checkout Hide does not read on its machine (`mission_wait_run_folder_unknown`); the machine holds at most 256 open waits (`mission_wait_full`).
    You cannot set it done yourself (`mission_wait_invalid`). A plan written with `"kind": "external"` and `"external": {…}` reads as a waiting node.
- A node names the repository it works in with `"repos": ["<key>"]`, one in this version (`mission_repos_too_many`); a node that names none works in the mission's home.
  A key is a folder of that name below the home (`be-a` is `<home>/be-a`), or a key of the plan's top `repos` table, which gives it a `path` (relative to the home, such as `../fe-a`, or absolute), a `destination` and a `check` command of its own; write the table only for what differs, and a plan that leaves a key's entry out keeps what the mission holds of it.
  A key is one folder name every system keeps: lower case letters, digits, `.`, `_` and `-`, ending in neither `.` nor `-`, no Windows device name such as `con`, no two alike in another case, and not the home's own key (`mission_repo_key_invalid`); a folder named otherwise is given a key with its path (`"repos": {"web": {"path": "Web App"}}`).
  Hide reads each path on the mission's machine before it takes the plan.
  A missing Git repository, a submodule's folder or a repository inside Hide Bot's Desk folder is refused with the key, path and reason (`mission_repo_unknown`).
  Move a repository inside a bot folder outside Desk and register it as a project before naming its new path.
  Two keys naming the same repository are refused (`mission_repo_twice`).
  A mission holds at most 16 repositories including home.
  A repository with a node's work in it stays: a started node keeps its repository, and a key whose repository holds a node's pull request or evidence keeps its path (`mission_repo_in_use`); a node left out of `repos` in a later plan keeps the one it has.
  Paths, issues and overlaps are each repository's: a node's `paths` are below its repository, `12` or `#12` in `issues` is an issue of its repository, and two nodes of different repositories never change the same file.
  A node on a finish line of a node in another repository (`"depends_on": ["api:c1"]`) starts once that line passes, from its own repository's destination, and merges after it; it stacks only on a node of its own repository, since a host takes no branch of another repository as a base.
  Plan one node per repository for work that spans several, and the nodes of one repository's contract first.

Before submitting, read `hide mission help checks` for criteria and gates, then `hide mission help dependencies` for ordering and ownership.
