"""How the journey reads a session: a read that met the agent writing is made
again within one bound, and any other refusal is the answer at once. A
scripted reader stands in for `journey_conversation`; no agent runs."""

import json
from pathlib import Path
import re
import sys
from types import SimpleNamespace
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from agent_journey import composer, journey as journey_module  # noqa: E402
from agent_journey.failure import FailureLogs  # noqa: E402
from agent_journey.journey import Journey  # noqa: E402
from agent_live_check.processes import Cancelled, ProcessError  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SESSION = "01a18610-a7a1-7812-981e-e852faafe089"
# What the reader answered in run 51603627403 while agy rewrote its index.
WRITING = (75, "", "antigravity_db_changed\n")
READ = (0, json.dumps({"path": "/s/transcript.jsonl", "events": [{"role": "user", "text": "go"}]}), "")
REFUSED = (1, "", "session_locate_failed: session_file_missing\n")


class Clock:
    """The journey's clock and its wait, which only the wait moves."""

    def __init__(self, cancelled=False):
        self.now, self.cancelled = 100.0, cancelled

    def monotonic(self):
        return self.now

    def wait(self, seconds):
        self.now += seconds
        return self.cancelled


class Conversation(unittest.TestCase):
    def journey(self, *answers, clock=None):
        """A journey whose reader gives `answers` in turn, the last one for good."""
        clock = clock or Clock()
        patch = mock.patch.object(journey_module, "time", clock)
        patch.start()
        self.addCleanup(patch.stop)
        reads = []

        def run(_command, **_kwargs):
            reads.append(clock.now)
            return answers[min(len(reads), len(answers)) - 1]

        runtime = SimpleNamespace(env={}, run=Path("/run"), home=Path("/home"), state=Path("/state"),
                                  owner=SimpleNamespace(run=run, cancelled=clock))
        journey = Journey(runtime, None, None, {}, {"id": "antigravity", "agent_cli": "agy", "model_flag": []},
                          Path("/repo"), {}, Path("/reader"), branch="b", created=[], sessions=Path("/s"),
                          route={}, composer_judge=None, failure_logs=FailureLogs(None))
        journey.reference, journey.checkout = {"kind": "id", "value": SESSION}, Path("/repo")
        return journey, reads

    def test_a_read_that_met_the_agent_writing_is_made_again_and_answers(self):
        journey, reads = self.journey(WRITING, WRITING, READ)
        self.assertEqual(journey.conversation(), {"session": SESSION, "path": "/s/transcript.jsonl",
                                                  "events": [{"role": "user", "text": "go"}]})
        self.assertEqual(len(reads), 3)

    def test_the_composer_cell_counts_the_prompts_of_a_session_the_agent_was_writing(self):
        journey, _reads = self.journey(WRITING, READ)
        self.assertEqual(composer.prompts(journey), 1)

    def test_any_other_refusal_fails_on_its_first_read(self):
        journey, reads = self.journey(REFUSED, READ)
        with self.assertRaisesRegex(ProcessError, "composer_session_unreadable: session_locate_failed: session_file_missing$"):
            composer.prompts(journey)
        self.assertEqual(len(reads), 1)
        # One that follows a read that met the agent writing is as final.
        journey, reads = self.journey(WRITING, REFUSED, READ)
        self.assertEqual(journey.conversation(), {"error": "session_locate_failed: session_file_missing"})
        self.assertEqual(len(reads), 2)

    def test_an_agent_that_never_stops_writing_fails_inside_the_bound(self):
        clock = Clock()
        journey, reads = self.journey(WRITING, clock=clock)
        self.assertEqual(journey.conversation(), {"error": "antigravity_db_changed (on every read for 15 s)"})
        self.assertGreater(len(reads), 2)
        self.assertLessEqual(reads[-1] - reads[0], journey_module.READ_SECONDS + journey_module.TURN_POLL_SECONDS)

    def test_a_cancelled_run_ends_the_wait(self):
        journey, reads = self.journey(WRITING, clock=Clock(cancelled=True))
        with self.assertRaises(Cancelled):
            journey.conversation()
        self.assertEqual(len(reads), 1)

    def test_the_reader_exits_with_the_code_the_journey_reads_again_on(self):
        reader = (ROOT / "hide-session/examples/journey_conversation.rs").read_text(encoding="utf-8")
        self.assertEqual(int(re.search(r"const MET_WRITING: i32 = (\d+);", reader).group(1)), journey_module.MET_WRITING)


if __name__ == "__main__":
    unittest.main()
