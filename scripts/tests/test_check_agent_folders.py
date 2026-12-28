"""`scripts/check-agent-folders.sh` fails where production Rust names an
agent's account folder outside its definition and the agent's own modules
(PRD agent-profiles D-13), and passes the places it allows."""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import rust_scan  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/check-agent-folders.sh"


def check(files: dict) -> subprocess.CompletedProcess:
    with tempfile.TemporaryDirectory() as root:
        for relative, text in files.items():
            path = pathlib.Path(root, relative)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return subprocess.run(
            ["bash", str(SCRIPT), root], capture_output=True, text=True, check=False
        )


NAMES_CODEX = 'pub fn codex(home: &Path) -> PathBuf {\n    home.join(".codex")\n}\n'


class CheckAgentFolders(unittest.TestCase):
    def test_a_folder_named_in_a_shared_module_fails_with_its_line(self):
        for literal in ['".codex"', '".claude/projects"', '".pi/agent"', '".omp/agent/sessions"',
                        '".grok"', '".gemini/config"', '".claude.json"', 'r".grok/sessions"',
                        '".hermes/state.db"', '"AppData/Local/hermes"', 'r"AppData\\Local\\hermes"',
                        '"D:\\\\home\\\\AppData\\\\Local\\\\hermes\\\\plugins"']:
            result = check({"crate/src/lib.rs": f"fn f() {{}}\nconst X: &str = {literal};\n"})
            self.assertEqual(result.returncode, 1, literal)
            self.assertRegex(result.stderr, r"crate/src/lib\.rs:2: names [a-z-]+'s folder ~/")

    def test_a_folder_built_from_several_literals_fails(self):
        for built in ['home.join(".gemini").join("antigravity-cli")',
                      'home.join(".gemini")\n        .join("config")',
                      'home.join(".claude").join("projects")',
                      '[".gemini", "config"].iter().collect::<PathBuf>()']:
            result = check({"crate/src/lib.rs": f"fn f(home: &Path) -> PathBuf {{\n    {built}\n}}\n"})
            self.assertEqual(result.returncode, 1, built)
            self.assertRegex(result.stderr, r"crate/src/lib\.rs:2: names [a-z-]+'s folder ~/")

    def test_an_agent_is_known_by_its_definition_once_hide_lists_it(self):
        """A new agent's folders come from its file, on every system, with no
        line written for it here; one Hide does not list yet has none."""
        with tempfile.TemporaryDirectory() as name:
            root = pathlib.Path(name)
            (root / "contracts").mkdir()
            (root / "hide-agent-adapter/agents").mkdir(parents=True)
            (root / "hide-agent-adapter/agents/new.toml").write_text(
                'id = "new"\n[account.vars]\n'
                'NEW_HOME = { default = "~/.new", windows_default = "~/AppData/Local/new", profile = "{account}" }\n'
                'XDG_DATA_HOME = { default = "~/.local/share", profile = "{account}/data" }\n'
                '[account.paths]\nhooks = false\nskills = "shared"\nplugins = "{NEW_HOME}/plugins"\n'
                'sessions = "{XDG_DATA_HOME}/new-data/new.db"\n'
                'login = { default = "~/.new.json", profile = "{NEW_HOME}/.new.json" }\n')
            listing = root / "contracts/agent-adapters.json"
            listing.write_text("[]")
            self.assertEqual(rust_scan.agent_folders(root), {})
            listing.write_text(json.dumps([{"id": "new"}]))
            self.assertEqual(rust_scan.agent_folders(root),
                             dict.fromkeys((".new", "AppData/Local/new", ".local/share/new-data", ".new.json"), "new"))
            listing.write_text(json.dumps([{"id": "new"}, {"id": "newer"}]))
            with self.assertRaisesRegex(SystemExit, r"no definition file in hide-agent-adapter/agents for \['newer'\]"):
                rust_scan.agent_folders(root)
            (root / "hide-agent-adapter/agents/newer.toml").write_text('id = "newer"\n')
            with self.assertRaisesRegex(SystemExit, r"names no place below the home for \['newer'\]"):
                rust_scan.agent_folders(root)

    def test_the_folders_hold_every_one_the_product_reads(self):
        """The journey contract's folders are `hide_agent_adapter::resolve`'s
        answer, so a form of a definition file that only it reads shows here."""
        folders = rust_scan.agent_folders(ROOT)
        for row in json.loads((ROOT / "contracts/agent-journey.json").read_text()):
            for system in ("home_folder", "windows_home_folder"):
                place = "/".join(row[system])
                known = [folder for folder, agent in folders.items()
                         if agent == row["id"] and f"{place}/".startswith(f"{folder}/")]
                self.assertTrue(known, f"{row['id']}'s {system} ~/{place} is below none of the folders "
                                "scripts/rust_scan.py (agent_folders) reads from its definition file")

    def test_a_failure_says_whose_folder_it_is_and_where_a_shared_one_goes(self):
        result = check({"crate/src/lib.rs": 'const X: &str = "AppData\\\\Local\\\\hermes\\\\plugins";\n'})
        self.assertIn("crate/src/lib.rs:1: names hermes's folder ~/AppData/Local/hermes", result.stderr)
        self.assertIn("SHARED_FOLDERS (scripts/rust_scan.py)", result.stderr)

    def test_only_the_root_agents_folder_is_left_out(self):
        result = check({"crate/src/agents/config.rs": NAMES_CODEX})
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("crate/src/agents/config.rs:2", result.stderr)
        result = check({"agents/runs/scratch/src/lib.rs": NAMES_CODEX})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_joined_names_that_are_no_agents_folder_pass(self):
        result = check({"crate/src/lib.rs": 'fn f(home: &Path) -> PathBuf {\n'
                        '    home.join(".config").join("hide").join("codex.json")\n}\n'
                        'const NAMES: [&str; 2] = [".gemini", "settings"];\n'})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_an_agent_module_a_comment_and_test_code_may_name_it(self):
        brace = 'const OPEN: &str = "{";\n'
        result = check({
            "crate/src/codex.rs": NAMES_CODEX,
            "crate/src/pi_extension.rs": 'const P: &str = ".pi/agent";\n',
            "crate/src/omp/mod.rs": 'const D: &str = ".omp/agent";\n',
            "crate/src/lib.rs": brace + "// ~/.codex is Codex's\nfn f() {}\n"
            "#[cfg(test)]\nmod tests {\n    const C: &str = \".claude\";\n}\n",
            "crate/src/fixtures_tests.rs": NAMES_CODEX,
            "crate/tests/it/main.rs": NAMES_CODEX,
            "crate/target/debug/build/out.rs": NAMES_CODEX,
        })
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_retired_agents_folder_and_a_word_alike_pass(self):
        result = check({"crate/src/lib.rs": 'const G: &str = ".gemini";\nconst C: &str = ".cursor";\n'
                        'const K: &str = "codex";\nconst M: &str = "$HOME/.codex is used";\n'})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_the_checkout_passes(self):
        result = subprocess.run(["bash", str(SCRIPT)], capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
