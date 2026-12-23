"""The poisoned-lock check finds every way a place gives up on a lock, leaves the ways
that go on alone, and reads every crate the daemon links."""
import contextlib
import importlib.util
import io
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



class PoisonedLocks(unittest.TestCase):
    def run_check(self, sources, manifests=None, not_a_mutex=None):
        """The check's exit code and errors over a checkout with these files."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifests = {"hided": '[dependencies]\nhide-core = { path = "../hide-core" }', "hide-core": "", **(manifests or {})}
            for crate, manifest in manifests.items():
                (root / crate / "src").mkdir(parents=True)
                (root / crate / "Cargo.toml").write_text(manifest)
            for path, body in sources.items():
                (root / path).write_text(f"fn run() {{\n{body}\n}}\n")
            spec = importlib.util.spec_from_file_location("check_poisoned_locks", ROOT / "scripts/check-poisoned-locks.py")
            check = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(check)
            check.ROOT, check.NOT_A_MUTEX = root, not_a_mutex or {}
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                return check.main(), err.getvalue()

    def test_every_way_to_give_up_fails_and_names_what_to_use(self):
        for body in GIVES_UP:
            with self.subTest(body):
                code, err = self.run_check({"hide-core/src/worker.rs": body})
                self.assertEqual(code, 1)
                self.assertRegex(err, r"hide-core/src/worker\.rs:[23]: ")
                self.assertIn("recover::lock", err)

    def test_a_place_that_goes_on_and_test_code_pass(self):
        for body in GOES_ON + ["}\n#[cfg(test)]\nmod tests { fn t() { runtime.lock().unwrap(); } "]:
            with self.subTest(body):
                self.assertEqual(self.run_check({"hide-core/src/worker.rs": body}), (0, ""))

    def test_every_crate_the_daemon_links_is_read_and_no_other(self):
        manifests = {
            "hide-core": '[target."cfg(unix)".dependencies]\nhide-node = { path = "../hide-node" }\n'
                         '[dev-dependencies]\nhide-fake = { path = "../hide-fake" }',
            "hide-node": "", "hide-fake": "",
        }
        gives_up = "let guard = held.lock().unwrap();"
        code, err = self.run_check({"hide-node/src/link.rs": gives_up}, manifests)
        self.assertEqual(code, 1)
        self.assertIn("hide-node/src/link.rs:2: ", err)
        self.assertEqual(self.run_check({"hide-fake/src/link.rs": gives_up}, manifests), (0, ""))

    def test_a_lock_that_is_no_mutex_passes_by_name_until_it_is_gone(self):
        path = "hide-core/src/worker.rs"
        named = {(path, "file"): "a file lock"}
        self.assertEqual(self.run_check({path: "file.lock()?;"}, not_a_mutex=named), (0, ""))
        code, err = self.run_check({path: "file.lock()?; state.lock().unwrap();"}, not_a_mutex=named)
        self.assertEqual((code, err.count("gives up")), (1, 1))
        code, err = self.run_check({path: ""}, not_a_mutex=named)
        self.assertEqual(code, 1)
        self.assertIn("drop it", err)


if __name__ == "__main__":
    unittest.main()
