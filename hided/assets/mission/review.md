### Verification strength

The mission's `strength` in `hide mission show --json` says how much checking you plan: Settings › Mission's `default_strength` when the mission was created, until a plan changes it.
Propose it in the plan's `strength`: `fast`, `normal` or `thorough`; when it differs from the setting, give why in one line in `strength_why` and say it with the plan.
When the operator asks for another strength, before or during the mission ("check this one thoroughly"), send the plan again with the new `strength` and its `strength_why`; Hide records the change as a mission event and the map's head shows it.
The gate holds only each node's own lines, the check command and CI; the strength is how you choose each node's `checks`.
Hide counts the review rounds against it: a node's rounds are the most heads any one of its review or verification checkers answered (the `--commit` it records), so a slow checker's answer on a head another already moved past opens none; on a node with no pull request, whose answers name no head, each new answer of a checker is its next round. The strength allows 1 round at `fast`, 3 at `normal` (a review and at most two re-reviews) and 4 at `thorough`; a mission from before strength counts as `normal`.
The rounds count from the node's current worker: binding a fresh worker (`hide mission node <key> --agent-id <agent-N>`) gives its checkers a fresh count.
`hide mission show` prints each node's rounds of the limit (`review 2/3 rounds`).

- `fast`: the node's own lines and CI only; a reviewer only on a node whose failure would be costly; one review round, with no re-review.
- `normal`: judge each node's risk.
  A risky node (a stored format, access, a gate, code many places depend on) gets a `review` and a `verify`, a check that runs it.
  An ordinary node gets one of the two.
  A low-risk node (docs, copy, a small fix) gets no checker.
  Review again at most twice, and a re-review reads only what changed since the review before.
- `thorough`: a `review` and a `verify` on every change node; several checkers deciding by `majority` on the risky ones; review again at most three times.
- When the round at the limit fails, the node stops there: Hide sends you one letter naming the node and its two choices, nothing to the operator, and tells its worker to wait for your letter; until you choose, the worker's next `check` (or its own lines) wakes no checker and no round opens.
  Choose yourself, without asking the operator, in three steps:
  1. Only ordinary or minor findings remain: tell the worker to fix only the serious ones in this pull request, which then merges; plan the rest as a follow-up node of this mission (`hide mission plan` with the node added; not an issue), and skip the line naming it: `hide mission skip <node> review --follow-up <follow-up node> --reason "<why>"` (`verify` for a verification).
     A skip of a line at the limit is refused without `--follow-up` (`mission_skip_follow_up_required`, an issue number alone included) and for a node that is not this mission's, is the node itself, or is done or dropped (`mission_follow_up_invalid`).
     To have the serious fixes looked at once more before the skip, ask the checker that raised them by letter to re-look only those on the fixed commit: its record opens that one round, a pass passes the line and the node goes on, and a failure leaves the node stopped for your next choice.
     The re-look is allowed once in a worker's rounds: once a line went past its limit, a later round that fails stops the node again and an answer on any new head is refused (`mission_relook_spent`), so only the skip with a follow-up node, a fresh worker or `hide mission decide` goes on from there; the line's other checkers still answer the head its newest answer read.
  2. A serious finding came back in the same area: hand the node to a fresh worker on a different model, with a handover note and a list of what not to try again (Handing a node to a fresh worker in `hide mission help run`); binding it gives its checkers a fresh round count.
  3. The fresh worker reaches the limit too: ask the operator with `hide mission decide --node <key>`; Hide's letter says so when the node's checkers counted rounds for an earlier worker.
  Only these end the stop: the line passing, its skip, or a fresh worker; a fresh checker bound in an ended checker's place carries that place's rounds and keeps the node stopped.
  A pass or a skip lets a `check` the worker recorded while it stood reach the checkers that have not answered it; a fresh worker's own next `check` opens round 1 of its count.
  While the node stands stopped, its worker waits on you and is never warned as stopped, and the stop counts in the operator's safety net like a raise of yours: settle it before you rest (`hide mission help health`).
- A minor finding that blocks nothing gets no push of its own: the worker gathers them and sends them with the next push the node needs.
- Choose every checker by the operator's agent list as you choose workers.
  Prefer a different kind of agent than the node's worker (a codex checker for a claude worker, a claude one for a codex worker); when the list has none, one installed here.
- A mission created before verification strength has none and shows the review and verify defaults it recorded (`checkers` in `hide mission show --json`) instead: follow them, or name a strength in the next plan.
