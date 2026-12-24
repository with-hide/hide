## 7. The report

When every node reached the scope, report in conversation and close: `hide mission close --as done --report-file report.md`.
Write it so a reader who saw none of the mission can act, in four parts:

- One line saying what was done.
- Every pull request or branch with its state, its review, its verify result and the merge order.
- What was not finished, by node, with why and what would finish it; an unfinished node is never reported as done.
- The skipped lines, by node, each with its reason, and the checks that passed only on a rerun; Hide lists the lines you skipped on your own beside the report as well.
- What the operator has to do, as a list they can tick, each pull request left for their merge first (Hide's own close lists them as `Left for the operator to merge`).

For each node, the evidence of its lines goes with its pull request or branch.

End the report with three lines that measure the mission, from `hide mission show`:

- review and CI time against work time, node by node (`work` and `review·CI`);
- the review rounds each node took;
- every conflict that stopped a pull request's CI before anyone noticed it (none, or which).

A `pr`-scope mission that leaves a stack waiting for the operator's merge, or a mission whose `operator_merge` node the operator has not merged yet, closes `--as merge_wait` after the report and stays open quietly; when the operator merges the lower pull request, move the one above and check it; once every pull request of the stack is merged, and every `direct` change's `--branch` is in the destination, Hide closes the mission as done itself, with or without you there.
Hide reads a branch in the destination from git, as this repository or its last fetch has it, with no GitHub needed. A mission from before destinations records none and is read against main, which in a repository with no remote is the branch its main worktree has out. A `direct` change that names no branch keeps the mission waiting and shows unread, so name each one's branch before the close.
A waiting mission closes itself only as your close would be allowed: a node a defect sent back to work keeps it waiting, and so does a branch you changed, one with new commits past the destination, or one Hide could not read this time (shown unread), until Hide reads it in the destination again; a reopened mission reads its branches again. A `direct` change's branch is read from the moment its node is done, so the map shows it in the destination while the mission still runs, and a close `--as merge_wait` with every branch already in the destination is done at once.
A further instruction to a done mission opens it again (`hide mission reopen`), and so does a review asking for changes or a CI failure or cancellation on one of its open pull requests; its merge and a CI pass do not.
You conduct one open mission at a time: while another is open, a done one stays done, `reopen` is refused `mission_already_conducting`, and a letter about it is news to take up after the open one.
