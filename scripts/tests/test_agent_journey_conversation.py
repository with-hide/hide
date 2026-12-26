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
REFUSED = (1, "", "session_file_missing\n")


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
    def journey(self, *answers, clock=None, takes=0):
        """A journey whose reader gives `answers` in turn, the last one for
        good, and takes `takes` seconds a read, which its deadline cuts as the
        guardian cuts a command."""
        clock = clock or Clock()
        patch = mock.patch.object(journey_module, "time", clock)
        patch.start()
        self.addCleanup(patch.stop)
        reads = []

        def run(_command, *, deadline, seconds, **_kwargs):
            reads.append(clock.now)
            ends = min(deadline, clock.now + seconds)
            clock.now = min(ends, clock.now + takes)
            if clock.now >= ends:
                raise ProcessError("command_timeout")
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

    def test_the_running_step_keeps_the_reads_that_met_the_agent_writing(self):
        journey, _reads = self.journey(WRITING, WRITING, READ, WRITING, READ)
        step = {"step": "composer"}
        journey.running = (step, None, 0)
        for _ in range(3):
            journey.conversation()
        self.assertEqual(step["met_writing"], {"reads": 3, "seconds": 3.0, "unread": 0})
        # A step whose reads all answered says nothing, and one left unread says so.
        journey, _reads = self.journey(READ)
        journey.running = (answered := {"step": "reply"}, None, 0)
        journey.conversation()
        self.assertEqual(answered, {"step": "reply"})
        journey, _reads = self.journey(WRITING)
        journey.running = (unread := {"step": "reply"}, None, 0)
        journey.conversation()
        self.assertEqual(unread["met_writing"]["unread"], 1)

    def test_the_composer_cell_counts_the_prompts_of_a_session_the_agent_was_writing(self):
        journey, _reads = self.journey(WRITING, READ)
        self.assertEqual(composer.prompts(journey), 1)

    def test_any_other_refusal_fails_on_its_first_read(self):
        journey, reads = self.journey(REFUSED, READ)
        with self.assertRaisesRegex(ProcessError, "composer_session_unreadable: session_file_missing$"):
            composer.prompts(journey)
        self.assertEqual(len(reads), 1)
        # One that follows a read that met the agent writing is as final.
        journey, reads = self.journey(WRITING, REFUSED, READ)
        self.assertEqual(journey.conversation(), {"error": "session_file_missing"})
        self.assertEqual(len(reads), 2)

    def test_an_agent_that_never_stops_writing_fails_inside_the_bound(self):
        clock = Clock()
        journey, reads = self.journey(WRITING, clock=clock)
        self.assertEqual(journey.conversation(), {"error": "antigravity_db_changed (on every read for 15 s)"})
        self.assertGreater(len(reads), 2)
        self.assertLessEqual(clock.now - reads[0], journey_module.READ_SECONDS)

    def test_a_slow_read_made_again_ends_at_the_bound_with_what_the_read_before_it_met(self):
        clock = Clock()
        journey, reads = self.journey(WRITING, clock=clock, takes=10)
        self.assertEqual(journey.conversation(), {"error": "antigravity_db_changed (on every read for 15 s)"})
        self.assertEqual((len(reads), clock.now - reads[0]), (2, journey_module.READ_SECONDS))
        # A first read past its cap is the reader's own failure, as it was.
        journey, _reads = self.journey(READ, takes=20)
        with self.assertRaisesRegex(ProcessError, "command_timeout"):
            journey.conversation()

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
