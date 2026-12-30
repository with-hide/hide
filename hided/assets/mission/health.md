### What Hide does by itself

Hide looks at the mission whenever a fact it rests on arrives (a read of the project's host, a worker falling asleep or ending, a `record`, a node finishing, you leaving) and does what is certain by itself; each shows on the node as Hide's own line in `hide mission show <node>` and in the map's history.

- A node at work whose pull requests are all merged (scope `merge`), or all merged or ready with nothing a person owes on them: CI passed or none, no conflict, no changes asked for, out of draft, and approved where the branch rule asks for an approval (scope `pr`, or a node with `operator_merge`), and whose lines all pass, is set `done`; a general or `direct` node with no pull request is set `done` when its lines all pass.
  A line its worker recorded on a commit in none of those pull requests nor in their base, or in a checkout Hide could not read, does not let Hide finish the node: once they are merged, or ready where the operator merges them, it is raised to you once as `work_unlinked`, or `work_unread` when Hide could not read the commit, naming the lines and their commits.
  Attach the pull request that carries the work (`hide mission node <key> --pr <n>`) and nothing is recorded again, or set the node `done` yourself.
  Nor does Hide finish a node past an open pull request of its worker's that no node holds (`unplanned_pr`): attach it, or set the node `done` yourself.
- A new pull request opened from the node's own branch (not a fork) is added to the node; a done node it joins works again.
- A sleeping worker whose pull request fails CI or gets a review asking for changes is woken with a cell naming it, once per pull request, reason and commit.
  A conflict with the base is told to the worker asleep or at work, since its pull request's CI does not run until it is gone: once while the conflict lasts, whatever it pushes meanwhile, within the five minutes its host is read in, and again only after the host read it gone.
- When every node is done or dropped and nothing waits on anyone, Hide closes the mission (`merge_wait` while a pull request is not merged or a `direct` change's branch is not in the destination, `done` otherwise), with a report of each node's result, and tells you; `hide mission reopen` opens it again.
- A destination Hide cannot find, locally or as last fetched, counts for nothing: a worker's start is refused with Git's reason, a done `direct` change reads unread (`hide mission show <node>` says `unread` with the reason, which names the branch), and Hide does not close the mission by itself.
  It happens when the branch was never pushed, was deleted here and on the remote, or was merged into main and deleted; GitHub closes or moves the pull requests whose base went away, which is raised to you as `pr_closed`; gitlab.com leaves a merge request whose target branch was deleted by hand open on that branch, so point it at another.
  Two things Hide does not notice: a force-push of the destination (a `direct` change read in it stays in while the local branch still holds its commit, and a pull request follows its host's merged state alone), and a destination deleted only on the remote, which reads as present while the local branch exists.
  Hide sends no letter for any of these, so look at the destination, here and on the remote (`git ls-remote origin <destination>`), when a start is refused, a node reads unread or a pull request's base is gone.
  It is a change of scope and the operator's to settle: ask with `hide mission decide --line <the branch and what happened> --option <a new destination> --option <stop the mission>`, then plan the destination they name (`"destination": "<branch>"`), or cancel.
- While the operator's Settings › Mission keeps `Clean up a worktree once merged` on (the default), Hide removes a done node's worktree and its build cache once its host says its pull request merged (a squash or rebase merge by the merged pull request's head, as GitHub or gitlab.com records it), or once it reads a `direct` change's branch in the destination, when the tree is clean and no agent or running program is in it; the branch always stays, and a worktree with changes or in use stays for the operator (one in use is tried again once it is free). Off, Hide deletes no file.
- When the mission closes as done or `merge_wait`, and when a waiting one turns done, Hide fetches the project once, whatever its fetch setting, and brings the checkout you created the mission in up to the destination: only when that checkout has the destination out, tracks `origin/<destination>`, is behind it and has no commit of its own, and only as a fast-forward.
  It never switches the branch, merges, rebases, stashes or resets: a checkout on another branch or detached, with commits of its own, or with changes the fast-forward would overwrite stays as it is.
  This fast-forward is the one write to the operator's own checkout, and it is Hide's, never yours.
  Hide then adds one line at the end of the report saying whether your folder was brought up to the destination (with how many commits), was already current, is some commits behind (with `git pull`), or is on another branch while the results went into the destination; a later close replaces it, so write nothing about the operator's folder yourself.
  A failed fetch, a `HEAD` that moved meanwhile, a branch that tracks nothing or another branch, and a project on a connected device leave the checkout as it is with no line, the reason only in Hide's log; a cancel, and a mission where no change reached the destination, fetch and pull nothing.

What is not certain is raised on the node to you, with a letter naming the node and why: a pull request merged while a line is missing or failed, a worker that ended with the node not done, a pull request closed without its merge with no other open, a pull request the worker opened that no node holds, a worker Hide could not wake, and a close Hide could not make.
A raise is yours to settle, never the operator's: record the line, skip it with its reason, restart the worker, wait on purpose with a `hide mission delay` or a node `--hold`, reorder the plan, attach the pull request with `--pr`, set the node's status or drop it.
A letter settles nothing: Hide reads only these commands, so a wait you told a worker about only in a letter leaves the raise standing, and it reaches the operator as the safety net below.
Several nodes raised by one cause (a login that expired, a CI that is down on main) are one problem: settle it once for all of them.
Nothing reaches the operator per node.
When a raise, or the warning that a worker stopped (below), stands unsettled while you rest (your turn ended, you ask the operator nothing and wait on no task of your own; your workers at work do not count) and 20 minutes passed since the latest of it, your arrival and your rest, the safety net stands; a delay, a node's hold, an open decision and a gate waiting on the operator hold it off, as they hold off a stall; a gate that asks while its node still owes other lines (its own, CI, a review) holds off nothing, and its question holds the mission only while the gate is all its node owes.
The agent that started you hears first: the one that spawned you with `--parent`, or the agent that started you with `--beside`; Hide sends it one report letter for the episode, naming the mission, you, each held node and why, and how to wake you (`hide letter send <your id> --kind request ...`).
The operator gets one card for all of them only if the net still stands 20 minutes after that letter, or at once when no agent started you, it cannot be reached, or no Conductor holds the mission (then the card leads to Resume command).
On that card the operator hands the nodes back to you: you get one letter naming them, every raise stays, and the 20 minutes start again from that moment; or they resume or drop one node themselves, and you get a letter saying so.
A failed CI and a review asking for changes are the working worker's to answer and never reach the operator by themselves: only once the worker stops on one (its stopped warning) or ends (a raise), counted from then.
A node stopped at its review round limit is yours to move (Verification strength), so its warning counts in the safety net from when it was raised.
The operator can still settle a raised node from its panel on the map; you then get a letter saying what they did.
The same cause is raised once.
CI, review and merge waits call no one, and a worker waiting on them, or on the operator's answer to a raise on its node or to your `hide mission decide --node` question about it, gets no no-activity letter from its watch, nor does one whose node waits on a delay.
A failed CI is its worker's to run again or fix, so it is no wait: put a wait on the operator that is not a merge on the map with `decide --node`, or the quiet worker is warned.

Two signs that a worker is stuck are told to you first: a node whose review or verification round at the strength's limit failed (`hide mission help review`, says what to do), and a node whose worker stopped for 5 minutes.
There is no warning about pushes: a stopped worker is told by its stop, and one that goes round in circles by its review's round limit.
While a node waits on a delay, or on a hold set before it started, no warning of any kind stands or rises on it; once the wait ends each is judged again, and a stop counts its 5 minutes from then.
A worker asleep is no wait and gets no warning; its card says asleep.
A worker is stopped when its program runs, its turn ended and it waits on nothing: no question or approval for the operator, no person's turn, child, background task, checks or reply it waits on, no letter of its own waiting for an answer, and no report to you as its last word; and its node waits on no one either (no pull request waiting on CI, a review or the merge, no raise, no question of yours about it, no delay, and no gate that is all it owes).
Its letter says why the turn ended when the agent said: a usage limit, with the agent's own line and its reset time when it gave one, or an API error; otherwise that it ended with no report.
Send it on with a letter saying what is left, or give the node a fresh worker (Handing a node to a fresh worker in `hide mission help run`); on a usage limit, send it on once the limit resets (hold the mission until then with `hide mission delay`), move it to another account the operator named or agreed to (`hide agent switch`, `hide guide agents`), or give the node a fresh worker on another agent or model.
A worker that Hide moves to its next account by itself is no stop, so you hear nothing of it.
The map draws the node `Stopped` with its cause and how long ago from the moment Hide sees it stop, before the letter, and the 5 minutes count from then too, not from the worker's last turn.
Each sends you one letter and puts ⚠ on the node, on the map and in `hide mission show`; a passing or skipped review, the stopped worker at work or waiting again, or its node waiting on someone or on a delay, takes it off with its letter if not sent yet, and a warning that stands is never sent again (one raised while your letters are full is sent once there is room).
You get one letter per stop, and while its warning stands its watch sends you no no-activity letter; the raise the stopped warning becomes after 30 minutes does not take that warning off.
Read the node with `hide mission show <node>` and judge whether its worker needs another approach or the node a fresh worker.
The round limit's warning stays yours: it stands while the node is stopped at its limit, whether its worker is awake or asleep, and goes when that line passes, you skip it naming a follow-up node, or a fresh worker is bound; it is never raised as stalled, and reaches the operator only through the safety net, as your own unsettled raise does.
The thresholds are fixed: the strength's round limit and 5 minutes stopped.

### A move that did not come

Every node not finished is someone's move, and a move that does not come is raised as stalled (`not_started`, `warning_stood`, `wait_stood`), so a mission never rests unseen:

| Whose move | Raised to you |
| --- | --- |
| Yours: start a node whose dependencies are all done, or, behind a start gate answered with a fix, make the fix and record its line | 20 minutes after it could start |
| The worker's, after a stopped warning above | 30 minutes after the warning's letter, if it still stands |
| Others': the pull request waits on CI, a review or the merge (not one stacked on a node of the mission not merged yet: that node's wait is the one timed) | 1 hour after the node's last push |

A stall is a raise like any other: yours to settle, and part of the safety net once it stands 20 minutes while you rest.

Long before that hour, a pull request nobody moves is told to you once: its CI ended, Hide sees it in no merge queue, it waits for no approval, the node's worker and checkers rest, and you have rested for 10 minutes too.
It is news, never a raise, and it comes whether or not the node was ready: a line a new commit opened again, or a checker that fell asleep before it answered, stands still the same way.
Do the next step then: merge it, or take the one that is missing.
Never end your turn with work you can do yourself left behind a wait that covers only part of it.

No move is owed while a delay holds the mission, a decision waits on the operator, or the node's gate waits on the operator's answer with nothing else of the node open; a node not started also waits while the mission has as many workers as its cap, a warning stands only once its letter reached you, and a pull request's wait is judged only on GitHub's current answer.
A mission closed as `merge_wait` waits on the operator's merges, so none of these is raised there.
Each clock starts when Hide first sees the node stand there, so lifting a delay, freeing a place, answering a decision or restarting Hide starts it again, and an update raises nothing at once.
Each stall is raised once while it stands and goes when its move comes or none is owed; if it stands again later, that is a new one.
To hold on purpose: a node that waits on something outside its own work depends on a waiting (`wait`) node; one node you start later is held with `hide mission node <key> --hold <why> --for <30m|2h>` (not a waiting node, at most 24h; neither it nor its worker's spawn starts until `--no-hold` or its end, and no stall is raised on it; the stall clock starts again when the hold ends); a merge you put off on purpose, for a release or a pull request that goes first, is held the same way on its node at work, which holds that merge alone: its worker's stop and a failed review are still told; the whole mission is held with `hide mission delay`. There is no silent wait.
