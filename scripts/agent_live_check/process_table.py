"""Process identities and RSS, without subprocesses or inspecting argv.

Darwin layouts follow sys/sysctl.h and sys/proc_info.h in the installed SDK.
Linux uses proc(5).
"""

import ctypes
import errno
import json
from dataclasses import dataclass, replace
from enum import Enum
import os
from pathlib import Path
import struct
import sys

MAX_SYSTEM_PROCESSES = 65_536
MAX_PROC_CONTEXT_BYTES = 1024 * 1024


class ProcessTable(dict):
    """Keep readable peers when some subjects cannot be inspected."""

    def __init__(self):
        super().__init__()
        self.unavailable = []
        self.vanished = []


class ProcessState(Enum):
    """What a pid is to the caller who saw one of its own start under it."""

    LIVE = "live"
    # Ours, running as another user: it became a set-user-ID program (ps, top).
    OTHER_USER = "other_user"
    ZOMBIE = "zombie"
    VANISHED = "vanished"
    # Ours ended, and the pid is somebody else's now.
    REPLACED = "replaced"

    @property
    def running(self):
        return self in (ProcessState.LIVE, ProcessState.OTHER_USER)

    @property
    def ours(self):
        return self.running or self is ProcessState.ZOMBIE


def require_complete(table):
    unavailable = getattr(table, "unavailable", ())
    if unavailable:
        raise RuntimeError("process_table_subjects_unavailable:" + json.dumps(
            {"count": len(unavailable), "subjects": unavailable[:4]},
            sort_keys=True, separators=(",", ":")))


def validate_linux_procfs(status: str, mountinfo: str, own_pid: int):
    # fs/proc/array.c emits one NSpid per namespace, beginning at procfs's
    # namespace. Even coincident PID numbers cannot hide an extra namespace.
    identities = [line.split()[1:] for line in status.splitlines()
                  if line.startswith("NSpid:")]
    if identities != [[str(own_pid)]]:
        raise RuntimeError("procfs_pid_namespace_unconfirmed")
    roots = []
    for line in mountinfo.splitlines():
        before, separator, after = line.partition(" - ")
        fields, filesystem = before.split(), after.split()
        if not separator or len(fields) < 6 or len(filesystem) < 3:
            raise RuntimeError("procfs_mount_context_unavailable")
        point = fields[4]
        if point == "/proc":
            roots.append((fields, filesystem))
        elif point.startswith("/proc/"):
            component = point.split("/")[2]
            if component.isdecimal() or component in ("self", "thread-self"):
                raise RuntimeError("procfs_process_view_overmounted")
    if len(roots) != 1:
        raise RuntimeError("procfs_mount_context_unavailable")
    fields, filesystem = roots[0]
    if fields[3] != "/" or filesystem[0] != "proc":
        raise RuntimeError("procfs_mount_context_unavailable")
    options = fields[5].split(",") + filesystem[2].split(",")
    if any(option.startswith("hidepid=") and option not in ("hidepid=0", "hidepid=off")
           for option in options):
        # hidepid can omit live processes from readdir or return ENOENT.
        raise RuntimeError("procfs_process_visibility_restricted")


def linux_procfs_context():
    contents = []
    for name in ("status", "mountinfo"):
        with (Path("/proc/self") / name).open("rb") as stream:
            data = stream.read(MAX_PROC_CONTEXT_BYTES + 1)
        if len(data) > MAX_PROC_CONTEXT_BYTES:
            raise RuntimeError("procfs_mount_context_over_budget")
        contents.append(data.decode("utf-8", errors="strict"))
    validate_linux_procfs(*contents, os.getpid())


@dataclass(frozen=True)
class Process:
    pid: int
    parent: int
    group: int
    birth: int
    rss: int
    zombie: bool
    uid: int
    traced: bool = False
    pointer_width: int = 8
    name: str = ""


class TaskInfo(ctypes.Structure):
    _fields_ = [(name, ctypes.c_uint64) for name in (
        "virtual", "resident", "total_user", "total_system", "threads_user",
        "threads_system")]
    _fields_ += [("counts", ctypes.c_int32 * 12)]


KERN_PROC_ALL, KERN_PROC_PID, KERN_PROC_PGRP = 0, 1, 2
KINFO_PROC_BYTES = 648  # sizeof(struct kinfo_proc) on 64-bit macOS.


def darwin_processes(selector, argument=0) -> dict[int, Process]:
    """The kernel's process table (`sysctl` KERN_PROC), each RSS still unread.

    It lists every process whoever runs it, from its start until it is reaped,
    where proc_pidinfo refuses a process that runs as another user: one of ours
    that became a set-user-ID program reads as unknown there. Offsets are
    sys/sysctl.h's, as in `hide_platform::process` (`mac::listed`).
    """
    library = ctypes.CDLL(None, use_errno=True)
    library.sysctl.argtypes = [ctypes.POINTER(ctypes.c_int), ctypes.c_uint, ctypes.c_void_p,
                               ctypes.POINTER(ctypes.c_size_t), ctypes.c_void_p, ctypes.c_size_t]
    mib = (ctypes.c_int * 4)(1, 14, selector, argument)  # CTL_KERN, KERN_PROC.
    size = ctypes.c_size_t(KINFO_PROC_BYTES)
    if selector != KERN_PROC_PID:
        # The kernel answers how much the table takes now; the room past it is
        # for what starts before the read, which a table past it refuses.
        if library.sysctl(mib, 4, None, ctypes.byref(size), None, 0):
            raise RuntimeError("process_table_unavailable_or_over_budget")
        size.value += size.value // 2 + 64 * KINFO_PROC_BYTES
    if size.value > MAX_SYSTEM_PROCESSES * KINFO_PROC_BYTES:
        raise RuntimeError("process_table_unavailable_or_over_budget")
    buffer = ctypes.create_string_buffer(size.value)
    if library.sysctl(mib, 4, buffer, ctypes.byref(size), None, 0) or size.value % KINFO_PROC_BYTES:
        raise RuntimeError("process_table_unavailable_or_over_budget")
    result = {}
    for offset in range(0, size.value, KINFO_PROC_BYTES):
        def field(form, at):
            return struct.unpack_from(form, buffer, offset + at)[0]
        flags, pid = field("i", 32), field("i", 40)
        result[pid] = Process(
            pid, parent=field("i", 560), group=field("i", 564),
            birth=field("q", 0) * 1_000_000 + field("i", 8), rss=-1, zombie=field("b", 36) == 5,
            uid=field("I", 420), traced=bool(flags & 0x800), pointer_width=8 if flags & 0x4 else 4,
            name=field("17s", 243).split(b"\0")[0].decode("utf-8", errors="replace"))
    return result


def snapshot(group: int | None = None) -> dict[int, Process]:
    result = ProcessTable()
    if sys.platform == "darwin":
        library = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
        library.proc_pidinfo.argtypes = [ctypes.c_int, ctypes.c_int,
                                        ctypes.c_uint64, ctypes.c_void_p,
                                        ctypes.c_int]
        listed = darwin_processes(KERN_PROC_ALL) if group is None else darwin_processes(KERN_PROC_PGRP, group)
        for pid, process in listed.items():
            # Only a process that runs as us tells its memory.
            if process.uid == os.getuid() and not process.zombie:
                task = TaskInfo()
                if library.proc_pidinfo(pid, 4, 0, ctypes.byref(task), ctypes.sizeof(task)) == ctypes.sizeof(task):
                    process = replace(process, rss=task.resident)
                else:
                    # It can end, or become a set-user-ID program, between the
                    # two reads. One fresh look at the table tells that from a
                    # running process whose RSS cannot be measured.
                    later = darwin_processes(KERN_PROC_PID, pid).get(pid)
                    if later is None or (later.birth != process.birth
                                         and group is not None and later.group != group):
                        # Only the old group's member ended. A host-wide sample
                        # retains replacements for independent ownership checks;
                        # a fresh member of this group still has unknown RSS.
                        result.vanished.append(pid)
                        continue
                    process = later
            result[pid] = process
    elif sys.platform.startswith("linux"):
        linux_procfs_context()
        with os.scandir("/proc") as entries:
            for index, entry in enumerate(entries):
                if index >= MAX_SYSTEM_PROCESSES:
                    raise RuntimeError("process_table_over_budget")
                if not entry.name.isdecimal():
                    continue
                try:
                    raw = (Path(entry.path) / "stat").read_text()
                    fields = raw[raw.rindex(")") + 2:].split()
                    if group is not None and int(fields[2]) != group:
                        continue
                    pid = int(entry.name)
                    result[pid] = Process(pid, int(fields[1]), int(fields[2]),
                                          int(fields[19]),
                                          int(fields[21]) * os.sysconf("SC_PAGE_SIZE"),
                                          fields[0] == "Z", os.stat(entry.path).st_uid,
                                          name=raw[raw.index("(") + 1:raw.rindex(")")])
                except (FileNotFoundError, ProcessLookupError):
                    continue
                except PermissionError as error:
                    result.unavailable.append({"pid": int(entry.name), "errno": error.errno})
    else:
        raise RuntimeError("process_supervision_requires_darwin_or_linux")
    if group is None and os.getpid() not in result:
        if not any(subject["pid"] == os.getpid() for subject in result.unavailable):
            raise RuntimeError("own_process_missing_from_table")
    return result


def descendants(table: dict[int, Process], root: int, known=None) -> dict[int, Process]:
    # A token-proven orphan remains an owned ancestry root. A recycled PID
    # cannot carry that proof into a different process's subtree.
    selected = {root} | {pid for pid, identity in (known or {}).items()
                         if pid in table and table[pid].birth == identity.birth}
    while True:
        added = {pid for pid, item in table.items() if item.parent in selected}
        if added <= selected:
            return {pid: table[pid] for pid in selected if pid in table}
        selected |= added


def identity_state(pid, birth, *, pointer_width=None, table=None):
    """What `pid` is to the one who saw a process of its own born there at
    `birth`: the same birth is the same process, whoever it runs as now, and
    any other birth is not ours. Only a table that cannot say is unknown.

    Width binds a procargs interpretation, not established process ownership.
    """
    if table is None:
        table = darwin_processes(KERN_PROC_PID, pid) if sys.platform == "darwin" else snapshot()
    if any(subject["pid"] == pid for subject in getattr(table, "unavailable", ())):
        raise RuntimeError("owned_process_identity_unavailable:" + str(pid))
    actual = table.get(pid)
    if actual is None:
        return ProcessState.VANISHED
    if actual.birth != birth:
        return ProcessState.REPLACED
    if actual.zombie:
        return ProcessState.ZOMBIE
    if pointer_width is not None and actual.pointer_width != pointer_width:
        raise RuntimeError("process_argument_width_changed:" + str(pid))
    return ProcessState.LIVE if actual.uid == os.getuid() else ProcessState.OTHER_USER


def retain_owned(host_table, known):
    """The processes already proven ours that the host's table still lists."""
    return {pid: host_table[pid] for pid, previous in known.items()
            if identity_state(pid, previous.birth, table=host_table).ours}


def live_members(table):
    return any(not p.zombie for p in table.values())


def group_state(table):
    require_complete(table)
    if not table:
        return ProcessState.VANISHED
    return ProcessState.LIVE if live_members(table) else ProcessState.ZOMBIE


class OwnerEnvironmentUnavailable(RuntimeError):
    """Structural facts only: never retain the queried argv or environment."""

    def __init__(self, reason, byte_count, argc, offset):
        self.details = {"reason": reason, "bytes": byte_count, "argc": argc, "offset": offset}
        super().__init__("owner_environment_unavailable:" + json.dumps(
            self.details, sort_keys=True, separators=(",", ":")))


def procargs_owned(data: bytes, pointer_width: int, expected) -> bool:
    """Prove token ownership or a complete negative KERN_PROCARGS2 answer."""
    argc = int.from_bytes(data[:4], sys.byteorder, signed=True) if len(data) >= 4 else None
    def refuse(reason, offset=0):
        raise OwnerEnvironmentUnavailable(reason, len(data), argc, offset)
    if len(data) < 4:
        refuse("header_short")
    if not 1 <= argc <= MAX_SYSTEM_PROCESSES:
        refuse("argc_invalid")
    if pointer_width not in (4, 8):
        refuse("width_invalid")
    offset = data.find(b"\0", 4)
    if offset < 0:
        refuse("path_unterminated", 4)
    offset += 1
    # exec_extract_strings aligns the saved executable path to the target's
    # pointer width. sysctl strips its 16-byte key and prepends a 4-byte argc.
    # Skipping every NUL here would also consume a legitimate empty argv[0].
    aligned = 4 + ((offset - 4 + pointer_width - 1) // pointer_width) * pointer_width
    if aligned >= len(data):
        refuse("padding_missing", offset)
    if any(data[offset:aligned]):
        refuse("padding_invalid", offset)
    offset = aligned
    first_empty = False
    for index in range(argc):
        end = data.find(b"\0", offset)
        if end < 0:
            refuse("argv_unterminated", offset)
        if index == 0:
            first_empty = end == offset
        offset = end + 1
    environment = [entry for entry in data[offset:].split(b"\0") if entry]
    # XNU may successfully return argv but omit ALL environment variables for
    # a restricted target. An empty/invalid environment cannot exclude ours.
    if not data.endswith(b"\0"):
        refuse("tail_unterminated", offset)
    if not environment:
        refuse("tail_empty", offset)
    if any(b"=" not in entry for entry in environment):
        refuse("tail_non_assignment", offset)
    if (any(expected(entry) for entry in environment) if callable(expected) else expected in environment):
        return True
    # XNU's restricted-target crop also skips every NUL after the path. With
    # empty argv[0] it can expose only an environment prefix. Missing ownership
    # in that prefix is not a complete negative observation.
    if first_empty:
        refuse("empty_argv_negative", offset)
    return False


def marked_descendants(table: dict[int, Process], marker, earliest: int = 0, *, known=None, remember=None, unknown=None) -> dict[int, Process]:
    """Find readable marked orphans; unavailable foreign context is diagnostic.

    A caller supplies the current/previous marker predicate. A missing or
    unreadable token never proves ownership; known identities retain their
    earlier proof only while their sampled birth still matches.
    """
    if sys.platform == "darwin":
        library = ctypes.CDLL(None, use_errno=True)
        library.sysctl.argtypes = [ctypes.POINTER(ctypes.c_int), ctypes.c_uint,
                                   ctypes.c_void_p, ctypes.POINTER(ctypes.c_size_t),
                                   ctypes.c_void_p, ctypes.c_size_t]
        buffer = None
    expected = marker if callable(marker) else ("HIDE_LIVE_CHECK_OWNER=" + marker).encode()
    result = {}
    for pid, process in table.items():
        if process.uid != os.getuid() or process.birth < earliest or process.zombie:
            continue
        identity = known.get(pid) if known else None
        if identity and identity.birth == process.birth:
            # An ancestry/token proof survives reparenting and exec. Reading
            # the argument stack again adds no ownership evidence and can race
            # with exec/exit. PID reuse still requires a new token proof.
            result[pid] = process
            if remember:
                remember(pid, process)
            continue
        # A marked helper can have a live escaped parent. Parentage and the
        # traced flag are not filters for positive marker ownership.
        if sys.platform.startswith("linux"):
            try:
                with (Path("/proc") / str(pid) / "environ").open("rb") as stream:
                    data = stream.read(MAX_PROC_CONTEXT_BYTES + 1)
                if not data or len(data) > MAX_PROC_CONTEXT_BYTES:
                    if unknown:
                        unknown(process)
                    continue
                entries = data.split(b"\0")
                owned = any(expected(entry) for entry in entries) if callable(expected) else expected in entries
                current = identity_state(pid, process.birth)
                if current.running and owned:
                    result[pid] = process
            except (FileNotFoundError, ProcessLookupError):
                if hasattr(table, "vanished"):
                    table.vanished.append(pid)
            except (OSError, RuntimeError):
                if unknown:
                    unknown(process)
            continue
        mib = (ctypes.c_int * 3)(1, 49, pid)  # CTL_KERN, KERN_PROCARGS2, pid (installed SDK).
        size = ctypes.c_size_t(MAX_PROC_CONTEXT_BYTES)
        if buffer is None:
            buffer = ctypes.create_string_buffer(MAX_PROC_CONTEXT_BYTES)
        if library.sysctl(mib, 3, buffer, ctypes.byref(size), None, 0):
            error = ctypes.get_errno()
            if error == errno.ESRCH:
                if hasattr(table, "vanished"):
                    table.vanished.append(pid)
                continue
            if unknown:
                unknown(process)
            continue
        try:
            current = identity_state(pid, process.birth, pointer_width=process.pointer_width)
        except RuntimeError:
            if unknown:
                unknown(process)
            continue
        if not current.running:
            if not current.ours and hasattr(table, "vanished"):
                table.vanished.append(pid)
            continue
        try:
            # Only this reply's prefix has kernel provenance. Reusing one
            # bounded buffer avoids allocating and copying 1 MiB per PID.
            owned = procargs_owned(buffer[:size.value], process.pointer_width, expected)
        except OwnerEnvironmentUnavailable:
            if unknown:
                unknown(process)
            continue
        if owned:
            result[pid] = process
            if remember:
                # Retain proven ownership even if a later unrelated process
                # refuses inspection and the overall scan must fail closed.
                remember(pid, process)
    return result
