"""The daily real-login journey's record and the journey account's logins
(scripts/agent_journey/daily.py, account.py; docs/VERIFICATION.md, The daily
real-login journey): what the morning check reads tells an agent's own state
apart from Hide's failure and carries no account name or screen text, and a
login an agent refreshed inside the run goes back to the account."""

import contextlib
import io
import json
import os
from pathlib import Path
import plistlib
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from agent_journey import account, daily, runner_python  # noqa: E402
from agent_journey.cli import require_new_report_folder  # noqa: E402
from agent_live_check.protection import ProtectionError  # noqa: E402
from agent_live_check.runtime import kept_login  # noqa: E402

# HOME and USERPROFILE belong to this module before any runner test starts.
# Its remaining removals must never reach the invoking account's home.
REMOVABLE, DEDICATED = account.removable, account.dedicated
_HOME = {}


def setUpModule():
    real = None
    if os.name != "nt":
        import pwd
        real = Path(pwd.getpwuid(os.getuid()).pw_dir).resolve()
    _HOME["before"] = {key: os.environ.get(key) for key in ("HOME", "USERPROFILE")}
    _HOME["folder"] = tempfile.TemporaryDirectory(prefix="journey-home-")
    for key in _HOME["before"]:
        os.environ[key] = _HOME["folder"].name
    if Path.home().resolve() != Path(_HOME["folder"].name).resolve() or Path.home().resolve() == real:
        raise RuntimeError("the daily runner's tests need a HOME of their own")


def tearDownModule():
    for key, value in _HOME["before"].items():
        if value is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = value
    _HOME["folder"].cleanup()


def cells(**statuses):
    return {name: {"status": status, "reason": "screen said: private words", "evidence": None} for name, status in statuses.items()}


REPORT = {
    "agents": [
        {"id": "claude-code", "version": "2.1.302 (Claude Code)"},
        {"id": "grok", "version": "grok 1.0.52"},
        {"id": "cursor", "excluded": "excluded: operator decision 2026-10-17"},
        {"id": "pi", "version": "1.0.4", "login": "pi's login is open in another process (busy)",
         "login_in_use": True},
        {"id": "omp", "version": "18.7.0"},
    ],
    "table": {
        "claude-code": cells(start="pass", reply="pass", profile="not measured"),
        "grok": cells(start="pass", reply="fail", title="fail"),
        "cursor": cells(start="excluded"),
        "pi": cells(start="not measured"),
        "omp": cells(start="not measured"),
    },
}
# A synthetic path, address and token a command or an agent might print.
# Split so the workstation-identity check does not read it as a real home.
PRIVATE = "/Users" "/someone/secret someone@example.com sk-ant-0123456789abcdef0123456789"


class ModuleIsolation(unittest.TestCase):
    def test_windows_module_setup_needs_no_posix_account_module(self):
        # Windows has no pwd and Path.home reads USERPROFILE. Exercise the
        # setup in a child so its HOME changes cannot disturb this module.
        program = """
import builtins, os, runpy, sys
from pathlib import Path
from types import SimpleNamespace
module = runpy.run_path(sys.argv[1])
setup, teardown = module['setUpModule'], module['tearDownModule']
setup.__globals__['os'] = SimpleNamespace(name='nt', environ=os.environ)
original = builtins.__import__
def without_pwd(name, *args, **kwargs):
    if name == 'pwd':
        raise ModuleNotFoundError('pwd is unavailable on Windows')
    return original(name, *args, **kwargs)
builtins.__import__ = without_pwd
before = {key: os.environ.get(key) for key in ('HOME', 'USERPROFILE')}
setup()
try:
    assert os.environ['HOME'] == os.environ['USERPROFILE']
    assert os.environ['HOME'] != before['HOME']
    assert Path.home() == Path(os.environ['HOME'])
finally:
    teardown()
assert {key: os.environ.get(key) for key in before} == before
"""
        done = subprocess.run([sys.executable, "-c", program, __file__],
                              capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr)


class OlderPython(unittest.TestCase):
    """`request` and `status` are asked over SSH, whose `python3` on macOS is
    the system's 3.9, under which the runner's code fails to import: on
    2026-12-01 `status` answered only `failed: TypeError` (runner_python.py)."""

    ENTRY = Path(daily.__file__).parents[1] / "agent-journey-daily.py"

    def setUp(self):
        self.home = Path(tempfile.mkdtemp(prefix="journey-python-"))
        self.addCleanup(shutil.rmtree, self.home, ignore_errors=True)
        self.started = []

    def launch_agent(self, interpreter):
        """The LaunchAgent `setup` writes (daily.plist), set up under `interpreter`."""
        path = runner_python.launch_agent(self.home)
        path.parent.mkdir(parents=True)
        with mock.patch.object(daily.sys, "executable", interpreter), \
                mock.patch.object(daily, "journey_root", return_value=self.home / "journey"):
            program = daily.plist({})
        with open(path, "wb") as stream:
            plistlib.dump(program, stream)

    def handoff(self, version, executable="/usr/bin/python3"):
        return runner_python.handoff([str(self.ENTRY), "status"], version=version, executable=executable,
                                     home=self.home, execv=lambda program, argv: self.started.append((program, argv)))

    def test_an_older_python_starts_the_command_under_the_launch_agents_interpreter(self):
        self.launch_agent("/opt/runner/bin/python3.14")
        self.assertIsNone(self.handoff((3, 9, 6)))
        self.assertEqual(self.started, [("/opt/runner/bin/python3.14",
                                         ["/opt/runner/bin/python3.14", "-X", "utf8", str(self.ENTRY), "status"])])

    def test_a_python_new_enough_runs_the_command_itself(self):
        self.launch_agent("/opt/runner/bin/python3.14")
        self.assertIsNone(self.handoff((3, 12, 0)))
        self.assertEqual(self.started, [])

    def test_an_older_python_with_no_interpreter_to_start_says_what_it_needs(self):
        refusal = "agent-journey-daily: needs Python 3.12 or newer"
        self.assertTrue(self.handoff((3, 9, 6)).startswith(refusal))
        # Named, but the one already running: starting it again would never end.
        self.launch_agent("/usr/bin/python3")
        self.assertTrue(self.handoff((3, 9, 6)).startswith(refusal))
        self.assertEqual(self.started, [])

    def test_status_prints_the_newest_record(self):
        record = json.dumps({"format": 1, "request": "0123abcd", "run": "ok"})
        (self.home / "journey").mkdir()
        (self.home / "journey" / daily.RECORD).write_text(record)
        printed = io.StringIO()
        with mock.patch.object(daily.account, "dedicated", return_value=True), \
                mock.patch.object(daily, "journey_root", return_value=self.home / "journey"), \
                contextlib.redirect_stdout(printed):
            code = daily.main(["status"])
        self.assertEqual((code, printed.getvalue()), (0, record + "\n"))

    @unittest.skipUnless(Path("/usr/bin/python3").is_file(), "the system Python an SSH command finds")
    def test_the_system_python_reaches_the_runner(self):
        # macOS's is 3.9; it hands the command to the LaunchAgent's Python,
        # whose runner answers, here that this is not the journey account.
        self.launch_agent(sys.executable)
        done = subprocess.run(["/usr/bin/python3", str(self.ENTRY), "status"], capture_output=True, text=True,
                              timeout=60, env={**os.environ, "HOME": str(self.home)})
        self.assertEqual((done.returncode, done.stdout, done.stderr),
                         (2, "", "refused: this is not the journey account (scripts/agent_journey/account.py)\n"))


class Summary(unittest.TestCase):
    def test_each_agent_reads_as_what_the_journey_saw(self):
        rows = {row["id"]: row for row in daily.summarize(REPORT)}
        self.assertEqual(rows["claude-code"]["result"], "pass")
        self.assertEqual(rows["claude-code"]["cli"], "2.1.302")
        self.assertEqual(rows["grok"]["result"], "fail")
        self.assertEqual(rows["grok"]["failed"], ["reply", "title"])
        self.assertEqual(rows["cursor"]["result"], "excluded")
        # A login held by an agent left open is not a sign-in the person must make.
        self.assertEqual(rows["pi"]["result"], "login in use")
        self.assertEqual(rows["omp"]["result"], "not measured")

    def test_an_agent_its_provider_refused_inside_the_run_names_the_cell_and_no_reason(self):
        report = {"agents": [{"id": "grok", "version": "grok 1.0.52", "provider_limit": {
                      "cell": "letter_busy", "reason": "provider usage limit: the agent's screen shows its usage limit",
                      "failure": "no assistant message carries JOURNEY-1"}}],
                  "table": {"grok": cells(start="pass", letter_busy="not measured", resume="not measured")}}
        grok = daily.summarize(report)[0]
        self.assertEqual((grok["result"], grok["failed"], grok["limit"]), ("pass", [], "letter_busy"))
        self.assertNotIn("usage", json.dumps(grok))
        self.assertNotIn("limit", daily.summarize(REPORT)[1])

    def test_an_agents_own_state_goes_beside_hides_failure_never_over_it(self):
        # A resume Hide broke stays failed when the agent's login expires
        # afterwards: the reader sees both.
        rows = daily.summarize(REPORT)
        asked = []
        daily.recheck(rows, {"grok": "grok"}, lambda kind: asked.append(kind) or "login needed")
        grok = next(row for row in rows if row["id"] == "grok")
        self.assertEqual((grok["result"], grok["failed"], grok["outside"]), ("fail", ["reply", "title"], "login needed"))
        self.assertEqual(asked, ["grok"])

    def test_an_agent_that_does_not_answer_first_is_not_measured_and_says_why(self):
        self.assertEqual(daily.unmeasured("codex", "login needed"),
                         {"id": "codex", "cli": None, "cells": {}, "failed": [], "result": "login needed",
                          "outside": "login needed"})
        self.assertEqual(daily.unmeasured("grok", "usage limit")["result"], "not measured")

    def test_what_the_agent_said_outside_hide_is_kept_nowhere(self):
        said = daily.Tail(daily.OUTPUT_TAIL)
        said.data += f"signed in as {PRIVATE}: usage limit reached".encode()
        stream = io.StringIO()
        with tempfile.TemporaryDirectory() as root, mock.patch.object(daily, "journey_root", return_value=Path(root)), \
                mock.patch.object(daily, "step", return_value=(1, said)):
            (Path(root) / "bin").mkdir()
            (Path(root) / "bin/grok").write_text("")
            self.assertEqual(daily.check_outside(None, "grok", stream, {}), "usage limit")
        for private in PRIVATE.split():
            self.assertNotIn(private, stream.getvalue())

    def test_a_signed_out_agy_reads_as_login_needed_and_gets_no_prompt(self):
        # agy 1.5.20 signed out answers a prompt (`-p`) by opening the account's browser on its Google
        # sign-in; its model list says so and starts nothing, so the prompt is never sent.
        signed_out = daily.Tail(daily.OUTPUT_TAIL)
        signed_out.data += (b"Fetching available models...\nError: Please sign in to view available models. "
                            b"Launch the CLI without arguments to sign in.\n")
        listed = daily.Tail(daily.OUTPUT_TAIL)
        listed.data += b"Fetching available models...\ngemini-4-hydrogen-high\tGemini 4 Hydrogen (High)\n"
        answered = daily.Tail(daily.OUTPUT_TAIL)
        answered.data += b"ok\n"
        for code, models, expected, prompted in ((1, signed_out, "login needed", False), (0, listed, "answers", True)):
            asked = []

            def step(owner, name, argv, stream, env, seconds, cwd=None, code=code, models=models):
                asked.append(argv[1:])
                return (code, models) if argv[1:] == ["models"] else (0, answered)
            with tempfile.TemporaryDirectory() as root, \
                    mock.patch.object(daily, "journey_root", return_value=Path(root)), \
                    mock.patch.object(daily, "step", side_effect=step):
                (Path(root) / "bin").mkdir()
                (Path(root) / "bin/agy").write_text("")
                self.assertEqual(daily.check_outside(None, "agy", io.StringIO(), {}), expected)
            self.assertEqual(asked[0], ["models"])
            self.assertEqual(any("-p" in args for args in asked), prompted)

    def test_what_an_agent_said_reads_as_its_kind(self):
        for said, kind in (("Claude AI usage limit reached|1764000000", "usage limit"),
                           ("You've hit your usage limit. Upgrade to Pro", "usage limit"),
                           ("ERROR: 429 Too Many Requests", "usage limit"),
                           ("Invalid API key · Please run /login", "login needed"),
                           ("Your refresh token was already used. Please log out and sign in again.", "login needed"),
                           ("401 Unauthorized", "login needed"),
                           ("Error: Not logged in. Run grok login.", "login needed"),
                           ("A new version is required; run npm i -g to update", "update needed"),
                           # A failure that only names a login on its way is not a refusal of it.
                           ("connect ECONNRESET while loading login state", "agent error"),
                           ("Segmentation fault", "agent error")):
            self.assertEqual(daily.agent_state(said), kind, said)

    def test_the_record_holds_results_and_no_account_or_screen_text(self):
        record = {"format": 1, "started": "2026-11-29T05:00:07+09:00", "if_stale": daily.STALE, "source": "main",
                  "request": None, "run": "ok", "exit": 1, "commit": "a" * 40, "minutes": 84,
                  "agents": daily.summarize(REPORT)}
        with tempfile.TemporaryDirectory() as root, mock.patch.object(daily, "journey_root", return_value=Path(root)), \
                mock.patch.object(account, "removable", side_effect=lambda home, path: Path(root) in Path(path).parents):
            daily.publish(record, io.StringIO())
            text = (Path(root) / daily.RECORD).read_text()
            self.assertEqual(sorted(path.name for path in Path(root).iterdir()), [daily.RECORD])
        read = json.loads(text)
        self.assertEqual({row["id"]: row["result"] for row in read["agents"]},
                         {"claude-code": "pass", "grok": "fail", "cursor": "excluded", "pi": "login in use",
                          "omp": "not measured"})
        for private in ("/Users/", "another process", "private words"):
            self.assertNotIn(private, text)


@unittest.skipIf(os.name == "nt", "the daily runner uses macOS flock and signals")
class Runner(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        # A lock the run can make, as the machine's shared one must be.
        self.settings = {"toolchain_bin": "/nowhere", "rustup_home": "/nowhere",
                         "cargo_lock": str(self.root / "cargo.lock")}
        self.addCleanup(lambda: __import__("shutil").rmtree(self.root, ignore_errors=True))
        self.runs = self.root / "runs"
        # The run's own account home: the runner maintains folders there, so a
        # test must never reach the home of the account running it.
        self.home = self.root / "home"
        self.home.mkdir()
        for target, name, value in ((daily, "journey_root", mock.Mock(return_value=self.root)),
                                    (daily, "runs_folder", mock.Mock(return_value=self.runs)),
                                    (daily, "account_home", mock.Mock(return_value=self.home)),
                                    # Stand in for the journey account: this test's own folder.
                                    (daily.account, "dedicated", lambda home=None: home == self.home),
                                    (daily.account, "removable",
                                     lambda home, path: home == self.home and self.root in Path(path).parents),
                                    (daily.signal, "signal", mock.Mock())):
            patcher = mock.patch.object(target, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def run_with(self, failure):
        (self.root / "request.json").write_text(json.dumps({"commit": "b" * 40, "id": "0123abcd"}))
        with mock.patch.object(daily, "checkout", side_effect=failure):
            code = daily.run(self.settings)
        return code, json.loads((self.root / daily.RECORD).read_text())

    def test_cli_links_replace_atomically_and_refuse_a_linked_parent(self):
        root = self.home / "journey"
        root.mkdir()
        table = (daily.CHECKOUT / "contracts/agent-clis.json").read_bytes()
        folder = root / "clis" / __import__("hashlib").sha256(table).hexdigest()[:16]
        folder.mkdir(parents=True)
        installed = folder / "installed.json"
        installed.write_text(json.dumps({"claude": str(folder / "first")}))
        with mock.patch.object(daily, "journey_root", return_value=root), \
                mock.patch.object(account, "removable", REMOVABLE), \
                mock.patch.object(Path, "unlink", side_effect=AssertionError("link update must not unlink")):
            daily.install_clis(None, io.StringIO(), {})
            installed.write_text(json.dumps({"claude": str(folder / "second")}))
            daily.install_clis(None, io.StringIO(), {})
            self.assertEqual(os.readlink(root / "bin/claude"), str(folder / "second"))
            (root / "bin").rename(root / "old-bin")
            vault = self.home / "vault"
            vault.mkdir()
            protected = vault / "claude"
            protected.write_bytes(b"keep this file")
            (root / "bin").symlink_to(vault, target_is_directory=True)
            with self.assertRaises(RuntimeError):
                daily.install_clis(None, io.StringIO(), {})
            self.assertEqual(protected.read_bytes(), b"keep this file")
            self.assertEqual(list(vault.iterdir()), [protected])

    def test_request_is_archived_and_a_linked_request_is_refused(self):
        root, runs = self.home / "journey", self.home / "runs"
        root.mkdir()
        request = root / "request.json"
        asked = {"commit": "b" * 40, "id": "0123abcd"}
        request.write_text(json.dumps(asked))
        with mock.patch.object(daily, "journey_root", return_value=root), \
                mock.patch.object(daily, "runs_folder", return_value=runs), \
                mock.patch.object(account, "removable", REMOVABLE), \
                mock.patch.object(daily, "checkout", side_effect=daily.Stage("checkout failed")), \
                mock.patch.object(Path, "unlink", side_effect=AssertionError("request must not unlink")):
            self.assertEqual(daily.run(self.settings), 1)
            archived = list(runs.glob("daily-*/request.json"))
            self.assertEqual(len(archived), 1)
            self.assertEqual(json.loads(archived[0].read_text()), asked)
            self.assertFalse(request.exists())
            request.symlink_to(archived[0])
            with self.assertRaises(RuntimeError):
                daily.run(self.settings)
            self.assertTrue(request.is_symlink())
            self.assertEqual(json.loads(archived[0].read_text()), asked)

    def test_a_run_that_did_not_finish_never_reads_as_ok(self):
        for failure, run in ((daily.Stage("install timed out"), "install timed out"),
                             (subprocess.TimeoutExpired("installer", 1), "runner failed: TimeoutExpired"),
                             (OSError(PRIVATE), "runner failed: OSError"),
                             (daily.Stopped(), "runner stopped")):
            with self.subTest(run=run):
                code, record = self.run_with(failure)
                self.assertNotEqual(code, 0)
                self.assertEqual((record["run"], record["request"]), (run, "0123abcd"))
                logs = "".join(path.read_text() for path in (self.root / "logs").iterdir())
                for private in PRIVATE.split():
                    self.assertNotIn(private, json.dumps(record))
                    self.assertNotIn(private, logs)

    def test_only_the_agents_that_answer_first_are_measured(self):
        kinds = {row["id"]: row["agent_cli"] for row in json.loads(
            (daily.CHECKOUT / "contracts/agent-journey.json").read_text())}
        silent = {"codex": "login needed", "grok": "usage limit"}
        journeys = []

        def journey(owner, name, argv, stream, env, seconds, cwd=daily.CHECKOUT):
            journeys.append(argv)
            run_dir = Path(argv[argv.index("--run-dir") + 1])
            run_dir.mkdir(parents=True, exist_ok=True)
            agents = argv[argv.index("--agents") + 1].split(",")
            (run_dir / "report.json").write_text(json.dumps({
                "agents": [{"id": key, "version": "1.0.0"} for key in agents],
                "table": {key: cells(start="pass") for key in agents}}))
            return 0, daily.Tail(daily.OUTPUT_TAIL)

        def outside(owner, kind, stream, env):
            return next((state for key, state in silent.items() if kinds[key] == kind), "answers")

        with mock.patch.object(daily, "checkout", return_value="c" * 40), mock.patch.object(daily, "install_clis"), \
                mock.patch.object(daily, "build"), mock.patch.object(daily, "check_outside", side_effect=outside), \
                mock.patch.object(daily, "step", side_effect=journey):
            code = daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        self.assertEqual((code, record["run"]), (0, "ok"))
        selected = journeys[0][journeys[0].index("--agents") + 1].split(",")
        self.assertEqual(sorted(selected), sorted(key for key in kinds
                                                  if key not in silent and key not in daily.EXCLUDED_AGENTS
                                                  and kinds[key] not in daily.UNSTARTED))
        rows = {row["id"]: row for row in record["agents"]}
        self.assertEqual(list(rows), list(kinds))
        self.assertEqual((rows["codex"]["result"], rows["codex"]["outside"]), ("login needed", "login needed"))
        self.assertEqual((rows["grok"]["result"], rows["grok"]["outside"]), ("not measured", "usage limit"))
        for key in kinds:
            if key not in daily.EXCLUDED_AGENTS and kinds[key] not in daily.UNSTARTED:
                continue
            self.assertEqual(rows[key]["result"], "excluded")
        self.assertEqual(rows["claude-code"]["result"], "pass")

    def test_a_requested_run_gives_the_journey_a_report_folder_that_does_not_exist_yet(self):
        # The journey refuses a report folder that exists (exit 2, no report); a request makes the run
        # folder to keep request.json in it.
        (self.root / "request.json").write_text(json.dumps({"commit": "b" * 40, "id": "0123abcd"}))
        kinds = [row["agent_cli"] for row in json.loads((daily.CHECKOUT / "contracts/agent-journey.json").read_text())]

        def journey(owner, name, argv, stream, env, seconds, cwd=daily.CHECKOUT):
            run_dir = Path(argv[argv.index("--run-dir") + 1])
            try:
                require_new_report_folder(run_dir, self.runs)  # the journey's own rule
            except ProtectionError:
                return 2, daily.Tail(daily.OUTPUT_TAIL)
            run_dir.mkdir(parents=True)
            agents = argv[argv.index("--agents") + 1].split(",")
            (run_dir / "report.json").write_text(json.dumps({
                "agents": [{"id": key, "version": "1.0.0"} for key in agents],
                "table": {key: cells(start="pass") for key in agents}}))
            return 0, daily.Tail(daily.OUTPUT_TAIL)

        with mock.patch.object(daily, "checkout", return_value="c" * 40), mock.patch.object(daily, "install_clis"), \
                mock.patch.object(daily, "build"), mock.patch.object(daily, "check_outside", return_value="answers"), \
                mock.patch.object(daily, "step", side_effect=journey):
            code = daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        self.assertEqual((code, record["run"], record["request"]), (0, "ok", "0123abcd"))
        self.assertEqual(len(list(self.runs.glob("daily-*/request.json"))), 1)
        self.assertEqual(len(list(self.runs.glob("daily-*/journey/report.json"))), 1)

    def test_a_journey_that_fails_keeps_what_it_printed_in_the_runs_private_folder_and_not_in_the_log(self):
        # Exit 2 before the report folder exists leaves no report, so the output is the only cause there is.
        refusal = daily.Tail(daily.OUTPUT_TAIL)
        refusal.data += b"invalid_agent_selection\n"

        with mock.patch.object(daily, "checkout", return_value="c" * 40), mock.patch.object(daily, "install_clis"), \
                mock.patch.object(daily, "build"), mock.patch.object(daily, "check_outside", return_value="answers"), \
                mock.patch.object(daily, "step", return_value=(2, refusal)):
            code = daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        self.assertEqual((code, record["run"], record["exit"]), (1, "journey left no report", 2))
        kept = list(self.runs.glob("daily-*/journey-output.txt"))
        self.assertEqual(len(kept), 1)
        self.assertEqual(kept[0].read_bytes(), b"invalid_agent_selection\n")
        self.assertEqual(kept[0].stat().st_mode & 0o077, 0)
        self.assertEqual(kept[0].parent.stat().st_mode & 0o077, 0)
        self.assertNotIn("invalid_agent_selection", "".join(p.read_text() for p in self.root.rglob("*.log")))

    def run_after_build(self, code, printed, broken=()):
        """A run whose build exits `code` after printing `printed` and leaves the journey's programs in a
        checkout of the test's own, each one a program but those in `broken`, which are left as the run of
        2026-12-05 left hided: a few KiB of data that cannot run. Its record, the steps it ran, and whether
        target is still there."""
        checkout = self.root / "hide"
        (checkout / "contracts").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(daily.CHECKOUT / "contracts/agent-journey.json", checkout / "contracts/agent-journey.json")
        for program in (program for _, programs in daily.BUILDS for program in programs):
            path = checkout / "target/debug" / program
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(os.urandom(2864) if program in broken else b"#!/bin/sh\n")
            path.chmod(0o644 if program in broken else 0o755)
        output = daily.Tail(daily.OUTPUT_TAIL)
        output.data += printed
        steps = []

        def step(owner, name, argv, stream, env, seconds, cwd=None):
            steps.append(name)
            return (code, output) if name == "build" else (0, daily.Tail(daily.OUTPUT_TAIL))

        with mock.patch.object(daily, "CHECKOUT", checkout), mock.patch.object(daily, "checkout", return_value="c" * 40), \
                mock.patch.object(daily, "install_clis"), mock.patch.object(daily, "step", side_effect=step), \
                mock.patch.object(daily, "check_outside", return_value="login needed"):
            daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        logs = "".join(path.read_text() for path in (self.root / "logs").iterdir())
        for private in PRIVATE.split():
            self.assertNotIn(private, json.dumps(record) + logs)
        return record, steps, (checkout / "target").exists()

    def test_a_build_that_leaves_a_broken_program_stops_there_and_the_next_build_starts_clean(self):
        # cargo counts a program whose debug-info strip failed as built, so only a target made anew makes it again.
        record, steps, target = self.run_after_build(0, f"Finished `dev` profile in {PRIVATE}\n".encode(),
                                                     broken=("hided",))
        self.assertEqual((record["run"], steps, target), ("build left a broken program", ["build"], False))

    def test_a_build_that_ran_out_of_room_says_so(self):
        for code, printed, broken in (
                # The run of 2026-12-05: rustc only warns, and the build exits 0.
                (0, "warning: stripping debug info with `rust-objcopy` failed: exit status: 1\n"
                    "  = note: LLVM ERROR: IO failure on output stream: No space left on device\n", ("hided",)),
                (101, f"error: failed to write {PRIVATE}: No space left on device (os error 28)\n", ()),
                (101, "ld: write() failed, errno=28\nclang: error: linker command failed with exit code 1\n", ())):
            with self.subTest(printed=printed.splitlines()[-1]):
                record, steps, target = self.run_after_build(code, printed.encode(), broken)
                self.assertEqual((record["run"], steps, target), ("no room to build", ["build"], False))

    def test_a_build_that_fails_for_its_code_keeps_target(self):
        # A unit that failed is not counted built: the next build makes it again from what target keeps.
        record, steps, target = self.run_after_build(101, b"error[E0425]: cannot find value `x` in this scope\n")
        self.assertEqual((record["run"], steps, target), ("build failed", ["build"], True))

    def test_a_build_that_leaves_every_program_goes_on_to_the_agents(self):
        record, steps, target = self.run_after_build(0, b"Finished `dev` profile\n")
        self.assertEqual((record["run"], steps, target), ("ok", ["build", "controller provider"], True))
        self.assertEqual({row["outside"] for row in record["agents"] if "outside" in row}, {"login needed"})

    def unmakeable_folder(self, *present):
        """A folder this account cannot create files in, as the journey account cannot in another account's
        home, holding the files named `present`."""
        folder = self.root / "another-home"
        folder.mkdir()
        for name in present:
            (folder / name).touch()
        folder.chmod(0o555)
        self.addCleanup(folder.chmod, 0o755)
        return folder

    @unittest.skipIf(hasattr(os, "geteuid") and os.geteuid() == 0, "root creates files in any folder")
    def test_the_build_runs_only_under_a_lock_the_account_can_make_again(self):
        # The run of 2026-12-12: the lock in another account's home was gone, lockf could not make it again
        # (exit 73), and the record said `build failed`, which reads as Hide's code.
        folder = self.unmakeable_folder("present.lock")
        for case, lock, run, steps in (
                ("removed from a folder the account cannot write", folder / "removed.lock",
                 "build lock unavailable", []),
                ("there today, but lost for good once removed", folder / "present.lock",
                 "build lock unavailable", []),
                ("removed from a folder the account can write", self.root / "removed.lock",
                 "ok", ["build", "controller provider"])):
            with self.subTest(case):
                self.settings["cargo_lock"] = str(lock)
                record, ran, target = self.run_after_build(0, b"Finished `dev` profile\n")
                self.assertEqual((record["run"], ran, target), (run, steps, True))
        self.assertTrue((self.root / "removed.lock").is_file())

    @unittest.skipIf(hasattr(os, "geteuid") and os.geteuid() == 0, "root creates files in any folder")
    def test_setup_refuses_a_lock_the_account_could_not_make_again_and_writes_nothing(self):
        checkout = self.root / "hide"
        checkout.mkdir()
        args = SimpleNamespace(cargo_lock=self.unmakeable_folder() / "cargo.lock", toolchain_bin=self.root,
                               rustup_home=self.root)
        said = io.StringIO()
        with mock.patch.object(daily, "CHECKOUT", checkout), \
                mock.patch.object(daily.account, "administrator", return_value=False), \
                mock.patch.object(daily, "install_clis", side_effect=AssertionError("setup went on")), \
                contextlib.redirect_stderr(said):
            code = daily.setup(args)
        self.assertEqual(code, 2)
        self.assertTrue(said.getvalue().startswith("refused: the shared cargo lock must be in a folder"))
        self.assertFalse((self.root / "settings.json").exists())
        self.assertFalse((Path.home() / account.MARKER).exists())

    def test_a_step_logs_its_exit_and_nothing_it_printed(self):
        stream = io.StringIO()
        with daily.OwnedProcesses(run_seconds=60) as owner:
            code, _ = daily.step(owner, "build", [sys.executable, "-c", f"print({PRIVATE!r}); raise SystemExit(3)"],
                                 stream, dict(os.environ), 30, cwd=self.root)
        self.assertEqual(code, 3)
        self.assertIn("build: exit 3", stream.getvalue())
        for private in PRIVATE.split():
            self.assertNotIn(private, stream.getvalue())

    def test_a_guardians_own_failure_reaches_the_log(self):
        # Only the process exception type crosses into the daily log.
        program = (f"import subprocess, sys, time\nprint({PRIVATE!r}, flush=True)\n"
                   "for _ in range(3):\n"
                   "    subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])\n"
                   "time.sleep(30)\n")
        stream = io.StringIO()
        with daily.OwnedProcesses(run_seconds=60, limits=daily.Limits(descendants=2)) as owner:
            with self.assertRaises(daily.ProcessError):
                daily.step(owner, "probe", [sys.executable, "-c", program], stream, dict(os.environ), 20,
                           cwd=self.root)
        self.assertIn("probe: ProcessSafetyError", stream.getvalue())
        for private in PRIVATE.split():
            self.assertNotIn(private, stream.getvalue())

    def test_a_guardians_failure_keeps_its_kind_and_none_of_its_message(self):
        # The guardian's own error names the program it could not start; the
        # log keeps the process exception type, not the guardian pipe.
        missing = PRIVATE.split()[0] + "/" + PRIVATE.split()[1]
        stream = io.StringIO()
        with daily.OwnedProcesses(run_seconds=60) as owner:
            with self.assertRaises(daily.ProcessError):
                daily.step(owner, "probe", [missing, PRIVATE.split()[2]], stream, dict(os.environ), 20,
                           cwd=self.root)
        self.assertIn("probe: ProcessSafetyError", stream.getvalue())
        for private in PRIVATE.split() + ["someone", "Errno"]:
            self.assertNotIn(private, stream.getvalue())

    def test_command_output_cannot_impersonate_a_guardian_error_in_the_log(self):
        forged = "guardian_failure:Account:SyntheticPrivateAccountName"
        stream = io.StringIO()
        with daily.OwnedProcesses(run_seconds=60) as owner:
            with self.assertRaises(daily.ProcessError):
                daily.step(owner, "probe", [sys.executable, "-c", f"print({forged!r}); raise SystemExit(125)"],
                           stream, dict(os.environ), 20, cwd=self.root)
        self.assertIn("probe: ProcessSafetyError", stream.getvalue())
        self.assertNotIn("SyntheticPrivateAccountName", stream.getvalue())
        self.assertNotIn("guardian_failure", stream.getvalue())

    def write(self, relative, size, days_old):
        path = self.home / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x" * size)
        stamp = time.time() - days_old * 86400
        os.utime(path, (stamp, stamp))
        return path

    def test_store_measurement_preserves_every_file_even_old_open_sessions(self):
        paths = [self.write(name, 400, 30) for name in (
            ".codex/auth.json", ".gemini/antigravity-cli/conversations/f.pb",
            ".claude/projects/-probe/a.jsonl", ".omp/agent/sessions/-probe/b.jsonl",
            ".omp/agent/sessions/-probe/.b.jsonl.lock.os", ".grok/sessions/probe/c/updates.jsonl",
            ".codex/sessions/2026/11/27/rollout-d.jsonl", ".pi/agent/sessions/probe/e.jsonl")]
        import fcntl
        with paths[3].open("rb") as session, paths[4].open("rb") as lock, \
                mock.patch.object(daily, "STORES_CAP", 1):
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.assertEqual(daily.stores_size(self.home), 3200)
            self.assertEqual(session.read(), b"x" * 400)
            for path in paths:
                self.assertEqual(path.read_bytes(), b"x" * 400)

    def test_a_run_that_grows_stores_past_the_cap_fails_even_when_all_cells_pass(self):
        def journey(owner, name, argv, stream, env, seconds, **kwargs):
            self.write(".codex/sessions/2026/11/28/rollout-new.jsonl", 101, 0)
            run_dir = Path(argv[argv.index("--run-dir") + 1])
            run_dir.mkdir(parents=True, exist_ok=True)
            agents = argv[argv.index("--agents") + 1].split(",")
            (run_dir / "report.json").write_text(json.dumps({
                "agents": [{"id": key, "version": "1.0.0"} for key in agents],
                "table": {key: cells(start="pass") for key in agents}}))
            return 0, daily.Tail(daily.OUTPUT_TAIL)

        with mock.patch.object(daily, "STORES_CAP", 100), \
                mock.patch.object(daily, "checkout", return_value="c" * 40), \
                mock.patch.object(daily, "install_clis"), mock.patch.object(daily, "build"), \
                mock.patch.object(daily, "check_outside", return_value="answers"), \
                mock.patch.object(daily, "step", side_effect=journey):
            code = daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        self.assertEqual((code, record["run"], record["exit"]), (1, "agent stores over cap", 0))
        self.assertTrue(all(row["result"] in ("pass", "excluded") for row in record["agents"]))
        self.assertEqual(daily.stores_size(self.home), 101)

    def test_stores_past_the_cap_with_nothing_ended_start_no_work(self):
        self.write(".codex/packages/daemon", 2000, 30)
        self.write(".pi/agent/sessions/--probe--/e.jsonl", 400, 0.1)
        work = mock.Mock(side_effect=AssertionError("started work"))
        with mock.patch.object(daily, "STORES_CAP", 1000), mock.patch.object(daily, "checkout", work), \
                mock.patch.object(daily, "install_clis", work), mock.patch.object(daily, "build", work), \
                mock.patch.object(daily, "check_outside", work), mock.patch.object(daily, "step", work):
            code = daily.run(self.settings)
        record = json.loads((self.root / daily.RECORD).read_text())
        self.assertEqual((code, record["run"], record["stores_mb"]), (1, "agent stores over cap", 0))
        self.assertTrue((self.home / ".pi/agent/sessions/--probe--/e.jsonl").exists())

    def test_a_run_outside_the_journey_account_makes_nothing(self):
        # The real check, whatever account runs the tests: none is the journey's here.
        with mock.patch.object(daily.account, "dedicated", DEDICATED), self.assertRaises(RuntimeError):
            daily.run(self.settings)
        self.assertEqual(list(self.root.iterdir()), [self.home])

    @unittest.skipUnless(sys.platform == "darwin", "the journey account is macOS's")
    def test_only_the_journey_accounts_own_files_are_removable(self):
        home = self.root / "hidejourney"
        session = home / ".claude/projects/-probe/a.jsonl"
        session.parent.mkdir(parents=True)
        session.write_text("{}")
        (home / account.MARKER).write_text("")
        outside = self.root / "other.jsonl"
        outside.write_text("{}")
        link = home / ".claude/projects/-probe/link.jsonl"
        link.symlink_to(outside)
        alias = home / "journey"
        alias.symlink_to(session.parent, target_is_directory=True)
        me = SimpleNamespace(pw_name=account.NAME, pw_dir=str(home))
        with mock.patch("pwd.getpwuid", return_value=me), mock.patch.object(account, "dedicated", DEDICATED), \
                mock.patch.object(account, "administrator", return_value=False):
            self.assertTrue(REMOVABLE(home, session))
            for path in (outside, link, home, alias / session.name):
                self.assertFalse(REMOVABLE(home, path), path)
            self.assertFalse(REMOVABLE(self.root, outside))
            with mock.patch("pwd.getpwuid", return_value=SimpleNamespace(pw_name="someone", pw_dir=str(home))):
                self.assertFalse(REMOVABLE(home, session))
            (home / account.MARKER).unlink()
            self.assertFalse(REMOVABLE(home, session))

    ENTRY = Path(daily.__file__).parents[1] / "agent-journey-daily.py"

    @unittest.skipUnless(sys.platform == "darwin", "macOS's admin group")
    def test_an_uncaught_failure_at_the_entry_point_names_only_its_kind(self):
        # launchd keeps the runner's stderr in the account's log. Setup asked
        # about an account that does not exist fails in pwd, whose message
        # names the account.
        name = PRIVATE.split()[1]
        done = subprocess.run([sys.executable, str(self.ENTRY), "setup", "--cargo-lock", PRIVATE.split()[0],
                               "--toolchain-bin", str(self.root), "--rustup-home", str(self.root)],
                              env={**os.environ, "USER": name}, capture_output=True, text=True, timeout=60)
        self.assertEqual((done.returncode, done.stdout, done.stderr),
                         (1, "", "agent-journey-daily: failed: KeyError\n"))

    def test_an_uncaught_failure_in_a_thread_names_only_its_kind(self):
        program = ("import runpy, sys, threading\n"
                   "runpy.run_path(sys.argv[1])\n"
                   f"def fail():\n    raise OSError({PRIVATE!r})\n"
                   "thread = threading.Thread(target=fail); thread.start(); thread.join()\n"
                   "fail()\n")
        done = subprocess.run([sys.executable, "-c", program, str(self.ENTRY)], capture_output=True, text=True,
                              timeout=60)
        self.assertEqual((done.returncode, done.stderr), (1, "agent-journey-daily: failed: OSError\n" * 2))

    def test_a_step_whose_output_cannot_be_read_fails_by_its_kind(self):
        # The reader thread's failure is the step's, raised to its caller.
        class Unreadable(daily.Tail):
            def read(self, stream):
                def refused():
                    raise OSError(PRIVATE)
                super().read(SimpleNamespace(fileno=refused))

        stream = io.StringIO()
        with mock.patch.object(daily, "Tail", Unreadable), daily.OwnedProcesses(run_seconds=60) as owner:
            with self.assertRaises(OSError):
                daily.step(owner, "probe", [sys.executable, "-c", "pass"], stream, dict(os.environ), 20,
                           cwd=self.root)
        self.assertIn("probe: output unreadable: OSError", stream.getvalue())
        for private in PRIVATE.split():
            self.assertNotIn(private, stream.getvalue())

    GRANDCHILD = "import os, sys, time; open(sys.argv[1], 'w').write(str(os.getpid())); time.sleep(60)"
    PARENT = ("import subprocess, sys, time\n"
              "subprocess.Popen([sys.executable, '-c', sys.argv[1], sys.argv[2]])\n"
              "time.sleep(60)\n")

    def ended(self, marker, seconds):
        """Whether the process whose pid `marker` holds ends within `seconds`."""
        end = time.monotonic() + seconds
        while not marker.is_file() or not marker.read_text():
            self.assertLess(time.monotonic(), end, "the grandchild never started")
            time.sleep(0.05)
        pid = int(marker.read_text())
        while True:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return True
            if time.monotonic() >= end:
                os.kill(pid, 9)
                return False
            time.sleep(0.05)

    def test_a_step_ends_its_whole_tree_at_its_deadline(self):
        marker = self.root / "grandchild"
        with daily.OwnedProcesses(run_seconds=60) as owner:
            with self.assertRaisesRegex(daily.Stage, "probe timed out"):
                daily.step(owner, "probe", [sys.executable, "-c", self.PARENT, self.GRANDCHILD, str(marker)],
                           io.StringIO(), dict(os.environ), 3, cwd=self.root)
        self.assertTrue(self.ended(marker, 0))

    def test_a_runner_killed_outright_leaves_no_command_running(self):
        # The guardian of each command ends its tree when the runner's end of
        # their pipe closes, SIGKILL included.
        marker = self.root / "grandchild"
        runner = (f"import io, os, sys\nsys.path.insert(0, {str(daily.CHECKOUT / 'scripts')!r})\n"
                  "from agent_journey import daily\n"
                  "with daily.OwnedProcesses(run_seconds=60) as owner:\n"
                  "    daily.step(owner, 'probe', [sys.executable, '-c', sys.argv[1], sys.argv[2], sys.argv[3]],"
                  " io.StringIO(), dict(os.environ), 60)\n")
        process = subprocess.Popen([sys.executable, "-c", runner, self.PARENT, self.GRANDCHILD, str(marker)],
                                   cwd=self.root)
        try:
            end = time.monotonic() + 20
            while not marker.is_file() or not marker.read_text():
                self.assertLess(time.monotonic(), end, "the grandchild never started")
                time.sleep(0.05)
        finally:
            process.kill()
            process.wait()
        self.assertTrue(self.ended(marker, 10), "the grandchild outlived its killed runner")

    @unittest.skipUnless(Path("/usr/bin/lockf").exists(), "lockf(1) is BSD's and macOS's")
    def test_the_shared_lock_is_free_once_a_step_that_held_it_ends(self):
        lock, marker = self.root / "cargo.lock", self.root / "grandchild"
        argv = ["/usr/bin/lockf", "-k", "-t", "0", str(lock), sys.executable, "-c", self.PARENT, self.GRANDCHILD,
                str(marker)]
        with daily.OwnedProcesses(run_seconds=60) as owner:
            with self.assertRaisesRegex(daily.Stage, "build timed out"):
                daily.step(owner, "build", argv, io.StringIO(), dict(os.environ), 3, cwd=self.root)
        self.assertTrue(self.ended(marker, 0))
        free = subprocess.run(["/usr/bin/lockf", "-k", "-t", "0", str(lock), "/usr/bin/true"])
        self.assertEqual(free.returncode, 0)

    def test_old_runs_go_past_their_count_or_their_bytes(self):
        self.runs.mkdir()
        for day in range(1, 6):
            (self.runs / f"daily-2026112{day}").mkdir()
            (self.runs / f"daily-2026112{day}" / "report.json").write_bytes(b"x" * 100)
        daily.keep_newest(self.runs, 4, 250)
        self.assertEqual(sorted(path.name for path in self.runs.iterdir()), ["daily-20261124", "daily-20261125"])
        daily.keep_newest(self.runs, 1, 10 ** 6)
        self.assertEqual([path.name for path in self.runs.iterdir()], ["daily-20261125"])


@unittest.skipIf(os.name == "nt", "login write-back belongs to the macOS journey account")
class WriteBackTest(unittest.TestCase):
    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.folder))
        (self.folder / "account").mkdir()
        (self.folder / "private").mkdir()

    def copy(self, name, content):
        source, private = self.folder / "account" / name, self.folder / "private" / name
        source.write_bytes(content)
        private.write_bytes(content)
        return source, private

    def test_a_login_the_agent_refreshed_goes_back_to_the_account(self):
        source, private = self.copy("auth.json", b'{"token": "old"}')
        entry = account.WriteBack(source, private)
        private.write_bytes(b'{"token": "new"}')
        self.assertEqual(account.write_back([entry], {private: kept_login(private)}),
                         {"auth.json": "written back"})
        self.assertEqual(source.read_bytes(), b'{"token": "new"}')
        self.assertEqual(source.stat().st_mode & 0o777, 0o600)

    def test_an_untouched_login_stays_as_it_is(self):
        source, private = self.copy("auth.json", b'{"token": "old"}')
        entry = account.WriteBack(source, private)
        before = source.stat().st_ino
        self.assertEqual(entry.apply(kept_login(private)), "unchanged")
        self.assertEqual(source.stat().st_ino, before)

    def test_a_login_changed_in_the_account_during_the_run_is_kept(self):
        source, private = self.copy("auth.json", b'{"token": "old"}')
        entry = account.WriteBack(source, private)
        private.write_bytes(b'{"token": "copy"}')
        source.write_bytes(b'{"token": "signed in again"}')
        self.assertIn("changed during the run", entry.apply(kept_login(private)))
        self.assertEqual(source.read_bytes(), b'{"token": "signed in again"}')

    def test_a_database_goes_back_whole_with_no_stale_journal(self):
        source = self.folder / "account" / "agent.db"
        with contextlib.closing(sqlite3.connect(source)) as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("CREATE TABLE auth (token TEXT)")
            db.execute("INSERT INTO auth VALUES ('old')")
            db.commit()
        private = self.folder / "private" / "agent.db"
        with contextlib.closing(sqlite3.connect(source)) as db, contextlib.closing(sqlite3.connect(private)) as copy:
            db.backup(copy)
        entry = account.WriteBack(source, private)
        with contextlib.closing(sqlite3.connect(private)) as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("UPDATE auth SET token = 'new'")
            db.commit()
        self.assertEqual(entry.apply(kept_login(private)), "written back")
        self.assertFalse(source.with_name("agent.db-wal").exists())
        with contextlib.closing(sqlite3.connect(source)) as db:
            self.assertEqual(db.execute("SELECT token FROM auth").fetchall(), [("new",)])


class Account(unittest.TestCase):
    def test_the_signed_in_journey_asks_whether_it_runs_on_the_journey_account(self):
        from agent_journey import cli
        from agent_live_check.protection import ProtectionError
        with mock.patch.object(cli, "journey_account", return_value=False) as asked:
            # Refused after the question, for an agent no adapter declares.
            with self.assertRaises(ProtectionError):
                cli.main(["--mode", "local", "--agents", "no-such-agent"])
        asked.assert_called_once()


    @unittest.skipIf(os.name == "nt", "no account database to stand in for")
    def test_only_the_journey_user_in_its_own_marked_home_is_the_journey_account(self):
        with tempfile.TemporaryDirectory() as home, mock.patch.object(account.sys, "platform", "darwin"):
            (Path(home) / account.MARKER).write_text("")
            journey = SimpleNamespace(pw_name=account.NAME, pw_dir=home)
            with mock.patch("pwd.getpwuid", return_value=journey):
                with mock.patch.object(account, "administrator", return_value=True):
                    self.assertFalse(account.dedicated(home))
                with mock.patch.object(account, "administrator", return_value=False):
                    self.assertTrue(account.dedicated(home))
                    with tempfile.TemporaryDirectory() as other:
                        (Path(other) / account.MARKER).write_text("")
                        self.assertFalse(account.dedicated(other))
            with mock.patch("pwd.getpwuid", return_value=SimpleNamespace(pw_name="someone", pw_dir=home)), \
                    mock.patch.object(account, "administrator", return_value=False):
                self.assertFalse(account.dedicated(home))
            (Path(home) / account.MARKER).unlink()
            with mock.patch("pwd.getpwuid", return_value=journey), \
                    mock.patch.object(account, "administrator", return_value=False):
                self.assertFalse(account.dedicated(home))

    def test_the_journey_account_exists_only_on_macos(self):
        # Windows has no account database to ask; the CLI installer asks
        # this question on every system.
        with tempfile.TemporaryDirectory() as home, mock.patch.object(account.sys, "platform", "win32"), \
                mock.patch.object(account, "administrator", side_effect=AssertionError("asked off macOS")):
            (Path(home) / account.MARKER).write_text("")
            self.assertFalse(account.dedicated(home))


if __name__ == "__main__":
    unittest.main()
