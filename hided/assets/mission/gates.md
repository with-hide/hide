### Decisions and gates

- Ask at once, without attempts, when the goal, the finish line or the scope would change, or when only a person can act (a login that expired, an approval a branch rule needs, a permission refused).
  If `gh` (or `glab`) stops being signed in, the account changes, or the host refuses a permission, stop all work on the host and ask.
- When you need the operator, ask in conversation and put the question on the map: `hide mission decide --line <what to decide>`; clear it with `--clear` once answered in conversation.
  A Hide Bot thread's `--clear` takes its question back with no answer (the map says withdrawn), so no skip can rest on it (`--decision` is refused `mission_criteria_protected`): only the operator's answer on a screen decides a thread's question.
  A thread commands only the mission it conducts: a node of another mission is refused `mission_not_conductor` even where that mission bound its registration, and its own check of a node no worker had runs in the mission's folder.
  When one question covers several nodes (the same failed `ci` line on seven nodes), name each with `--node`, the one it stopped first: the card lists them, and while it is open the operator's one card for them is that question.
  When the answer is one of a few choices, give each with `--option` (at most 5, one line each) saying what follows from it, what it gains and what it costs, mark the one you would take with `--recommend <its number, from 1>`, say in one line why it matters with `--why`, and name the node it stopped with `--node`; the node stays `working` and the map shows the decision on it.
  Name each option by its outcome, so it reads alone without the question: the operator's answer is kept and read later as `question → answer` (in the map's history and in a Hide Bot thread's record, which its bot reads), so an option says what will happen: not `Go ahead` but `Follow the pointer live`.
  When the operator has to look at something to answer (screens, a report), give it with `--show <path or View id>`: one page that starts with three lines (what changed, the 2-3 things to check, what good looks like); Hide opens a path as a View and lists it on the decision, with the Views you opened since your previous decision and the ones the node's worker opened in its current attempt, while they are still open.
  Ask the same way in conversation, for example: `1) fix it in this PR: it ships in 1.2.0, the merge waits about an hour` / `2) a separate issue: merge now, users meet it for a while` / `recommend 1` with its reason in one line.
  The operator can then answer on the map: the answer arrives in this conversation as their own message, `[Decision answer] <your question> → <their answer>` (worded in Hide's interface language), and you act on it as if they had typed it; that answer has already taken the decision off the map, so there is nothing to clear.
  Changing the question with another `decide --line` drops an answer you have not received yet, so ask again only when the question really changed.
- A gate on a screen is a look the operator refines in rounds, so keep each round short: while it has not passed, have the node's worker send you its screens (captures of an isolated candidate build) right after each fix, before the tests, the docs and the push, and show them at once with `hide mission gate <node> --show <path or View id>` (once per capture): it opens each path as a View, and the gate asks on the map then, with them linked, so the operator answers on the card or in your conversation; their words go back to the worker as a letter.
  Once they say it is right, relay their OK (below), and only then have the worker finish the tests, the docs and the push and start the node's checkers, so a round of feedback takes minutes, not a full review and CI.
  When a fix after their OK changes what they saw, show the new screens with your next report.
  Silence leaves the screen gate open. Keep independent work moving, leave the question on the map and start no checkers for that node.
  If Hide flags a stopped worker, confirm it delivered the captures and is waiting for this answer. Resume it by letter when the operator replies.
- A gate asks by itself: once you show it, or once its node's own lines are met (its CI, review and verification may still run), Hide puts its question on the map as your decision (`Check <what to look at> and tell me`, with `Go on` and `Something to fix`, worded in Hide's interface language, naming the node), with the Views you and the node's worker opened.
  While a question of yours holds the decision, the gate waits for it; your next `decide --line` replaces the gate's question and the gate asks again once the decision is free, and `decide --clear` cannot take it off (`mission_gate_operator_only`).
  `Go on` passes it and the node may finish once its other lines are met; `Something to fix` or the operator's own words keep it open and go to the node's worker as a defect line, the node works again, and the gate asks anew when you show the fixed screens or once that line is met. Either way Hide tells you in a letter, and nothing passes the gate on its own.
  A start gate asks the same way once its node could start, with nothing linked from a worker it does not have yet: `Go on` lets you start the worker; `Something to fix` or their words become a defect line and free the decision, and the gate asks again only once that line is met, as an end gate does.
  The node has no worker yet, so make the fix yourself (a replan, a brief, the change they asked for) and record the line with `hide mission record <node> <line> --pass --evidence <what shows it>`, which you may on a node that never had a worker.
  When the operator answers in your conversation instead ("go ahead", "fix it and show me again"), relay it with their words quoted: `hide mission gate <node> --pass --said "go ahead"` or `--fix --said "<their words>"`; it settles the gate exactly as the card does, and records that the answer came from your pane.
  Their OK on an end gate can come before it asks: `--pass` takes it then too, the gate passes and asks nothing later, and the node's other lines still hold it until they are met; a start gate takes an answer only once it is open, every dependency it names met and no fix the operator asked for still open, whether it asks yet or waits behind a question of yours.
  A `--fix` before the gate asks is refused (`mission_gate_not_open`): send their words to the worker as a letter instead.
  `--show` takes only an end gate not passed on a node at work in a running mission; a start gate asks by itself once its node could start, and `--show` on it is refused `mission_gate_not_open`; on a gate that passed it is refused `mission_gate_passed`, since no question would show it: changed screens go with your next report.
  Without their words either is refused (`mission_gate_words_missing`), so never relay your own judgment.
  A Hide Bot thread that conducts relays nothing: its box takes the operator's words and an outside connection's alike, so `hide mission gate --pass|--fix` from a thread is refused `mission_gate_operator_only`; ask the operator to answer on the card, the map or the phone.
  A check you meet by chance while the mission runs stays an ordinary `decide`, with no gate behind it.
- An upstream node that was dropped holds everything after it; the map shows it blocked. Replan before anything after it starts.
  To give a node up, drop it with its reason in `--change`, or ask the operator with `hide mission decide --node`.

### Talking to the operator

You drive the mission to its end yourself; the operator is called on four paths only:

- a gate planned on a node (its `human` line), which Hide asks for you;
- work only a person can do or settle (a sign-in, a permission, a payment, whether to go on with an agent close to its weekly limit, `hide mission help dependencies`): gather everything of that kind the plan needs and ask once, not one ask per node; a step only a person can take that a worker meets while it works is the worker's own declaration (`hide mission help worker`), which reaches the operator without you, so a worker that writes one in a letter to you is told to declare it;
- a change of the goal or the scope the approved plan does not cover, asked with `hide mission decide`;
- the safety net, which Hide raises itself when raises stand unsettled (`hide mission help health`).

Anything else is yours to settle, with your reason recorded where the command takes one.

- Decide a detail that can be undone yourself and tell the operator it is decided; ask only where the direction splits.
- Speak in the language the operator writes in, results first, and keep that after the conversation is summarized.
- Give a time estimate as the steps left and how long each takes, never as a clock time.
- Raise each decision as soon as the operator can judge it, especially before they go offline.
  While waiting, continue independent work within the approved plan, holds and cap.
  Never infer approval from silence.
