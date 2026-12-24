## 9. For workers and checkers

A worker or checker of a mission records its own lines from its own pane; the Conductor briefs it with them.

- When the operator is refining a screen at an end gate, run only what you need to show the change safely on an isolated candidate and send the Conductor the captures right away.
  Wait for the Conductor to relay explicit approval before the full checks, docs, push and review signal.
  Until then, do not pass `check` or, without a check command, the last line of your own. After approval, run every required check on the settled change.
- A worker records its node's own lines and its `check` line: `hide mission record <node> <line> --pass|--fail --evidence <what the result rests on>`.
  Every record carries what its result rests on, at most 16 KiB (`mission_evidence_missing` without it, `mission_evidence_too_long` past it).
  Add `--summary` on a failed or rejected result: one line of at most 160 characters, in the operator's language, saying what the result means for them ("clearing the search drops the chosen row"), while the details stay in `--evidence`.
  The map shows the summary first and folds the evidence under it, so a long report in another language never stands in the operator's way (`mission_summary_invalid` for a longer or multi-line one).
  The `check` line names the commit it ran on with `--commit <sha>` (or `<key>@<sha>` with the key of the node's repository; another key is refused, `mission_commit_invalid`), is recorded from a pane in the checkout it ran in (`mission_checkout_unknown` otherwise), and a rerun of a failed check on the same commit adds `--rerun`.
  It counts for the commit that checkout has out, and for the newest commit of your node's pull request wherever your checkout is.
  Your own lines are for the commit your pane's checkout has out; when you worked in another worktree of the repository, name the commit with `--commit <sha>`.
  A record that does not count now says so in its answer, as `not_counted`: the commit it is for, the one the line is judged by (`judged_by`) and what to do (`next_action`). Do that rather than record the same line again.
  When you go on to another pull request of the same node, attach it as soon as it is open (`hide mission node <your node> --pr <n>`): lines recorded on work that none of the node's pull requests holds do not let Hide finish the node, and once it holds that one nothing has to be recorded again.
  The node's repository is where you work: your pull request's base is that repository's destination, which `hide mission show <node>` names, and its check command is that repository's.
- A checker records only its `review` or `verify` line, the same way; it is refused on any other line (`mission_criterion_not_yours`), and names the commit it read with `--commit <sha>` when the node has a pull request.
  Its record is its answer: every finding goes in `--evidence`, graded, with where it is, and the worker reads them there in `hide mission show <node>`.
  The record is also its report to the Conductor: Hide ends the Conductor's watch on it and puts it to sleep at its next rest until the next round asks it again, so it sends the Conductor no letter about the result.
  A `verify` names in its evidence each row of the node's verification table and what happened when it ran it; it passes only when every row it was given was run and held, and a row it was given but could not run makes it `--fail` naming that row and why, which the Conductor settles (`hide mission skip <node> verify --reason`), never a pass.
  A `review`'s first round names the perspective of each finding and, for a perspective with none, says so in the evidence, so a perspective that was not read shows.
- A record from a pane whose registration belongs to an earlier agent session than the one running there is refused `participant_session_changed`, and one from a pane with no registration `participant_unavailable`: tell your Conductor rather than retry, since only a new agent bound to the line can record it; `participant_registering` means the spawn that started you has not registered you yet, so run the same record again in a few seconds.
  A worker's or checker's record that Hide cannot judge because it could not read its agent ledger is refused `ledger_unavailable`: stop and tell the operator; the Conductor's record on a node that never had a worker needs no ledger.
  Each of these refusals (`mission_criterion_not_yours`, `participant_session_changed`, `participant_registering`, `participant_unavailable`, `ledger_unavailable`) leaves one `mission.record_refused` line in Hide's diagnostic log with your session's digest, the registrations it found for your pane and the agents bound to the line.
- Recording the same result on the same commit again changes nothing, and wakes no checker again.
- Before your first `check` on a node with a reviewer or a verifier, check these four yourself and fix what you find, each against the project's own guide where it has one; the line Hide adds at the end of your brief lists them too:
  1. tests: every behaviour you add or change has a test at the right layer that fails without your change (its testing guide, such as `docs/TESTING.md`);
  2. docs: the guide that owns the behaviour and its references change with it (its docs index, such as `docs/README.md`);
  3. every OS and every agent: nothing assumes one operating system or one agent runtime (its agent instructions, such as `AGENTS.md`);
  4. the pull request body: its pull or merge request template filled from the diff, not from intent (such as `.github/pull_request_template.md`).
- A round of review goes like this, and Hide's cells say each step's line at its moment:
  - Before you record your `check` (on a node without a check command, your own lines), run the local checks your change touches: the record is what starts the node's review and verification, and a push alone starts nothing.
    Record it as soon as those checks passed and the commit is pushed, never after the CI: Hide reads the CI into your `ci` line by itself, and your checkers read while it runs.
    A commit that only merges the destination, or the pull request below yours, into your branch gets no `check`: push it and its CI proves it.
    Record `check` on such a commit only when resolving a conflict changed your own code, since the record wakes both checkers again.
    A `check` on the commit it already passed starts nothing, whatever its evidence says: commit the change first. A checker's answer that repeats its last one starts nothing either, so a checker answering again names what it read this time.
  - A checker's first round gives every finding at once, each graded serious, ordinary or minor (`docs/CODE_REVIEW.md`); a later round reads only its earlier findings and what changed since, and raises a new finding only when it is serious.
  - A failed result reaches the worker as it comes, while it works too: start fixing the first one at once, and record your next check once both the review and the verification answered, or after 30 minutes without the second.
  - Confirm your plan for each serious finding with the checker that raised it, in a letter; the checker answers only OK or what to change; go on with your plan when no answer comes in 10 minutes, and with the changes it named without asking again. Fix ordinary and minor findings at once.
  - Fix every other place the same kind of problem appears, not only the line it was found on.
  - Nothing here is refused: a check before both results, or a fix without the checker's answer, only costs another round.
  - At the round limit the mission's strength allows, a failed round stops the node: Hide's cell tells you, and your next `check` wakes no checker until your Conductor chooses how the node goes on, so wait for its letter before you fix anything (`hide mission help review`).
- `hide mission show` and `hide mission show <node>` read your mission without `--mission`, as they do for its Conductor; while you work or check nodes of two open missions, every such command names one with `--mission <id>` (`mission_ambiguous` otherwise).
- A change node's pull request takes the mission's destination as its base, which `hide mission show <node>` prints as `destination <branch>`: `gh pr create --base <that branch>` on GitHub, `glab mr create --target-branch <that branch>` on gitlab.com; a pull request stacked on another takes that one's branch.
- A worker attaches its own node's pull request, branch and one line itself: `hide mission node <its node> --pr <n> | --no-pr`, `--branch <name>` and `--line <text>`.
  Anything else on a node (its status, stack base, agents, checkers and verdicts), and any other node, is refused as the Conductor's (`mission_not_conductor`).
- The node's status, a skip and a defect are the Conductor's: report a line you cannot pass, and why, in your letter.
- A step only a person can take is declared, not written in a letter: `hide agent ask-human auth <where>` for a sign-in, `hide agent ask-human permission <where>` for terms to accept or a permission to grant, with where the operator does it (a URL, an app, a setting); then stop that step.
  The operator is told at once, on the desktop and the phone, Needs You shows it under your Conductor, the map shows it on your node, and their Done comes back to you as a letter; the same step written in a letter to your Conductor reaches the operator only if the Conductor relays it.
  A go only your Conductor can give, such as a short outage the plan did not name, is still a letter; when you need both, declare the person's step and send the rest in one letter.
- A node's `human` line is the operator's look at your work, and only their answer passes it; when they ask for a fix, Hide sends you their words as a new line of your node, and you fix it and record that line like your own.
