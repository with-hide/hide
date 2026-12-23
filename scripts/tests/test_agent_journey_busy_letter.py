"""The `letter_busy` cell of the journey, from the evidence of a run; no agent runs.

The answers of Hide, the agent's session and its Stop hook stand in at the
boundaries the journey reads them from; docs/verifying/journey.md owns the cell.
"""

import json
from pathlib import Path
import shutil
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_journey import cells, journey

CONTRACT = json.loads((Path(__file__).resolve().parents[2] / "contracts/agent-journey.json").read_text())
HELD, LETTER = "JOURNEY-00000001", "JOURNEY-00000002"


class Grok(journey.Journey):
    """Grok in the real-login run of 2026-12-16 05:00, each time after the
    letter's own (with-hide/hide#4034): its held turn ended 108 ms after Hide
    had the letter, and the command that sent it answered at 224 ms."""

    def take_keys(self, record): return True
    def engine_agent(self): return {}

    def conversation(self):
        return {"session": "s", "events": [
            {"role": "user", "text": journey.HELD_PROMPT.format(HELD), "at": self.sent - 1163},
            {"role": "assistant", "text": HELD + "\n\n" + LETTER, "at": self.sent - 109}]}


class BusyLetter(unittest.TestCase):
    def test_a_turn_that_ends_before_the_send_command_answers_was_working_when_the_letter_came(self):
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        sent = int(time.time() * 1000) - 3000  # The whole run is over when the command answers here.
        shown = {"state": "delivered", "hook_confirmed": True, "bell_attempts": 0, "tool_handovers": 1}
        answers = {"send": {"id": "letter-44", "created_at_unix_ms": sent}, "show": shown}
        stop = {"session": "s", "reason": "end_turn", "subagent": False}
        stops = [{**stop, "active": False, "answers": [HELD], "at": sent + 108},
                 {**stop, "active": True, "answers": [LETTER], "at": sent + 2108}]
        runtime = SimpleNamespace(run=folder, state=folder, home=folder, probe=folder, ended=lambda label: [],
                                  owner=SimpleNamespace(cancelled=SimpleNamespace(wait=lambda seconds: False)))
        daemon = SimpleNamespace(mark=lambda pane: 0, dispatch=lambda *event: None, activities=lambda pane, since: [
            ("working", sent - 1154), ("stopped", sent + 119), ("stopped", sent + 2686)])
        controller = SimpleNamespace(hide=lambda args: {"ok": True, "value": answers[args[1]]},
                                     read_pane=lambda pane, **which: "")
        row = next(row for row in CONTRACT if row["id"] == "grok")
        table = cells.plan(CONTRACT, ["grok"])
        for name in ("start", "letter"):
            cells.settle(table, "grok", name, cells.PASS, "fixture")
        grok = Grok(runtime, daemon, controller, table, {**row, "stop_observer": None}, None, {"id": "grok"}, None,
                    branch="b", created=[], sessions=folder, route={}, composer_judge=None, failure_logs=None)
        grok.sent, grok.session, grok.reference, grok.pane = sent, "s", {"value": "s"}, "w1:p1"
        grok.stop_observer = SimpleNamespace(arm=lambda *state: None, read=lambda: stops, close=lambda: None)
        with mock.patch.object(journey, "token", side_effect=[HELD, LETTER]):
            grok.letter_busy()
        cell = table["grok"]["letter_busy"]
        self.assertEqual(cell["status"], cells.PASS, cell["reason"])


if __name__ == "__main__":
    unittest.main()
