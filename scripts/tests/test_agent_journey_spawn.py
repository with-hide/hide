"""Journey starts obey the product's spawn CLI boundary for launch choices.

The expected split is owned by hided/src/agent_cli.rs: --model before -- is
the retained launch choice; arguments after -- reach only the first start.
The first start of a real CLI carries its first prompt as Hide's --brief,
a markdown brief of many lines like a real spawn's, which the agent's own
record has to confirm (docs/delivery.md, Input an
agent did not take); a stand-in's first start keeps the agent's prompt
argument, and so does the untrusted start of an agent Hide launches a prompt
to, while that of an agent Hide only types to carries it as --brief.
Capture the outbound command before any product process or provider runs.
"""

import json
from pathlib import Path
import re
import sys
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_journey import cells
from agent_journey.journey import Journey

ROOT = Path(__file__).resolve().parents[2]
MODEL = "gemini-3.8-flash-medium"


class SpawnCommand(Exception):
    def __init__(self, argv):
        super().__init__("spawn command captured without execution")
        self.argv = argv


class SpawnBoundary:
    def hide(self, argv):
        raise SpawnCommand(argv)


class JourneySpawn(unittest.TestCase):
    def command(self, *, model=None, untrusted=False, brief_start=True, agent="antigravity"):
        contract = json.loads((ROOT / "contracts/agent-journey.json").read_text())
        row = next(row for row in contract if row["id"] == agent)
        runtime = SimpleNamespace(run=Path("run"), probe=Path("run/probe"))
        journey = Journey(runtime, None, SpawnBoundary(), cells.plan(contract, [row["id"]]), row,
                          Path("repository"), {}, None, branch="journey-" + agent, created=[],
                          sessions=Path("sessions"), route={}, composer_judge=None, failure_logs=None, model=model,
                          brief_start=brief_start)
        with self.assertRaises(SpawnCommand) as captured:
            if untrusted:
                journey.untrusted(Path("untrusted-repository"))
            else:
                journey.start()
        argv = captured.exception.argv
        self.assertEqual(argv[:2], ["agent", "spawn"])
        if "--" not in argv:
            return argv, []
        separator = argv.index("--")
        return argv[:separator], argv[separator + 1:]

    def assert_brief_only(self, outer, native):
        self.assertEqual(native, [])
        self.assertEqual(outer.count("--brief"), 1)
        # A real spawn's shape: Claude Code records a paste of four lines or
        # more, or of 800 characters or more, wrapped as pasted content, and
        # the record has to confirm that brief too.
        brief = outer[outer.index("--brief") + 1]
        self.assertGreaterEqual(len(brief), 800)
        self.assertGreaterEqual(len(brief.strip().splitlines()), 4)
        self.assertIn("`", brief)
        self.assertRegex(brief.strip().splitlines()[-1], r"^Reply with exactly JOURNEY-[0-9A-F]{8}$")
        self.assertEqual(len(re.findall(r"JOURNEY-[0-9A-F]{8}", brief)), 1)

    def assert_typed_prompt(self, outer, native):
        self.assertEqual(native, [])
        self.assertEqual(outer.count("--brief"), 1)
        self.assertRegex(outer[outer.index("--brief") + 1], r"^Reply with exactly JOURNEY-[0-9A-F]{8}$")

    def assert_prompt_only(self, native):
        self.assertEqual(len(native), 2)
        self.assertEqual(native[0], "-i")
        self.assertRegex(native[1], r"^Reply with exactly JOURNEY-[0-9A-F]{8}$")

    def test_first_start_sets_the_products_retained_model_choice(self):
        outer, native = self.command(model=MODEL)
        self.assertIn("--model", outer)
        self.assertEqual(outer[outer.index("--model") + 1], MODEL)
        self.assertEqual(outer.count("--model"), 1)
        self.assert_brief_only(outer, native)

    def test_a_stand_ins_first_start_keeps_the_agents_prompt_argument(self):
        outer, native = self.command(brief_start=False)
        self.assertNotIn("--brief", outer)
        self.assert_prompt_only(native)

    def test_untrusted_start_sets_the_products_retained_model_choice(self):
        outer, native = self.command(model=MODEL, untrusted=True)
        self.assertIn("--model", outer)
        self.assertEqual(outer[outer.index("--model") + 1], MODEL)
        self.assertEqual(outer.count("--model"), 1)
        self.assert_typed_prompt(outer, native)

    def test_an_untrusted_start_types_the_prompt_of_an_agent_hide_never_launches_one_to(self):
        # agy 1.5.19 runs a start argument behind its folder trust question,
        # so Hide types its first input, as it types Pi's; the journey's
        # start does too.
        for agent in ("pi", "antigravity"):
            with self.subTest(agent=agent):
                outer, native = self.command(untrusted=True, agent=agent)
                self.assert_typed_prompt(outer, native)
        # A stand-in has no ladder of its own and keeps the prompt argument.
        outer, native = self.command(untrusted=True, agent="pi", brief_start=False)
        self.assertNotIn("--brief", outer)
        self.assertEqual(native[0], "--")
        self.assertEqual(len(native), 2)
        self.assertRegex(native[1], r"^Reply with exactly JOURNEY-[0-9A-F]{8}$")

    def test_starts_without_a_model_leave_the_product_default(self):
        for untrusted in (False, True):
            with self.subTest(untrusted=untrusted):
                outer, native = self.command(untrusted=untrusted)
                self.assertNotIn("--model", outer)
                if untrusted:
                    self.assert_typed_prompt(outer, native)
                else:
                    self.assert_brief_only(outer, native)



class Answers:
    """A controller whose `hide agent spawn` answers each of `answers` in turn."""

    def __init__(self, *answers):
        self.answers, self.asked = list(answers), []

    def hide(self, argv):
        self.asked.append(argv)
        return self.answers.pop(0)


def brief_not_submitted(cause):
    return {"ok": False, "error": {"code": "brief_not_submitted",
                                   "message": "The agent started but did not take its brief within 30 seconds",
                                   "spawn": {"id": "spawn-7", "pane": "w1:p2", "cause": cause}}}


class SpawnRetry(unittest.TestCase):
    """The same intent is asked again only for the refusals the product says
    a later ask of the same command finishes (hided/src/server.rs,
    `delivery_next_action`)."""

    def spawn(self, controller):
        contract = json.loads((ROOT / "contracts/agent-journey.json").read_text())
        row = next(row for row in contract if row["id"] == "pi")
        # A stop the operator asked for never comes, and no pause between asks is waited out.
        owner = SimpleNamespace(cancelled=SimpleNamespace(wait=lambda seconds: False))
        runtime = SimpleNamespace(run=Path("run"), probe=Path("run/probe"), owner=owner)
        journey = Journey(runtime, None, controller, cells.plan(contract, ["pi"]), row, Path("repository"), {}, None,
                          branch="journey-pi", created=[], sessions=Path("sessions"), route={}, composer_judge=None,
                          failure_logs=None)
        return journey.spawn("journey-pi", Path("repository"), "journey-pi", Path("worktree"), "Reply", brief=True)

    def test_a_brief_the_agent_was_not_ready_for_is_asked_again_with_the_same_intent(self):
        # Pi in a fresh private home was still downloading its tools at the core's 30 s brief wait.
        started = {"ok": True, "value": {"pane": "w1:p2", "id": "agent-1"}}
        controller = Answers(brief_not_submitted("not_ready"), started)
        args, answer, attempts = self.spawn(controller)
        self.assertEqual(answer, started)
        self.assertEqual(attempts, [brief_not_submitted("not_ready"), started])
        self.assertEqual(controller.asked, [args, args])
        self.assertEqual(args[args.index("--intent") + 1], "journey-pi")

    def test_a_brief_refused_for_another_cause_is_the_starts_answer(self):
        for cause in ("question", "agent_ended", "folder_trust", None):
            with self.subTest(cause=cause):
                controller = Answers(brief_not_submitted(cause), {"ok": True, "value": {}})
                _, answer, attempts = self.spawn(controller)
                self.assertEqual(answer, brief_not_submitted(cause))
                self.assertEqual(len(attempts), 1)


if __name__ == "__main__":
    unittest.main()
