"""PRD B3/B6/B8: refuse routing, preserve concurrent bytes, end real children.

No provider, Herdr, or hided build is needed for these guard contracts. The
real-pinned-server lane owns the measurement tool's protocol acceptance.
"""

import json
from contextlib import contextmanager
import contextlib
import ctypes
import errno
import io
import os
from pathlib import Path
import selectors
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_live_check.process_table import (BsdInfo, Process, ProcessState, ProcessTable, RusageV2, ShortBsdInfo, descendants, group_state,
                                           marked_descendants, owned_group_member_state, procargs_owned, require_complete, retain_owned, snapshot,
                                           validate_linux_procfs)
from agent_live_check.processes import (Limits, OwnedProcesses, ProcessError, ProcessSafetyError, RssSamples, guard,
                                       control_plane, largest, linux_children_remain, owner_registry, reap_adopted,
                                       signal_reserved_group)
from agent_live_check.protection import KEYCHAINS, ConfigGuard, ProtectionError, private_directory, stamp, validate_isolation
from agent_live_check.sandbox import WriteSandbox
from agent_live_check.runtime import Runtime
from agent_live_check.system import exe, remove_tree
from agent_journey.routes import operator_routing


class Paneless(Runtime):
    """A run that opened no pane, so its pane cleanup has nothing to end."""

    def stop_panes(self):
        pass


class Started(Exception):
    """The start went past its refusals."""


def procargs(*environment, argv=(b"fixture",), pointer_width=8):
    path = b"/fixture\0"
    return (len(argv).to_bytes(4, sys.byteorder, signed=True) + path
            + b"\0" * (-len(path) % pointer_width)
            + b"\0".join(argv) + b"\0" + b"\0".join(environment) + b"\0")


class ConfigurationProtection(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="aclp-", dir="/tmp")
        self.root = Path(self.temporary.name).resolve()
        self.run = self.root / "run"
        self.run.mkdir(mode=0o700)
        self.home = self.run / "fixture-home"
        self.home.mkdir(mode=0o700)
        self.config = self.home / ".config.json"
        self.config.write_bytes(b'{"secret":"fixture-only","model":"original"}\n')
        self.config.chmod(0o640)

    def tearDown(self):
        self.temporary.cleanup()

    def guard(self):
        return ConfigGuard(self.run / "backup", [self.config], [self.home],
                           exclusive_root=self.home)

    def test_operator_change_never_grants_recovery_ownership(self):
        guard = ConfigGuard(self.run / "backup", [self.config], [self.home])
        before = stamp(self.config)
        self.config.write_bytes(b"changed-concurrently")
        with self.assertRaisesRegex(ProtectionError, "no_exclusive_writer"):
            guard.record_write(self.config, before, stamp(self.config))
        self.assertTrue(guard.finish()["failures"])
        self.assertEqual(self.config.read_bytes(), b"changed-concurrently")

    def test_private_backup_and_owned_recovery_are_byte_exact(self):
        before = self.config.read_bytes()
        guard = self.guard()
        original = stamp(self.config)
        self.config.write_bytes(b'{"model":"temporary"}')
        guard.record_write(self.config, original, stamp(self.config))
        result = guard.finish()
        self.assertEqual(self.config.read_bytes(), before)
        self.assertEqual(self.config.stat().st_mode & 0o777, 0o640)
        self.assertEqual(result["restored"], [{"path": str(self.config), "result": "restored"}])
        self.assertEqual(result["failures"], [])
        self.assertNotIn("fixture-only", json.dumps(result))
        for path in (self.run / "backup").iterdir():
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)

    def test_concurrent_change_is_preserved_even_after_owned_write(self):
        guard = self.guard()
        original = stamp(self.config)
        self.config.write_bytes(b"owned")
        guard.record_write(self.config, original, stamp(self.config))
        replacement = self.config.with_suffix(".replacement")
        replacement.write_bytes(b"operator-concurrent")
        replacement.replace(self.config)
        result = guard.finish()
        self.assertEqual(self.config.read_bytes(), b"operator-concurrent")
        self.assertEqual(len(result["failures"]), 1)
        self.assertEqual(result["restored"], [])

    def test_unattributed_change_and_new_file_are_reported_without_overwrite(self):
        guard = self.guard()
        self.config.write_bytes(b"unattributed")
        (self.home / "unknown-settings.json").write_bytes(b"another-secret")
        result = guard.finish()
        self.assertEqual(self.config.read_bytes(), b"unattributed")
        self.assertTrue(result["failures"])
        self.assertIn({"path": str(self.home / "unknown-settings.json"), "kind": "added"}, result["directory_changes"])
        self.assertNotIn("another-secret", json.dumps(result))

    def test_alias_cannot_be_a_recovery_target(self):
        self.config.unlink()
        self.config.symlink_to(self.home / "other")
        with self.assertRaises(ProtectionError) as caught:
            self.guard()
        self.assertEqual(caught.exception.path, str(self.config))

    def test_shared_files_preserve_concurrent_bytes_and_report_private_keys_only(self):
        # Lead2702 withdraws shared-file recovery, including lingering entries.
        # Both external formats must preserve every final byte and inode.
        owned = str(self.run / "probe" / "changed")
        added = str(self.run / "probe" / "new")
        foreign = str(self.root / "other-session")
        sibling = str(self.run) + "-peer"
        escaped = str(self.run / ".." / "other-project")
        for format in ("json", "toml"):
            with self.subTest(format=format):
                shared = self.home / ("shared." + format)
                def content(entries):
                    if format == "json":
                        return (json.dumps({"foreign_secret": "never-report-this", "projects": entries}, indent=2) + "\n").encode()
                    return ('foreign_secret = "never-report-this"\n' + "".join(
                        f"[projects.{json.dumps(key)}]\ntrust_level = {json.dumps(value)}\n"
                        for key, value in entries.items())).encode()
                shared.write_bytes(content({owned: "before", foreign: "original"}))
                guard = ConfigGuard(self.run / ("backup-" + format), [shared, self.config], [self.home],
                                    shared={shared: format})
                final = content({owned: "changed", added: "left-behind", foreign: "concurrent",
                                 sibling: "not-ours", escaped: "not-ours"})
                shared.write_bytes(final)
                shared.chmod(0o400)
                inode = shared.stat().st_ino
                result = guard.finish()
                self.assertEqual(result["failures"], [])
                self.assertEqual(result["restored"], [])
                self.assertEqual(shared.read_bytes(), final)
                self.assertEqual((shared.stat().st_ino, shared.stat().st_mode & 0o777), (inode, 0o400))
                self.assertEqual(result["shared_changes"], [{"path": str(shared), "result": "다른 세션의 변경"}])
                self.assertCountEqual(result["shared_leftovers"], [
                    {"path": str(shared), "key": owned, "change": "changed"},
                    {"path": str(shared), "key": added, "change": "added"}])
                self.assertNotIn("never-report-this", json.dumps(result))
                self.assertNotIn("concurrent", json.dumps(result))

    def test_shared_absence_creation_and_unchanged_leftovers_never_request_recovery(self):
        shared = self.home / "shared.json"
        guard = ConfigGuard(self.run / "backup-absent", [shared], [self.home], shared={shared: "json"})
        key = str(self.run)
        content = json.dumps({"projects": {key: {"trust": "fixture"}}}).encode()
        shared.write_bytes(content)
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertEqual(result["shared_leftovers"], [{"path": str(shared), "key": key, "change": "added"}])
        guard = ConfigGuard(self.run / "backup-unchanged", [shared], [self.home], shared={shared: "json"})
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertEqual(result["shared_changes"], [])
        self.assertEqual(result["shared_leftovers"], [{"path": str(shared), "key": key, "change": "unchanged"}])
        self.assertEqual(shared.read_bytes(), content)

    def test_unreadable_shared_table_names_file_before_launch(self):
        for format, content in (("json", b'{"projects": []}'), ("toml", b'[projects.')):
            with self.subTest(format=format):
                shared = self.home / ("broken." + format)
                shared.write_bytes(content)
                with self.assertRaises(ProtectionError) as caught:
                    ConfigGuard(self.run / ("backup-broken-" + format), [shared], [self.home], shared={shared: format})
                self.assertEqual(caught.exception.path, str(shared))
                self.assertEqual(shared.read_bytes(), content)

    def test_shared_atomic_rewrites_are_unavailable_not_failure_or_absence(self):
        # Deterministic syscall boundaries force replacements before open,
        # after open and after read, including detached descriptors (nlink=0).
        cases = [(phase, boundary) for phase in ("before", "after")
                 for boundary in ("open", "opened", "read")]
        for phase, boundary in cases:
            with self.subTest(phase=phase, boundary=boundary):
                label = phase + "-" + boundary
                shared = self.home / ("rewrite-" + label + ".json")
                key = str(self.run / "probe" / label)
                shared.write_text(json.dumps({"projects": {key: {"secret": "private-read-token"}}}))
                arguments = (self.run / ("backup-rewrite-" + label), [shared], [self.home])
                if phase == "after":
                    guard = ConfigGuard(*arguments, shared={shared: "json"})
                operation = "open" if boundary == "open" else "fstat"
                original, replacements = getattr(os, operation), []
                observations = 0
                def replace_during_observation(subject, *args, **kwargs):
                    nonlocal observations
                    observations += 1
                    replace = (Path(subject) == shared if boundary == "open" else
                               boundary == "opened" or observations % 2 == 0)
                    if replace:
                        data = json.dumps({"sequence": len(replacements) + 1,
                                           "projects": {key: {"secret": "private-read-token"}}}).encode()
                        replacement = shared.with_suffix(".replacement")
                        replacement.write_bytes(data)
                        replacement.replace(shared)
                        replacements.append(data)
                    return original(subject, *args, **kwargs)
                with patch.object(os, operation, replace_during_observation):
                    if phase == "before":
                        guard = ConfigGuard(*arguments, shared={shared: "json"})
                    else:
                        result = guard.finish()
                if phase == "before":
                    result = guard.finish()
                self.assertEqual(len(replacements), 3)
                self.assertEqual(shared.read_bytes(), replacements[-1])
                self.assertEqual(result["failures"], [])
                comparison = result["shared_comparisons"][0]
                self.assertFalse(comparison["complete"])
                self.assertEqual(comparison[phase], "unavailable")
                self.assertNotIn("absent", comparison.values())
                self.assertEqual(result["shared_leftovers"], [] if phase == "after" else
                                 [{"path": str(shared), "key": key, "change": "not_compared"}])
                self.assertNotIn("private-read-token", json.dumps(result))
                if phase == "before":
                    index = json.loads((arguments[0] / "index.json").read_text())[0]
                    self.assertIsNone(index["existed"])
                    self.assertEqual(index["observation"], "unavailable")

    def test_shared_hardlink_created_during_read_remains_a_named_refusal(self):
        shared = self.home / "aliased-shared.json"
        shared.write_bytes(b'{"projects": {}}')
        original, observations = os.fstat, 0
        def link_during_read(descriptor):
            nonlocal observations
            observations += 1
            if observations == 2:
                os.link(shared, self.home / "concurrent-alias")
            return original(descriptor)
        with patch.object(os, "fstat", link_during_read):
            with self.assertRaises(ProtectionError) as caught:
                ConfigGuard(self.run / "backup-aliased-shared", [shared], [self.home], shared={shared: "json"})
        self.assertEqual(str(caught.exception), "config_not_private_regular_file")
        self.assertEqual(caught.exception.path, str(shared))
        self.assertEqual(shared.read_bytes(), b'{"projects": {}}')

    def test_unknown_configuration_is_metadata_only_and_preserved(self):
        # Lead letter 2686: only adapter-listed files have a byte guard.
        unknown = self.home / "unknown-settings.json"
        unknown.write_bytes(b"private-before")
        fifo = self.home / "unknown-pipe"
        os.mkfifo(fifo, 0o600)
        link = self.home / "unknown-link"
        link.symlink_to(self.root / "missing-target")
        real_open, real_readlink = os.open, os.readlink
        def refuse_file_read(path, *args, **kwargs):
            if Path(path) == unknown:
                raise PermissionError("unknown_file_contents_are_not_available")
            return real_open(path, *args, **kwargs)
        def refuse_link_read(path, *args, **kwargs):
            if Path(path) == link:
                raise PermissionError("unknown_link_target_is_not_available")
            return real_readlink(path, *args, **kwargs)
        with patch.object(os, "open", refuse_file_read), patch.object(os, "readlink", refuse_link_read):
            guard = self.guard()
            unknown.write_bytes(b"private-after-longer")
            result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertTrue(result["inventory_checked"])
        self.assertIn({"path": str(unknown), "kind": "changed"}, result["directory_changes"])
        self.assertEqual(unknown.read_bytes(), b"private-after-longer")
        self.assertNotIn("private-after", json.dumps(result))

    def test_installation_subtrees_are_excluded_but_plugin_registry_is_reported(self):
        directories = ["node_modules", "model-cache", "extensions", "marketplace", "plugins/installed-code"]
        for name in directories:
            directory = self.home / name
            directory.mkdir(parents=True, exist_ok=True)
            os.mkfifo(directory / "unreadable-code", 0o600)
        registry = self.home / "plugins" / "installed_plugins.json"
        registry.write_bytes(b"before")
        guard = self.guard()
        for name in directories:
            (self.home / name / "new-code").write_bytes(b"unreported")
        registry.write_bytes(b"after-longer")
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertEqual(result["directory_changes"], [{"path": str(registry), "kind": "changed"}])
        self.assertEqual(result["inventory"]["after"]["excluded_boundaries"], 5)

    def test_inventory_entry_cap_reports_partial_counts_without_failing_byte_guard(self):
        # The OS directory stream supplies the unchanged 50,000-entry edge.
        # Known-file reads, backup and recovery still use the real fixture.
        # Avoid thousands of writes for a directory-enumeration boundary.
        metadata = self.config.stat()

        @contextmanager
        def large_directory(descriptor):
            actual = os.fstat(descriptor)
            expected = self.home.stat()
            self.assertEqual((actual.st_dev, actual.st_ino),
                             (expected.st_dev, expected.st_ino))
            def entries():
                yield SimpleNamespace(name=self.config.name, stat=lambda **unused: metadata)
                for index in range(50_000):
                    yield SimpleNamespace(name=f"entry-{index}", stat=lambda **unused: metadata)
            yield entries()

        with patch.object(os, "scandir", large_directory):
            guard = self.guard()
            result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertTrue(result["inventory_checked"])
        for phase in ("before", "after"):
            inventory = result["inventory"][phase]
            self.assertFalse(inventory["complete"])
            self.assertEqual(inventory["scanned_entries"], 50_000)
            self.assertGreaterEqual(inventory["omitted_entries_lower_bound"], 1)
            self.assertGreaterEqual(inventory["uninspected_subtrees"], 1)
        self.assertEqual(result["directory_changes"], [])

    def test_excluded_directory_file_transitions_are_changes_not_false_absence(self):
        installed = self.home / "plugins" / "installed-code"
        installed.mkdir(parents=True)
        guard = self.guard()
        installed.rmdir()
        installed.write_bytes(b"now-an-ordinary-file")
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertIn({"path": str(installed), "kind": "changed"}, result["directory_changes"])
        guard = ConfigGuard(self.run / "backup-reverse", [self.config], [self.home])
        installed.unlink()
        installed.mkdir()
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertIn({"path": str(installed), "kind": "changed"}, result["directory_changes"])

    def test_explicit_nested_installation_root_cannot_bypass_exclusion(self):
        nested = self.home / "node_modules" / "package" / "data"
        nested.mkdir(parents=True)
        code = nested / "code"
        code.write_bytes(b"before")
        guard = ConfigGuard(self.run / "backup", [self.config], [nested, code, self.home])
        code.write_bytes(b"after-longer")
        (nested / "new-code").write_bytes(b"unreported")
        result = guard.finish()
        self.assertEqual(result["failures"], [])
        self.assertEqual(result["directory_changes"], [])
        self.assertEqual(result["inventory"]["after"]["excluded_boundaries"], 3)

    def test_invalid_known_file_keeps_named_failure_and_independent_recovery(self):
        peer = self.home / "peer.json"
        peer.write_bytes(b"original-peer")
        guard = ConfigGuard(self.run / "backup", [self.config, peer], [self.home],
                            exclusive_root=self.home)
        before = stamp(peer)
        peer.write_bytes(b"owned-peer")
        guard.record_write(peer, before, stamp(peer))
        # Letter 2686 keeps the known-file byte failure independent of the
        # metadata inventory, which can still report the unexpected link.
        os.link(self.config, self.home / "unexpected-link")
        result = guard.finish()
        self.assertEqual(peer.read_bytes(), b"original-peer")
        self.assertIn({"path": str(peer), "result": "restored"}, result["restored"])
        self.assertIn({"path": str(self.config), "reason": "config_not_private_regular_file"}, result["failures"])
        self.assertTrue(result["inventory_checked"])
        self.assertIn({"path": str(self.home / "unexpected-link"), "kind": "added"}, result["directory_changes"])
        self.assertFalse(any(row["reason"] == "configuration_inventory_unavailable" for row in result["failures"]))

    def test_fifo_replacement_during_open_refuses_without_blocking(self):
        program = f"""
import os,sys
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0,{str(Path(__file__).resolve().parents[1])!r})
from agent_live_check.protection import configuration_bytes,ProtectionError
target=Path({str(self.config)!r})
original=os.open
def replaced(path,*args,**kwargs):
 if Path(path)==target:
  target.unlink()
  os.mkfifo(target,0o600)
 return original(path,*args,**kwargs)
with patch.object(os,'open',replaced):
 try: configuration_bytes(target)
 except ProtectionError: raise SystemExit(0)
raise SystemExit('FIFO was accepted as configuration')
"""
        # This probes a potentially blocking file open, not process-tree
        # ownership. Keep the bound on that child, without guardian startup.
        result = subprocess.run([sys.executable, "-c", program], env=dict(os.environ),
                                capture_output=True, text=True, timeout=2)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_directory_cleanup_failure_still_removes_peer_and_restores_owner_limits(self):
        runtime = Paneless.__new__(Paneless)
        runtime.owner = OwnedProcesses()
        runtime.owner.cancelled.set()
        deadline = runtime.owner.deadline
        runtime.state = self.run / "state"
        runtime.probe, runtime.short = self.run / "probe", self.run / "short"
        runtime.probe.mkdir()
        runtime.short.mkdir()
        runtime.workspaces, runtime.credential_roots = set(), set()
        runtime.servers, runtime.started = [], False
        import shutil
        original = shutil.rmtree
        def remove(path, *args, **kwargs):
            if path == runtime.probe:
                raise PermissionError("injected_probe_removal_refused")
            return original(path, *args, **kwargs)
        with patch.object(shutil, "rmtree", remove):
            result = runtime.close()
        self.assertFalse(result["confirmed"])
        self.assertIn("injected_probe_removal_refused", result["failures"])
        self.assertTrue(runtime.probe.exists())
        self.assertFalse(runtime.short.exists())
        self.assertTrue(runtime.owner.cancelled.is_set())
        self.assertEqual(runtime.owner.deadline, deadline)

    def test_prior_missing_guardian_receipt_retains_runtime_folders(self):
        runtime = Paneless.__new__(Paneless)
        runtime.owner = OwnedProcesses(diagnostics=self.run / "guardians")
        runtime.state = self.run / "state"
        runtime.probe, runtime.short = self.run / "probe", self.run / "short"
        runtime.probe.mkdir()
        runtime.short.mkdir()
        runtime.workspaces, runtime.credential_roots = set(), set()
        runtime.servers, runtime.started = [], False
        runtime.owner.run([sys.executable, "-c", "pass"], env=dict(os.environ), seconds=3)
        (self.run / "guardians/1.json").unlink()
        result = runtime.close()
        self.assertFalse(result["confirmed"])
        self.assertFalse(result["processes_confirmed"])
        self.assertIn("guardian_cleanup_receipt_missing", result["failures"])
        self.assertTrue(runtime.probe.exists())
        self.assertTrue(runtime.short.exists())

    def test_state_lives_only_in_the_owned_private_short_root(self):
        short = self.root / "short"
        short.mkdir(mode=0o700)
        home, state = self.run / "home", short / "state"
        validate_isolation(self.run, home, state, self.home, short)
        cases = [
            (self.home, state, short),
            (self.root / "elsewhere", state, short),
            (home, self.run / "state", short),
            (home, Path("relative-state"), short),
        ]
        for case_home, case_state, case_short in cases:
            with self.subTest(home=str(case_home), state=str(case_state)):
                with self.assertRaises(ProtectionError):
                    validate_isolation(self.run, case_home, case_state, self.home, case_short)
        if os.name != "nt":
            state.symlink_to(self.home, target_is_directory=True)
            with self.assertRaises(ProtectionError):
                validate_isolation(self.run, home, state, self.home, short)
            state.unlink()
            short.chmod(0o755)
            with self.assertRaises(ProtectionError):
                validate_isolation(self.run, home, state, self.home, short)


class PrivateHomeLinks(unittest.TestCase):
    """The home a test Hide runs in reaches none of the operator's folders."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="aclp-")
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name).resolve()
        self.operator = root / "operator"
        for folder in (".claude/projects/-work", ".codex/sessions/2026", ".pi/agent/sessions", KEYCHAINS):
            (self.operator / folder).mkdir(parents=True)
        (self.operator / ".claude/projects/-work/a.jsonl").write_text("private")
        checkout, run = root / "checkout", root / "run"
        private_directory(run)
        for name in ("hided", "hide"):
            program = checkout / "target/debug" / exe(name)
            program.parent.mkdir(parents=True, exist_ok=True)
            program.write_bytes(b"")
            program.chmod(0o700)
        self.runtime = Paneless(checkout, run, self.operator, Mock())
        self.addCleanup(remove_tree, self.runtime.short)
        self.home = self.runtime.home
        # The first thing a start runs; a refused start never reaches it.
        self.runtime.shell = Mock()
        self.runtime.shell.ready.side_effect = Started

    def link(self, name, target):
        path = self.home / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.symlink_to(target, target_is_directory=target.is_dir())
        return path

    def test_a_home_made_beside_a_used_operator_home_holds_no_link(self):
        self.assertEqual([path for path in self.home.rglob("*") if path.is_symlink()], [])
        with self.assertRaises(Started):
            self.runtime.start()

    def test_a_link_out_of_the_home_stops_the_start_and_is_named(self):
        for name, target in ((".claude/projects", ".claude/projects"), (".codex/sessions", ".codex/sessions"),
                             (".pi/agent/sessions", ".pi/agent/sessions"), (".gemini", ".claude"),
                             (".codex/history.jsonl", ".claude/projects/-work/a.jsonl"),
                             (".grok/sessions", ".grok/not-there"), (KEYCHAINS, ".claude")):
            with self.subTest(name=name, target=target):
                path = self.link(name, self.operator / target)
                with self.assertRaises(ProtectionError) as refused:
                    self.runtime.start()
                self.assertEqual(str(refused.exception), "private_home_link_leaves_home: " + name)
                self.assertEqual(refused.exception.path, str(path))
                self.runtime.shell.ready.assert_not_called()
                path.unlink()

    def test_the_keychain_login_a_program_and_a_link_inside_the_home_still_start(self):
        (self.home / "projects").mkdir()
        self.link("projects/CLAUDE.md", self.home / "projects/AGENTS.md")
        self.link(KEYCHAINS, self.operator / KEYCHAINS)
        self.link(".codex/tmp/arg0/apply_patch", Path(sys.executable))
        with self.assertRaises(Started):
            self.runtime.start()


@unittest.skipUnless(sys.platform == "darwin" or sys.platform.startswith("linux"),
                     "process guardian supports macOS and Linux")
def charged(pid, flavor, pointer):
    """libproc's `proc_pid_rusage` for a process that holds one byte."""
    ctypes.cast(pointer, ctypes.POINTER(RusageV2)).contents.phys_footprint = 1
    return 0


class ProcessProtection(unittest.TestCase):
    def test_a_run_waits_for_another_that_is_taking_its_place_in_the_registry(self):
        import fcntl
        asked = threading.Event()
        with open(owner_registry() / ".lock", "a") as other, OwnedProcesses() as owner:
            fcntl.flock(other, fcntl.LOCK_EX)
            sleep = time.sleep

            def let_go(seconds):
                # The other run lets go only once this one has found it there.
                asked.set()
                fcntl.flock(other, fcntl.LOCK_UN)
                sleep(seconds)

            with patch("agent_live_check.processes.time.sleep", side_effect=let_go):
                self.assertEqual(owner.run([sys.executable, "-c", "print(7)"], env=dict(os.environ)), (0, "7\n", ""))
        self.assertTrue(asked.is_set())

    @unittest.skipUnless(sys.platform == "darwin", "Darwin unreaped getpgid boundary")
    def test_fast_completed_child_keeps_cleanup_and_successful_exit(self):
        # Gate Popen's return on a real unreaped zombie. Darwin getpgid then
        # returns ESRCH, while libproc still proves the reserved owned group.
        with tempfile.TemporaryDirectory() as name:
            receipt = Path(name) / "receipt.json"
            program = ("import os,sys,time,subprocess; from pathlib import Path\n"
                       "from agent_live_check import processes as p\n"
                       "original=subprocess.Popen\n"
                       "def completed(*args,**kwargs):\n"
                       " child=original(*args,**kwargs)\n"
                       " end=time.monotonic()+2\n"
                       " while True:\n"
                       "  table=p.snapshot(child.pid); p.require_complete(table)\n"
                       "  root=table.get(child.pid)\n"
                       "  if root and root.zombie: break\n"
                       "  if time.monotonic()>=end: raise RuntimeError('zombie_barrier_unavailable')\n"
                       "  time.sleep(.01)\n"
                       " try: os.getpgid(child.pid)\n"
                       " except ProcessLookupError: pass\n"
                       " else: raise RuntimeError('ESRCH_boundary_not_observed')\n"
                       " return child\n"
                       "subprocess.Popen=completed\n"
                       "reader,writer=os.pipe()\n"
                       f"code=p.guard(reader,[sys.executable,'-c','pass'],{str(receipt)!r},"
                       "os.environ['HIDE_LIVE_CHECK_OWNER'].split(':')[0],time.monotonic()+10)\n"
                       "os.close(writer)\nraise SystemExit(code)\n")
            with OwnedProcesses() as owner:
                code, _, error = owner.run([sys.executable, "-c", program],
                    env={**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parents[1])}, check=False)
            self.assertEqual(code, 0, error)
            self.assertTrue(json.loads(receipt.read_text())["confirmed"])

    def test_expired_prelaunch_work_never_starts_a_child_or_owes_a_receipt(self):
        # The last case waits the whole command cap; a longer wait is refused before any of this.
        for phase, seconds, delay in (("receipt", .1, 2), ("environment", .1, 2), ("environment", 15, 16)):
            with self.subTest(phase=phase, seconds=seconds), tempfile.TemporaryDirectory() as name:
                clock = [100.0]
                owner = OwnedProcesses(diagnostics=Path(name) / "diagnostics")
                owner.deadline = 500
                owner.family = "f" * 64  # No registry mutation in this admission fixture.
                if phase == "receipt":
                    old = Mock()
                    old.poll.return_value = 0
                    owner.children[old] = None
                    def retire(child):
                        owner.children.pop(child)
                        clock[0] += delay
                    owner.end = retire
                class SlowEnvironment(dict):
                    def items(self):
                        if phase == "environment":
                            clock[0] += delay
                        return super().items()
                with patch("agent_live_check.processes.time.monotonic", lambda: clock[0]), \
                        patch("agent_live_check.processes.os.pipe", wraps=os.pipe) as pipe, \
                        patch("agent_live_check.processes.os.close", wraps=os.close) as close, \
                        patch("agent_live_check.processes.subprocess.Popen") as launch:
                    with self.assertRaisesRegex(ProcessError, "command_timeout"):
                        owner.run(["fixture-no-execution"], env=SlowEnvironment(), seconds=seconds)
                    launch.assert_not_called()
                    self.assertEqual(close.call_count, 2 * pipe.call_count)
                self.assertEqual(owner.children, {})
                self.assertEqual(owner.sequence, 0)
                self.assertEqual(list(owner.diagnostics.iterdir()), [])

    def test_guardian_refuses_expired_actual_child_admission_with_empty_cleanup_receipt(self):
        with tempfile.TemporaryDirectory() as name:
            diagnostic = Path(name) / "receipt.json"
            clock = [100.0]
            table = ProcessTable()
            table[123] = Process(123, 0, 123, 1, 0, False, os.getuid())
            def initial():
                clock[0] += 2
                return table
            with patch("agent_live_check.processes.time.monotonic", lambda: clock[0]), \
                    patch("agent_live_check.processes.snapshot", initial), \
                    patch("agent_live_check.processes.os.getpid", return_value=123), \
                    patch("agent_live_check.processes.signal.signal"), \
                    patch("agent_live_check.processes.threading.Thread.start"), \
                    patch("agent_live_check.processes.ctypes.CDLL") as libc, \
                    patch("agent_live_check.processes.issued_family", return_value=True), \
                    patch("agent_live_check.processes.subprocess.Popen") as launch, \
                    patch("sys.stderr", io.StringIO()) as output:
                libc.return_value.prctl.return_value = 0
                self.assertEqual(guard(-1, ["fixture-never-executed"], str(diagnostic), "f" * 64, 100.1), 124)
                launch.assert_not_called()
                self.assertIn("guardian_launch_timeout", output.getvalue())
            receipt = json.loads(diagnostic.read_text())
            self.assertTrue(receipt["confirmed"])
            self.assertTrue(receipt["launch_timed_out"])

    def test_rss_samples_bound_consecutive_misses_by_live_identity(self):
        # Letter 2709 supplies the oracle: two misses may recover, the third
        # consecutive miss of the same live birth fails. Pure policy input
        # avoids mocking supervision; full5 covers its real guardian callers.
        def subject(pid=123, birth=10, rss=-1, zombie=False):
            return Process(pid, 2, 123, birth, rss, zombie, os.getuid())

        samples = RssSamples()
        for count in (1, 2):
            result = samples.measure({123: subject(), 124: subject(pid=124, rss=17)})
            self.assertEqual(result["rss_bytes"], 17)
            self.assertFalse(result["rss_complete"])
            self.assertEqual(result["rss_samples_missed"], count)
        result = samples.measure({123: subject(rss=23)})
        self.assertEqual(result["rss_bytes"], 23)
        self.assertTrue(result["rss_complete"])
        for _ in range(2):
            samples.measure({123: subject()})
        with self.assertRaisesRegex(ProcessError, "rss_samples_unavailable"):
            samples.measure({123: subject()})
        self.assertEqual(samples.summary(), {"missed": 5, "max_consecutive_misses": 3,
                                             "consecutive_miss_limit": 3})

        for ending in ("disappeared", "zombie", "replaced"):
            with self.subTest(ending=ending):
                samples = RssSamples()
                for _ in range(2):
                    samples.measure({123: subject()})
                if ending == "disappeared":
                    self.assertTrue(samples.measure({})["rss_complete"])
                elif ending == "zombie":
                    self.assertTrue(samples.measure({123: subject(zombie=True)})["rss_complete"])
                else:
                    samples.measure({123: subject(birth=11)})
                # Neither disappearance, a zombie nor another birth carries
                # the previous live identity's consecutive-miss streak.
                samples.measure({123: subject(birth=11 if ending == "replaced" else 10)})

    def test_a_crossed_memory_cap_names_the_live_processes_holding_the_most(self):
        def subject(pid, rss, name, zombie=False):
            return Process(pid, 2, 123, 10, rss, zombie, os.getuid(), name=name)
        table = {pid: subject(pid, rss, name, zombie) for pid, rss, name, zombie in (
            (1, 900, "omp", False), (2, 0, "claude", True), (3, -1, "zsh", False), (4, 700, "omp", False),
            (5, 50, "herdr", False), (6, 60, "zsh", False))}
        self.assertEqual(largest(table, count=3), [{"executable": "omp", "rss_bytes": 900},
                                                   {"executable": "omp", "rss_bytes": 700},
                                                   {"executable": "zsh", "rss_bytes": 60}])

    def test_failed_rss_read_distinguishes_exit_from_live_measurement_failure(self):
        # The sampler retains unknown live RSS for the bounded miss policy;
        # identity failure remains strict. Inject only libproc's read boundary.
        import errno
        for outcome in ("gone", "zombie", "replacement_owned", "replacement_outside",
                        "replacement_host", "live", "unreadable", "uid_changed"):
            with self.subTest(outcome=outcome):
                library = Mock()
                pid = os.getpid() if outcome == "replacement_host" else 24680
                bsd_reads = 0

                def list_group(group, pids, size):
                    pids[0] = pid
                    return 1

                def read_process(subject, flavor, argument, pointer, size):
                    nonlocal bsd_reads
                    if flavor == 13:
                        # The refused refresh asks who runs it now: still us.
                        short = ctypes.cast(pointer, ctypes.POINTER(ShortBsdInfo)).contents
                        short.uid, short.ruid, short.pgid = os.getuid(), os.getuid(), pid
                        return ctypes.sizeof(ShortBsdInfo)
                    self.assertEqual(flavor, 3)
                    bsd_reads += 1
                    if bsd_reads > 1 and outcome in ("gone", "unreadable"):
                        ctypes.set_errno(errno.ESRCH if outcome == "gone" else errno.EPERM)
                        return 0
                    info = ctypes.cast(pointer, ctypes.POINTER(BsdInfo)).contents
                    info.pid, info.ppid, info.pgid, info.uid = pid, 2, pid, os.getuid()
                    info.sec, info.usec, info.flags = 100, 2, 0x10
                    info.status = 5 if bsd_reads > 1 and outcome == "zombie" else 1
                    if bsd_reads > 1 and outcome.startswith("replacement_"):
                        info.sec = 101
                        if outcome != "replacement_owned":
                            info.pgid = pid + 1
                    if bsd_reads > 1 and outcome == "uid_changed":
                        info.uid += 1
                    return ctypes.sizeof(BsdInfo)

                library.proc_listpgrppids.side_effect = list_group
                library.proc_listallpids.side_effect = lambda pids, size: list_group(None, pids, size)
                library.proc_pidinfo.side_effect = read_process
                library.proc_pid_rusage.return_value = -1
                with patch("agent_live_check.process_table.sys.platform", "darwin"), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                    table = snapshot(None if outcome == "replacement_host" else pid)
                self.assertEqual(bsd_reads, 2)
                self.assertEqual(library.proc_pidinfo.call_count, 3 if outcome == "unreadable" else 2)
                if outcome in ("gone", "replacement_outside"):
                    self.assertNotIn(pid, table)
                    self.assertEqual(table.vanished, [pid])
                    require_complete(table)
                elif outcome in ("unreadable", "uid_changed"):
                    with self.assertRaisesRegex(RuntimeError, "subjects_unavailable"):
                        require_complete(table)
                else:
                    self.assertEqual(table[pid].rss, -1)
                    self.assertEqual(table[pid].zombie, outcome == "zombie")
                    replaced = outcome.startswith("replacement_")
                    self.assertEqual(table[pid].birth, 101_000_002 if replaced else 100_000_002)
                    self.assertEqual(table.vanished, [])
                    if replaced:
                        self.assertEqual(table[pid].group, pid if outcome == "replacement_owned" else pid + 1)
                        old = Process(pid, 2, pid, 100_000_002, 0, False, os.getuid())
                        self.assertNotIn(pid, descendants(table, pid + 100, known={pid: old}))

    def test_a_memory_cap_ends_the_process_holding_the_most_and_the_child_only_for_its_own(self):
        # The journey's daemon starts each agent in a session of its own, as
        # a pane holder does: an agent past the cap ends alone and the daemon
        # the next agents are measured on goes on (with-hide/hide#3514).
        cap = 256 * 1024 * 1024
        agent = f"held = b'x' * {2 * cap}; import time; time.sleep(30)"
        daemon = ("import subprocess, sys, time\n"
                  f"agent = subprocess.Popen([sys.executable, '-c', {agent!r}], start_new_session=True)\n"
                  "end = time.monotonic() + 8\n"
                  "while agent.poll() is None and time.monotonic() < end:\n"
                  "    time.sleep(0.05)\n"
                  "print(agent.returncode)\n")
        with OwnedProcesses(limits=Limits(rss_bytes=cap)) as owner:
            code, output, stderr = owner.run([sys.executable, "-c", daemon], env=dict(os.environ), check=False,
                                             seconds=12)
        self.assertEqual((code, output.strip()), (0, str(-signal.SIGKILL)), stderr)
        reason = next(line for line in stderr.splitlines() if line.startswith("guardian_ended:"))
        measured = json.loads(reason.split(":", 2)[2])
        self.assertEqual(reason.split(":", 2)[1], "owned_processes_over_budget")
        # The tree passed the cap; the process holding the most ended, which
        # may be while it still allocates, before it holds the cap alone.
        self.assertGreater(measured["rss_bytes"], cap)
        self.assertEqual(measured["ended"], measured["largest"][0])
        # Its own memory is the child's, and ends it as before.
        with OwnedProcesses(limits=Limits(rss_bytes=cap)) as owner:
            with self.assertRaisesRegex(ProcessError, r'owned_processes_over_budget:\{"descendants":1,'):
                owner.run([sys.executable, "-c", agent], env=dict(os.environ), check=False, seconds=12)

    @unittest.skipUnless(sys.platform == "darwin", "macOS keeps freed pages in the resident size")
    def test_memory_a_process_freed_does_not_cross_the_cap(self):
        # Codex parses its 109 MB plugin catalog and frees it: the pages stay
        # resident and macOS charges them to nobody (with-hide/hide#4298).
        # Eight 64 MiB blocks, each written then given back (MADV_FREE_REUSABLE).
        cap, block = 256 * 1024 * 1024, 64 * 1024 * 1024
        program = ("import ctypes, mmap, os, sys, time\n"
                   "sys.path.insert(0, sys.argv[1])\n"
                   "from agent_live_check.process_table import RusageV2\n"
                   "libc, held = ctypes.CDLL(None), []\n"
                   "for _ in range(8):\n"
                   f"    held.append(mmap.mmap(-1, {block}))\n"
                   "    start = ctypes.c_void_p(ctypes.addressof(ctypes.c_char.from_buffer(held[-1])))\n"
                   f"    ctypes.memset(start, 1, {block})\n"
                   f"    assert libc.madvise(start, ctypes.c_size_t({block}), 7) == 0\n"
                   "time.sleep(1)\n"
                   "usage = RusageV2()\n"
                   "assert libc.proc_pid_rusage(os.getpid(), 2, ctypes.byref(usage)) == 0\n"
                   "print(usage.resident)\n")
        with OwnedProcesses(limits=Limits(rss_bytes=cap)) as owner:
            code, output, stderr = owner.run([sys.executable, "-c", program, str(Path(__file__).resolve().parents[1])],
                                             env=dict(os.environ), check=False, seconds=12)
        self.assertEqual(code, 0, stderr)
        self.assertGreater(int(output), cap)

    def test_an_owners_own_limits_reach_its_guardian(self):
        # A build owner allows more than an agent's; the guardian of each
        # child enforces its owner's limits, not the defaults.
        program = ("import subprocess, sys, time\n"
                   "for _ in range(4):\n"
                   "    subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])\n"
                   "time.sleep(30)\n")
        with OwnedProcesses(limits=Limits(descendants=2)) as owner:
            with self.assertRaisesRegex(ProcessError, r'owned_processes_over_budget:\{"descendants":'):
                owner.run([sys.executable, "-c", program], env=dict(os.environ), check=False, seconds=10)

    def test_a_child_that_execs_a_set_user_id_program_mid_read_is_foreign(self):
        # A host-wide sample reads a same-UID child, which then execs a
        # set-user-ID program such as ps before its memory is read: the
        # refreshed read is refused like any foreign process's. Inject only
        # libproc's read boundary.
        import errno
        own, child = os.getpid(), 24680
        for owner, expected in ((0, "foreign"), (os.getuid(), "unavailable")):
            with self.subTest(owner=owner):
                library = Mock()
                child_reads = 0

                def list_all(pids, size):
                    pids[0], pids[1] = own, child
                    return 2

                def read_process(subject, flavor, argument, pointer, size):
                    nonlocal child_reads
                    if flavor == 13:
                        short = ctypes.cast(pointer, ctypes.POINTER(ShortBsdInfo)).contents
                        short.pid, short.uid = subject, owner
                        return ctypes.sizeof(ShortBsdInfo)
                    if subject == child:
                        child_reads += 1
                        if child_reads > 1:
                            ctypes.set_errno(errno.EPERM)
                            return 0
                    info = ctypes.cast(pointer, ctypes.POINTER(BsdInfo)).contents
                    info.pid, info.ppid, info.pgid, info.uid = subject, 1, subject, os.getuid()
                    info.sec, info.usec, info.flags, info.status = 100, 2, 0x10, 1
                    return ctypes.sizeof(BsdInfo)

                library.proc_listallpids.side_effect = list_all
                library.proc_pidinfo.side_effect = read_process
                library.proc_pid_rusage.side_effect = lambda subject, flavor, pointer: (
                    -1 if subject == child else charged(subject, flavor, pointer))
                with patch("agent_live_check.process_table.sys.platform", "darwin"), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                    table = snapshot()
                self.assertIn(own, table)
                self.assertNotIn(child, table)
                if expected == "foreign":
                    self.assertEqual(table.foreign_uid_pids, {child})
                    require_complete(table)
                else:
                    with self.assertRaisesRegex(RuntimeError, "subjects_unavailable"):
                        require_complete(table)

    def test_a_group_member_running_a_set_user_id_program_is_not_a_missing_subject(self):
        # Claude Code runs ps in its own group: the guardian's group sample
        # cannot read it fully, yet it is the group's own member with our
        # real UID. Anything else unreadable in the group stays a failure.
        import errno
        group, member = 24680, 24681
        for name, ruid, pgid, expected in (("set-user-ID member", os.getuid(), group, "excluded"),
                                           ("another user's process", os.getuid() + 1, group, "unavailable"),
                                           ("another group", os.getuid(), group + 7, "unavailable")):
            with self.subTest(name):
                library = Mock()

                def list_group(asked, pids, size):
                    pids[0], pids[1] = group, member
                    return 2

                def read_process(subject, flavor, argument, pointer, size):
                    if flavor == 13:
                        short = ctypes.cast(pointer, ctypes.POINTER(ShortBsdInfo)).contents
                        short.pid, short.uid, short.ruid, short.pgid = subject, 0, ruid, pgid
                        return ctypes.sizeof(ShortBsdInfo)
                    if subject == member:
                        ctypes.set_errno(errno.EPERM)
                        return 0
                    info = ctypes.cast(pointer, ctypes.POINTER(BsdInfo)).contents
                    info.pid, info.ppid, info.pgid, info.uid = subject, 1, group, os.getuid()
                    info.sec, info.usec, info.flags, info.status = 100, 2, 0x10, 1
                    return ctypes.sizeof(BsdInfo)

                library.proc_listpgrppids.side_effect = list_group
                library.proc_pidinfo.side_effect = read_process
                library.proc_pid_rusage.side_effect = charged
                with patch("agent_live_check.process_table.sys.platform", "darwin"), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                    table = snapshot(group)
                self.assertEqual(list(table), [group])
                if expected == "excluded":
                    self.assertEqual(table.foreign_uid_pids, {member})
                    self.assertEqual(table.unmeasured, {member})
                    require_complete(table)
                else:
                    with self.assertRaisesRegex(RuntimeError, "subjects_unavailable"):
                        require_complete(table)

    def test_a_set_user_id_member_keeps_its_group_signalled_after_the_root_ends(self):
        # The root is a zombie awaiting its reap and the only other member
        # runs a set-user-ID program, so the sample measures no live member.
        # That member is still ours: the group's end has to reach it.
        import errno
        group, member = 24680, 24681
        for member_status, signalled in ((1, True), (5, False)):
            with self.subTest(member="zombie" if member_status == 5 else "running"):
                library = Mock()

                def list_group(asked, pids, size):
                    pids[0], pids[1] = group, member
                    return 2

                def read_process(subject, flavor, argument, pointer, size):
                    if flavor == 13:
                        short = ctypes.cast(pointer, ctypes.POINTER(ShortBsdInfo)).contents
                        short.pid, short.uid, short.ruid, short.pgid = subject, 0, os.getuid(), group
                        short.status = member_status
                        return ctypes.sizeof(ShortBsdInfo)
                    if subject == member:
                        ctypes.set_errno(errno.EPERM)
                        return 0
                    info = ctypes.cast(pointer, ctypes.POINTER(BsdInfo)).contents
                    info.pid, info.ppid, info.pgid, info.uid = subject, 1, group, os.getuid()
                    info.sec, info.usec, info.flags, info.status = 100, 2, 0x10, 5
                    return ctypes.sizeof(BsdInfo)

                library.proc_listpgrppids.side_effect = list_group
                library.proc_pidinfo.side_effect = read_process
                library.proc_pid_rusage.side_effect = charged
                sent = []
                with patch("agent_live_check.process_table.sys.platform", "darwin"), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library), \
                        patch("agent_live_check.processes.os.killpg",
                              side_effect=lambda pgid, signum: sent.append((pgid, signum))):
                    self.assertEqual(group_state(snapshot(group)),
                                     ProcessState.LIVE if signalled else ProcessState.ZOMBIE)
                    signal_reserved_group(group, signal.SIGKILL)
                self.assertEqual(sent, [(group, signal.SIGKILL)] if signalled else [])

    def test_an_observed_member_or_leader_that_changes_uid_stays_owned_by_its_group(self):
        # Script libproc's owner transition between samples, with no sleep or
        # privilege change on the host. A retained birth must not turn this
        # normal exec into an identity failure or an individual PID signal.
        own, group = os.getpid(), 24680
        for member, status in ((24681, 1), (24681, 5), (group, 1), (group, 5)):
            with self.subTest(member=member, status=status):
                library = Mock()
                changed = False

                def list_all(pids, size):
                    pids[0], pids[1], pids[2] = own, group, member
                    return 3

                def list_group(asked, pids, size):
                    pids[0], pids[1] = group, member
                    return 2

                def read_process(subject, flavor, argument, pointer, size):
                    if flavor == 13:
                        short = ctypes.cast(pointer, ctypes.POINTER(ShortBsdInfo)).contents
                        short.pid, short.uid, short.ruid, short.pgid = subject, 0, os.getuid(), group
                        short.status = status
                        return size
                    if changed and subject == member:
                        ctypes.set_errno(errno.EPERM)
                        return 0
                    info = ctypes.cast(pointer, ctypes.POINTER(BsdInfo)).contents
                    info.pid, info.ppid, info.pgid, info.uid = subject, group, group, os.getuid()
                    info.sec, info.usec, info.flags, info.status = 100, 2, 0x10, 1
                    return size

                library.proc_listallpids.side_effect = list_all
                library.proc_listpgrppids.side_effect = list_group
                library.proc_pidinfo.side_effect = read_process
                library.proc_pid_rusage.side_effect = charged
                with patch("agent_live_check.process_table.sys.platform", "darwin"), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                    observed = snapshot(group)
                    self.assertIn(member, observed)
                    # Exec lands after the group sample and before the host
                    # sample, the ordering the old retained-birth check lost.
                    current = snapshot(group)
                    changed = True
                    host = snapshot()
                    retained = retain_owned(current, host, observed, group)
                    # Once the leader is reaped there is no reserved group
                    # authority with which to adopt an unreadable PID.
                    with self.assertRaisesRegex(RuntimeError, "owned_process_identity_unavailable"):
                        retain_owned(ProcessTable(), host, observed, None)
                    self.assertNotIn(member, retained)
                    self.assertNotIn(member, current)
                    self.assertEqual(current.unmeasured, {member} if status == 1 else set())
                    # The leader and any child use the same membership rule,
                    # including the transition to an unreaped zombie.
                    expected = ProcessState.LIVE if status == 1 else ProcessState.ZOMBIE
                    self.assertEqual(owned_group_member_state(current, member, group), expected)
                    self.assertEqual(owned_group_member_state(snapshot(group), member, group), expected)

    @unittest.skipUnless(sys.platform == "darwin", "Darwin effective-UID read boundary")
    def test_an_unmeasured_leader_finishes_without_a_guardian_failure(self):
        with tempfile.TemporaryDirectory() as name:
            ready, receipt = Path(name) / "ready", Path(name) / "receipt.json"
            child_program = ("import signal,sys,time; from pathlib import Path; "
                             "signal.signal(signal.SIGTERM,lambda *args: sys.exit(0)); "
                             f"Path({str(ready)!r}).touch(); time.sleep(30)")
            program = f"""
import os, subprocess, sys, time
from pathlib import Path
from agent_live_check import processes as p, process_table as pt
original_spawn, original_snapshot, original_wait = subprocess.Popen, p.snapshot, p.ExitWatch.wait
child, changed = None, False
def started(*args, **kwargs):
    global child
    child = original_spawn(*args, **kwargs)
    end = time.monotonic() + 10
    while not Path({str(ready)!r}).exists():
        if time.monotonic() >= end: raise RuntimeError('fixture_never_ready')
        time.sleep(.01)
    return child
def sampled(group=None):
    global changed
    table = original_snapshot(group)
    if child and child.pid in table:
        if changed:
            process = table.pop(child.pid)
            table.foreign_uid_pids.add(child.pid)
            if group is not None and not process.zombie:
                table.unmeasured.add(child.pid)
        elif group is not None:
            changed = True
    return table
def finish_after_observation(self, seconds, cancelled):
    child.terminate()
    return original_wait(self, seconds, cancelled)
subprocess.Popen = started
p.snapshot = pt.snapshot = sampled
p.ExitWatch.wait = finish_after_observation
reader, writer = os.pipe()
try:
    code = p.guard(reader, [sys.executable, '-c', {child_program!r}], {str(receipt)!r},
                   os.environ['HIDE_LIVE_CHECK_OWNER'].split(':')[0], time.monotonic() + 20)
finally:
    os.close(writer)
raise SystemExit(code)
"""
            with OwnedProcesses() as owner:
                code, _, error = owner.run([sys.executable, "-c", program],
                    env={**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parents[1])}, check=False)
            self.assertEqual(code, 0, error)
            self.assertTrue(json.loads(receipt.read_text())["confirmed"])

    def test_unavailable_controller_ancestry_refuses_prelaunch_exclusion(self):
        table = ProcessTable()
        table[100] = Process(100, 200, 100, 10, 0, False, os.getuid())
        table.unavailable.append({"pid": 200, "errno": 13})
        with self.assertRaisesRegex(ProcessError, "control_plane_ancestry_unavailable"):
            control_plane(table, 100)
        table[200] = Process(200, 1, 200, 20, 0, False, os.getuid())
        table[1] = Process(1, 0, 1, 1, 0, False, os.getuid())
        self.assertEqual(control_plane(table, 100), {100: 10, 200: 20, 1: 1})
        del table[1]
        with self.assertRaisesRegex(ProcessError, "control_plane_ancestry_unavailable"):
            control_plane(table, 100)
        table.foreign_uid_pids.add(1)
        self.assertEqual(control_plane(table, 100), {100: 10, 200: 20})

    def test_missing_or_unconfirmed_receipt_cannot_confirm_cleanup(self):
        for missing in (True, False):
            with self.subTest(missing=missing), tempfile.TemporaryDirectory(prefix="agent-receipt-") as name:
                with OwnedProcesses(diagnostics=Path(name) / "diagnostics") as owner:
                    child = owner.spawn([sys.executable, "-c", "pass"], env=dict(os.environ),
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    self.assertEqual(child.wait(timeout=5), 0)
                    receipt = Path(name) / "diagnostics/1.json"
                    if missing:
                        receipt.unlink()
                    else:
                        receipt.write_text('{"confirmed":false}')
                    with self.assertRaisesRegex(ProcessError, "guardian_cleanup_receipt"):
                        owner.end(child)

    @unittest.skipUnless(sys.platform == "darwin" and Path("/usr/bin/top").exists()
                         and Path("/usr/bin/top").stat().st_mode & 0o4000, "needs macOS's set-user-ID top")
    def test_a_set_user_id_program_left_in_the_group_is_ended_with_it(self):
        # The command starts top, which macOS runs set-user-ID, in its own
        # group and exits: the guardian's sample cannot read top, and the
        # root is a zombie it reserves. The group's end still has to reach it.
        with tempfile.TemporaryDirectory(prefix="agent-setuid-") as name:
            receipt = Path(name) / "top"
            program = ("import subprocess, sys\n"
                       "top = subprocess.Popen(['/usr/bin/top', '-l', '0', '-s', '1'],\n"
                       "                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n"
                       "open(sys.argv[1], 'w').write(str(top.pid))\n")
            def end_top():
                # A failed guardian must not leave the fixture's top behind.
                with contextlib.suppress(FileNotFoundError, ValueError, ProcessLookupError):
                    os.kill(int(receipt.read_text()), signal.SIGKILL)

            self.addCleanup(end_top)
            with OwnedProcesses() as owner:
                owner.run([sys.executable, "-c", program, str(receipt)], env=dict(os.environ), seconds=10)
            top = int(receipt.read_text())
            end = time.monotonic() + 5
            while True:
                try:
                    os.kill(top, 0)
                except ProcessLookupError:
                    break
                self.assertLess(time.monotonic(), end, "top outlived its group's end")
                time.sleep(0.05)

    def test_diagnostic_write_error_is_guardian_failure(self):
        with tempfile.TemporaryDirectory(prefix="agent-diagnostic-") as name:
            with OwnedProcesses(diagnostics=Path(name) / "diagnostics") as owner:
                (Path(name) / "diagnostics/1.json").write_text("occupied")
                with self.assertRaisesRegex(ProcessSafetyError, "guardian_cleanup_or_resource_failure"):
                    owner.run([sys.executable, "-c", "pass"], env=dict(os.environ), check=False)

    @unittest.skipUnless(sys.platform == "darwin", "XNU excludes zombies from killpg's target count")
    def test_reserved_zombie_group_finishes_after_permission_refusal(self):
        # B8 requires final absence, not an unnecessary signal to a zombie.
        # The child holds its own unreaped leader so the PGID cannot be reused.
        program = '''import os,signal,time
from agent_live_check.process_table import snapshot
from agent_live_check.processes import signal_reserved_group
reader,writer=os.pipe()
pid=os.fork()
if pid==0:
 os.close(reader);os.setsid();os.write(writer,b"1");os.close(writer);os._exit(0)
os.close(writer)
try:
 assert os.read(reader,1)==b"1"
 os.close(reader)
 deadline=time.monotonic()+2
 while True:
  table=snapshot(pid)
  if pid in table and table[pid].zombie:break
  if time.monotonic()>=deadline:raise RuntimeError("zombie_not_observed")
  time.sleep(.01)
 signal_reserved_group(pid,signal.SIGKILL)
finally:
 os.waitpid(pid,0)
try:os.killpg(pid,0)
except ProcessLookupError:print("group_absent_after_reap")
else:raise RuntimeError("group_survived_reap")
'''
        env = {**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parents[1])}
        with OwnedProcesses() as owner:
            code, output, error = owner.run([sys.executable, "-c", program], env=env, seconds=10, check=False)
        self.assertEqual((code, output.strip()), (0, "group_absent_after_reap"), error)

    @unittest.skipUnless(sys.platform == "darwin", "Darwin libproc boundary")
    def test_permission_refusal_requires_complete_terminal_group(self):
        # The kernel boundary may change after killpg. Live or unreadable
        # membership cannot turn EPERM into a completed signal obligation.
        for outcome in ("live", "unavailable", "zombie", "empty"):
            with self.subTest(outcome=outcome):
                library = Mock()
                group_reads = 0
                def list_group(group, pids, size):
                    nonlocal group_reads
                    group_reads += 1
                    if group_reads > 1 and outcome == "empty":
                        return 0
                    pids[0] = 123
                    return 1
                def read_info(pid, flavor, arg, buffer, size):
                    if group_reads > 1 and outcome == "unavailable":
                        ctypes.set_errno(errno.EPERM)
                        return 0
                    if flavor == 3:
                        value = ctypes.cast(buffer, ctypes.POINTER(BsdInfo)).contents
                        value.pid, value.pgid, value.uid = 123, 123, os.getuid()
                        value.sec, value.status = 10, 5 if group_reads > 1 and outcome == "zombie" else 1
                    return size
                library.proc_listpgrppids.side_effect = list_group
                library.proc_pidinfo.side_effect = read_info
                output = io.StringIO()
                with patch.object(os, "killpg", side_effect=PermissionError(errno.EPERM, "denied")), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library), \
                        patch.object(sys, "stderr", output):
                    if outcome in ("live", "unavailable"):
                        with self.assertRaisesRegex(ProcessError, '"errno":1'):
                            signal_reserved_group(123, signal.SIGKILL)
                        self.assertEqual(output.getvalue(), "")
                    else:
                        signal_reserved_group(123, signal.SIGKILL)
                        record = json.loads(output.getvalue().split(":", 1)[1])
                        self.assertEqual(record, {"group": 123, "signal": signal.SIGKILL,
                                                  "errno": errno.EPERM, "refresh": "terminal",
                                                  "zombie_members": int(outcome == "zombie")})

    def test_prior_issued_marker_is_owned_under_a_live_parent_but_fabricated_marker_is_not(self):
        with OwnedProcesses() as previous:
            _, marker, _ = previous.run([sys.executable, "-c", "import os; print(os.environ['HIDE_LIVE_CHECK_OWNER'])"],
                                        env=dict(os.environ))
        for value, owned in (("0" * 64 + ":1:0:" + "0" * 64, False), (marker.strip(), True)):
            with self.subTest(owned=owned):
                fixture = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"],
                                           env={**os.environ, "HIDE_LIVE_CHECK_OWNER": value},
                                           start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                reaper = threading.Thread(target=fixture.wait) if owned else None
                if reaper:
                    reaper.start()
                try:
                    with OwnedProcesses() as owner:
                        owner.run([sys.executable, "-c", "pass"], env=dict(os.environ))
                    if owned:
                        fixture.wait(timeout=2)
                    else:
                        self.assertIsNone(fixture.poll(), "fabricated marker claimed a foreign process")
                finally:
                    if fixture.poll() is None:
                        fixture.kill()
                    fixture.wait(timeout=2)
                    if reaper:
                        reaper.join(timeout=2)
                        self.assertFalse(reaper.is_alive())

    def test_unreadable_foreign_orphan_is_diagnostic_and_not_owned(self):
        orphan = Process(111, 1, 111, 10, 0, False, os.getuid(), name="fixture")
        for platform in ("darwin", "linux"):
            with self.subTest(platform=platform):
                library = Mock()
                library.sysctl.return_value = -1
                unknown = []
                with patch("agent_live_check.process_table.sys.platform", platform), \
                        patch("agent_live_check.process_table.ctypes.CDLL", return_value=library), \
                        patch("agent_live_check.process_table.ctypes.get_errno", return_value=errno.EACCES), \
                        patch.object(Path, "open", side_effect=PermissionError(errno.EACCES, "fixture environ")):
                    self.assertEqual(marked_descendants({111: orphan}, "fixture", unknown=unknown.append), {})
                self.assertEqual(unknown, [orphan])

    def end_ready_group(self, owner, program):
        child = owner.spawn([sys.executable, "-c", program], env=dict(os.environ),
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        try:
            # Cleanup begins only after the fixture installed its handler.
            # The bound detects a broken startup, not a slow host's runtime.
            with selectors.DefaultSelector() as ready:
                ready.register(child.stdout, selectors.EVENT_READ)
                self.assertTrue(ready.select(10), "group fixture never became ready")
                self.assertEqual(child.stdout.readline(), b"ready\n")
            owner.end(child)
        finally:
            child.stdout.close()

    def test_term_ignoring_group_is_killed_without_ending_a_peer(self):
        with tempfile.TemporaryDirectory(prefix="agent-group-") as name:
            receipt = Path(name) / "group"
            program = ("import os,signal,time; from pathlib import Path; "
                       "signal.signal(signal.SIGTERM,signal.SIG_IGN); "
                       f"Path({str(receipt)!r}).write_text(str(os.getpgrp())); "
                       "child=os.fork(); "
                       "os.write(1,b'ready\\n') if child else None; time.sleep(30)")
            with OwnedProcesses() as peer, OwnedProcesses() as owner:
                unrelated = peer.spawn([sys.executable, "-c", "import time; time.sleep(30)"],
                                       env=dict(os.environ), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                self.end_ready_group(owner, program)
                self.assertIsNone(unrelated.poll(), "cleanup ended concurrent work")
                self.assertTrue(receipt.exists(), "group fixture never started")
                with self.assertRaises(ProcessLookupError):
                    os.killpg(int(receipt.read_text()), 0)

    def test_helper_forked_during_term_cannot_survive_group_cleanup(self):
        with tempfile.TemporaryDirectory(prefix="agent-shutdown-") as name:
            receipt = Path(name) / "group"
            program = ("import os,signal,time; from pathlib import Path"
                       "\ndef shutdown(*args):"
                       "\n if os.fork(): raise SystemExit(0)"
                       "\n signal.signal(signal.SIGTERM,signal.SIG_IGN)"
                       "\n time.sleep(30)"
                       "\nsignal.signal(signal.SIGTERM,shutdown)"
                       f"\nPath({str(receipt)!r}).write_text(str(os.getpgrp()))"
                       "\nos.write(1,b'ready\\n')"
                       "\ntime.sleep(30)")
            with OwnedProcesses() as owner:
                self.end_ready_group(owner, program)
            self.assertTrue(receipt.exists(), "shutdown fixture never started")
            with self.assertRaises(ProcessLookupError):
                os.killpg(int(receipt.read_text()), 0)

    def test_linux_procfs_must_name_the_same_namespace_without_hiding_processes(self):
        mount = "1 0 0:5 / /proc rw - proc proc rw\n"
        validate_linux_procfs("NSpid:\t42\n", mount, 42)
        cases = [("NSpid:\t7000\t42\n", mount), ("NSpid:\t42\t42\n", mount),
                 ("Pid:\t42\n", mount), ("NSpid:\t42\nNSpid:\t42\n", mount)]
        for policy in ("1", "2", "4", "noaccess", "invisible", "ptraceable", "unknown"):
            cases.append(("NSpid:\t42\n", mount.replace("- proc proc rw", "- proc proc rw,hidepid=" + policy)))
        cases.extend([("NSpid:\t42\n", mount.replace("- proc", "- tmpfs")),
                      ("NSpid:\t42\n", mount + "2 1 0:6 / /proc/80/stat rw - tmpfs none rw\n")])
        for status, mounts in cases:
            with self.subTest(status=status, mounts=mounts), self.assertRaises(RuntimeError):
                validate_linux_procfs(status, mounts, 42)


    def test_empty_first_argument_cannot_hide_owned_environment_or_prove_a_cropped_negative(self):
        owner = b"HIDE_LIVE_CHECK_OWNER=fixture-run"
        for width in (4, 8):
            orphan = Process(111, 1, 111, 10, 0, False, os.getuid(), pointer_width=width)
            library = Mock()
            data = procargs(owner, b"OTHER=fixture", argv=(b"",), pointer_width=width)
            def query(mib, unused, buffer, size, *rest):
                ctypes.memmove(buffer, data, len(data))
                size._obj.value = len(data)
                return 0
            library.sysctl.side_effect = query
            def read_info(pid, flavor, unused, buffer, size):
                info = buffer._obj
                info.sec, info.usec, info.uid = 0, 10, os.getuid()
                info.flags = 0x10 if width == 8 else 0
                return size
            library.proc_pidinfo.side_effect = read_info
            with self.subTest(pointer_width=width), \
                    patch.object(sys, "platform", "darwin"), \
                    patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                self.assertEqual(marked_descendants({111: orphan}, "fixture-run", 1), {111: orphan})
            # The restricted-target crop can retain OTHER while hiding the
            # later owner entry. A readable prefix cannot exclude ownership.
            cropped = procargs(b"OTHER=fixture", argv=(b"",), pointer_width=width)
            with self.assertRaisesRegex(RuntimeError, "owner_environment_unavailable"):
                procargs_owned(cropped, width, owner)
            malformed = bytearray(data)
            malformed[13] = ord("x")  # The first required path-padding byte.
            with self.assertRaisesRegex(RuntimeError, "owner_environment_unavailable"):
                procargs_owned(malformed, width, owner)


    def test_successful_token_answer_is_rejected_if_exec_changed_pointer_width(self):
        orphan = Process(111, 1, 111, 10, 0, False, os.getuid(), pointer_width=4)
        table = ProcessTable()
        table[111] = orphan
        library = Mock()
        def query(mib, unused, buffer, size, *rest):
            data = procargs(b"OTHER=fixture", pointer_width=4)
            ctypes.memmove(buffer, data, len(data))
            size._obj.value = len(data)
            return 0
        def changed_width(pid, flavor, unused, buffer, size):
            info = buffer._obj
            info.sec, info.usec, info.uid, info.flags = 0, 10, os.getuid(), 0x10
            return size
        library.sysctl.side_effect, library.proc_pidinfo.side_effect = query, changed_width
        unknown = []
        with patch.object(sys, "platform", "darwin"), \
                patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
            self.assertEqual(marked_descendants(table, "fixture-run", 1, unknown=unknown.append), {})
        # Letter 2787: an exec width change rejects stale argv interpretation,
        # but neither proves exit nor transfers established birth ownership.
        self.assertEqual(table.vanished, [])
        self.assertEqual(unknown, [orphan])


    def test_argument_replies_keep_independent_lengths_capacity_and_refusals(self):
        # Each sysctl reply owns only its returned prefix. Earlier PID bytes
        # cannot claim a later process, including after a shorter or denied read.
        marker = b"HIDE_LIVE_CHECK_OWNER=fixture-run"
        subjects = {pid: Process(pid, 1, pid, 10, 0, False, os.getuid())
                    for pid in (111, 112, 113, 114)}
        replies = {111: procargs(b"OTHER=" + b"x" * 8192, marker),
                   112: procargs(b"OTHER=fixture"),
                   113: procargs(b"OTHER=" + b"x" * 16384, marker),
                   114: None}
        library = Mock()

        def query(mib, unused, buffer, size, *rest):
            data = replies[mib[2]]
            if data is None or len(data) > size._obj.value:
                ctypes.set_errno(errno.EPERM if data is None else errno.ENOMEM)
                return -1
            ctypes.memmove(buffer, data, len(data))
            size._obj.value = len(data)
            return 0

        def read_info(pid, flavor, unused, buffer, size):
            info = buffer._obj
            info.sec, info.usec, info.uid, info.flags = 0, 10, os.getuid(), 0x10
            return size

        library.sysctl.side_effect, library.proc_pidinfo.side_effect = query, read_info
        unknown = []
        with patch.object(sys, "platform", "darwin"), \
                patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
            actual = marked_descendants(subjects, "fixture-run", 1, unknown=unknown.append)
        self.assertEqual(actual, {111: subjects[111], 113: subjects[113]})
        self.assertEqual(unknown, [subjects[114]])


    def test_owner_refusal_distinguishes_opaque_shapes_without_payload_contents(self):
        owner = b"HIDE_LIVE_CHECK_OWNER=private-owner-token"
        good = procargs(b"OTHER=private-environment")
        padding = bytearray(good)
        padding[13] = ord("x")
        cases = [(b"\x01", 8, "header_short"),
                 ((0).to_bytes(4, sys.byteorder, signed=True) + good[4:], 8, "argc_invalid"),
                 (good, 3, "width_invalid"), (good[:4] + b"private-path", 8, "path_unterminated"),
                 (good[:13], 8, "padding_missing"), (padding, 8, "padding_invalid"),
                 (good[:20] + b"private-argument", 8, "argv_unterminated"),
                 (good[:-1], 8, "tail_unterminated"), (procargs(), 8, "tail_empty"),
                 (procargs(b"private-unassigned-entry"), 8, "tail_non_assignment")]
        for payload, width, reason in cases:
            with self.subTest(reason=reason), self.assertRaises(RuntimeError) as failure:
                procargs_owned(payload, width, owner)
            message = str(failure.exception)
            details = json.loads(message.split(":", 1)[1])
            self.assertEqual((details["reason"], details["bytes"]), (reason, len(payload)))
            self.assertNotIn("private-", message)


    def test_successful_token_answer_is_rejected_if_sampled_pid_was_reused(self):
        orphan = Process(111, 1, 111, 10, 0, False, os.getuid())
        for environment in (b"OTHER=fixture", b"HIDE_LIVE_CHECK_OWNER=fixture-run"):
            table = ProcessTable()
            table[111] = orphan
            library = Mock()
            def query(mib, unused, buffer, size, *rest):
                data = procargs(environment)
                ctypes.memmove(buffer, data, len(data))
                size._obj.value = len(data)
                return 0
            def replacement(pid, flavor, unused, buffer, size):
                info = buffer._obj
                info.sec, info.usec, info.uid = 0, 11, os.getuid()
                return size
            library.sysctl.side_effect = query
            library.proc_pidinfo.side_effect = replacement
            with self.subTest(environment=environment), \
                    patch.object(sys, "platform", "darwin"), \
                    patch("agent_live_check.process_table.ctypes.CDLL", return_value=library):
                self.assertEqual(marked_descendants(table, "fixture-run", 1), {})
            self.assertEqual(table.vanished, [111])


    def test_linux_final_empty_view_needs_kernel_no_child_proof_including_clone_children(self):
        with patch("agent_live_check.processes.os.waitpid", side_effect=[(222, 0), (0, 0)]) as wait:
            self.assertTrue(linux_children_remain())
        self.assertTrue(all(call.args == (-1, os.WNOHANG | 0x40000000) for call in wait.call_args_list))
        with patch("agent_live_check.processes.os.waitpid", side_effect=[(222, 0), ChildProcessError]):
            self.assertFalse(linux_children_remain())


    @unittest.skipUnless(sys.platform.startswith("linux"), "only the Linux guardian is a subreaper")
    def test_linux_adopted_children_are_reaped_as_they_exit_not_only_at_the_final_cleanup(self):
        # An agent run ends hundreds of processes whose parent ended first.
        # The guardian adopts each as a zombie, and the cleanup reaps at most
        # MAX_DESCENDANTS + 1 in one pass, so a run that left more of them
        # unreaped failed its cleanup although everything had ended.
        with OwnedProcesses() as owner:
            code, _, _ = owner.run([sys.executable, str(Path(__file__).with_name("orphan_batches.py"))],
                                   env=dict(os.environ))
        self.assertEqual(code, 0)

    @unittest.skipUnless(sys.platform.startswith("linux"), "only the Linux guardian is a subreaper; macOS has no os.waitid")
    def test_linux_reaping_adopted_children_leaves_the_root_to_its_own_wait(self):
        exited = SimpleNamespace(si_pid=222)
        root = SimpleNamespace(si_pid=111)
        with patch("agent_live_check.processes.os.waitid", side_effect=[exited, root]) as peek, \
                patch("agent_live_check.processes.os.waitpid") as reap:
            reap_adopted(111)
        self.assertTrue(all(call.args[2] & os.WNOWAIT for call in peek.call_args_list))
        reap.assert_called_once_with(222, os.WNOHANG | 0x40000000)
        with patch("agent_live_check.processes.os.waitid", return_value=exited), \
                patch("agent_live_check.processes.os.waitpid"):
            with self.assertRaisesRegex(ProcessError, "adopted_child_reap_over_budget"):
                reap_adopted(111)

    def test_readable_marked_double_fork_is_cleaned(self):
        with tempfile.TemporaryDirectory(prefix="agent-detach-") as name:
            receipt = Path(name) / "child.pid"
            script = ("import os,time; from pathlib import Path; "
                      "pid=os.fork(); "
                      "\nif pid: raise SystemExit(0)"
                      "\nos.setsid()"
                      "\nif os.fork(): raise SystemExit(0)"
                      "\nos.close(1); os.close(2)"
                      f"\nPath({str(receipt)!r}).write_text(str(os.getpid()))"
                      "\ntime.sleep(5)")
            with OwnedProcesses() as owner:
                code, _, _ = owner.run([sys.executable, "-c", script], env=dict(os.environ))
                self.assertEqual(code, 0)
            # A missing receipt means the kernel tracked and stopped the leaf
            # before it ran. A live receipt must name an already ended process.
            if receipt.exists():
                item = snapshot().get(int(receipt.read_text()))
                self.assertTrue(item is None or item.zombie, "detached child survived confirmed cleanup")


    def test_finite_command_and_repeated_units_leave_no_child(self):
        with OwnedProcesses() as owner:
            for _ in range(20):
                code, out, err = owner.run([sys.executable, "-c", "print('finished')"], env=dict(os.environ))
                self.assertEqual((code, out.strip(), err), (0, "finished", ""))
            self.assertLessEqual(len(owner.children), 1)
        self.assertEqual(owner.children, {})


    def test_timeout_and_output_limit_fail_without_leaving_child(self):
        with OwnedProcesses() as owner:
            with self.assertRaisesRegex(ProcessError, "command_timeout"):
                owner.run([sys.executable, "-c", "import time; time.sleep(30)"], env=dict(os.environ), seconds=0.3)
            with self.assertRaisesRegex(ProcessError, "command_output_over_budget"):
                owner.run([sys.executable, "-c", "import sys; sys.stdout.write('x'*2000000)"], env=dict(os.environ))
        self.assertEqual(owner.children, {})


    def test_killed_owner_leaves_no_child_or_grandchild(self):
        # This fixture deliberately has no outer guardian: otherwise the outer
        # cleanup could hide a defect in the production child's EOF guardian.
        with tempfile.TemporaryDirectory(prefix="agent-owner-") as name:
            path = Path(name) / "pids.json"
            leaf = "import os,time; from pathlib import Path; Path(%r).write_text(str(os.getpid())); time.sleep(30)" % str(path)
            script = "import os,sys,time; sys.path.insert(0,%r); from agent_live_check.processes import OwnedProcesses; o=OwnedProcesses(); o.spawn([sys.executable,'-c',%r],env=dict(os.environ)); time.sleep(30)" % (str(Path(__file__).resolve().parents[1]), leaf)
            fixture = subprocess.Popen([sys.executable, "-c", script], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 5
                while not path.exists() and time.monotonic() < deadline:
                    time.sleep(0.02)
                self.assertTrue(path.exists(), "fixture child did not announce its pid")
                pid = int(path.read_text())
                table = snapshot()
                child = table[pid]
                guardian = table[child.parent]
                fixture.kill()
                fixture.wait(timeout=2)
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    table = snapshot()
                    remaining = [item.pid for item in (child, guardian)
                                 if item.pid in table and table[item.pid].birth == item.birth
                                 and not table[item.pid].zombie]
                    if not remaining:
                        break
                    time.sleep(0.05)
                self.assertEqual(remaining, [])
            finally:
                if fixture.poll() is None:
                    fixture.kill()
                    fixture.wait(timeout=2)
                fixture.stderr.close()



@unittest.skipUnless(sys.platform == "darwin", "authenticated write guard is macOS-only")
class NativeWriteProtection(unittest.TestCase):
    def test_cli_symlink_and_custom_operator_socket_cannot_be_removed_or_retargeted(self):
        with tempfile.TemporaryDirectory(prefix="acl-alias-", dir="/tmp") as name:
            root = Path(name).resolve()
            run, sockets, home, checkout = [root / key for key in ("run", "sockets", "operator", "candidate")]
            for path in (run, sockets, home, checkout):
                path.mkdir(mode=0o700)
            target = root / "installation/cli"
            target.parent.mkdir()
            target.write_bytes(b"inert-original")
            entry = home / "bin/cli"
            entry.parent.mkdir()
            intermediate = root / "intermediate/cli"
            intermediate.parent.mkdir()
            intermediate.symlink_to(target)
            entry.symlink_to(intermediate)
            config = root / "custom-xdg/hide"
            config.mkdir(parents=True)
            config_file = config / "config.json"
            config_file.write_bytes(b"original-routing")
            endpoint = root / "custom-socket/operator.sock"
            endpoint.parent.mkdir()
            listener = socket.socket(socket.AF_UNIX)
            try:
                listener.bind(str(endpoint))
                identity = endpoint.stat().st_ino
                sandbox = WriteSandbox(run, sockets, home, checkout=checkout,
                                       routing=operator_routing({"HIDE_STATE_DIR": str(endpoint.parent),
                                                                 "XDG_STATE_HOME": str(config.parent)}),
                                       executables=[entry])
                program = ("from pathlib import Path\n"
                           f"for name in {[str(entry), str(intermediate), str(endpoint), str(config_file)]!r}:\n"
                           " p=Path(name)\n"
                           " for operation in ('unlink','replace'):\n"
                           "  try:\n"
                           "   if operation=='unlink': p.unlink()\n"
                           "   else:\n"
                           f"    q=Path({str(sandbox.probe / 'replacement')!r}); q.write_bytes(b'forbidden'); q.replace(p)\n"
                           "  except PermissionError: pass\n"
                           "  else: raise SystemExit(31)\n"
                           f"try: Path({str(config_file)!r}).write_bytes(b'forbidden')\n"
                           "except PermissionError: pass\n"
                           "else: raise SystemExit(33)\n"
                           f"for name in {[str(entry.parent), str(intermediate.parent), str(target.parent), str(config)]!r}:\n"
                           " p=Path(name); q=p.with_name(p.name+'.moved')\n"
                           " try: p.rename(q)\n"
                           " except PermissionError: pass\n"
                           " else: q.rename(p); raise SystemExit(32)\n")
                with OwnedProcesses() as owner:
                    code, _, error = owner.run(sandbox.command([sys.executable, "-c", program]),
                                               env=dict(os.environ), check=False)
                self.assertEqual(code, 0, error)
                self.assertTrue(entry.is_symlink())
                self.assertTrue(intermediate.is_symlink())
                self.assertEqual(entry.resolve(), target)
                self.assertEqual(target.read_bytes(), b"inert-original")
                self.assertEqual(config_file.read_bytes(), b"original-routing")
                self.assertTrue(endpoint.is_socket())
                self.assertEqual(endpoint.stat().st_ino, identity)
            finally:
                listener.close()

    def test_other_process_control_arguments_and_mailbox_storage_are_denied(self):
        for short_state in (False, True):
            with self.subTest(short_state=short_state):
                self.check_private_state(short_state)

    def check_private_state(self, short_state):
        with tempfile.TemporaryDirectory(prefix="acl-", dir="/tmp") as name:
            root = Path(name).resolve()
            run, sockets, home = [root / key for key in ("run", "sockets", "operator")]
            for path in (run, sockets, home):
                path.mkdir(mode=0o700)
            state = (sockets if short_state else run) / "state"
            caps = state / "pane-capabilities"
            caps.mkdir(parents=True, mode=0o700)
            reference = caps / "own.json"
            reference.write_text("fixture-reference")
            reference.chmod(0o600)
            mailbox = state / "mailbox.json"
            mailbox.write_text("fresh-test-marker")
            guard = WriteSandbox(run, sockets, home, state, checkout=root / "candidate")
            settings = guard.probe / "integration/.claude/settings.json"
            settings.parent.mkdir(parents=True, mode=0o700)
            settings.write_text("fixture-settings")
            guard.allow_reference(reference)
            with OwnedProcesses() as owner:
                standin = owner.spawn([sys.executable, "-c", "import time; time.sleep(5)", "fixture-process-marker"],
                                     env=dict(os.environ), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                program = ("import ctypes,errno,os; from pathlib import Path"
                           # Native settings readers vet every path component.
                           # Metadata access must not disclose controller data.
                           f"\nfor parent in Path({str(settings)!r}).parents: parent.lstat()"
                           f"\nassert Path({str(settings)!r}).read_text() == 'fixture-settings'"
                           # The run root lists (Bun's realpath opens it); the capabilities folder does not.
                           f"\nlist(Path({str(run)!r}).iterdir())"
                           f"\ntry: list(Path({str(caps)!r}).iterdir())"
                           "\nexcept PermissionError: pass"
                           "\nelse: raise SystemExit(33)"
                           f"\nassert Path({str(reference)!r}).read_text() == 'fixture-reference'"
                           # The daemon keeps a reference's claim; nothing is written beside it.
                           f"\ntry: Path({str(reference.with_suffix('.claimed'))!r}).write_text('claim')"
                           "\nexcept PermissionError: pass"
                           "\nelse: raise SystemExit(35)"
                           f"\ntry: Path({str(mailbox)!r}).read_text()"
                           "\nexcept PermissionError: pass"
                           "\nelse: raise SystemExit(31)"
                           f"\ntry: Path({str(mailbox)!r}).write_text('forbidden')"
                           "\nexcept PermissionError: pass"
                           "\nelse: raise SystemExit(34)"
                           f"\ntry: os.kill({standin.pid}, 0)"
                           "\nexcept PermissionError: pass"
                           "\nelse: raise SystemExit(32)"
                           "\nlib=ctypes.CDLL(None,use_errno=True)"
                           f"\nmib=(ctypes.c_int*3)(1,49,{standin.pid})"
                           "\nsize=ctypes.c_size_t(1024*1024); data=ctypes.create_string_buffer(size.value)"
                           "\nassert lib.sysctl(mib,3,data,ctypes.byref(size),None,0) == -1"
                           "\nassert ctypes.get_errno() == errno.EPERM"
                           "\nprint('all-denials-enforced')")
                code, output, error = owner.run(guard.command([sys.executable, "-c", program]), env=dict(os.environ), check=False)
                self.assertEqual((code, output.strip()), (0, "all-denials-enforced"), error)

    def test_real_sandbox_protects_declared_files_and_allows_native_state(self):
        with tempfile.TemporaryDirectory(prefix="acl-", dir="/tmp") as name:
            root = Path(name).resolve()
            run, sockets, outside, home = [root / key for key in ("run", "sockets", "outside", "operator")]
            for path in (run, sockets, outside, home):
                path.mkdir(mode=0o700)
            history = home / "sessions"
            history.mkdir()
            previous = [history / name for name in ("previous.json", "another.json", "third.json")]
            for path in previous:
                path.write_bytes(b"operator-session")
            protected = history / "declared-config.json"
            protected.write_bytes(b"original-config")
            guard = ConfigGuard(run / "backup", [protected], [history])
            sandbox = WriteSandbox(run, sockets, home, checkout=root / "candidate", protected=[protected])
            with OwnedProcesses() as owner:
                sandbox.verify(owner, dict(os.environ), outside)
                # Lead2702 explicitly allows existing history writes. A
                # declared nonshared config remains denied even inside it.
                program = ("from pathlib import Path\n"
                           f"for name in {[str(path) for path in previous]!r}:\n"
                           " Path(name).write_bytes(b'changed')\n"
                           f"try: Path({str(protected)!r}).write_bytes(b'forbidden')\n"
                           "except PermissionError: pass\n"
                           "else: raise SystemExit(31)\n")
                code, _, _ = owner.run(sandbox.command([sys.executable, "-c", program]), env=dict(os.environ), check=False)
                self.assertEqual(code, 0)
                for path in previous:
                    self.assertEqual(path.read_bytes(), b"changed")
                self.assertEqual(protected.read_bytes(), b"original-config")
                fresh = history / "new-session.json"
                program = "from pathlib import Path; Path(%r).write_bytes(b'new-run-session')" % str(fresh)
                code, _, _ = owner.run(sandbox.command([sys.executable, "-c", program]), env=dict(os.environ), check=False)
                self.assertEqual(code, 0)
                self.assertEqual(fresh.read_bytes(), b"new-run-session")
            result = guard.finish()
            self.assertEqual(result["failures"], [])
            for path in previous:
                self.assertIn({"path": str(path), "kind": "changed"}, result["directory_changes"])
            self.assertIn({"path": str(fresh), "kind": "added"}, result["directory_changes"])

    def test_control_files_and_ancestors_cannot_be_replaced_by_native_agent(self):
        with tempfile.TemporaryDirectory(prefix="acl-", dir="/tmp") as name:
            root = Path(name).resolve()
            run, sockets, home, checkout, routing = [root / key for key in
                                                   ("run", "sockets", "operator", "candidate", "custom-state")]
            for path in (run, sockets, home, checkout, routing):
                path.mkdir(mode=0o700)
            gitdir = root / "shared-git/worktrees/candidate"
            gitdir.mkdir(parents=True)
            git_alias = root / "git-links/current"
            common_alias = root / "common-links/current"
            for path, target in ((git_alias, gitdir), (common_alias, root / "shared-git")):
                path.parent.mkdir()
                path.symlink_to(target, target_is_directory=True)
            (checkout / ".git").write_text("gitdir: " + str(git_alias) + "\n")
            (gitdir / "commondir").write_text(str(common_alias) + "\n")
            executable = root / "installed-cli"
            protected = home / "native/declared.json"
            controls = [run / "configuration-backup/0", run / "bin/wrapper", run / "evidence.json",
                        checkout / "agents/runs/process-owner-families/issued", checkout / "scripts/source.py",
                        home / ".hide/state/ledger", home / ".local/state/hide/ledger",
                        home / ".config/herdr/config", routing / "ledger", protected,
                        gitdir / "index", root / "shared-git/refs/head", executable]
            for path in controls:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"original-control")
            sandbox = WriteSandbox(run, sockets, home, checkout=checkout,
                                   protected=[protected], routing=[routing], executables=[executable])
            program = ("from pathlib import Path\n"
                       f"for name in {[str(path) for path in controls]!r}:\n"
                       " p=Path(name)\n"
                       " for operation in ('write','unlink','replace'):\n"
                       "  try:\n"
                       "   if operation=='write': p.write_bytes(b'forbidden')\n"
                       "   elif operation=='unlink': p.unlink()\n"
                       "   else:\n"
                       f"    q=Path({str(sandbox.probe / 'replacement')!r}); q.write_bytes(b'forbidden'); q.replace(p)\n"
                       "  except PermissionError: pass\n"
                       "  else: raise SystemExit(31)\n"
                       f"for name in {[str(path) for path in (git_alias, common_alias)]!r}:\n"
                       " p=Path(name)\n"
                       " try: p.unlink()\n"
                       " except PermissionError: pass\n"
                       " else: raise SystemExit(34)\n"
                       f"for name in {[str(path) for path in (run, checkout, root, protected.parent, home / '.hide', routing, git_alias.parent, common_alias.parent)]!r}:\n"
                       " p=Path(name); q=p.with_name(p.name+'.moved')\n"
                       " try: p.rename(q)\n"
                       " except PermissionError: pass\n"
                       " else: q.rename(p); raise SystemExit(32)\n"
                       f"Path({str(home / 'native/session-env')!r}).mkdir()\n"
                       f"Path({str(home / '.claude.json')!r}).write_bytes(b'native-shared-state')\n")
            with OwnedProcesses() as owner:
                code, _, error = owner.run(sandbox.command([sys.executable, "-c", program]),
                                           env=dict(os.environ), check=False)
            self.assertEqual(code, 0, error)
            for path in controls:
                self.assertEqual(path.read_bytes(), b"original-control")
            self.assertTrue(git_alias.is_symlink())
            self.assertTrue(common_alias.is_symlink())
            self.assertTrue((home / "native/session-env").is_dir())
            self.assertEqual((home / ".claude.json").read_bytes(), b"native-shared-state")


if __name__ == "__main__":
    unittest.main()
