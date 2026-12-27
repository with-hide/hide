"""What Hide's Hermes plugin tells of the model calls Hermes answered, run as `test_plugin.py` runs it."""

import time
import unittest
from unittest import mock

from test_plugin import FOLDER, ONE, PATIENCE, Case


class Spending(Case):
    """What each answered model call spent, which nothing of Hermes's own keeps by day."""

    def spend(self, conversation=ONE, call="api:1", event="post_api_request", **more):
        """A model call as Hermes 1.1.1 tells it."""
        usage = {"input_tokens": 800, "output_tokens": 50, "cache_read_tokens": 200, "cache_write_tokens": 0,
                 "reasoning_tokens": 10, "request_count": 1, "cache_write_by_ttl": (), "cache_reported": True,
                 "cache_write_reported": False, "prompt_reported": True, "prompt_tokens": 1000, "total_tokens": 1050}
        self.fire(event, **{"session_id": conversation, "turn_id": "t1", "api_request_id": call, "model": "m",
                            "provider": "custom", "started_at": 1798275858.5, "ended_at": 1798275859.25, "usage": usage,
                            "response": {"assistant_message": {"content": "PRIVATE"}}, "platform": "cli", **more})

    def counted(self, count):
        """The calls the helper was told, once there are `count`."""
        told = lambda: [each for call in self.calls("usage") for each in call["question"]["calls"]]
        self.wait(f"{count} calls", lambda: len(told()) >= count)
        return told()

    def test_every_answered_call_is_told_once_whoever_made_it_and_none_of_its_words(self):
        # No pane shows the first; the others are a subagent's, Hermes's own fork's and one beside no turn.
        self.answer({"prompt": {"pane": None}})
        self.prompt()
        self.spend()
        self.spend("20261226_child", platform="subagent")
        self.context.fork = "background_review"
        self.spend("20261226_fork")
        self.spend("", "aux-1", "post_auxiliary_call", aux_task="compression", error=None, streaming=False)
        told = self.counted(4)
        self.assertEqual([call["session"] for call in told], [ONE, "20261226_child", "20261226_fork", ""])
        self.assertEqual(
            told[0],
            {"request": "api:1", "started_at": 1798275858.5, "ended_at": 1798275859.25, "session": ONE, "cwd": FOLDER,
             "model": "m", "provider": "custom", "usage": {
                 "input_tokens": 800, "output_tokens": 50, "cache_read_tokens": 200, "cache_write_tokens": 0,
                 "cache_write_by_ttl": [], "reasoning_tokens": 10, "prompt_reported": True}},
        )
        self.assertEqual(len(self.counted(4)), 4)

    def test_an_attempt_that_failed_or_is_read_by_another_call_is_not_told(self):
        for more in ({"error": "Timeout: late", "usage": None}, {"streaming": True, "usage": None}):
            self.spend("", "aux-1", "post_auxiliary_call", **more)
        # A provider that answered without its counts is told as that.
        self.spend(call="api:2", usage=None)
        self.assertEqual([(call["request"], call["usage"]) for call in self.counted(1)], [("api:2", None)])

    def test_a_folder_no_project_can_be_found_by_is_no_folder(self):
        folders = ("", "/" + "x" * 4096, "/cut\udcff")
        for number, folder in enumerate(folders):
            with mock.patch.object(self.context, "session_cwd", lambda: folder):
                self.spend(call=f"api:{number}")
        self.assertEqual([call["cwd"] for call in self.counted(len(folders))], [None] * len(folders))

    def test_a_call_no_helper_could_read_holds_up_no_other(self):
        self.spend(call="api:1", model="cut\udcff")
        self.spend(call="api:2", started_at=float("nan"))
        self.spend(call="api:3")
        self.assertEqual([(call["request"], call["model"]) for call in self.counted(2)], [("api:1", "cut?"), ("api:3", "m")])

    def test_calls_the_helper_did_not_write_are_told_again(self):
        self.start(LOOK_EVERY=0.01, SAY_AGAIN=0.02)
        self.answer({"usage": {"exit": 3}})
        for number in range(20):
            self.spend(call=f"api:{number}")
        self.wait("a second try", lambda: len(self.calls("usage")) >= 2)
        self.answer({"usage": {"counted": True}})
        self.wait("the end", lambda: not self.plugin.calls and not self.plugin.counting)
        runs = [[each["request"] for each in call["question"]["calls"]] for call in self.calls("usage")]
        self.assertEqual({each for run in runs for each in run}, {f"api:{number}" for number in range(20)})
        self.assertLessEqual(max(map(len, runs)), self.module.CALLS_AT_ONCE)

    def test_calls_that_cannot_be_written_are_kept_up_to_a_limit_and_the_lost_ones_said(self):
        self.start(CALLS_LIMIT=3, LOOK_EVERY=0.01, SAY_AGAIN=0.02)
        self.answer({"usage": {}})
        for number in range(5):
            self.spend(call=f"api:{number}")
        self.assertEqual([call["request"] for call in self.plugin.calls], ["api:2", "api:3", "api:4"])
        self.wait("the count of the lost", lambda: any(call["question"]["lost"] >= 2 for call in self.calls("usage")))

    def test_a_process_that_ends_gives_its_last_calls_a_moment_and_no_more(self):
        self.spend()
        self.plugin.settle()
        self.assertEqual(len(self.calls("usage")), 1)
        self.start(LAST_CALLS=0.1)
        self.answer({"usage": {"exit": 3}})
        self.spend()
        begun = time.monotonic()
        self.plugin.settle()
        self.assertLess(time.monotonic() - begun, PATIENCE / 2)


if __name__ == "__main__":
    unittest.main()
