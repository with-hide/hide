#!/usr/bin/env python3
"""Moves each pin of contracts/agent-clis.json to the latest release the
nightly's agent canary passed, for the weekly `agent pins` job
(`.github/workflows/agent-pins.yml`).

Usage: agent-cli-pins.py --body <body.md> [--run-url <url>]

The "Agent CLI support record" (`scripts/agent-canary-record.py`, issue
#2552) keeps, per agent, the latest release the canary checked as
`scripts/agent-cli-latest.py` read it (its version, and agy's file and sha512
for each system) and whether it passed on every system the record holds. A
pin moves to that release only when it passed and is newer than the pin; a
failing or unknown agent, and one whose record names no release yet, keeps
its pin. Every pin, moved or kept, must stay at or above the agent's
`minimum_version` in contracts/agent-journey.json, or nothing is written.
When a pin moves, the table is rewritten in place and `<body.md>` gets the
pull request's body; when none does, nothing is written and the job opens
nothing. Standard output says why each agent moved or stayed.
"""

import argparse
import importlib.util
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import clis  # noqa: E402
from agent_journey.contract import active_rows, load_contract  # noqa: E402

_RECORD = importlib.util.spec_from_file_location("agent_canary_record", ROOT / "scripts/agent-canary-record.py")
record = importlib.util.module_from_spec(_RECORD)
_RECORD.loader.exec_module(record)

VERSION = re.compile(r"^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.]+))?$")


def order(text):
    """A version's sort key: a prerelease sorts below its release."""
    found = VERSION.match(text or "")
    if not found:
        raise ValueError(f"{text!r} is not a version")
    major, minor, patch, pre = found.groups()
    return int(major), int(minor), int(patch), pre is None, pre or ""


def moves(pins, state, contract):
    """The pin table after the move, and per agent `(pin, new or None, why)`."""
    table, found = dict(pins), {}
    for row in active_rows(contract):
        agent, kind = row["id"], row["agent_cli"]
        pin = pins[kind]["version"]
        entry = state["agents"].get(agent)
        release = (entry or {}).get("release")
        if entry is None:
            why = "not in the support record"
        elif entry["status"] != "pass":
            why = f"{entry['checked']} is {entry['status']} in the support record"
        elif release is None:
            why = f"the support record names no release of {entry['checked']} yet"
        elif order(release["version"]) <= order(pin):
            why = "no newer release passed"
        else:
            table[kind] = {**pins[kind], **release}
            names = sorted(entry["systems"])
            systems = ", ".join(names[:-1]) + " and " + names[-1] if len(names) > 1 else names[0]
            found[agent] = (pin, release["version"], f"passed on {systems} ({entry['last_pass_date']})")
            continue
        found[agent] = (pin, None, why)
    for row in active_rows(contract):
        held = table[row["agent_cli"]]["version"]
        if order(held) < order(row["minimum_version"]):
            raise ValueError(f"{row['id']}: the pin {held} is below its minimum_version {row['minimum_version']}")
    return table, found


def body(found, run_url):
    """The pull request's body, in the repository's template."""
    moved = sorted((agent, item) for agent, item in found.items() if item[1])
    kept = sorted((agent, item) for agent, item in found.items() if not item[1])
    issue = record.RECORD_ISSUE
    lines = [
        f"Related: #{issue}",
        "",
        "## Summary",
        "",
        "### Problem",
        "",
        "Every CI lane installs the agent CLI versions `contracts/agent-clis.json` pins, while an operator who "
        "updates installs each vendor's latest release.",
        f"The nightly agent canary passed newer releases on every system it measured (#{issue}); "
        "this weekly pull request moves those pins to them.",
        "",
        "| Agent | Pinned | Moves to | Canary |",
        "| --- | --- | --- | --- |",
        *(f"| `{agent}` | {pin} | {new} | {why} |" for agent, (pin, new, why) in moved),
        "",
        *(["Kept at the pin:", "", *(f"- `{agent}` {pin}: {why}" for agent, (pin, _, why) in kept), ""]
          if kept else []),
        "Same for the user: only the agent CLI versions CI installs and measures move.",
        "",
        "## Not verified",
        "",
        "- The canary runs the journey on Linux and macOS and holder restart on Linux, macOS and Windows; "
        "this pull request's `agent CLIs` lane also installs every pin on Linux and Windows, and its "
        "`agent journey fake model` lane runs the moved agents on all three.",
        "- The canary runs the fake-model journey; a real login is measured by the daily real-login journey "
        "on main after the merge.",
        "",
        "<details><summary>Evidence</summary>",
        "",
        f"- **Verified**: the support record #{issue} holds a pass on every system for each moved release.",
        "- **Generated**: `contracts/agent-clis.json`, by `scripts/agent-cli-pins.py` from the support record.",
        *([f"- Job: {run_url}"] if run_url else []),
        "",
        "</details>",
    ]
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--body", type=Path, required=True, help="where the pull request's body goes")
    parser.add_argument("--run-url", default="")
    args = parser.parse_args(argv)
    pinned = json.loads(clis.PINNED.read_text())
    state = record.read_state(record.record_issue())
    try:
        table, found = moves(pinned["clis"], state, load_contract(ROOT))
    except ValueError as error:
        print(f"::error title=agent pins::{error}", file=sys.stderr)
        return 1
    for agent, (pin, new, why) in sorted(found.items()):
        print(f"{agent}: {pin} -> {new} ({why})" if new else f"{agent}: stays at {pin} ({why})")
    if table == pinned["clis"]:
        print("every pin is current")
        return 0
    clis.PINNED.write_text(json.dumps({**pinned, "clis": table}, indent=2) + "\n")
    args.body.write_text(body(found, args.run_url))
    return 0


if __name__ == "__main__":
    sys.exit(main())
