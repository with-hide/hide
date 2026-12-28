#!/usr/bin/env bash
# An agent's account folders are named in one place: its definition's
# `[account]` (`hide-agent-adapter/agents/*.toml`), which
# `hide_agent_adapter::resolve` reads for every caller (docs/ARCHITECTURE.md,
# Agent profiles and accounts). This check fails when production Rust names
# one of those folders anywhere else, so a reader or an installer cannot
# fix an agent's folder again and miss the account a profile runs in.
#
# What it reads: every string literal of production Rust, and every path
# built from several of them (a `.join("…")` chain, an array of literals);
# comments, test files, a module behind `#[cfg(test)]` and every item behind
# it are left out, as `scripts/rust_scan.py` reads them, and so are the root
# `agents/` and `vendor/` folders and build output. What it allows: a module that
# is one agent's own (its file or folder is named after the agent), which
# handles what only that agent does with the folder the account names; and
# the files listed in ALLOWED below, each with its reason.
#
# Usage: scripts/check-agent-folders.sh [root]   (root defaults to the checkout)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="${1:-$here/..}"

exec python3 - "$here" "$root" <<'PY'
import pathlib
import re
import sys

sys.path.insert(0, sys.argv[1])
import rust_scan  # noqa: E402

ROOT = pathlib.Path(sys.argv[2]).resolve()

# The checkout this script is in, whose definition files name each agent's
# folders on every system and what its own module is named after. A retired
# agent's folders (`.gemini` alone, `.cursor`) are not an account's.
DEFINITIONS = pathlib.Path(sys.argv[1]).parent
NAMES = rust_scan.agent_names(DEFINITIONS)
# A path in Rust source has `/`, `\` in a raw string or `\\` in another.
SEPARATOR = r"[/\\]+"
FOLDERS = rust_scan.agent_folders(DEFINITIONS)
FOLDER = re.compile(
    rf"(?:^|{SEPARATOR})("
    + "|".join(SEPARATOR.join(re.escape(part) for part in folder.split("/")) for folder in sorted(FOLDERS))
    + rf")(?:$|{SEPARATOR})"
)

# Files that may name an agent's folder, each with why.
ALLOWED = {
    "hide-platform/src/programs.rs":
        "the folders vendors' installers put a program in, Hermes's on "
        "Windows below its account's folder",
    "hide-agent-adapter/src/declarations.rs":
        "each agent's Rust declaration: the documented install routes an "
        "update is told apart by and the configuration files a journey "
        "watches, which are the vendor's install layout, not an account's places",
    "hide-agent-adapter/src/journey.rs":
        "the journey's fake home: Grok's stop observer file, which the "
        "journey writes into the fake account it lays out",
}

# Folders whose Rust is not Hide's own production code: at the checkout's
# root, the local-only harness namespace and the vendored crates; anywhere,
# build output.
ROOT_SKIPPED = {"agents", "vendor", ".git"}
SKIPPED = {"target", "node_modules", "dist", "out"}


def rust_files():
    for path in sorted(ROOT.rglob("*.rs")):
        relative = path.relative_to(ROOT)
        if relative.parts[0] in ROOT_SKIPPED or SKIPPED.intersection(relative.parts[:-1]):
            continue
        yield relative.as_posix(), path


LITERAL = re.compile(r'(?<![A-Za-z0-9_])b?r(#*)"(.*?)"\1|b?"((?:\\.|[^"\\])*)"', re.S)
# A path built from several literals: a chain of `.join("…")` calls, or an
# array of literals (`[".gemini", "config"]`), read as the names joined
# by `/`.
QUOTED = r'"(?:\\.|[^"\\])*"'
JOINS = re.compile(r"(?:\.join\(\s*" + QUOTED + r"\s*\)\s*){2,}")
ARRAY = re.compile(r"\[\s*" + QUOTED + r"(?:\s*,\s*" + QUOTED + r")+\s*,?\s*\]")


def built_paths(text: str):
    """Each path `text` builds from several literals, with where it starts."""
    for pattern in (JOINS, ARRAY):
        for match in pattern.finditer(text):
            names = [name[1:-1] for name in re.findall(QUOTED, match.group(0))]
            yield match.start(), "/".join(names)


def main() -> int:
    trees = [ROOT]
    tested = rust_scan.test_modules(ROOT, trees)
    failures = []
    for relative, path in rust_files():
        if rust_scan.test_file(relative) or relative in tested:
            continue
        if relative in ALLOWED or rust_scan.agent_module(relative, NAMES):
            continue
        source = path.read_text(errors="replace")
        text = rust_scan.strip_test_items(
            rust_scan.strip(source), rust_scan.strip(source, keep_literals=True)
        )
        found = [
            (match.start(), match.group(2) if match.group(2) is not None else match.group(3))
            for match in LITERAL.finditer(text)
        ]
        for start, content in found + list(built_paths(text)):
            if match := FOLDER.search(content):
                folder = re.sub(SEPARATOR, "/", match.group(1))
                line = text.count("\n", 0, start) + 1
                failures.append(f"{relative}:{line}: names {FOLDERS[folder]}'s folder ~/{folder}: {content!r}")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        print(
            "\nAn agent's folders come from its definition's [account] through "
            "hide_agent_adapter::resolve (Account::path, AgentAdapter::place_in); "
            "agent-specific handling belongs in that agent's own module "
            "(scripts/check-agent-folders.sh). A folder that is not the agent's alone, since other "
            "programs keep theirs in it, goes in SHARED_FOLDERS (scripts/rust_scan.py).",
            file=sys.stderr,
        )
        return 1
    print("agent folders: named only in agent definitions and agent modules")
    return 0


sys.exit(main())
PY
