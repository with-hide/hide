"""The weekly `agent pins` job: a pin moves to the release the canary's
record says passed on every system, agy's files included, and a failing,
unknown or older release leaves it where it is."""

import importlib.util
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import clis  # noqa: E402
from agent_journey.contract import active_rows, load_contract  # noqa: E402


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


pins_script = load("agent_cli_pins", "scripts/agent-cli-pins.py")
record = pins_script.record
attribution = load("check_no_attribution", "scripts/check-no-attribution.py")
# The canary's fake journey and holder restart reports.
canary = load("agent_canary_tests", "scripts/tests/test_agent_canary.py")

CONTRACT = load_contract(ROOT)
KINDS = {row["id"]: row["agent_cli"] for row in active_rows(CONTRACT)}
AGY_FILES = {system: {"url": f"https://agy/99.0.0/{system}", "sha512": "ab" * 64} for system in clis.AGY_SYSTEMS}
PASS = ("pass", [])


def recorded(results, version="99.0.0"):
    """The record's state as the next job reads it back from the issue body,
    after a canary run that measured every CLI at `version` with `results`
    (`{agent: {system: verdict}}`, every other agent passing everywhere)."""
    releases = {kind: {"version": version, **({"files": AGY_FILES} if kind == "agy" else {})}
                for kind in KINDS.values()}
    verdicts = {agent: results.get(agent, {system: PASS for system in record.SYSTEMS}) for agent in KINDS}
    state = record.updated_state({"agents": {}}, CONTRACT, releases, verdicts, "2026-12-14")
    return record.read_state(record.render(state, {}, {}, "https://run"))


class Moves(unittest.TestCase):
    pins = clis.table()

    def test_a_release_that_passed_everywhere_replaces_the_pin_with_agys_files(self):
        table, found = pins_script.moves(self.pins, recorded({}), CONTRACT)
        self.assertEqual({kind: row["version"] for kind, row in table.items()}, {kind: "99.0.0" for kind in self.pins})
        self.assertEqual(table["agy"]["files"], AGY_FILES)
        # Only the release's fields move; how each CLI installs stays the pin's.
        self.assertEqual(table["claude"]["package"], self.pins["claude"]["package"])
        self.assertEqual(table["claude"]["install_scripts"], self.pins["claude"]["install_scripts"])
        self.assertEqual(found["codex"], (self.pins["codex"]["version"], "99.0.0", "passed on linux, macos and windows (2026-12-14)"))

    def test_a_failing_unknown_or_older_release_keeps_the_pin(self):
        state = recorded({"codex": {"linux": ("fail", ["linux: composer is fail"]), "macos": PASS},
                          "pi": {"linux": PASS, "macos": ("unknown", ["macos: no report"])}})
        table, found = pins_script.moves(self.pins, state, CONTRACT)
        for agent, why in (("codex", "99.0.0 is fail in the support record"),
                           ("pi", "99.0.0 is unknown in the support record")):
            self.assertEqual(table[KINDS[agent]], self.pins[KINDS[agent]])
            self.assertEqual(found[agent], (self.pins[KINDS[agent]]["version"], None, why))
        self.assertEqual(table["grok"]["version"], "99.0.0")
        older, found = pins_script.moves(self.pins, recorded({}, version="0.0.1"), CONTRACT)
        self.assertEqual(older, self.pins)
        self.assertEqual(found["grok"][1:], (None, "no newer release passed"))

    def test_a_release_that_failed_holder_restart_keeps_the_pin(self):
        # #3898: the canary's journey passed codex 0.175.0 and omp 19.4.11,
        # and holder restart failed both once they were pinned.
        journey = {system: canary.report() for system in record.JOURNEY_SYSTEMS}
        holders = {system: canary.holder_report() for system in record.SYSTEMS}
        latest = dict(holders, linux=canary.holder_report(failing="codex", reason="no turn in 180 s"))
        versions = {kind: "99.0.0" for kind in KINDS.values()}
        results = record.verdicts(CONTRACT, versions, {kind: row["version"] for kind, row in self.pins.items()},
                                  [(record.JOURNEY, record.JOURNEY_SYSTEMS, journey, journey),
                                   (record.HOLDER, record.SYSTEMS, latest, holders)])
        releases = {kind: {"version": "99.0.0", **({"files": AGY_FILES} if kind == "agy" else {})}
                    for kind in KINDS.values()}
        state = record.updated_state({"agents": {}}, CONTRACT, releases, results, "2026-12-14")
        table, found = pins_script.moves(self.pins, record.read_state(record.render(state, {}, {}, "")), CONTRACT)
        self.assertEqual(table["codex"], self.pins["codex"])
        self.assertEqual(found["codex"][1:], (None, "99.0.0 is fail in the support record"))
        self.assertEqual(table["omp"]["version"], "99.0.0")
        self.assertEqual(found["omp"][2], "passed on linux, macos and windows (2026-12-14)")

    def test_a_record_written_before_it_kept_releases_moves_nothing(self):
        state = recorded({})
        for entry in state["agents"].values():
            del entry["release"]
        table, found = pins_script.moves(self.pins, state, CONTRACT)
        self.assertEqual(table, self.pins)
        self.assertEqual(found["omp"][2], "the support record names no release of 99.0.0 yet")

    def test_no_pin_moves_below_its_minimum_version(self):
        low = {kind: {**row, "version": "0.0.1"} for kind, row in self.pins.items()}
        with self.assertRaisesRegex(ValueError, "below its minimum_version"):
            pins_script.moves(low, recorded({}, version="0.0.2"), CONTRACT)

    def test_the_body_passes_the_attribution_check(self):
        _, found = pins_script.moves(self.pins, recorded({"codex": {"linux": ("fail", []), "macos": PASS}}), CONTRACT)
        body = pins_script.body(found, "https://run")
        self.assertIsNone(attribution.offence(body))
        self.assertIn("| `claude-code` | ", body)
        self.assertIn("- `codex` ", body)


if __name__ == "__main__":
    unittest.main()
