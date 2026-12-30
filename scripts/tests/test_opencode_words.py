"""What `install-agent-clis.py` asks an installed OpenCode about Hide's plugin
(scripts/agent_journey/opencode_words.py): the names it looks for are the ones
the two halves use, a tool nobody decided on is said, and so is each thing that
is gone or did not answer."""

from pathlib import Path
import os
import re
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import opencode_words  # noqa: E402

HALVES = "".join((ROOT / f"hide-agent-hooks/src/opencode_plugin/{half}.js").read_text(encoding="utf-8")
                 for half in ("server", "tui"))
GUARDS = opencode_words.GUARDS.read_text(encoding="utf-8")
# What OpenCode 2.6.7 listed on 2026-12-28, and `handoff`, new in 2.7.0.
TOOLS = ["edit", "execute", "handoff", "opencode_worktree_remove", "patch", "read", "shell", "subagent", "write"]


class Words(unittest.TestCase):
    def test_the_names_are_the_ones_the_halves_lean_on(self):
        named = set(re.findall(r'hook\("([a-z.]+)"', HALVES)) - {"prompt"}
        named |= set(re.findall(r'"((?:session|server)\.[a-z.]+)"', HALVES))
        # A turn's four events are read by the word after their common start.
        named = {name for name in named if not name.endswith(".")}
        self.assertEqual(named - set(opencode_words.NAMES), set())
        for name in opencode_words.NAMES:
            self.assertIn(name.removeprefix("session.execution."), HALVES)

    def test_an_opencode_that_has_it_all_moved_nothing(self):
        self.assertEqual(opencode_words.moved(TOOLS, set(opencode_words.NAMES), GUARDS), [])

    def test_a_new_tool_and_each_name_that_is_gone_are_said(self):
        carried = set(opencode_words.NAMES) - {"create.before"}
        self.assertEqual(opencode_words.moved([*TOOLS, "notebook_edit"], carried, GUARDS), [
            "its program no longer names create.before",
            "tools neither judged nor in OPENCODE_UNJUDGED (payload.rs): notebook_edit",
        ])
        self.assertEqual(opencode_words.moved([], set(opencode_words.NAMES), GUARDS), ["it listed no tool"])

    @unittest.skipIf(os.name == "nt", "the stand-in is a shell script")
    def test_a_program_whose_server_answers_nothing_fails_with_its_words(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "opencode"
            program.write_text("#!/bin/sh\necho 'no server' >&2\nexit 1\n", encoding="utf-8")
            program.chmod(0o755)
            within, opencode_words.LOADED_WITHIN = opencode_words.LOADED_WITHIN, 0.2
            try:
                self.assertEqual(opencode_words.check(program, {"PATH": "/usr/bin:/bin"}),
                                 ["its server listed no tools for a plugin: no server"])
            finally:
                opencode_words.LOADED_WITHIN = within


if __name__ == "__main__":
    unittest.main()
