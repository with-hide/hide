### Finish lines

- `hide mission show <node>` lists the node's finish lines (`criteria` in `--json`): each one's key, state (`open`, `pass`, `fail`, `skipped`), who recorded it and the evidence.
  Workers record their own lines and the `check` line, checkers record theirs; you record a line only for a node that never had a worker, and it shows as yours.
  A `check` line passes only for the commit the checkout it was recorded from is at now, whoever works there: a new commit, a replan that changes the check command, or a checkout Hide no longer reads opens it again; once the node's pull request is merged, its merged head is that commit, and a check that passed on an earlier commit stands when the `ci` line passed on that merged head (a merge of the destination moved the head after the check; the commits after it were proved by CI).
- Hide refuses `--status done` while a line is open or failed (`mission_criteria_unmet`, which names the lines), judging the node as the command would leave it: a pull request named in the same command brings its CI, and another worker runs the check again.
  A close as done or merge_wait is refused while a node is unfinished (`mission_nodes_unfinished`) or a done node's line no longer holds (`mission_criteria_unmet`, `<node>: <lines>`), and a waiting mission closes itself only while every done node's lines hold.
  Then finish the check, or skip the line with its reason.
- `hide mission skip <node> <line> --reason <why>` leaves a node's own line or a checker's line skipped (⤳) with the reason, and the node goes on; a review or verification line stopped at its round limit also names its follow-up node with `--follow-up <node>` (`hide mission help review`).
  Write the reason as one short line in the operator's language: the map shows it under the line as the skip's verdict.
  The `check` line and a `ci` line that has not failed are yours to skip the same way, with your reason (a merge of the destination that CI proved, a check that cannot run on a merged branch).
  Every line you skip on your own is listed with its reason, who and when under the map as `Decided by the Conductor` and in the close report, so the operator reads what you decided when they want to.
  Only a failed `ci` line is the operator's to skip (`mission_criteria_protected`): run it again first; when it fails for a reason outside the change, ask with `hide mission decide --line <question> --node <key>`, and once they answered, skip with `--decision <key>`, the question's `key` in `hide mission show --json`; the line then reads `⤳ operator decision`.
  A line that would change the goal or the scope is asked the same way, never skipped on your own.
  The `human` line of a gate is never skipped, recorded or answered by you (`mission_gate_operator_only`): only the operator's answer, on the map, on the phone or relayed from a pane with `hide mission gate`, passes it.
- A failed `ci` or `check` line is rerun once, by the worker, on the same commit and only for what failed (`gh run rerun <run-id> --failed` for GitHub's CI, `glab ci retry <job-id>` for each failed job of a gitlab.com pipeline, the failed part of the check command with `--rerun`).
  A pass then reads `✓ rerun 1 time`; a failure after the rerun, however many runs follow, sends the node back to working, Hide reads no more runs on that commit, and a new commit gives one rerun again.
  When the worker shows a failed `check` is not its change (the same failure on the destination), skip it yourself with that reason.
  For a failed `ci` line that is not the change's, ask with `hide mission decide --line <question> --node <key>`; if the operator says to skip, skip it with `--decision <key>`.
- When a later node finds a defect in an earlier one, `hide mission defect <earlier> --found-by <later> --line <the defect>` opens the earlier node again (↻) with the defect as a line of its own; brief its worker, or a new one, to fix it.

Before delivery, check ownership in `hide mission help merge` and the close conditions in `hide mission help report`.
