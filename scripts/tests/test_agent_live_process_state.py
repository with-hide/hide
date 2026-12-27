"""Letter 2787/B8: terminal races end signals, never the absence obligation.

`ProcessStateContract` substitutes only kernel and filesystem boundaries and
launches no helper. `AnotherUsersProcess` asks the real kernel about a process
of ours that turns another user's under the guardian, and about a pid another
user's process holds; the fake model lane runs this file on macOS too
(agent-journey.yml).
"""

import contextlib
import ctypes
from dataclasses import replace
import errno
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_live_check.process_table import Process, ProcessState, ProcessTable, identity_state, retain_owned, snapshot
from agent_live_check.processes import OwnedProcesses, ProcessError, RssSamples, group_exists, signal_identity, signal_reserved_group
import holder_owned


def kernel(answer):
    """The Darwin process table, answered by `answer(selector, argument)`."""
    return patch("agent_live_check.process_table.darwin_processes", side_effect=answer)


class ProcessStateContract(unittest.TestCase):
    def test_expected_birth_distinguishes_terminal_and_unknown_metadata(self):
        subject = Process(123, 2, 123, 10, 0, False, os.getuid())
        for name, actual, expected in (
                ("live", subject, ProcessState.LIVE),
                ("zombie", replace(subject, zombie=True), ProcessState.ZOMBIE),
                ("gone", None, ProcessState.VANISHED),
                ("replacement", replace(subject, birth=11, uid=subject.uid + 1), ProcessState.REPLACED),
                ("other user", replace(subject, uid=subject.uid + 1), ProcessState.OTHER_USER)):
            table = ProcessTable()
            if actual is not None:
                table[123] = actual
            with self.subTest(name=name):
                self.assertIs(identity_state(123, 10, table=table), expected)
        for name in ("unavailable", "width"):
            table = ProcessTable()
            if name == "unavailable":
                table.unavailable.append({"pid": 123, "errno": errno.EPERM})
            else:
                table[123] = replace(subject, pointer_width=4)
            with self.subTest(name=name), self.assertRaises(RuntimeError):
                identity_state(123, 10, pointer_width=8, table=table)
        # An exec can change argv width without ending established birth proof.
        self.assertIs(identity_state(123, 10, table=table), ProcessState.LIVE)

    def test_darwin_fresh_identity_and_denied_signal_share_terminal_states(self):
        subject = Process(123, 2, 123, 10, 0, False, os.getuid())
        states = {"gone": ProcessState.VANISHED, "replacement": ProcessState.REPLACED, "zombie": ProcessState.ZOMBIE}
        for outcome in ("live", *states, "unavailable", "other user"):
            reads = 0
            def listed(selector, pid):
                nonlocal reads
                reads += 1
                if reads == 1 or outcome == "live":
                    return {123: subject}
                if outcome == "unavailable":
                    raise RuntimeError("process_table_unavailable_or_over_budget")
                return {"gone": {}, "replacement": {123: replace(subject, birth=11)},
                        "zombie": {123: replace(subject, zombie=True)},
                        "other user": {123: replace(subject, uid=subject.uid + 1)}}[outcome]
            with self.subTest(outcome=outcome), patch.object(sys, "platform", "darwin"), kernel(listed), \
                    patch.object(os, "kill", side_effect=PermissionError(errno.EPERM, "denied")):
                if outcome in states:
                    self.assertIs(signal_identity(subject, signal.SIGTERM), states[outcome])
                else:
                    with self.assertRaises((PermissionError, RuntimeError)):
                        signal_identity(subject, signal.SIGTERM)

    def test_darwin_terminal_identity_needs_no_signal(self):
        subject = Process(123, 2, 123, 10, 0, False, os.getuid())
        for table, expected in (({}, ProcessState.VANISHED), ({123: replace(subject, birth=11)}, ProcessState.REPLACED),
                                ({123: replace(subject, zombie=True)}, ProcessState.ZOMBIE)):
            with self.subTest(expected=expected), patch.object(sys, "platform", "darwin"), \
                    kernel(lambda *_: table), \
                    patch.object(os, "kill", side_effect=AssertionError("terminal birth must not be signalled")):
                self.assertIs(signal_identity(subject, signal.SIGKILL), expected)

    def test_terminal_group_denial_keeps_presence_until_actual_disappearance(self):
        for outcome in ("zombie", "gone", "live", "unavailable"):
            def listed(selector, group):
                if outcome == "unavailable":
                    raise RuntimeError("process_table_unavailable_or_over_budget")
                return {} if outcome == "gone" else {
                    123: Process(123, 2, 123, 10, -1, outcome == "zombie", os.getuid())}
            with self.subTest(outcome=outcome), patch.object(sys, "platform", "darwin"), kernel(listed), \
                    patch.object(ctypes, "CDLL", return_value=Mock()), \
                    patch.object(os, "killpg", side_effect=PermissionError(errno.EPERM, "denied")):
                if outcome in ("live", "unavailable"):
                    with self.assertRaises((PermissionError, RuntimeError)):
                        group_exists(123)
                else:
                    self.assertEqual(group_exists(123), outcome == "zombie")
                    # No signal is needed for terminal members or an empty
                    # group, but zombies stay present.
                    with patch.object(os, "killpg", side_effect=AssertionError("terminal group must not be signalled")):
                        signal_reserved_group(123, signal.SIGKILL)
            with patch.object(os, "killpg", side_effect=ProcessLookupError(errno.ESRCH, "gone")):
                self.assertFalse(group_exists(123))

    def test_unavailable_group_metadata_does_not_abandon_its_reserved_signal(self):
        library = Mock()
        library.sysctl.return_value = -1
        sent = []
        with patch.object(sys, "platform", "darwin"), patch.object(ctypes, "CDLL", return_value=library), \
                patch.object(os, "killpg", side_effect=lambda group, signum: sent.append((group, signum))):
            with self.assertRaisesRegex(ProcessError, "owned_group_metadata_unavailable"):
                signal_reserved_group(123, signal.SIGTERM)
        self.assertEqual(sent, [(123, signal.SIGTERM)])

    def test_linux_group_and_birth_come_from_the_same_stat_record(self):
        with tempfile.TemporaryDirectory(prefix="process-state-") as directory:
            root = Path(directory)
            (root / "self").mkdir()
            (root / "self/status").write_text("NSpid:\t" + str(os.getpid()) + "\n")
            (root / "self/mountinfo").write_text("1 0 0:5 / /proc rw - proc proc rw\n")
            (root / "123").mkdir()
            original_open, original_stat = Path.open, os.stat
            def redirect(path):
                path = Path(path)
                return root / path.relative_to("/proc") if path.is_relative_to("/proc") else path
            def proc_open(path, *args, **kwargs):
                return original_open(redirect(path), *args, **kwargs)
            def proc_stat(path, *args, **kwargs):
                return original_stat(redirect(path), *args, **kwargs)
            for group in (999, 123):
                fields = ["0"] * 22
                fields[0], fields[1], fields[2], fields[19], fields[21] = "S", "2", str(group), "20", "1"
                (root / "123/stat").write_text("123 (replacement) " + " ".join(fields))
                entries = Mock()
                entries.__enter__ = Mock(return_value=iter([SimpleNamespace(name="123", path="/proc/123")]))
                entries.__exit__ = Mock(return_value=False)
                with self.subTest(group=group), patch.object(sys, "platform", "linux"), \
                        patch.object(os, "scandir", return_value=entries), \
                        patch.object(os, "getpgid", return_value=123), \
                        patch.object(Path, "open", proc_open), patch.object(os, "stat", proc_stat):
                    table = snapshot(123)
                self.assertEqual(list(table), [123] if group == 123 else [])
                if table:
                    self.assertEqual((table[123].group, table[123].birth), (123, 20))


# One of ours that turns another user's when it is told to: it becomes a
# set-user-ID program that goes on, top on macOS and, on Linux, su waiting for
# a password on a pipe nobody writes to.
TURNS = """import os,sys
sys.stdin.read(1)
reader,writer=os.pipe()
os.dup2(reader,0);os.set_inheritable(writer,True)
for out in 1,2:os.dup2(os.open(os.devnull,os.O_WRONLY),out)
os.execv(*(('/usr/bin/top',['top','-l','0','-s','1']) if sys.platform=='darwin' else ('/usr/bin/su',['su'])))
"""


@unittest.skipIf(os.name == "nt" or os.getuid() == 0, "another user's process needs a user who is not root")
class AnotherUsersProcess(unittest.TestCase):
    def test_the_same_birth_stays_ours_through_a_change_of_user_until_it_is_gone(self):
        child = subprocess.Popen([sys.executable, "-c", TURNS], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                 stderr=subprocess.DEVNULL, start_new_session=True)
        try:
            ours = snapshot()[child.pid]
            self.assertIs(identity_state(child.pid, ours.birth), ProcessState.LIVE)
            child.stdin.close()
            end = time.monotonic() + 20
            while identity_state(child.pid, ours.birth) is not ProcessState.OTHER_USER:
                self.assertLess(time.monotonic(), end, "the fixture never changed its user")
                time.sleep(0.01)
            table = snapshot()
            kept = retain_owned(table, {child.pid: ours})
            self.assertEqual(kept, {child.pid: table[child.pid]})
            self.assertEqual(holder_owned.started(child.pid), ours.birth)
            samples = RssSamples()
            for _ in range(4):
                samples.measure(kept)
            self.assertEqual(samples.missed, 0)
            signal_identity(ours, signal.SIGKILL)
            self.assertEqual(child.wait(timeout=10), -signal.SIGKILL)
            self.assertIs(identity_state(child.pid, ours.birth), ProcessState.VANISHED)
        finally:
            child.kill()
            child.wait(timeout=10)

    def test_a_pid_another_users_process_holds_now_is_dropped_and_never_signalled(self):
        ended = Process(1, os.getpid(), 1, 10, 0, False, os.getuid())
        self.assertEqual(retain_owned(snapshot(), {1: ended}), {})
        with patch.object(os, "kill", side_effect=AssertionError("somebody else's process was signalled")):
            self.assertIs(signal_identity(ended, signal.SIGKILL), ProcessState.REPLACED)

    def test_the_guardian_keeps_and_ends_a_process_that_changed_its_user(self):
        # The command itself, or a helper of its own session found by its
        # marker, changes its user once the guardian holds it. The command
        # ends only after the guardian sampled it that way (run 52003499937).
        for escaped in (False, True):
            with self.subTest(escaped=escaped), tempfile.TemporaryDirectory(prefix="agent-user-") as name:
                receipt, subject, go = (Path(name) / part for part in ("receipt.json", "subject", "go"))
                os.mkfifo(go)
                turns = (f"import os,sys; open({str(subject)!r}+'.new','w').write(str(os.getpid())); "
                         f"os.rename({str(subject)!r}+'.new',{str(subject)!r}); "
                         f"sys.stdin=open({str(go)!r})\n" + TURNS)
                command = turns if not escaped else (
                    f"import subprocess,sys,time; subprocess.Popen([sys.executable,'-c',{turns!r}],"
                    "start_new_session=True); time.sleep(60)")
                program = f"""
import os, signal, sys, time
from pathlib import Path
from agent_live_check import processes as p
sample, held, changed = p.snapshot, 0, 0
def sampled(group=None):
    global held, changed
    table = sample(group)
    if group is not None or not Path({str(subject)!r}).exists():
        return table
    pid = int(Path({str(subject)!r}).read_text())
    if pid not in table or changed == 3:
        return table
    if table[pid].uid == os.getuid():
        held += 1
        if held == 2:  # The sample before this one was held to its end.
            with open({str(go)!r}, 'w') as told: told.write('x')
    else:
        changed += 1
        if changed == 3:
            root = pid
            while table[root].parent != os.getpid(): root = table[root].parent
            os.kill(root, signal.SIGKILL)
    return table
p.snapshot = sampled
reader, writer = os.pipe()
p.guard(reader, [sys.executable, '-c', {command!r}], {str(receipt)!r},
        os.environ['HIDE_LIVE_CHECK_OWNER'].split(':')[0], time.monotonic() + 12, time.monotonic() + 12)
print(changed)
"""
                env = {**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parents[1])}
                try:
                    with OwnedProcesses() as owner:
                        code, output, error = owner.run([sys.executable, "-c", program], env=env, check=False)
                    self.assertNotIn("guardian_", error)
                    self.assertEqual((code, output.split()[-1:]), (0, ["3"]), error)
                    self.assertTrue(json.loads(receipt.read_text())["confirmed"])
                    with self.assertRaises(ProcessLookupError):
                        os.kill(int(subject.read_text()), 0)
                finally:
                    # A guardian that failed must not leave the fixture behind.
                    with contextlib.suppress(FileNotFoundError, ProcessLookupError):
                        os.kill(int(subject.read_text()), signal.SIGKILL)


if __name__ == "__main__":
    unittest.main()
