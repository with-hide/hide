"""`scripts/run-script-tests.py`, which `policy` runs every script test with: no file's result is lost beside another's."""
import contextlib
import importlib.util
import io
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("run_script_tests", ROOT / "scripts/run-script-tests.py")
runner = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(runner)

PASSES = "import unittest\nclass T(unittest.TestCase):\n    def test_a(self): pass\n    def test_b(self): pass\n"
FAILS = "import unittest\nclass T(unittest.TestCase):\n    def test_a(self): self.fail('the reason')\n"
CRASHES = "raise RuntimeError('not importable')\n"
EMPTY = "import unittest\n"


class SideBySide(unittest.TestCase):
    def run_files(self, **files):
        with tempfile.TemporaryDirectory() as folder:
            paths = []
            for name, text in files.items():
                paths.append(Path(folder) / f"test_{name}.py")
                paths[-1].write_text(text)
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                passed = runner.run(paths, 4)
        return passed, out.getvalue(), err.getvalue()

    def test_every_file_passing_passes_and_counts_every_test(self):
        passed, out, err = self.run_files(one=PASSES, two=PASSES)
        self.assertTrue(passed, out)
        self.assertIn("ran 4 tests in 2 files", out)
        self.assertEqual(err, "")

    def test_one_bad_file_beside_good_ones_fails_the_run_and_shows_its_output(self):
        for text, shown in ((FAILS, "the reason"), (CRASHES, "not importable"), (EMPTY, "0 tests")):
            with self.subTest(shown=shown):
                passed, out, err = self.run_files(good=PASSES, bad=text, other=PASSES)
                self.assertFalse(passed)
                self.assertIn(shown, out)
                self.assertEqual(err, "failed: test_bad.py\n")


if __name__ == "__main__":
    unittest.main()
