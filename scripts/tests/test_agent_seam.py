"""The agent seam check finds an agent named in common code, in each form a
name takes, and passes the places it allows."""
import pathlib
import subprocess
import sys
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parents[1] / "check-agent-seam.py"
DEFINITIONS = {
    "hide-agent-adapter/agents/codex.toml": 'id = "codex"\nexecutables = ["codex"]\n',
    "hide-agent-adapter/agents/antigravity.toml": 'id = "antigravity"\naliases = ["agy"]\nexecutables = ["agy"]\n',
    "hide-agent-adapter/agents/new-comer.toml": 'id = "new-comer"\nexecutables = ["newc"]\n',
    "hide-agent-adapter/agents/cursor.toml": 'id = "cursor"\n',
}


def check(files: dict) -> subprocess.CompletedProcess:
    with tempfile.TemporaryDirectory() as root:
        for relative, text in {**DEFINITIONS, **files}.items():
            path = pathlib.Path(root, relative)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return subprocess.run(
            [sys.executable, str(SCRIPT), root], capture_output=True, text=True, check=False
        )


class AgentSeam(unittest.TestCase):
    def test_each_form_of_an_agents_name_in_common_code_fails_with_its_file_and_line(self):
        rust = {
            "an id compared": 'kind == "codex"',
            "an id in a match": 'match kind { "codex" => 1, _ => 2 }',
            "an alias": 'matches!(kind, "agy")',
            "a program": 'find_cli("newc")',
            "a raw string": 'kind == r"codex"',
            "a variant": "row.key == AgentId::Codex",
            "a variant of another list": "agent == hide_session::Agent::Antigravity",
            "an arm of a new list": "match self { Self::Codex => 1 }",
            "a new agent's variant": "key == AgentId::NewComer",
            "a variant that starts with the name": "source == LimitSource::CodexUsage",
            "an arm that starts with the name": "match id { ComponentId::CodexHook => 1, _ => 2 }",
        }
        for what, code in rust.items():
            with self.subTest(what):
                result = check({"hide-core/src/common.rs": f"fn one() {{}}\nfn two() {{ {code}; }}\n"})
                self.assertEqual(result.returncode, 1, result.stdout)
                self.assertIn("hide-core/src/common.rs:2: ", result.stderr)
        for what, code in {
            "a glob import": "use hide_agent_adapter::AgentId::*;",
            "a wrapped import": "use hide_agent_adapter::AgentId::{\n    Antigravity,\n    Codex,\n};",
        }.items():
            with self.subTest(what):
                result = check({"hide-core/src/common.rs": f"\n{code}\n"})
                self.assertIn("hide-core/src/common.rs:2: an agent list taken in whole", result.stderr)
        web = {
            "a string": 'export const is = (id: string) => id === "codex";',
            "single quotes": "export const is = (id: string) => id === 'agy';",
            "markup": 'export const Mark = () => <AgentMark kind="new-comer" />;',
            "an object's key": "export const LOGOS = { codex: 1 };",
        }
        for what, code in web.items():
            for file in ("web/src/common.tsx", "desktop/src/main/common.ts"):
                with self.subTest(f"{what} in {file}"):
                    result = check({file: f"\n{code}\n"})
                    self.assertEqual(result.returncode, 1, result.stdout)
                    self.assertIn(f"{file}:2: ", result.stderr)

    def test_a_list_of_agents_declared_in_common_code_fails_however_its_arms_are_named(self):
        for what, code in {
            "names": "enum Lane { Codex, Other }",
            "first words": "pub enum Source {\n    /// One.\n    CodexUsage { at: u64 },\n    AntigravityUsage(u8),\n}",
            "globbed": "#[derive(Debug)]\nenum Lane { Antigravity, Codex }\nuse Lane::*;\nfn f(l: Lane) -> u8 { match l { Codex => 1, _ => 2 } }",
        }.items():
            with self.subTest(what):
                result = check({"hide-core/src/common.rs": f"{code}\n"})
                self.assertEqual(result.returncode, 1, result.stdout)
                self.assertIn("a list of agents declared", result.stderr)

    def test_a_variant_of_one_agents_own_and_a_plain_enum_pass(self):
        result = check({"hide-core/src/common.rs":
                        "enum Why { Gone, CodexUnread }\nenum Color { Cursor, Text }\n"
                        "fn f(w: PaneReopenFailure) -> bool { w == PaneReopenFailure::CodexUnread }\n"
                        "fn g(d: crate::codex_launch::CodexDaemon) -> bool { d == crate::codex_launch::CodexDaemon::Unknown }\n"
                        "fn h(e: Event) -> bool { matches!(e, Event::CursorMoved) }\n"})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_an_agents_own_file_a_declared_owner_and_sample_data_may_name_it(self):
        leak = 'fn f() { kind == "codex" || key == AgentId::Codex; }\n'
        result = check({
            "hide-core/src/codex_launch.rs": leak,
            "hide-host/src/login/codex.rs": leak,
            "hide-core/src/new_comer/start.rs": leak,
            "hide-session/src/catalog.rs": leak,
            "hide-core/src/schema/snapshot/written_parts/screen.rs": leak,
            "web/src/practice/world.ts": 'export const agent = "codex";\n',
        })
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_new_shared_file_beside_the_listed_ones_is_common_code(self):
        for folder in ("hide-session/src", "hide-agent-hooks/src", "hide-kit/src", "hide-agent-adapter/src"):
            with self.subTest(folder):
                result = check({f"{folder}/shared.rs": 'fn f() { agent == Agent::Codex; }\n'})
                self.assertEqual(result.returncode, 1, result.stdout)
                self.assertIn(f"{folder}/shared.rs:1: ", result.stderr)

    def test_a_file_that_only_starts_like_an_agents_name_is_common_code(self):
        result = check({"hide-core/src/codexes.rs": 'fn f() { kind == "codex"; }\n'})
        self.assertEqual(result.returncode, 1, result.stdout)

    def test_comments_tests_and_words_that_only_hold_a_name_pass(self):
        result = check({
            "hide-core/src/common.rs": '// "codex" is asked elsewhere\n'
                                       'const NOTE: &str = "start codex once";\n'
                                       "fn at(bytes: &[u8]) { std::io::Cursor::new(bytes); }\n"
                                       '#[cfg(test)]\nmod tests {\n    const K: &str = "codex";\n}\n',
            "hide-core/src/runtime/tests/agents.rs": 'const K: &str = "codex";\n',
            "hide-core/tests/it/main.rs": 'const K: &str = "codex";\n',
            "web/src/common.ts": '/** The kind (`codex`, "codex"). */\nexport const n = 1; // "codex"\n',
            "web/src/common.test.ts": 'const kind = "codex";\n',
        })
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_named_line_is_skipped_and_the_next_one_is_not(self):
        known = 'export const SUGGESTED_INSTALLS = ["claude-code", "codex"] as const;\n'
        self.assertEqual(check({"web/src/firstRun.ts": known}).returncode, 0)
        result = check({"web/src/firstRun.ts": known + 'export const MORE = ["codex"];\n'})
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("web/src/firstRun.ts:2: ", result.stderr)


if __name__ == "__main__":
    unittest.main()
