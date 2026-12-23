#!/usr/bin/env python3
"""No npm package that ships in a Hide app has a high or critical advisory.

`pnpm audit` reads the lockfile against the npm registry's advisories. What
ships is what the members' `dependencies` reach, and Electron, which the
packager wants among `devDependencies` although its runtime is the app; the
build tools and test runners beside it reach no operator and are not judged.

It runs where `cargo deny` does: for a pull request that changes the lockfile
and nightly (docs/BUILD.md, "Licenses and advisories"). An advisory whose
fault reaches no code Hide calls, with its fix behind a pin, is listed under
`auditConfig.ignoreGhsas` in `pnpm-workspace.yaml` with that reason.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
REFUSED = ("high", "critical")


def refused(production, development):
    """The advisories that stop, one line each, from pnpm's two reports."""
    found = [*production["advisories"].values(),
             *(entry for entry in development["advisories"].values() if entry["module_name"] == "electron")]
    return sorted(
        f"{entry['module_name']} {', '.join(sorted({finding['version'] for finding in entry['findings']}))}: "
        f"{entry['severity']}, fixed in {entry['patched_versions']}, {entry['url']}"
        for entry in found if entry["severity"] in REFUSED
    )


def report(section):
    # pnpm exits 1 when it finds anything, so its answer is what says whether it ran.
    run = subprocess.run(["pnpm", "audit", section, "--json"], cwd=ROOT, capture_output=True, text=True, timeout=120)
    try:
        answer = json.loads(run.stdout)
        answer["advisories"].values()
    except (ValueError, KeyError, TypeError, AttributeError):
        sys.exit(f"pnpm audit {section} gave no report (exit {run.returncode}): {(run.stdout + run.stderr).strip()[:2000]}")
    return answer


def main():
    lines = refused(report("--prod"), report("--dev"))
    if lines:
        sys.exit("a package that ships has a high advisory; move it to the fixed version:\n" + "\n".join(lines))
    print("no package that ships has a high advisory")


if __name__ == "__main__":
    main()
