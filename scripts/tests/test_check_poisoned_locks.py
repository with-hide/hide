"""The poisoned-lock check finds every way a place gives up on a lock, leaves the ways
that go on alone, and keeps a baseline that only goes down."""
import contextlib
import importlib.util
import io
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

GIVES_UP = [
    "let Ok(mut guard) = runtime.lock() else { return };",
    "if let Ok(mut guard) = runtime\n    .lock()\n{ guard.go(); }",
    "if ready && let Ok(guard) = runtime.lock() { guard.go(); }",
    "let guard = runtime.lock().ok()?;",
    "let guard = runtime.lock()?;",
    "let guard = runtime.lock().map_err(|_| \"poisoned\")?;",
    "let guard = runtime.lock().unwrap();",
    "let guard = runtime.lock().expect(\"lock\");",
    "let changed = match runtime.lock() { Ok(mut guard) => guard.go(), Err(_) => return };",
    "let guard = runtime.lock().unwrap_or_else(|_| panic!());",
    "let (guard, _) = wake.wait_timeout(guard, wait(1)).ok()?;",
]
GOES_ON = [
    "let guard = lock(&runtime);",
    "let guard = runtime.lock().unwrap_or_else(PoisonError::into_inner);",
    "let guard = runtime.lock().unwrap_or_else(|poisoned| poisoned.into_inner());",
    "let guard = match runtime.lock() { Ok(guard) => guard, Err(poisoned) => poisoned.into_inner() };",
    "let mut pending = self.lock(); pending.go();",
    "let held = self.lock()?;",
    "let guard = wake.wait_timeout(guard, wait(1)).unwrap_or_else(PoisonError::into_inner).0;",
    "let guard = wake.wait_timeout(guard, wait(1)).map(|(guard, _)| guard).unwrap_or_else(|p| p.into_inner().0);",
    "// let guard = runtime.lock().unwrap();",
    "let text = \"runtime.lock().unwrap()\";",
]


def load(root):
    spec = importlib.util.spec_from_file_location("check_poisoned_locks", ROOT / "scripts/check-poisoned-locks.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.ROOT = root
    module.BASELINE = root / "scripts" / "poisoned-locks-baseline.json"
    return module


class PoisonedLocks(unittest.TestCase):
    def tree(self, body, baseline):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        source = root / "hide-core/src/worker.rs"
        source.parent.mkdir(parents=True)
        source.write_text(f"fn run() {{\n{body}\n}}\n")
        (root / "scripts").mkdir()
        (root / "scripts/poisoned-locks-baseline.json").write_text(json.dumps(baseline))
        return root, load(root)

    def run_check(self, check, *argv):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            code = check.main(list(argv))
        return code, err.getvalue()

    def test_every_way_to_give_up_fails_and_names_what_to_use(self):
        for body in GIVES_UP:
            with self.subTest(body):
                _, check = self.tree(body, {})
                code, err = self.run_check(check)
                self.assertEqual(code, 1)
                self.assertIn("hide-core/src/worker.rs: 1 place(s)", err)
                self.assertIn("recover::lock", err)

    def test_a_place_that_goes_on_and_test_code_pass(self):
        for body in GOES_ON + ["}\n#[cfg(test)]\nmod tests { fn t() { runtime.lock().unwrap(); } "]:
            with self.subTest(body):
                _, check = self.tree(body, {})
                self.assertEqual(self.run_check(check), (0, ""))

    def test_every_crate_the_daemon_runs_is_read(self):
        root, check = self.tree("", {})
        for tree in check.TREES:
            self.assertTrue((ROOT / tree).is_dir(), tree)
        below = root / "hide-node/src/link.rs"
        below.parent.mkdir(parents=True)
        below.write_text("fn run() { let guard = held.lock().unwrap(); }\n")
        code, err = self.run_check(check)
        self.assertEqual(code, 1)
        self.assertIn("hide-node/src/link.rs", err)

    def test_the_baseline_only_goes_down(self):
        for name, value in {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}.items():
            previous = os.environ.get(name)
            restore = os.environ.pop if previous is None else os.environ.__setitem__
            self.addCleanup(restore, name, previous)
            os.environ[name] = value
        path = "hide-core/src/worker.rs"
        root, check = self.tree(GIVES_UP[3], {path: 1})
        git = ["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@example.invalid"]
        for args in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "base"]):
            subprocess.run(git + args, check=True, capture_output=True)
        self.assertEqual(self.run_check(check, "--base", "HEAD")[0], 0)

        (root / path).write_text("fn run() {\n" + GIVES_UP[3] + "\n" + GIVES_UP[6] + "\n}\n")
        self.assertEqual(self.run_check(check)[0], 1)
        check.BASELINE.write_text(json.dumps({path: 2}))
        self.assertEqual(self.run_check(check)[0], 0)
        code, err = self.run_check(check, "--base", "HEAD")
        self.assertEqual(code, 1)
        self.assertIn("is 2, up from 1", err)

        (root / path).write_text("fn run() {}\n")
        self.assertEqual(self.run_check(check, "--lower")[0], 0)
        self.assertEqual(json.loads(check.BASELINE.read_text()), {})


if __name__ == "__main__":
    unittest.main()
