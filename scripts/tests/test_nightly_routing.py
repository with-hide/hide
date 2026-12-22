"""Each nightly browser/desktop suite runs once, with OS-only dispatch preserved.

Read the actual calling workflows, including verify's calls. The small adapter
below models GitHub's expression boundary for these jobs; actionlint checks the
workflow syntax separately. Expected suites come from docs/TESTING.md, not the
workflow's current matrix.
"""
from collections import Counter
import importlib.util
import json
from pathlib import Path
import re
import unittest

import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github/workflows"
spec = importlib.util.spec_from_file_location("ci_plan", ROOT / "scripts/ci-plan.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)


def expression(value, lane, system=""):
    """`lane` is the run's lane, as nightly-scope chose it from the hand run's
    input or the schedule's cron line."""
    if not isinstance(value, str) or not value.startswith("${{"):
        return value
    scope = ci.nightly_scope(lane)
    code = re.sub(r"needs\.scope\.outputs\.([a-z-]+)",
                  lambda match: repr(json.dumps(scope[match.group(1)])), value[3:-2])
    code = code.replace("matrix.system", repr(system))
    code = code.replace("&&", " and ").replace("||", " or ")
    return eval(code, {"__builtins__": {}, "fromJSON": json.loads, "contains": lambda items, item: item in items})


def suites(lane):
    nightly = yaml.safe_load((WORKFLOWS / "nightly.yml").read_text())["jobs"]
    verify = yaml.safe_load((WORKFLOWS / "pr.yml").read_text())["jobs"]
    found = []

    def add(job, system=""):
        name = job["uses"].rsplit("/", 1)[-1]
        if name not in ("web-e2e.yml", "desktop-e2e.yml"):
            return
        called = yaml.safe_load((WORKFLOWS / name).read_text())
        defaults = called[True]["workflow_call"]["inputs"]
        values = {key: item.get("default") for key, item in defaults.items()}
        values.update({key: expression(value, lane, system) for key, value in job.get("with", {}).items()})
        if values["shards"] == 0:
            return  # Only the builds a later call's shards run on: no suite.
        found.append((name, values["runner"], values["grep"], values["shards"], values.get("keep-screenshots", False)))

    for job in nightly.values():
        uses = job.get("uses", "")
        if not uses or not expression(job.get("if", True), lane):
            continue
        if uses.endswith("/pr.yml"):
            # Nightly's non-PR call plans every web and desktop lane. The plan
            # and its required-gate enforcement are held by test_ci_plan.py.
            for nested in verify.values():
                if "uses" in nested:
                    add(nested)
        elif "strategy" in job:
            for system in expression(job["strategy"]["matrix"]["system"], lane):
                add(job, system)
        else:
            add(job)
    return Counter(found)


WEB_LINUX = ("web-e2e.yml", "ubuntu-latest", "", 16, False)
# The Windows `@platform` suite is sharded by this system's own durations, in
# `verify` and in the nightly's own call alike, and the macOS one by its own in
# the nightly: on one shard each outgrew its step's 20-minute cap
# (docs/TESTING.md, "Balancing the e2e shards").
WEB_MACOS = ("web-e2e.yml", "macos-15", "@platform", 2, False)
WEB_WINDOWS = ("web-e2e.yml", "windows-latest", "@platform", 3, False)
DESKTOP_MACOS = ("desktop-e2e.yml", "macos-15", "", 2, False)
DESKTOP_LINUX = ("desktop-e2e.yml", "ubuntu-latest", "@platform", 1, True)
DESKTOP_WINDOWS = ("desktop-e2e.yml", "windows-latest", "@platform", 1, True)


class NightlyRouting(unittest.TestCase):
    def test_schedule_and_all_run_each_suite_once(self):
        expected = Counter([WEB_LINUX, WEB_MACOS, WEB_WINDOWS, DESKTOP_MACOS, DESKTOP_LINUX, DESKTOP_WINDOWS])
        # Monday and Thursday's schedule, and a hand run of `all`.
        self.assertEqual(ci.NIGHTLY_SCHEDULES["17 17 * * 0,3"], "all")
        self.assertEqual(suites("all"), expected)

    def test_the_other_days_run_linux_and_windows_and_no_macos_suite(self):
        self.assertEqual(ci.NIGHTLY_SCHEDULES["17 17 * * 1,2,4,5,6"], "daily")
        self.assertEqual(suites("daily"), Counter([WEB_WINDOWS, DESKTOP_LINUX, DESKTOP_WINDOWS]))

    def test_os_only_dispatch_keeps_its_suites_without_starting_other_systems(self):
        for lane, expected in (
            ("linux", [DESKTOP_LINUX]),
            ("macos", [WEB_MACOS, DESKTOP_MACOS]),
            ("windows", [WEB_WINDOWS, DESKTOP_WINDOWS]),
            ("agy", []),
        ):
            with self.subTest(lane=lane):
                self.assertEqual(suites(lane), Counter(expected))


if __name__ == "__main__":
    unittest.main()
