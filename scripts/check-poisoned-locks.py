#!/usr/bin/env python3
"""No new place in the daemon gives up on a lock a panic poisoned (ADR 0006, A panic in the daemon).

A panic while a thread holds a lock poisons it for the rest of the process. The
daemon goes on after a panic, so a place that reads the poison as a failure
(`let Ok(guard) = runtime.lock() else { return }`, `.lock().ok()?`,
`.lock().unwrap()`) stops working for good while the app looks alive. A lock is
taken with `recover::lock`; a crate below `hide-core`, and a condvar wait that
hands the guard back, take it with `PoisonError::into_inner`.

Read here: the production Rust of every crate the daemon runs (`TREES`);
comments, literals and test code are left out. Counted: `lock()`, `try_lock()`,
`wait_timeout(...)`, `wait_while(...)` and `wait_timeout_while(...)` whose result
is matched on, unwrapped or turned into an error or a default. `self.lock()` is a
type's own method, not a mutex. `wait(...)` is not read, since a child, a ticket
and a condvar all spell it so.

`scripts/poisoned-locks-baseline.json` holds how many each file has today, never a
line number. A file fails when it has more; `--lower` brings the numbers down, and
`--base REF` (CI: `HEAD^1`) also refuses a number higher than REF's, a renamed file
carrying its old file's.
"""
import argparse
import json
import pathlib
import re
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rust_scan  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "scripts" / "poisoned-locks-baseline.json"
TREES = tuple(
    f"{crate}/src"
    for crate in (
        "hide-agent-adapter", "hide-agent-hooks", "hide-ai", "hide-core", "hide-desk", "hide-holder-protocol",
        "hide-host", "hide-kit", "hide-memory", "hide-node", "hide-node-link", "hide-peer", "hide-peer-iroh",
        "hide-peer-protocol", "hide-platform", "hide-project", "hide-relay-protocol", "hide-screen-rules",
        "hide-session", "hide-shell", "hide-voice", "hided",
    )
)

TAKEN = re.compile(r"(?<!\bself)\.\s*(?:(?:try_)?lock\s*\(\s*\)|wait_(?:timeout_while|timeout|while)\s*(?=\())")
GIVES_UP = re.compile(
    r"\s*(?:\?|\.\s*(?:ok|err|map|map_err|map_or|map_or_else|and_then|is_ok|is_err|is_ok_and|is_err_and"
    r"|expect|unwrap|unwrap_or|unwrap_or_default|unwrap_or_else|ok_or|ok_or_else|or_else)\b)"
)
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
    """The 1-based lines where the production code of `raw` gives up on a poisoned lock."""
    code = rust_scan.strip_test_items(rust_scan.strip(raw))
    lines = []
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
        lines.append(code.count("\n", 0, match.start()) + 1)
    return lines


def measure() -> dict:
    trees = [ROOT / tree for tree in TREES if (ROOT / tree).is_dir()]
    test_modules = rust_scan.test_modules(ROOT, trees)
    found = {}
    for path in sorted(path for tree in trees for path in tree.rglob("*.rs")):
        relative = path.relative_to(ROOT).as_posix()
        if rust_scan.test_file(relative) or relative in test_modules:
            continue
        lines = give_ups(path.read_text(encoding="utf-8"))
        if lines:
            found[relative] = lines
    return found


def git(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True, timeout=10)


def raised(baseline: dict, ref: str) -> list:
    """The numbers of `baseline` higher than the one `ref` holds for the file."""
    if git("rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}").returncode != 0:
        raise SystemExit(f"--base {ref}: not a commit this checkout has")
    shown = git("show", f"{ref}:{BASELINE.relative_to(ROOT).as_posix()}")
    if shown.returncode != 0:
        return []  # The change that introduces the baseline.
    base = json.loads(shown.stdout)
    renames = {}
    for line in git("diff", "-M", "--name-status", "--diff-filter=R", ref).stdout.splitlines():
        _, old, new = line.split("\t")
        renames[new] = old
    out = []
    for relative, count in sorted(baseline.items()):
        allowed = base.get(relative, base.get(renames.get(relative, ""), 0))
        if count > allowed:
            out.append(f"{BASELINE.name}: {relative} is {count}, up from {allowed}; it only goes down")
    return out


def main(argv: list) -> int:
    parser = argparse.ArgumentParser(description="Refuse a new place that gives up on a poisoned lock.")
    parser.add_argument("--lower", action="store_true", help="bring the baseline down to what there is now")
    parser.add_argument("--base", metavar="REF", help="also refuse a baseline number higher than REF's (CI: HEAD^1)")
    args = parser.parse_args(argv)
    found = measure()
    baseline = json.loads(BASELINE.read_text())
    if args.lower:
        kept = {path: min(count, len(found[path])) for path, count in baseline.items() if path in found}
        BASELINE.write_text(json.dumps(kept, indent=2, sort_keys=True) + "\n")
        print(f"{BASELINE.name}: {sum(kept.values())} left")
        return 0
    failures = [
        f"{path}: {len(lines)} place(s) give up on a poisoned lock; the baseline allows "
        f"{baseline.get(path, 0)} (lines {', '.join(map(str, lines))})"
        for path, lines in found.items() if len(lines) > baseline.get(path, 0)
    ]
    if args.base:
        failures += raised(baseline, args.base)
    if failures:
        print("\n".join(failures), file=sys.stderr)
        print(
            "Take the lock with `recover::lock` (hide-core/src/recover.rs), or below hide-core with "
            "`.unwrap_or_else(PoisonError::into_inner)`, which go on after a panic; "
            "docs/adr/0006-resident-process-ownership.md, A panic in the daemon.",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
