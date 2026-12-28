"""What `install-agent-clis.py` asks an installed Hermes about Hide's plugin
(scripts/agent_journey/hermes_words.py): the table names what the plugin
really reads, and each thing that can move is said."""

import ast
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import hermes_words  # noqa: E402

PLUGIN = ROOT / "hide-agent-hooks/src/hermes_plugin/plugin.py"
GUARDS = hermes_words.GUARDS.read_text(encoding="utf-8")


def registered():
    """Each hook the plugin registers and the arguments its callback takes by name."""
    tree = ast.parse(PLUGIN.read_text(encoding="utf-8"))
    named = {node.name: {arg.arg for arg in node.args.args} - {"self"}
             for node in ast.walk(tree) if isinstance(node, ast.FunctionDef)}
    register = next(node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "register")
    table = next(node for node in ast.walk(register) if isinstance(node, ast.Dict) and len(node.keys) > 5)
    hooks = {key.value: named[value.attr] for key, value in zip(table.keys, table.values)}
    # An answered call hands on what it spent.
    hooks["post_api_request"] |= named["spent"] - {"error", "streaming"}
    return hooks


class Words(unittest.TestCase):
    fits = {"hooks": {name: sorted(words) for name, words in hermes_words.HOOKS.items()},
            "tools": ["terminal", "write_file", "memory"], "missing": []}

    def test_the_table_is_what_the_plugin_registers_and_reads(self):
        self.assertEqual(hermes_words.HOOKS, registered())

    def test_the_context_table_is_what_the_plugin_asks_of_its_context(self):
        text = PLUGIN.read_text(encoding="utf-8")
        called = set(re.findall(r"\bctx\.(\w+)\(", text))
        # What an older Hermes may lack is asked for by its name.
        self.assertLessEqual(called, set(hermes_words.CONTEXT))
        for name in (*set(hermes_words.CONTEXT) - called, hermes_words.GATEWAY_LOCK):
            self.assertIn(f'"{name}"', text)

    def test_a_hermes_that_has_it_all_moved_nothing(self):
        self.assertEqual(hermes_words.moved(self.fits, GUARDS), [])

    def test_each_thing_that_moved_is_said(self):
        hooks = {**self.fits["hooks"], "pre_tool_call": ["args", "session", "tool_name"]}
        del hooks["subagent_stop"]
        found = {"hooks": hooks, "tools": ["terminal", "print_file"], "missing": ["psutil: No module named 'psutil'"]}
        self.assertEqual(hermes_words.moved(found, GUARDS), [
            "psutil: No module named 'psutil'",
            "the hook pre_tool_call no longer gives session_id",
            "the hook subagent_stop is gone",
            "tools neither judged nor in HERMES_UNJUDGED (payload.rs): print_file",
        ])

    def test_a_hooks_arguments_are_read_where_it_is_fired(self):
        source = ("def go(kwargs):\n    if has_hook('on_session_open'):\n"
                  "        plugins.invoke_hook('on_session_open', session_id=1, **kwargs)\n"
                  "        _invoke_hook('on_session_open', platform=2)\n        invoke_hook('another', x=1)\n")
        self.assertEqual(hermes_words.fired([("a.py", source)]), {"on_session_open": {"session_id", "platform"}})


if __name__ == "__main__":
    unittest.main()
