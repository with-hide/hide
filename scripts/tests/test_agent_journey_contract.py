"""A new adapter needs every journey route, every place a script or a guide
names each agent, and a valid generated declaration.

These checks read declarations, route data and guides only; no CLI, login or
model runs. docs/agent-hooks.md, Adding an agent, is the checklist they hold.
"""

import copy
import json
from pathlib import Path
import re
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import ci, clis, fake_lane, fake_private, local  # noqa: E402
from agent_journey.contract import active_rows, load_contract  # noqa: E402
from agent_live_check.protection import ProtectionError  # noqa: E402

CELL = re.compile(r"(?<!\\)\|")


def section(path, heading):
    """The text under `heading` in a guide, up to the next heading of the same or a higher level."""
    lines = (ROOT / path).read_text().splitlines()
    level = len(heading) - len(heading.lstrip("#"))
    start = lines.index(heading) + 1
    end = next((index for index in range(start, len(lines))
                if re.match(r"#{1,%d} " % level, lines[index])), len(lines))
    return lines[start:end]


def tables(lines):
    """Each Markdown table in `lines` as its rows of cells, the header row first and no separator row."""
    found, rows = [], []
    for line in [*lines, ""]:
        if line.startswith("|"):
            cells = [cell.strip() for cell in CELL.split(line.strip())[1:-1]]
            if not all(re.fullmatch(r":?-+:?", cell) for cell in cells):
                rows.append(cells)
        elif rows:
            found.append(rows)
            rows = []
    return found


def version(text):
    return tuple(int(part) for part in text.split("."))


class Guides:
    """The per-agent rows of docs/agent-hooks.md and docs/INSTALL.md."""

    def __init__(self):
        support, features = tables(section("docs/agent-hooks/agent-support.md", "## Support table"))[:2]
        self.support = {row[0] for row in support[1:]}
        self.features = {label.strip() for cell in features[0][2:] for label in cell.split(",")}
        minimums = tables(section("docs/agent-hooks/agent-support.md", "## The oldest version of each agent"))[0]
        self.minimums = {row[0]: row[1] for row in minimums[1:]}
        updates = tables(section("docs/agent-hooks/agent-support.md", "## Updating an agent that is too old"))[0]
        self.updates = {row[0] for row in updates[1:]}
        systems = [row[0] for table in tables(section("docs/install/systems.md", "## What each system supports"))
                   for row in table[1:]]
        listed = [cell for cell in systems if "each with its hook or extension and skill" in cell]
        self.agents_row = listed[0] if len(listed) == 1 else ""
        self.letters = {cell.rsplit("one row per agent: ", 1)[-1] for cell in systems
                        if cell.startswith("Letters to an agent while it works")} | set(systems)
        self.site = re.findall(r"<li>([^<]+)</li>", (ROOT / "site/public/index.html").read_text())
        # The page draws each name's mark from its place in the list.
        marks = dict(re.findall(r'\.wall li:nth-child\((\d+)\) \{[^}]*--mark: url\("\./([^"]+)"\)',
                                (ROOT / "site/public/landing.css").read_text()))
        self.marked = {label for place, label in enumerate(self.site, start=1)
                       if (ROOT / "site/public" / marks.get(str(place), "no mark")).is_file()}
        # What the page says of a started agent, once in each language.
        self.privacy = re.findall(r'<tr data-event="hide_agent_started">.*?</tr>',
                                  (ROOT / "site/public/privacy.html").read_text(), re.S)


def named(label, text):
    return re.search(r"(?<!\w)" + re.escape(label) + r"(?!\w)", text) is not None


def watched(home):
    """Whether the local keyless journey's operator watch sees the agent's folder in the operator's HOME."""
    folder = "/".join(home)
    return (any(folder == name or folder.startswith(name + "/") for name in fake_private.WATCH)
            or any(name.startswith(folder + "/") for name in fake_private.CONFIGURATION))


class Registration(unittest.TestCase):
    def test_every_registered_agent_has_every_piece_outside_its_declaration(self):
        """One verdict per agent that names every piece it still lacks, each
        with the line of docs/agent-hooks.md, Adding an agent, that adds it."""
        labels = {row["id"]: row["label"] for row in json.loads((ROOT / "contracts/agent-adapters.json").read_text())}
        guides, pins = Guides(), clis.table()
        missing = {}
        for row in active_rows(load_contract(ROOT)):
            kind, label, minimum = row["agent_cli"], labels[row["id"]], row["minimum_version"]
            pin = pins.get(kind)
            checks = [
                (kind in local.ROUTES, "a local isolation route in scripts/agent_journey/local.py (ROUTES)"),
                (kind in ci.AGENT_ENV, "a disposable CI home in scripts/agent_journey/ci.py (AGENT_ENV)"),
                (kind in fake_lane.PROVIDERS, "a fake model route in scripts/agent_journey/fake_lane.py (PROVIDERS)"),
                (bool((row.get("fake_home") or {}).get("auto_update")),
                 "the switch that turns its own update check off, in its declaration's fake_home (auto_update), "
                 "which every journey route applies (scripts/agent_journey/update_policy.py)"),
                (pin is not None, "a CLI pin in contracts/agent-clis.json"),
                (pin is None or version(pin["version"]) >= version(minimum),
                 f"a CLI pin at or above its minimum {minimum} in contracts/agent-clis.json"),
                (watched(row["home_folder"]),
                 f"its folder {'/'.join(row['home_folder'])} in the operator watch of "
                 "scripts/agent_journey/fake_private.py (WATCH or CONFIGURATION)"),
                (watched(row["windows_home_folder"]),
                 f"its folder on Windows, {'/'.join(row['windows_home_folder'])}, in the operator watch of "
                 "scripts/agent_journey/fake_private.py: name its own folder there, not one above it, since "
                 "on_windows_too moves only the names at or below it"),
                (label in guides.support, f"a row for {label} in docs/agent-hooks.md, Support table"),
                (label in guides.features, f"a column for {label} in docs/agent-hooks.md, Support table's features"),
                (guides.minimums.get(label) == minimum,
                 f"a row for {label} at {minimum} in docs/agent-hooks.md, The oldest version of each agent"),
                (bool(row.get("update_commands")),
                 "an update route for each documented way of installing it, with its source, in "
                 "hide-agent-adapter/src/declarations.rs (updates)"),
                (label in guides.updates,
                 f"rows for {label} in docs/agent-hooks.md, Updating an agent that is too old"),
                (named(label, guides.agents_row),
                 f"{label} in the agents row of docs/INSTALL.md, What each system supports"),
                (label in guides.letters,
                 f"a row for {label} under Letters to an agent while it works in docs/INSTALL.md, "
                 "What each system supports"),
                (label in guides.site, f"<li>{label}</li> in the agent list of site/public/index.html"),
                (label in guides.marked,
                 f"the mark of {label} for its place in that list: a `.wall li:nth-child(n)` rule in "
                 "site/public/landing.css whose `--mark` is a file under site/public/assets/agents"),
                (len(guides.privacy) == 2 and all(named(label, row) for row in guides.privacy),
                 f"{label} in both hide_agent_started rows of site/public/privacy.html, whose effective date "
                 "moves with it"),
            ]
            lacking = [piece for present, piece in checks if not present]
            if lacking:
                missing[row["id"]] = lacking
        self.assertFalse(missing, "\n" + "\n".join(f"{agent} lacks:\n  - " + "\n  - ".join(pieces)
                                                       for agent, pieces in missing.items()))

    def test_the_installed_cli_set_matches_the_registered_agents(self):
        self.assertEqual(set(clis.table()), {row["agent_cli"] for row in active_rows(load_contract(ROOT))})


class GeneratedContract(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        (self.root / "contracts").mkdir()
        self.path = self.root / "contracts/agent-journey.json"
        self.rows = load_contract(ROOT)

    def write(self, rows):
        self.path.write_text(json.dumps(rows))

    def test_a_new_registration_is_read_without_updating_a_support_list(self):
        added = {**self.rows[0], "id": "newly-registered-agent"}
        self.write([*self.rows, added])
        self.assertIn(added, active_rows(load_contract(self.root)))

    def test_a_missing_empty_or_malformed_contract_is_refused(self):
        with self.assertRaises(ProtectionError):
            load_contract(self.root)
        for content in ("{", "[]", "{}", "[null]"):
            with self.subTest(content=content):
                self.path.write_text(content)
                with self.assertRaises(ProtectionError):
                    load_contract(self.root)

    def test_an_agents_folder_elsewhere_on_windows_is_watched_there_with_its_files(self):
        rows = [{"home_folder": [".new"], "windows_home_folder": ["AppData", "Local", "new"]},
                {"home_folder": [".same"], "windows_home_folder": [".same"]}]
        names = (".new", ".new/auth.json", ".newer", ".same/auth.json")
        self.assertEqual(fake_private.on_windows_too(names, rows),
                         (*names, "AppData/Local/new", "AppData/Local/new/auth.json"))

    def test_duplicate_agents_and_missing_unknown_or_non_boolean_cells_are_refused(self):
        defects = []
        for folder in ("home_folder", "windows_home_folder"):
            rows = copy.deepcopy(self.rows)
            del rows[-1][folder]
            defects.append(rows)
        defects.append([*self.rows, self.rows[0]])
        for defect in ("missing", "unknown", "string", "integer"):
            rows = copy.deepcopy(self.rows)
            declared = rows[0]["cells"]
            if defect == "missing":
                del declared["title"]
            elif defect == "unknown":
                declared["invented"] = True
            else:
                declared["title"] = "true" if defect == "string" else 1
            defects.append(rows)
        for rows in defects:
            with self.subTest(rows=rows[:1]):
                self.write(rows)
                with self.assertRaises(ProtectionError):
                    load_contract(self.root)


if __name__ == "__main__":
    unittest.main()
