#!/usr/bin/env python3
"""No place in the daemon gives up on a lock a panic poisoned (ADR 0006, A panic in the daemon).

A panic while a thread holds a lock poisons it for the rest of the process. The
daemon goes on after a panic, so a place that reads the poison as a failure
(`let Ok(guard) = runtime.lock() else { return }`, `.lock().ok()?`,
`.lock().unwrap()`) stops working for good while the app looks alive. A lock is
taken with `recover::lock`; a crate below `hide-core`, and a condvar wait that
hands the guard back, take it with `PoisonError::into_inner`.

Read here: the production Rust of every workspace crate `hided` links; comments, literals and test code are left out. Refused: `lock()`, `try_lock()`,
`wait_timeout(...)`, `wait_while(...)` and `wait_timeout_while(...)` whose result
is matched on, unwrapped or turned into an error or a default. `self.lock()` is a
type's own method, not a mutex; the lock inside that method is read. `wait(...)`
is not read, since a child, a ticket and a condvar all spell it so.

`NOT_A_MUTEX` names the locks nothing poisons: a file's, and an async runtime's.
"""
import pathlib
import re
import sys
import tomllib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rust_scan  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
# (file, what the lock is taken on): why a panic does not poison it.
NOT_A_MUTEX = {
    ("hide-host/src/label_lock.rs", "file"): "a file lock",
    ("hide-platform/src/fs/lock.rs", "file"): "a file lock",
    ("hide-node/src/ssh/host.rs", "inner.writer"): "a tokio mutex",
}

TAKEN = re.compile(r"(?<!\bself)\.\s*(?:(?:try_)?lock\s*\(\s*\)|wait_(?:timeout_while|timeout|while)\s*(?=\())")
GIVES_UP = re.compile(
    r"\s*(?:\?|\.\s*(?:ok|err|map|map_err|map_or|map_or_else|and_then|is_ok|is_err|is_ok_and|is_err_and"
    r"|expect|unwrap|unwrap_or|unwrap_or_default|unwrap_or_else|ok_or|ok_or_else|or_else)\b)"
)
RECEIVER = re.compile(r"([\w.]+)\s*$")
# The statement the lock is taken in reads its result as a pattern.
MATCHED = re.compile(r"(?:\b(?:Ok|Err)\s*\((?:[^()]|\([^()]*\))*\)\s*=|\bmatch\b)[^;{}]*$")


def closing(text: str, opening: int) -> int:
    """The index after the bracket that closes the one at `opening`."""
    pairs, depth = {"(": ")", "{": "}"}, 0
    opened, closed = text[opening], pairs[text[opening]]
    for index in range(opening, len(text)):
        if text[index] == opened:
            depth += 1
        elif text[index] == closed:
            depth -= 1
            if depth == 0:
                return index + 1
    return len(text)


def give_ups(raw: str) -> list:
    """Where the production code of `raw` gives up on a poisoned lock: (1-based line, what the lock is taken on)."""
    code = rust_scan.strip_test_items(rust_scan.strip(raw))
    places = []
    for match in TAKEN.finditer(code):
        end = match.end() if code[match.end() - 1] == ")" else closing(code, match.end())
        after = GIVES_UP.match(code, end)
        if after:
            method = after.group(0).strip()
            opening = code.find("(", after.end())
            if method.endswith("map"):  # `.map(|(guard, _)| guard)` before the same recovery
                rest = GIVES_UP.match(code, closing(code, opening))
                if rest and rest.group(0).strip().endswith("unwrap_or_else"):
                    method, opening = "unwrap_or_else", code.find("(", rest.end())
            if method.endswith("unwrap_or_else") and "into_inner" in code[opening:closing(code, opening)]:
                continue
        else:
            matched = MATCHED.search(code, max(0, match.start() - 400), match.start())
            if not matched:
                continue
            if matched.group(0).startswith("match"):
                body = code.find("{", end)
                if "into_inner" in code[body:closing(code, body)]:
                    continue
        receiver = RECEIVER.search(code, max(0, match.start() - 200), match.start())
        places.append((code.count("\n", 0, match.start()) + 1, receiver.group(1) if receiver else ""))
    return places


def linked(crate: str = "hided", seen: tuple = ()) -> tuple:
    """The folders of the workspace crates `crate` links, itself first; what only its tests or its build use is left out."""
    if crate in seen:
        return seen
    seen += (crate,)
    manifest = tomllib.loads((ROOT / crate / "Cargo.toml").read_text(encoding="utf-8"))
    for table in (manifest, *manifest.get("target", {}).values()):
        for dependency in table.get("dependencies", {}).values():
            if isinstance(dependency, dict) and "path" in dependency:
                folder = (ROOT / crate / dependency["path"]).resolve()
                seen = linked(folder.relative_to(ROOT.resolve()).as_posix(), seen)
    return seen


def main() -> int:
    trees = [tree for crate in linked() if (tree := ROOT / crate / "src").is_dir()]
    test_modules = rust_scan.test_modules(ROOT, trees)
    failures, unused = [], set(NOT_A_MUTEX)
    for path in sorted(path for tree in trees for path in tree.rglob("*.rs")):
        relative = path.relative_to(ROOT).as_posix()
        if rust_scan.test_file(relative) or relative in test_modules:
            continue
        for line, receiver in give_ups(path.read_text(encoding="utf-8")):
            if (relative, receiver) in NOT_A_MUTEX:
                unused.discard((relative, receiver))
            else:
                failures.append(f"{relative}:{line}: gives up on a poisoned lock")
    if failures:
        failures.append(
            "Take the lock with `recover::lock` (hide-core/src/recover.rs), or below hide-core with "
            "`.unwrap_or_else(PoisonError::into_inner)`, which go on after a panic; "
            "docs/adr/0006-resident-process-ownership.md, A panic in the daemon."
        )
    failures += [f"NOT_A_MUTEX: {path} takes no lock on `{receiver}` now; drop it" for path, receiver in sorted(unused)]
    if failures:
        print("\n".join(failures), file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
