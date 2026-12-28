"""The fork cell: Fork agent makes the operator's own copy of the agent's
conversation, and Hide names where it came from.

The operator chooses Fork agent from the pane menu, which sends `fork_pane`
with the tab placement, and types into the fork to use it; the journey sends
the same event on its own screen and types one prompt into the fork's pane.
An agent that tells its session only at its first turn, as Codex does, is
registered as a fork only after it. Hide then shows a new row whose
`forked_from` names the source's pane, with a session of its own that
Herdr's integration reported and in which Hide's reader finds the answer, and
`hide agent list` registers the fork as a root (no parent) whose origin is
the source (docs/status-model.md, Where a parent comes from).

The fork leaves the source its own: while the fork's pane stands, the source
sleeps, wakes and answers in its session once more. An agent that held the
source's conversation from the fork's pane would be refused here, as Hermes
was when its fork was opened on the source (2026-12-28).
"""

from agent_live_check.processes import ProcessError

from . import cells

CELL = "fork"
# The fork starts the agent again; a CLI's start takes seconds, and Hide
# registers a fork once the fork's session is reported.
FORK_SECONDS = 90


def forked_row(rest, source):
    """The row Hide shows as forked from pane `source`, or None."""
    return next((row for row in (rest.get("navigator") or {}).get("agents") or []
                 if (row.get("forked_from") or {}).get("pane_id") == source), None)


def panes(runtime):
    """The pane ids the run's engine holds now."""
    return runtime.pane_ids()


def verdict(row, source_session, engine_session, listed, source_agent):
    """`row` the forked row, `engine_session` its pane's session as the engine
    reports it, `listed` its `hide agent list` entry, which names the
    session as the agent's hook reported it."""
    if not row:
        return cells.FAIL, "no row is shown as forked from the source"
    session = row.get("session_id")
    if not session or session == source_session:
        return cells.FAIL, f"the forked row's session is {session}, not one of its own"
    status, reason = cells.emitter_verdict(engine_session)
    if status != cells.PASS:
        return status, "the fork's " + reason[0].lower() + reason[1:]
    if not listed:
        return cells.FAIL, "hide agent list has no registration for the fork's pane"
    # Hide registers a session as the hook names it, a path for Pi and omp,
    # while the row shows its native id, so the engine's is matched to the registration.
    if (engine_session or {}).get("value") != listed.get("session"):
        return cells.FAIL, (f"The engine reports session {(engine_session or {}).get('value')} in the fork, Hide "
                            f"registered {listed.get('session')}")
    if listed.get("parent") is not None or listed.get("origin") != source_agent:
        return cells.FAIL, (f"the fork is registered with parent {listed.get('parent')} and origin "
                            f"{listed.get('origin')}, not as a root from {source_agent}")
    return cells.PASS, (f"forked from {row['forked_from']['pane_id']} into its own session {session}, a root "
                        f"whose origin is {source_agent}")


def source_again(journey, record):
    """The source slept, woken and answering once more beside its fork."""
    verdict = journey.sleep_and_wake(record)
    if verdict[0] == cells.PASS:
        verdict = journey.resumed(record, record["session_before"].get("value"))
    return cells.Verdict(verdict[0], "the source beside its fork: " + verdict[1], cells.kind(verdict))


def measure(journey):
    if not cells.measurable(journey.table, journey.id, CELL):
        return
    record = {"source": {"pane": journey.pane, "agent": journey.agent}}
    journey.record[CELL] = record
    source_session = (journey.daemon.row(journey.pane) or {}).get("session_id")
    record["source"]["session"] = source_session
    before = panes(journey.runtime)
    journey.daemon.dispatch(
        "fork_pane", {"pane_id": journey.pane, "placement": "tab", "origin": "operator"}
    )
    try:
        journey.runtime.wait(lambda: panes(journey.runtime) - before, FORK_SECONDS)
    except ProcessError as error:
        record["pane_wait"] = str(error)
    # Only this agent runs, so every pane that appeared since is the fork's,
    # marked by Hide or not; the journey closes each one with the agent's.
    opened = record["opened"] = sorted(panes(journey.runtime) - before)
    journey.opened.extend(opened)
    if len(opened) != 1:
        journey.settle(CELL, (cells.FAIL, f"Fork agent opened {len(opened)} panes, not one"),
                       journey.evidence(CELL, record))
        return
    try:
        turn, read, value = journey.turn_in(opened[0], record.setdefault("prompt", {}))
    except ProcessError as error:
        # The fork's own screen, not its source's, says why it took no turn.
        journey.settle(CELL, (cells.FAIL, str(error)), journey.evidence(CELL, record), pane=opened[0])
        return

    def forked(rest):
        row = forked_row(rest, journey.pane)
        return row if row and row.get("session_id") and row["session_id"] != source_session else None
    try:
        journey.daemon.wait(forked, FORK_SECONDS, "a row forked from the source with a session of its own")
    except ProcessError as error:
        record["fork_wait"] = str(error)
    rest = journey.daemon.snapshot() or {}
    row = record["row"] = forked_row(rest, journey.pane)
    pane = (row or {}).get("pane_id")
    engine_session = (journey.runtime.agent(pane) or {}).get("agent_session") if pane else None
    if not row:
        # A fork Hide did not mark: what the engine and Hide show in its pane.
        record["unmarked"] = {"engine_session": (journey.runtime.agent(opened[0]) or {}).get("agent_session"),
                              "hide_row": {key: (journey.daemon.row(opened[0]) or {}).get(key)
                                           for key in ("session_id", "forked_from", "identity_label")}}
    listed = next((item for item in journey.controller.list_agents()
                   if pane and item.get("pane") == pane), None)
    record["prompt"].update(turn=turn, read=read)
    record.update(engine_session=engine_session, listed=listed, errors=list(journey.daemon.errors))
    settled = verdict(row, source_session, engine_session, listed, journey.agent)
    if settled[0] == cells.PASS:
        answer = cells.with_turn(cells.reply_verdict(read, listed["session"], value), turn)
        # A fork whose turn was never answered keeps that kind, which a
        # provider's refusal of its turn explains (journey.settle).
        settled = (settled[0], settled[1] + "; " + answer[1]) if answer[0] == cells.PASS else \
            cells.Verdict(answer[0], "the fork's answer: " + answer[1], cells.kind(answer))
    shown = opened[0]
    if settled[0] == cells.PASS and journey.table[journey.id]["sleep_wake"]["status"] == cells.PASS:
        again = source_again(journey, record.setdefault("source_again", {}))
        settled = (cells.PASS, settled[1] + "; " + again[1]) if again[0] == cells.PASS else again
        shown = journey.pane
    journey.settle(CELL, settled, journey.evidence(CELL, record), pane=shown)
