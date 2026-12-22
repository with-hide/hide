#!/usr/bin/env python3
"""Run every test of the repository's scripts, one process per test file, side by side.

    python3 scripts/run-script-tests.py            # every scripts/tests/test_*.py
    python3 scripts/run-script-tests.py ci_plan    # the files whose name holds a word

`policy` runs this on every pull request (docs/TESTING.md, "Which lanes a pull
request runs"). In one process the suite took 4.5 minutes of a runner's four
processors' time on one of them, and a pull request that changes only a
document waited for nothing else. As many files run at once as the machine has
processors, the largest first, so a long file does not start last.

No file reads this account's Git configuration, as on a runner, where there
is none: a signing key asked for by several files at once refuses some of them.

A file's output is printed whole once it ends, only when it failed; the last
lines name the tests that ran and the files that took longest. A failed file, and
a file that ran no test, fail the run.
"""
from concurrent.futures import ThreadPoolExecutor, as_completed
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parent.parent
TESTS = ROOT / "scripts" / "tests"
RAN = re.compile(r"^Ran (\d+) tests? in ", re.M)


def run_file(path):
    """One test file in a process of its own: its name, exit status, tests run, seconds and output."""
    started = time.monotonic()
    result = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(path.parent), "-p", path.name],
        cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        env={**os.environ, "GIT_CONFIG_GLOBAL": os.devnull})
    output = result.stdout.decode("utf-8", "replace")
    ran = RAN.findall(output)
    return path.name, result.returncode, int(ran[-1]) if ran else 0, time.monotonic() - started, output


def run(paths, workers):
    """Whether every file passed with at least one test."""
    results = []
    with ThreadPoolExecutor(workers) as pool:
        for done in as_completed([pool.submit(run_file, path) for path in paths]):
            name, status, count, seconds, output = done.result()
            results.append((seconds, name, count))
            if status != 0 or count == 0:
                results[-1] += (True,)
                print(f"::group::{name} failed (exit {status}, {count} tests)\n{output}\n::endgroup::", flush=True)
    failed = sorted(result[1] for result in results if len(result) == 4)
    slowest = ", ".join(f"{name} {seconds:.0f} s" for seconds, name, *_ in sorted(results, reverse=True)[:5])
    print(f"ran {sum(result[2] for result in results)} tests in {len(results)} files, {workers} at once; slowest: {slowest}")
    if failed:
        print(f"failed: {', '.join(failed)}", file=sys.stderr)
    return not failed


def main():
    words = sys.argv[1:]
    paths = [path for path in TESTS.glob("test_*.py") if not words or any(word in path.name for word in words)]
    if not paths:
        print(f"no file of {TESTS.relative_to(ROOT)} matches {words}", file=sys.stderr)
        sys.exit(2)
    paths.sort(key=lambda path: (-path.stat().st_size, path.name))
    sys.exit(0 if run(paths, os.cpu_count() or 1) else 1)


if __name__ == "__main__":
    main()
