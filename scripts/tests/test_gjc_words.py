"""What `install-agent-clis.py` asks an installed gjc about Hide's extension
(scripts/agent_journey/gjc_words.py): the names it looks for are the ones the
extension uses, a tool nobody decided on is said, and so is each thing that is
gone or did not answer."""

import os
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import gjc_words  # noqa: E402

SOURCE = "".join((ROOT / f"hide-agent-hooks/src/{file}").read_text(encoding="utf-8")
                 for file in ("pi_extension.rs", "pi_extension/gjc_host.js", "pane.rs"))
GUARDS = gjc_words.GUARDS.read_text(encoding="utf-8")
# What gjc 0.24.1 listed on 2026-12-29, and the tool it adds once a model for pictures is named.
TOOLS = ["read", "bash", "edit", "ast_grep", "ast_edit", "ask", "debug", "bisect", "eval", "python", "ssh", "find",
         "search", "lsp", "browser", "computer", "task", "subagent", "job", "monitor", "cron", "recipe", "irc",
         "todo_write", "web_search", "search_tool_bm25", "skill_discovery", "telegram_send", "write", "skill", "goal",
         "move_session", "resolve", "generate_image"]


class Words(unittest.TestCase):
    def test_the_names_are_ones_the_extension_leans_on(self):
        for name in gjc_words.NAMES:
            self.assertIn(name, SOURCE)

    def test_a_gjc_that_has_it_all_moved_nothing(self):
        self.assertEqual(gjc_words.moved(TOOLS, set(gjc_words.NAMES), GUARDS), [])

    def test_a_new_tool_and_each_name_that_is_gone_are_said(self):
        carried = set(gjc_words.NAMES) - {"session_branch"}
        self.assertEqual(gjc_words.moved([*TOOLS, "notebook"], carried, GUARDS), [
            "its program no longer names session_branch",
            "tools neither judged nor in GJC_UNJUDGED (payload.rs): notebook"])
        self.assertIn("it listed no tool", gjc_words.moved([], set(gjc_words.NAMES), GUARDS))

    def test_a_tool_taken_out_of_the_lists_is_said(self):
        without = GUARDS.replace('"generate_image", ', "")
        self.assertNotEqual(without, GUARDS)
        self.assertEqual(len(gjc_words.moved(TOOLS, set(gjc_words.NAMES), without)), 1)

    @unittest.skipIf(os.name == "nt", "the stand-in is a shell script")
    def test_a_gjc_that_lists_nothing_says_what_it_said(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "gjc"
            program.write_text("#!/bin/sh\necho 'no such option' >&2\nexit 2\n", encoding="utf-8")
            program.chmod(0o755)
            self.assertEqual(gjc_words.check(program, {"PATH": "/usr/bin:/bin"}),
                             ["it listed no tools for an extension: no such option"])


if __name__ == "__main__":
    unittest.main()
