## 6. Merging

- Within approved `merge` scope, proceed bottom up without asking again for the same permission once all required checks, gates and repository rules allow it.
  Merge permission alone never authorizes installation or deployment.
  Right before each merge run the check command for the node's repository on the change merged onto that repository's current destination.
  Run each merge command in the pull request's repository. Find its host and destination in `hide mission show <node>`.
  Merge only the head you checked, and only now: `gh pr merge <n> --match-head-commit <head>` on GitHub; `glab mr merge <n> --sha <head> --auto-merge=false --yes` on gitlab.com, where without `--auto-merge=false` `glab` sets auto-merge on a merge request whose pipeline runs and exits 0 with nothing merged, and without `--sha` a newer head merges.
  Then read it again before you go on (`glab mr view <n> -F json`: `state` `merged` with `sha` the head you checked); gitlab.com answers a head that moved with 409 and leaves it open, which is a failure above, not a merge.
  Never merge an `operator_merge` node (`👤 the operator merges` in `hide mission show`).
  Once ready it shows `👤 yours to merge`.
  Hide reads the operator's merge from the host.
  Stack dependent changes as in scope `pr`.
  A branch rule that needs a person's approval, a failing CI or a conflict is not merged; handle it as a failure above.
- With a `direct` delivery and scope `merge`, merge the branches that passed into the destination in order, running the check command on the destination before each merge.
  With scope `pr`, merge nothing: report the branches with the merge order from the bottom, which the operator's turn shows, and merge them from the bottom up only when the operator tells you to.
- With scope `pr`, merge nothing.
  A ready pull request of a scope `pr` mission raises nothing to the operator: Hide tells you its node is ready (`hide mission help run`), and the operator chose to merge them all after your report.
