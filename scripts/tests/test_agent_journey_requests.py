"""Request counts from synthetic session records; no agent runs."""

import contextlib
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_journey.requests import model_requests


FOLDER = tempfile.TemporaryDirectory()


def tearDownModule():
    FOLDER.cleanup()


def session(*records):
    path = Path(FOLDER.name) / f"{len(list(Path(FOLDER.name).iterdir()))}.jsonl"
    path.write_text("".join((record if isinstance(record, str) else json.dumps(record)) + "\n" for record in records))
    return path


class Requests(unittest.TestCase):
    def test_claude_counts_responses_by_message_id(self):
        path = session({"type": "assistant", "message": {"id": "a"}}, {"type": "assistant", "message": {"id": "a"}},
                       {"type": "assistant", "message": {"id": "b"}}, {"type": "user", "message": {"id": "c"}},
                       {"type": "assistant", "isApiErrorMessage": True, "message": {"id": "d"}})
        self.assertEqual(model_requests("claude", [path]), 2)

    def test_a_claude_fork_counts_the_responses_it_copied_once(self):
        source = session({"type": "assistant", "message": {"id": "a"}}, {"type": "assistant", "message": {"id": "b"}})
        fork = session({"type": "assistant", "message": {"id": "a"}}, {"type": "assistant", "message": {"id": "b"}},
                       {"type": "assistant", "message": {"id": "c"}})
        self.assertEqual(model_requests("claude", [source, fork]), 3)

    def test_grok_pi_omp_and_agy_count_their_own_response_records(self):
        grok = session({"params": {"update": {"sessionUpdate": "turn_completed", "prompt_id": "p1", "usage": {"modelCalls": 2}}}},
                       {"params": {"update": {"sessionUpdate": "turn_completed", "prompt_id": "p1", "usage": {"modelCalls": 2}}}},
                       {"params": {"update": {"sessionUpdate": "turn_completed", "prompt_id": "p2", "usage": {"modelCalls": 1}}}},
                       {"params": {"update": {"sessionUpdate": "agent_message_chunk"}}})
        self.assertEqual(model_requests("grok", [grok]), 3)
        pi = session({"type": "session"}, {"type": "message", "id": "a", "message": {"role": "assistant"}},
                     {"type": "message", "id": "b", "message": {"role": "user"}},
                     {"type": "message", "id": "c", "message": {"role": "assistant"}})
        fork = session({"type": "session"}, {"type": "message", "id": "a", "message": {"role": "assistant"}},
                       {"type": "message", "id": "d", "message": {"role": "assistant"}})
        for kind in ("pi", "omp"):
            self.assertEqual(model_requests(kind, [pi]), 2)
            self.assertEqual(model_requests(kind, [pi, fork]), 3)
        agy = session({"type": "USER_INPUT"}, {"type": "PLANNER_RESPONSE"}, {"type": "SYSTEM_MESSAGE"}, {"type": "PLANNER_RESPONSE"})
        self.assertEqual(model_requests("agy", [agy]), 2)

    def test_codex_counts_token_count_events(self):
        path = session(*([{"type": "event_msg", "payload": {"type": "token_count"}}] * 3),
                       {"type": "event_msg", "payload": {"type": "agent_message"}})
        self.assertEqual(model_requests("codex", [path, path]), 6)

    def test_opencode_counts_a_sessions_own_answers_and_not_the_ones_a_fork_copied(self):
        database = Path(FOLDER.name) / "opencode.db"
        with contextlib.closing(sqlite3.connect(database)) as connection, connection:
            connection.execute("CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT)")
            # The ids 2.6.7 wrote: a copy's ends in the place it had in its source.
            connection.executemany("INSERT INTO session_message VALUES (?, ?, ?)", [
                ("msg_2bacfaed2001", "ses_a", "user"), ("msg_2bacfaed3001", "ses_a", "assistant"),
                ("msg_2bacfb133001", "ses_a", "assistant"), ("msg_2bacfb8d6001_2", "ses_b", "assistant"),
                ("msg_2bacfb8d6001_3", "ses_b", "assistant"), ("msg_2bacfc055001", "ses_b", "assistant")])
        self.assertEqual(model_requests("opencode", [database / "ses_a"]), 2)
        self.assertEqual(model_requests("opencode", [database / "ses_a", database / "ses_b"]), 3)
        self.assertEqual(model_requests("opencode", [database / "ses_none"]), 0)


if __name__ == "__main__":
    unittest.main()
