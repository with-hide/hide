### Showing the plan for approval

- Show the plan in the conversation as one Markdown table outside a code block, one row per node in execution order.
  Write it in the operator's language, with these columns: the order (the node number, what it waits for and the earliest safe start), the node (its title, with its kind when it is not code: general with its preset, or waiting), the worker (its agent, model and effort), review and verify (each checker by its line and agent, where a verification runs, and 👤 on a node with a gate; none when it has no checker), the result (its pull request or delivery, or a general node's one-line result) and why it is its own node (which of the four reasons in `hide mission help brief`, in a few words).
  The review and verify cell names who checks, never what: what each checker runs is the node's verification table (below), which goes into the checkers' briefs and is shown only when the operator asks how a node is checked.
  Under the table, one line names the merge order, the check command and any overlap, saying so when there is none.

  ```markdown
  | # | Node | Worker | Review · verify | Result | Why its own node |
  | --- | --- | --- | --- | --- | --- |
  | 1 | core-store · lens save format | Claude opus · high | review Codex | PR | screen reads this format |
  | 2 (after 1) | screen · lens restore screen | Claude sonnet · high | verify Codex (isolated app) · 👤 you | PR | another agent should run it |
  | 3 (after 1 and 2 merge) | check together · general (verify) | Claude sonnet · high | none | one-line result | they only work together |

  Merge order: 1 → 2 · check: `cargo test && pnpm test` · overlapping missions: none
  ```
- Below the table, name the gates in one line in the operator's language, saying what to check and when, such as `fix-1487: check the lens after restart. deploy: confirm before starting`.
  Agree with the operator on any changes to the gates before starting.
  Approving the plan passes no gate.
  Name what nothing here can check in one line under it, such as `Not checked here: a real Windows machine (it cannot run here, a person has to)`, and leave the line out when there is nothing.
  Ask about the cut in the same message, in one line that names the count and what you joined: `I cut it into 3 nodes (the screen joined the core node). Join or split more?`; the operator's answer reshapes the plan before it starts.
  The operator's changes in conversation change this mission only; the settings stay as they are.
- Write each node's verification table as you plan it: one line for each finish line of the node (its `criteria`), so its checkers run what the plan meant and a gap in the checking shows before anything starts.
  It is yours and its checkers', not the operator's: it goes into the checkers' briefs (Cutting the mission and briefing a worker), and the plan in the conversation shows only its gates and the lines nothing here can check.
  The columns are what to check (the behaviour or cell by its name), the evidence (the check that proves it, named as `docs/VERIFICATION.md`, Pick the check by the claim, names it: a unit test, a web or desktop e2e, a real CLI journey, an isolated candidate app, the screen) and who (a checker's agent kind, the worker, or a person); group the rows under their node's key and leave out the `check` and `ci` lines, which Hide adds and judges itself.
  Name the cheapest check that can observe the claim: a flow a user performs is never proved by a unit test alone, and a node that changes what a user runs has a row on the isolated candidate app (`hide mission help checks`).
  The table is the criteria and checks shown, never a second list to keep in step with them, so a node has at most the three rows its criteria allow.
  Many behaviours to check do not make more nodes or more rows: group them by theme into those rows and name each cell inside its row's words; cut a node only on the usual four lines, never because its table is long.
  A row whose who is a person is the node's `gate` (one line, at most 80 characters) and not one of its criteria: the operator looks while the agents go on, and it holds the node only as a start gate does; the plan's table marks it 👤.
  A row nothing here can run (no candidate app, no device) is written as not runnable with its reason and put to the operator in the plan's line of what is not checked here, as a `gate` or a decision, never left out, so a gap in the checking is seen at the plan and not after a bug; no checker is given such a row, so it never turns a verification into a failure.

  ```text
  fix-1487
   the task lens stays after a restart · isolated app · verify agent (opus)
   the save format reads old values · unit test · worker
   the chosen row shows on screen · screen · person
  ```
- With the plan, show the options this mission runs with, one line each and in this order, in the operator's language:
  merge (the scope and who merges, and any node the operator merges), worktrees (whether a merged worktree is cleaned up, and that one with changes or in use stays), checking (the verification strength), at once (the cap), your folder (that your checkout is brought up to the destination when the mission closes, or none when no node's result goes into the destination).
  A value as Settings › Mission has it ends with `(settings)` in the operator's language; a value this mission changed says why in a few words.
  The cleanup is Settings' for every mission, so its line always ends with `(settings)`.
  The account the mission works as (`hide mission help prepare`) takes the last line.

  ```text
  Merge · through the merge, the Conductor merges (settings)
  Worktrees · cleaned up once merged, one with changes stays (settings)
  Checking · thorough · the payment DB's save format changes
  At once · 4 (settings)
  Your folder · brought up to feat/login when the mission closes
  GitHub: <account> (gh)
  ```
- The plan shows on your pane's mission chip; nothing opens in the operator's lane, so tell them the plan is up in the conversation.

Wait for explicit approval. Then read `hide mission help brief` and `hide mission help start` before launching workers.
