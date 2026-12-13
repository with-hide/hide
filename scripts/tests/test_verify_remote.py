"""The caller must not mistake a lost remote job for a pass or run it twice."""
import contextlib
import io
from pathlib import Path
import runpy
import shlex
import subprocess
import sys
import unittest
from unittest.mock import patch


main = runpy.run_path(str(Path(__file__).parents[1] / "verify-remote.py"))["main"]
BOOT = "191D62EA-7272-452B-B28B-B723D8927FAB"
OTHER = "560DEE22-7A25-4881-8E58-B506C4EE1432"
ARGS = ["verify-remote.py", "--host", "builder", "--checkout", "/work/one two",
        "--lock", "/work/build.lock", "--commit", "a" * 40, "nextest", "-E", "test(=a::b)"]


class Verification(unittest.TestCase):
    def run_remote(self, status, after=None):
        replies = [subprocess.CompletedProcess([], 0, BOOT), subprocess.CompletedProcess([], status)]
        if after is not None:
            replies.append(subprocess.CompletedProcess([], 0, after))
        errors = io.StringIO()
        with patch.object(sys, "argv", ARGS), patch("subprocess.run", side_effect=replies) as remote, \
                contextlib.redirect_stderr(errors):
            result = main()
        commands = [call.args[0][-1] for call in remote.call_args_list]
        checks = [c for c in commands if c.startswith("bash ")]
        self.assertEqual(len(checks), 1, "never repeat a check on a lost connection")
        self.assertEqual(shlex.split(checks[0])[-7:], [ARGS[4], ARGS[6], BOOT, *ARGS[8:]])
        return result, errors.getvalue()

    def test_only_a_completed_success_passes(self):
        self.assertEqual(self.run_remote(0)[0], 0)
        for status in (1, 75, 127):
            self.assertEqual(self.run_remote(status)[0], status)

    def test_lost_connection_is_not_proof_the_job_died(self):
        result, message = self.run_remote(255, BOOT)
        self.assertEqual(result, 2)
        self.assertIn("unknown", message)
        result, message = self.run_remote(255, OTHER)
        self.assertEqual(result, 1)
        self.assertIn("restarted", message)
        result, message = self.run_remote(255, "")
        self.assertEqual(result, 2)
        self.assertIn("No confirmed result", message)

    def test_no_boot_session_means_no_build(self):
        with patch.object(sys, "argv", ARGS), patch("subprocess.run", side_effect=OSError("unreachable")) as remote, \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(main(), 2)
            self.assertEqual(remote.call_count, 1)
