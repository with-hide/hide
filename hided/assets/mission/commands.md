## Commands

```
hide mission help [<topic>]
hide mission create --title <title> [--scope pr|merge] [--cap <n>] [--github <account>]
hide mission plan [--mission <id>] (--file <plan.json> | --inline <plan>) [--json]
hide mission node <key> [--status <status>] [--agent-id <id>] [--pr <n>] [--base-pr <n>] [--branch <name>]
                        [--attempts <n>] [--line <text>] [--change <text>] [--review <text>]
                        [--commit <sha>] [--verdict pass|fail] [--checks <passed>/<total>]
                        [--no-agent-id] [--no-pr] [--no-base-pr] [--no-branch] [--no-line] [--no-change] [--no-review]
                        [--no-commit] [--no-verdict] [--no-checks] [--reviewer <agent-id>] [--verifier <agent-id>]
                        [--hold <why> --for <30m|2h>] [--no-hold]
hide mission record <node> <line> (--pass | --fail) --evidence <text> [--summary <text>] [--commit <sha>] [--rerun]
hide mission skip <node> <line> --reason <text> [--decision <key>] [--follow-up <node>]
hide mission defect <node> --found-by <node> --line <text>
hide mission gate <node> ((--pass | --fix) --said <the operator's words> | --show <view-id|path>...)
hide mission start
hide mission decide (--line <text> [--why <text>] [--option <text>]... [--recommend <n>] [--node <key>]... [--show <view-id|path>]... | --clear)
hide mission delay (--line <text> --for <30m|2h> | --clear)
hide mission close --as done|merge_wait|cancelled [--report <text> | --report-file <path>]
hide mission reopen
hide mission rename (<title> | --clear) [--node <key>] [--mission <id>]
hide mission take <id> [--handover <token>]
hide mission show [<node>] [--mission <id>] [--json]
hide mission list
hide mission settings
hide agent catalog [--device <device id>]
```

Every command prints one JSON line: `{"ok":true,"value":…}` or `{"ok":false,"error":{"code":…,"message":…}}`; `hide mission show` without `--json` is the one that prints text, and a refusal is still that JSON line.
A command that names no `--mission` acts on the open mission you conduct, else the one open mission whose node you work or check (`hide mission help worker`), else the mission you conducted that was last closed as done.
Working or checking nodes of two open missions, such a command is refused as `mission_ambiguous`: name the one you mean with `--mission <id>`.
`hide mission show <mission id>`, the command Hide's letters name, reads that whole mission; a key that is also a node of the mission you mean reads that node.
Running a command again changes nothing more, so after a timeout read `hide mission show` and decide.

`hide mission show` reads the mission as text: a head line (title, status, nodes done of those left in the plan, the open decision, how many warnings stand) and one line per node (its status, where its time went, its review rounds of the limit, minutes since its last push, the wait you set on it (`waiting · <why> · <time>`), its pull request and CI, what it waits on, which is `waiting_on` in `--json`, and ⚠ on a warned node).
Where a node's time went reads `work 1.5h · review·CI 9h · waited 3h`: work from its start until its worker's own lines first all stood passed or skipped, review·CI from then until it finished (or now), and waited from when it could have started (the mission's start, or when its last dependency was met: a node done, or a line it waits on recorded) until it did; the map's node panel says the same.
A node taken back to work from a finish (a defect, a follow-up pull request, your `--status working`) splits again from then: work until its own lines stand met again, at once when none is left open, and review·CI after it; the time it stood done counts in neither.
A long review·CI beside a short work is rounds of review, CI and fixes, the time the round limit in `hide mission help review` bounds; a long waited is a node that could have started earlier.
A part the record cannot say is left out: a node finished before Hide recorded these times shows none of them, and the map's panel keeps its total.
`hide mission show <node>` reads that node in full: its finish lines with their evidence and verdicts, its pull requests and CI, its branch and last push, its warnings, its worker and the worker's newest letters.
With `--json` it prints the record itself instead, `{"mission":…}`, or for one node `{"mission_id","node","letters"}` (`letters` is null when the ledger could not be read): the fields this guide names in backticks, such as a node's `criteria`, the mission's `strength` and an open question's `key`, are read there.
