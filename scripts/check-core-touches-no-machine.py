#!/usr/bin/env python3
"""The core decides and keeps state; it never touches a machine (PRD
core-host-node D-21). Files, processes, the Herdr socket and session files
are a node's, reached through `NodeLink`; this check fails when production
code under `hide-core/src` reaches one directly.

Test code is exempt: test-only files, a module file its parent declares
behind `#[cfg(test)]`, and every item behind `#[cfg(test)]`. The core's own
stores are excused by name below, each with the reason it is the core's and
not a machine fact, and so is what a later layer of the PRD moves out, named
with that layer; nothing else may join either list without a reason. Each
excused file carries the number of machine touches it has, so a new one in
an excused file fails like one anywhere else.
"""
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rust_scan  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "hide-core" / "src"


def scanned() -> list:
    """The public core production tree."""
    return [CORE]

# What reaching a machine looks like, with what to do instead.
BANNED = [
    (r"\b(ureq|reqwest|hyper|attohttpc|isahc|curl)\b",
     "uses an HTTP client; ask the core own node instead"),
    (r"\bstd::process\b(?!::id\(\))|\bCommand::new\b|\bprocess::Command\b",
     "starts a process; ask a node (`Call::*`) instead"),
    (r"\bstd::fs\b|(?<![\w:])fs::|\bFile::(open|create)\b|\bOpenOptions\b",
     "touches a file; ask a node, or keep it in one of the core's stores"),
    (r"\.(exists|is_file|is_dir|canonicalize|metadata|symlink_metadata|read_dir|read_link)\(\)",
     "reads the file system; ask a node"),
    (r"\bcap_std\b", "opens a directory capability; ask a node"),
    (r"\bhide_host::", "calls node code in process; go through `NodeLink`"),
    # Checking the type of an already returned error does no I/O.
    (r"\bhide_platform::(?:(?:process|watch|ipc)\b"
     r"|fs\b(?!::(?:below::is_refusal|in_use::held_by_another)\b))",
     "uses the platform layer's machine access; that is a node's"),
    (r"\bhide_project::(resolve|facts|git)\b",
     "reads a folder; ask a node for `Call::Project`"),
    (r"\bhide_session::(SessionCatalog|SessionCursor|read_bounded|search_read)\b"
     r"|\bhide_session::(links::(candidates|read)|label_transcript::read|session_activity::read)\b",
     "reads session files; ask the node that holds them"),
    (r"\blibc::", "calls the operating system; that is a node's"),
    (r"\bUnixStream\b|\bTcpStream\b|\bLocalSocketConnector\b",
     "opens a socket; a node holds the Herdr connection"),
    (r"\bstd::net\b|\bUnixListener\b|\bTcpListener\b",
     "listens on the network; that is a node's"),
    (r"\btokio::(fs|process|net)\b", "reaches the machine through tokio; ask a node"),
    (r"\.(try_exists|is_symlink)\(\)", "reads the file system; ask a node"),
    (r"\b(std::)?env::(current_exe|current_dir|set_current_dir|home_dir)\b",
     "reads where this process runs; that is a node's"),
    (r"\bhide_ai::settings::(load|save)\b",
     "reads or writes the AI choice file; keep it in one of the core's stores"),
]

# The core's own stores and their plumbing: state the core owns and moves
# with it (PRD core-host-node D-10), never a fact of the machine it runs on.
# Each entry is the number of machine touches the file has and why.
STORES = {
    "hide-core/src/persistence.rs": (
        10,
        "the core's UI state file, including durable directory/write receipts "
        "with the durable writer's own access type, the state folder's identity "
        "that keeps its directory receipt once per folder, the write error's "
        "phase before sleeping-session effects, and the read of "
        "the nodes that dial a core moved before 1.2.0, asked with no core running",
    ),
    "hide-core/src/workspace_views.rs": (6, "the core's saved View layouts"),
    "hide-core/src/delivery/ledger.rs": (
        15,
        "the core's delivery ledger: its state folder's durability at start, "
        "and the old JSON file builds before the store kept it in, read once",
    ),
    "hide-core/src/delivery/store.rs": (
        4,
        "the core's delivery ledger store (letters, registrations, spawns), "
        "made private, and the old JSON file beside it looked for to import",
    ),
    "hide-core/src/labels/store.rs": (3, "the core's agent label store"),
    "hide-core/src/labels/import.rs": (1, "reads the core's own earlier label store once"),
    "hide-core/src/links/store.rs": (6, "the core's link graph store"),
    "hide-core/src/suggestions/store.rs": (
        5,
        "the core's suggestion store (records, notebooks, settings), set aside "
        "and rebuilt when it cannot be read, and read beside its worker for the "
        "Projects whose Hide AI is off, a store not made yet holding none",
    ),
    "hide-core/src/usage_ledger/store.rs": (1, "the core's usage ledger and retained daily totals"),
    "hide-core/src/local_issues.rs": (5, "the core's local issue store"),
    "hide-core/src/mission_events.rs": (
        2,
        "the core's per-mission event logs; an ended mission's log is deleted or "
        "swept, and each log is written through latest_file; "
        "the same writer then asks mission_store to write the mission files "
        "after the logs they go with",
    ),
    "hide-core/src/mission_store.rs": (
        9,
        "the core's mission bodies and index, split from missions.json: reads "
        "the index, sweeps orphan bodies, creates the mission folder and "
        "atomically replaces its private files; "
        "explicit shelf reads run outside the runtime lock; startup streams "
        "and reconciles and trims index rows through the same writer before sweeping, "
        "and committed shelf eviction also deletes its owned history",
    ),
    "hide-core/src/latest_file.rs": (
        10,
        "the write and read of a core store that keeps only its latest value "
        "(the saved GitHub answers, the panes held as a draft, the automations), "
        "the one copy a store keeps of the file a schema conversion read, "
        "the file a store could not read set aside beside it after checking that it "
        "opens and for collisions, "
        "and the file a store of many files removes after what was handed before it",
    ),
    "hide-core/src/desk/thread_store.rs": (
        5,
        "Hide Bot's thread store (ADR 0066): its folder and the one owner-only "
        "copy of desk.json the move to thread 1 keeps, each thread file written "
        "through the store's one writer, and at start the thread files no index "
        "line names, listed and removed",
    ),
    "hide-core/src/desk/thread_store/archive.rs": (
        1,
        "Hide Bot's older thread parts and cursor pages (ADR 0066), written "
        "durably by the existing thread writer and removed under its folder",
    ),
    "hide-core/src/desk/bots.rs": (
        4,
        "Hide Bot's bots (PRD Hide Bot 2 D-17): each made bot's folder under "
        "Desk's folder in the core's state folder, made or judged and removed "
        "name by name with no link through the platform layer's folder below "
        "(`hide_platform::fs::below`), its replaced or deleted picture removed "
        "from Desk's sent files only, and Desk's folder read once at start "
        "with its links followed so no spelling of it becomes a project (B31)",
    ),
    "hide-core/src/diagnostics.rs": (7, "the core's own log file"),
    "hide-core/src/engine/own/store.rs": (
        7,
        "the core's own engine's saved layout beside the core's state file "
        "(PRD engine-bundle-3-core-owns D-6): written with the durable "
        "writer's own access type, and a file it cannot use moved into its "
        "backups folder, the newest three kept (read through latest_file)",
    ),
    "hide-core/src/herdr_import.rs": (
        10,
        "the core's record of a Herdr session's move beside the engine's saved "
        "layout (PRD engine-bundle-4-herdr-removal D-25) and the save a "
        "device's node read, kept there until the next start imports it, both "
        "written with the durable writer's own access type; and the core's "
        "delivery ledger, whose registrations the move hands over before the "
        "core runs",
    ),
    "hide-core/src/labels/mod.rs": (
        1,
        "reads the operator's AI choice, a core store beside the core's "
        "state file (`hide_ai::settings`)",
    ),
    "hide-core/src/session_sync/coordinator.rs": (
        2,
        "reads and writes the operator's AI choice, a core store beside the "
        "core's state file (`hide_ai::settings`)",
    ),
    "hide-core/src/node_migration.rs": (
        20,
        "converts the core's own stores to node ids once, where they were "
        "written, before any link exists (PRD core-host-node D-10), including "
        "listing the split mission folder's bodies and index for rewriting, "
        "and looks for the delivery ledger's store and its old file, which "
        "it imports first and never writes; lists and removes its own oldest "
        "backup folders past their cap (with-hide/hide#3154)",
    ),
    "hide-core/src/node_migration/devices.rs": (
        10,
        "renames a dialed device an earlier build registered under its SSH "
        "alias to its machine id in the core's own stores and its engine "
        "folder, once, where they were written, before the core starts on "
        "them, resuming from its journal beside them",
    ),
    "hide-core/src/memory_hook.rs": (
        1,
        "looks whether the core's Memory store exists before asking a node, "
        "a core store beside the core's state file",
    ),
    "hide-core/src/global_instruction.rs": (
        16,
        "the Hide global instruction beside the core's state file: "
        "read as a regular file, a link "
        "followed only to an existing text file, and written with the checked "
        "save so an edit the operator made meanwhile is kept",
    ),
}

# What a later layer of the PRD moves to a node, with that layer. Each entry
# goes in the change that moves it; the check fails once a listed file no
# longer reaches a machine, so a stale entry cannot linger.
LATER_LAYERS = {}

# Fixtures that are built for tests and never shipped.
FIXTURES = {
}


def test_only(path: pathlib.Path) -> bool:
    tree = next(root for root in scanned() if path.is_relative_to(root))
    return rust_scan.test_file(path.relative_to(tree).as_posix())


def test_modules() -> set:
    """Module files a parent declares behind `#[cfg(test)]`, which only a
    test build compiles."""
    return rust_scan.test_modules(ROOT, scanned())


def findings(path: pathlib.Path) -> list:
    relative = path.relative_to(ROOT).as_posix()
    text = rust_scan.strip_test_items(rust_scan.strip(path.read_text()))
    found = []
    for number, line in enumerate(text.splitlines(), 1):
        for pattern, advice in BANNED:
            if re.search(pattern, line):
                found.append(f"{relative}:{number}: {line.strip()}\n    {advice}")
    return found


def main() -> int:
    failures = []
    excused = {**STORES, **LATER_LAYERS}
    for listed in sorted({**excused, **FIXTURES}):
        if not (ROOT / listed).exists():
            failures.append(f"{listed}: listed as excused but no longer exists; remove the entry")
    tests = test_modules()
    for path in sorted(path for tree in scanned() for path in tree.rglob("*.rs")):
        relative = path.relative_to(ROOT).as_posix()
        if test_only(path) or relative in tests or relative in FIXTURES:
            continue
        found = findings(path)
        if relative in excused:
            allowed, reason = excused[relative]
            if not found:
                failures.append(
                    f"{relative}: listed as excused ({reason}) but reaches no machine; remove the entry"
                )
            elif len(found) != allowed:
                failures.append(
                    f"{relative}: listed with {allowed} machine touch(es) ({reason}) but has "
                    f"{len(found)}; move a new one to a node, or change the count with its reason\n"
                    + "\n".join(found)
                )
            continue
        failures.extend(found)
    if failures:
        print("The core reaches the machine directly (PRD core-host-node D-21):", file=sys.stderr)
        print("\n".join(failures), file=sys.stderr)
        print(f"{len(failures)} finding(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
