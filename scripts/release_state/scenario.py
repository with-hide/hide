"""The release-state scenario, run inside the core container as its account.

It drives a released core the way the operator and agents do: through the
shell's /ws (`agent_journey.daemon`) and through the release's own `hide` CLI
typed into stand-in agents (`agent.py`), on this machine and on the dialed
device `mini`. Each step stores what a later build has to rename when the
device takes its machine id, or what it reads back about an agent: its
launch, sleep and archive records, the project settings, and the device
kit's record and hooks. A step the release refuses is recorded with its
answer and the run goes on; a step the rest depends on stops the run.

It writes what each step did to the report path it is given (JSON).
"""

import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import time
import uuid

sys.path.insert(0, "/scripts")
from agent_journey.daemon import Daemon  # noqa: E402
from agent_live_check.processes import ProcessError  # noqa: E402

HIDE = "/opt/hide/hide"
CORE_ID = "c0de0000000000000000000000000001"
# Claude Code's adapter id in the kit, which its switch names.
KIT_CLAUDE = "claude-code"
HOME = Path.home()
STATE = HOME / ".hide/state"
# The ssh alias the core dials. A release before device naming registers the
# device under it; a later one under the machine id its node reports.
ALIAS = "mini"
CORE_REPO = HOME / "core-proj"
DEVICE_REPO = "/home/remote/dev-proj"
# A plain folder holding two repositories no project row holds, whose
# mission's nodes work in them (PRD mission-multi-repo).
SHOP = HOME / "shop"
ORIGIN = "https://github.com/example/release-state.git"
WAIT = 60
COMMAND = 90


class Stop(Exception):
    """A step the rest of the scenario needs did not happen."""


class NotInRelease(Exception):
    """The release itself refuses the step: it stores nothing to cover."""


class Scenario:
    def __init__(self, report):
        self.report_path = Path(report)
        self.steps = []
        self.daemon = Daemon(STATE, threading.Event())
        self.request = 0
        self.agents = {}
        self.device = None
        self.missions = []
        self.desk_thread = None

    # --- the shell's side -------------------------------------------------

    def send(self, kind, payload):
        self.daemon.dispatch(kind, payload)

    def rid(self, what):
        self.request += 1
        return f"release-state-{what}-{self.request}"

    def wait(self, predicate, what, seconds=WAIT):
        try:
            return self.daemon.wait(lambda rest: predicate(rest), seconds, what)
        except ProcessError as error:
            raise Stop(str(error)) from error

    def device_session(self, rest):
        row = next((row for row in (rest.get("status") or {}).get("remote") or [] if row.get("target_id") == self.device), None)
        return (row or {}).get("session") or {}

    def checkouts(self, rest, device):
        workspaces = (self.device_session(rest) if device else rest.get("navigator") or {}).get("workspaces") or []
        return [(workspace, checkout) for workspace in workspaces for checkout in workspace.get("checkouts") or []]

    def checkout(self, rest, device, path):
        return next(((w, c) for w, c in self.checkouts(rest, device) if c.get("path") == path), None)

    def tabs(self, rest, device, path):
        found = self.checkout(rest, device, path)
        return found[1].get("tabs") or [] if found else []

    def place(self, pane):
        """(device, workspace, checkout, tab) of a pane shown anywhere."""
        rest = self.daemon.snapshot() or {}
        for device in (False, True):
            for workspace, checkout in self.checkouts(rest, device):
                for tab in checkout.get("tabs") or []:
                    if any(row.get("id") == pane for row in tab.get("panes") or []):
                        return device, workspace, checkout, tab
        raise Stop(f"pane {pane} is in no tab")

    def agent_rows(self, rest):
        return ((rest.get("navigator") or {}).get("agents") or []) + (self.device_session(rest).get("agents") or [])

    def show(self, pane):
        """Brings the pane's tab to the screen: the shell types only into a shown tab."""
        device, workspace, checkout, tab = self.place(pane)
        if device:
            self.send("remote_control", {"target_id": self.device, "request_id": self.rid("focus"), "action": "focus_workspace",
                                         "workspace_id": workspace["id"], "checkout_id": checkout["id"], "focus_device": True})
            self.wait(lambda rest: (rest.get("workspace_view") or {}).get("path") == checkout["path"], "device workspace in front")
            self.send("remote_control", {"target_id": self.device, "request_id": self.rid("tab"), "action": "focus_tab",
                                         "tab_id": tab["id"]})
        else:
            self.send("focus_tab", {"workspace_id": workspace["id"], "checkout_id": checkout["id"], "tab_id": tab["id"],
                                    "focus_device": True})

        def shown(rest):
            view = rest.get("workspace_view") or {}
            if view.get("path") != checkout["path"]:
                return False
            return tab["id"] in json.dumps((view.get("agent_layout") or {}).get("root"))
        self.wait(shown, f"tab of {pane} in front")
        time.sleep(1)

    def type(self, pane, text):
        self.show(pane)
        data = (text + "\r").encode()
        self.send("key", {"pane_id": pane, "bytes_base64": base64.b64encode(data).decode()})

    # --- an agent's side --------------------------------------------------

    def start_agent(self, pane, name, host_scope, raw_pane):
        session = str(uuid.uuid4())
        self.type(pane, f"claude --session-id {session}")
        self.wait(lambda rest: any(row.get("session_id") == session for row in self.agent_rows(rest)),
                  f"{name}'s session on its row")
        device = pane.startswith("remote:")
        self.agents[name] = {"pane": pane, "session": session, "device": device, "seen": 0}
        answer = self.run(name, f"hide agent register --host-scope {host_scope} --session {session} "
                                f"--instance {raw_pane} --name {name} --pane {raw_pane} --json")
        if not (answer.get("json") or {}).get("ok"):
            raise Stop(f"{name} did not register: {answer}")
        self.agents[name]["id"] = answer["json"]["value"]["id"]
        return self.agents[name]

    def results(self, agent):
        path = f"/tmp/release-state-agents/{agent['session']}.jsonl"
        if agent["device"]:
            done = subprocess.run(["ssh", ALIAS, f"cat {path} 2>/dev/null"], text=True, capture_output=True, timeout=30)
            text = done.stdout
        else:
            text = Path(path).read_text() if Path(path).exists() else ""
        return [json.loads(line) for line in text.splitlines() if line.strip()]

    def run(self, name, command):
        """Runs `command` in the agent's pane as the agent; its result."""
        agent = self.agents[name]
        self.type(agent["pane"], "!" + command)
        end = time.monotonic() + COMMAND
        while time.monotonic() < end:
            rows = self.results(agent)
            if len(rows) > agent["seen"]:
                agent["seen"] = len(rows)
                result = rows[-1]
                for line in reversed(result["out"].splitlines()):
                    try:
                        result["json"] = json.loads(line)
                        break
                    except ValueError:
                        continue
                return result
            time.sleep(1)
        raise Stop(f"{name} did not finish `{command}`")

    # --- the steps --------------------------------------------------------

    def step(self, name, function, required=False):
        started = time.time()
        try:
            detail = function()
            self.steps.append({"step": name, "ok": True, "detail": detail})
        except NotInRelease as error:
            self.steps.append({"step": name, "ok": None, "detail": f"not in this release: {error}"})
        except Exception as error:  # noqa: BLE001 - a step's failure is the report's content
            self.steps.append({"step": name, "ok": False, "detail": f"{type(error).__name__}: {error}"})
            if required:
                raise
        finally:
            self.steps[-1]["seconds"] = round(time.time() - started, 1)
            self.save()

    def save(self):
        self.report_path.write_text(json.dumps({"steps": self.steps, "agents": self.agents, "missions": self.missions},
                                               indent=1))

    def spawn(self, name, command):
        """A spawn, run again while it answers that it may still be running."""
        for _ in range(8):
            result = self.run(name, command)
            answer = result.get("json") or {}
            if answer.get("ok") is True:
                return answer
            if (answer.get("error") or {}).get("code") not in ("request_timeout", "native_identity_unavailable", "spawn_busy"):
                break
            time.sleep(5)
        raise Stop(f"`{command}` answered rc={result['rc']} {result['out'][-1500:]} {result['err'][-400:]}")

    def checked(self, name, command, accept=lambda answer: answer.get("ok") is True):
        result = self.run(name, command)
        answer = result.get("json") or {}
        if result["rc"] != 0 or not accept(answer):
            raise Stop(f"`{command}` answered rc={result['rc']} {result['out'][-1500:]} {result['err'][-400:]}")
        return answer

    def projects(self):
        git = ["git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid"]
        script = (f"set -e; mkdir -p {{0}} && cd {{0}} && git init -q -b main && git remote add origin {ORIGIN}"
                  " && printf 'release state\\n' > README.md && printf '# notes\\n' > notes.md && git add ."
                  f" && {' '.join(git)} commit -q -m init")
        subprocess.run(["bash", "-c", script.format(CORE_REPO)], check=True)
        subprocess.run(["ssh", ALIAS, script.format(DEVICE_REPO)], check=True)
        self.send("create_workspace", {"path": str(CORE_REPO), "label": "core-proj", "initialize_git": False})
        self.wait(lambda rest: self.tabs(rest, False, str(CORE_REPO)), "core project with its first tab")
        self.send("register_device", {"id": ALIAS, "label": ALIAS, "ssh_alias": ALIAS, "host_consent": True})
        self.device = self.wait(lambda rest: next((row["target_id"] for row in (rest.get("status") or {}).get("remote") or []
                                                   if row.get("state") == "connected" and row.get("session")), None),
                                "device connected", 180)
        self.send("create_workspace", {"device_id": self.device, "path": DEVICE_REPO, "label": "dev-proj", "initialize_git": False})
        self.wait(lambda rest: self.tabs(rest, True, DEVICE_REPO), "device project with its first tab")
        return "core-proj on the core, dev-proj on mini"

    def first_pane(self, device, path):
        return self.tabs(self.daemon.snapshot(), device, path)[0]["panes"][0]["id"]

    def new_device_tab(self):
        rest = self.daemon.snapshot()
        workspace, checkout = self.checkout(rest, True, DEVICE_REPO)
        before = {pane["id"] for tab in checkout["tabs"] for pane in tab["panes"]}
        self.send("remote_control", {"target_id": self.device, "request_id": self.rid("create-tab"), "action": "create_tab",
                                     "workspace_id": workspace["id"], "checkout_id": checkout["id"], "cwd": DEVICE_REPO,
                                     "label": checkout.get("next_tab_label") or "Tab"})
        return self.new_pane(before)

    def split(self, pane):
        before = {row["id"] for tab in self.tabs(self.daemon.snapshot(), True, DEVICE_REPO) for row in tab["panes"]}
        self.send("remote_control", {"target_id": self.device, "request_id": self.rid("split"), "action": "split_pane",
                                     "pane_id": pane, "direction": "right", "cwd": None})
        return self.new_pane(before)

    def new_pane(self, before):
        def created(rest):
            now = [row["id"] for tab in self.tabs(rest, True, DEVICE_REPO) for row in tab["panes"]]
            return next((pane for pane in now if pane not in before), None)
        pane = self.wait(created, "a new device pane")
        time.sleep(2)
        return pane

    def kit_agent(self, rest):
        """Claude Code's row in the device's kit report, once it has one."""
        device = next((row for row in (rest.get("navigator") or {}).get("devices") or [] if row.get("id") == self.device), None)
        return next((row for row in ((device or {}).get("kit") or {}).get("agents") or [] if row.get("id") == KIT_CLAUDE), None)

    def claude_on(self):
        """Claude Code switched on for the device, as its row's switch does,
        once the device's kit has reported: a switch sent before the report
        changes nothing, and a later release starts no agent there while it
        is off. It leaves the device's kit record with the choice and
        Claude's settings.json with Hide's hooks beside the operator's.
        The core runs outside a desktop package, whose kit installs nothing
        (`kit.unavailable`, standalone), so only the device has a kit."""
        row = self.wait(self.kit_agent, "the device kit's Claude Code row", 120)
        if row.get("availability") != "available":
            raise Stop(f"Claude Code is {row.get('availability')} on the device")
        if not row.get("enabled"):
            self.send("kit_agent_set", {"device_id": self.device, "agent": KIT_CLAUDE, "enabled": True})
            row = self.wait(lambda rest: (lambda now: now if now and now.get("enabled") and (now.get("hook") or {}).get("state")
                                          == "installed" else None)(self.kit_agent(rest)), "Claude Code on with its hook", 120)
        return {"enabled": row.get("enabled"), "hook": (row.get("hook") or {}).get("state"),
                "skill": (row.get("skill") or {}).get("state")}

    def agents_up(self):
        core = self.first_pane(False, str(CORE_REPO))
        self.start_agent(core, "core-a", str(STATE / "engine"), core)
        device_a = self.first_pane(True, DEVICE_REPO)
        self.start_agent(device_a, "dev-a", self.device, raw(device_a))
        device_b = self.new_device_tab()
        self.start_agent(device_b, "dev-b", self.device, raw(device_b))
        return {name: {k: agent[k] for k in ("id", "pane")} for name, agent in self.agents.items()}

    def views(self):
        self.checked("dev-a", "hide file open notes.md", lambda answer: answer.get("ok") is True)
        self.checked("dev-b", "hide file open notes.md", lambda answer: answer.get("ok") is True)
        self.checked("core-a", "hide file open README.md", lambda answer: answer.get("ok") is True)
        return "notes.md on mini opened by dev-a and dev-b; README.md on the core by core-a"

    def pane_move(self):
        shell = self.split(self.agents["dev-a"]["pane"])
        _, _, _, source = self.place(shell)
        _, _, _, destination = self.place(self.agents["dev-b"]["pane"])
        self.show(shell)
        request = self.rid("move")
        self.send("pane_move", {"request_id": request, "workspace": {"device_id": self.device, "checkout_path": DEVICE_REPO},
                                "group_id": None,
                                "source": {"pane_id": shell, "tab_id": source["id"], "area_id": "a1"},
                                "destination": {"type": "tab", "pane_id": self.agents["dev-b"]["pane"],
                                                "tab_id": destination["id"], "area_id": "a1"}})
        operation = self.wait(lambda rest: next((op for op in (rest.get("status") or {}).get("async_operations") or []
                                                 if op.get("id") == request and op.get("phase") in ("completed", "failed")),
                                                None), "the pane move")
        if operation["phase"] != "completed":
            raise Stop(f"the move failed: {operation.get('message')}")
        return f"{shell} moved into dev-b's tab"

    def letters(self):
        # retired-spellings: kept from here: this drives a released core's own hide, which knows letters only by this spelling
        self.checked("dev-a", "hide request send core-a --intent release-state-a-to-core --kind progress "
                              "--body 'dev-a reached the core'")
        self.checked("core-a", "hide request send dev-a --intent release-state-core-to-a --kind request "
                               "--body 'core-a asks dev-a'")
        # retired-spellings: kept to here
        return "dev-a -> core-a (progress), core-a -> dev-a (request)"

    def paired_letter(self):
        """A letter from core-a to an agent of a machine paired with the
        core (PRD device-connect-iroh D-71): the ledger keeps it under that
        machine's connection id, addressed to a registration there. The
        scenario pairs no machine, so every release records the step as not
        done until a generator starts a second Hide beside the core;
        `hide-core`'s tests write these records over each released folder
        until then (`docs/TESTING.md`, Upgrading a released state folder)."""
        peers = ((self.daemon.snapshot() or {}).get("navigator") or {}).get("peers") or []
        machine = next((peer for peer in peers if peer.get("opens") == "active" and peer.get("connected")), None)
        if machine is None:
            raise NotInRelease("the core opens no paired machine")
        device = machine["device_id"]
        # retired-spellings: kept from here: this drives a released core's own hide, which knows a device's option only by this spelling
        listed = self.checked("core-a", f"hide agent list --machine {device}")
        # retired-spellings: kept to here
        agent = next((row.get("id") for row in listed.get("items") or [] if row.get("id")), None)
        if agent is None:
            raise Stop(f"{device} lists no agent to write to")
        # retired-spellings: kept from here: this drives a released core's own hide, which knows letters only by this spelling
        self.checked("core-a", f"hide request send core:{device}:agent:{agent} --intent release-state-core-to-paired "
                               "--kind request --body 'core-a asks the paired machine'")
        # retired-spellings: kept to here
        return f"core-a -> core:{device}:agent:{agent} (request)"

    def away_bot(self):
        """A Hide Bot thread the operator opened with `@` of a bot of a
        machine paired with the core (PRD bot-other-device): the thread's line
        keeps that bot's id with its device and the connection key of its
        seat, and `desk.json` the bots that device told. The scenario pairs no
        machine, so every release records the step as not done until a
        generator starts a second Hide beside the core; `hide-core`'s tests
        write these records over each released folder until then
        (`docs/TESTING.md`, Upgrading a released state folder)."""
        bots = ((self.daemon.snapshot() or {}).get("desk") or {}).get("device_bots") or []
        bot = next((bot for bot in bots if not bot.get("unreachable")), None)
        if bot is None:
            raise NotInRelease("the core names no bot of a paired machine")
        self.send("desk_thread_call", {"request_id": self.rid("away-bot"), "call": {"send": {
            "bot": "hide", "text": "release state away bot", "mentions": [], "to": [bot["id"]],
            "intent": "release-state-away-bot"}}})
        thread = self.wait(lambda rest: next((row["number"] for row in ((rest.get("desk_threads") or {}).get("rows") or [])
                                              if row.get("lead") == bot["id"]), None), "the thread that bot leads")
        return f"thread {thread} is led by {bot['id']}"

    def memory(self):
        rest = self.daemon.snapshot()
        for device, path in ((True, DEVICE_REPO), (False, str(CORE_REPO))):
            workspace, _ = self.checkout(rest, device, path)
            # One Memory change runs at a time; another is refused as busy.
            self.send("memory_action", {"workspace_id": workspace["id"], "action": "enable", "number": None})
            time.sleep(8)
        device = self.checked("dev-a", "hide memory add 'The release-state project keeps its notes in notes.md'",
                              lambda answer: True)
        core = self.checked("core-a", "hide memory add 'The core project keeps its readme short'", lambda answer: True)
        return {"device": device, "core": core}

    # retired-spellings: kept from here: a released core runs its own hide, which knows only --json <plan>
    def plan_spawn(self):
        plan = {"nodes": [{"key": "review", "title": "리뷰", "depends_on": [], "status": "planned", "delegate": True}]}
        self.checked("dev-a", f"hide task set --json '{json.dumps(plan)}'")
        answer = self.spawn("dev-a", "hide agent spawn --parent here --plan-node review --name dev-plan-child "
                                       f"--kind claude --repo {DEVICE_REPO} --branch plan-child "
                                       "--brief 'Review notes.md and report'")
        return answer

    def mission(self):
        """A mission conducted from the device, with its worker there: a
        worker on another machine than the mission's needs the project's
        GitHub repository read, which no run without GitHub can give."""
        created = self.checked("dev-a", "hide mission create --title 'Release state'")
        mission = answered(created).get("mission", {}).get("id") or answered(created).get("id")
        plan = {"scope": "pr", "strength": "fast",
                "nodes": [{"key": "look", "title": "notes check", "kind": "research",
                           "criteria": ["notes.md is named with what it holds"],
                           "steps": ["Read notes.md", "Write what it holds", "Report it"],
                           "worker": {"agent": "claude", "model": "sonnet"}}]}
        self.checked("dev-a", f"hide mission plan --json '{json.dumps(plan)}'")
        self.device_plan = plan
        self.checked("dev-a", "hide mission start")
        spawned = self.spawn("dev-a", f"hide agent spawn --parent here --intent {mission}:look --name dev-worker "
                                      f"--kind claude --repo {DEVICE_REPO} --branch main --path {DEVICE_REPO} "
                                      "--brief 'Read notes.md and report'")
        worker = (spawned.get("value") or {}).get("id")
        self.checked("dev-a", f"hide mission node look --status working --agent-id {worker}")
        return {"mission": mission, "worker": worker}

    def decision_view(self):
        """The device mission's decision naming notes.md, opened by dev-a on
        the device, then closed: the question's link keeps the View with the
        device agent that had it open (`kept.opener`: its machine, terminal
        and session), which a later build stamps the View it opens again
        with. A release before decisions named Views refuses `--show`."""
        result = self.run("dev-a", "hide mission decide --line 'Is notes.md ready?' --option ready --option 'not yet' "
                                   "--show notes.md")
        self.refusal(result, "the decision")
        rows = self.wait(lambda rest: next((mission.get("decision_views") for mission in
                                            (rest.get("missions") or {}).get("items") or []
                                            if mission.get("decision_views")), None), "the decision's View")
        view = rows[0]["display_id"]
        self.checked("dev-a", f"hide view close {view}")
        # A release before links kept their View drops the row once it closes.
        def closed(rest):
            rows = [row for mission in (rest.get("missions") or {}).get("items") or []
                    for row in mission.get("decision_views") or [] if row.get("display_id") == view or row.get("closed")]
            return (not rows or any(row.get("closed") for row in rows)) and ("kept" if rows else "dropped")
        kept = self.wait(closed, "the decision's View closed")
        return f"{view} linked to the device mission's decision and closed ({kept})"

    def refusal(self, result, what):
        """Nothing when `result` answered ok; else a refusal this release
        cannot take (a usage error, an unknown request, or `--show` it does
        not know) is not in it, and any other stops the step."""
        answer = result.get("json") or {}
        if answer.get("ok") is True:
            return
        code = refused_code(answer)
        if result["rc"] != 0 and (code in (None, "invalid_request", "usage") or "--show" in result["err"]):
            raise NotInRelease(f"rc={result['rc']} {result['err'][-300:]}")
        raise Stop(f"{what} was refused: {result['out'][-800:]} {result['err'][-300:]}")

    def shown_gate(self):
        """While the decision above still holds the question, the device
        mission's node gets a gate and the Conductor shows notes.md for it:
        the device View is kept on the gate's line (`criteria.shown`, with
        the device's id) until the gate asks. A release before `gate --show`
        is named as such."""
        plan = getattr(self, "device_plan", None)
        if plan is None:
            raise Stop("the device mission was not made")
        nodes = [dict(node, gate="the notes page") for node in plan["nodes"]]
        self.refusal(self.run("dev-a", f"hide mission plan --json '{json.dumps(dict(plan, nodes=nodes))}'"),
                     "the gate's plan")
        self.refusal(self.run("dev-a", "hide mission gate look --show notes.md"), "the gate's showing")
        return "notes.md shown for the look gate"

    def mission_states(self):
        """Missions in the states a later build has to read as they were:
        one closed done and one with its nodes at work, stacked on another
        pull request, behind a gate asked and a gate passed, waiting on an
        outside branch, verified, and held, conducted on the core; one
        waiting for a direct change's branch beside one whose branch it read
        in main, conducted by a second agent on the core.
        With the device mission above (a research node worked on the
        device), these are the states the upgrade test holds every later
        build to. A part the release does not have is named in the answer
        and left out."""
        skipped = []

        def branch(name, repo, device):
            script = (f"cd {repo} && git branch {name} $(git -c user.name=fixture -c user.email=fixture@example.invalid "
                      f"commit-tree 'HEAD^{{tree}}' -p HEAD -m {name})")
            subprocess.run(["ssh", ALIAS, script] if device else ["bash", "-c", script], check=True)

        def mission(agent, title, plan):
            created = self.checked(agent, f"hide mission create --title '{title}'")
            self.checked(agent, f"hide mission plan --json '{json.dumps(plan)}'")
            self.checked(agent, "hide mission start")
            return answered(created).get("mission", {}).get("id")

        def met(agent, node):
            self.checked(agent, f"hide mission record {node} c1 --pass --evidence 'read in notes.md'")

        def optional(agent, command, what):
            result = self.run(agent, command)
            if (result.get("json") or {}).get("ok") is not True:
                skipped.append(f"{what}: rc={result['rc']} {(result['err'] or result['out'])[-200:]}")
                return False
            return True

        def shown(mission, predicate, what):
            return self.wait(lambda rest: next((row for row in (rest.get("missions") or {}).get("items") or []
                                                if row.get("id") == mission and predicate(row)), None), what)

        done = mission("core-a", "States done", {"nodes": [
            {"key": "find", "title": "Find it", "kind": "research", "criteria": ["the cause is named"]}]})
        met("core-a", "find")
        self.checked("core-a", "hide mission node find --status done")
        self.checked("core-a", "hide mission close --as done --report 'The cause is named.'")

        branch("feat/out", CORE_REPO, False)
        nodes = [
            {"key": "work", "title": "Change it", "kind": "change", "delivery": "pr", "criteria": ["it builds"]},
            {"key": "top", "title": "Change on top", "kind": "change", "delivery": "pr", "criteria": ["it builds too"]},
            {"key": "out", "title": "Outside branch", "kind": "external", "external": {"branch": "feat/out"}},
            {"key": "check", "title": "Run it", "kind": "verify", "criteria": ["it runs"]},
            {"key": "later", "title": "Later", "kind": "research", "criteria": ["it is written"]},
            {"key": "seen", "title": "Looked at", "kind": "research", "criteria": ["the page is read"]},
            {"key": "look", "title": "To look at", "kind": "research", "criteria": ["the list is read"]}]
        gated = [dict(node, gate=f"the {node['key']} page") if node["key"] in ("seen", "look") else node for node in nodes]
        # A release before gates refuses a plan that names one.
        running = self.checked("core-a", "hide mission create --title 'States running'")
        running = answered(running).get("mission", {}).get("id")
        planned = self.run("core-a", f"hide mission plan --json '{json.dumps({'nodes': gated})}'")
        gates = (planned.get("json") or {}).get("ok") is True
        if not gates:
            skipped.append(f"gates: rc={planned['rc']} {(planned['err'] or planned['out'])[-200:]}")
            self.checked("core-a", f"hide mission plan --json '{json.dumps({'nodes': nodes})}'")
        self.checked("core-a", "hide mission start")
        self.checked("core-a", "hide mission node work --status working --pr 31 --branch feat/work")
        self.checked("core-a", "hide mission node top --status working --pr 32 --base-pr 31")
        met("core-a", "check")
        self.checked("core-a", "hide mission node check --status done --verdict pass --checks 3/3")
        optional("core-a", "hide mission node later --hold 'waits for the list' --for 2h", "hold")
        if gates:
            # A gate asks once its node works and its other lines are met,
            # one at a time: the first is passed, the second stays asked.
            for node in ("seen", "look"):
                self.checked("core-a", f"hide mission node {node} --status working")
            met("core-a", "seen")
            shown(running, lambda row: row.get("decision"), "the first gate's question")
            self.checked("core-a", "hide mission gate seen --pass --said 'looks right'")
            self.checked("core-a", "hide mission node seen --status done")
            met("core-a", "look")
            shown(running, lambda row: row.get("decision"), "the second gate's question")
        shown(running, lambda row: any(node.get("key") == "out" and node.get("line") for node in row.get("nodes") or []),
              "the outside branch read")
        # retired-spellings: kept to here

        # A pane conducts one open mission, and a release reads a branch
        # only where it knows the default branch, which it does not for a
        # device project it never listed the branches of: a second agent on
        # the core conducts the waiting one.
        rest = self.daemon.snapshot()
        workspace, checkout = self.checkout(rest, False, str(CORE_REPO))
        before = {row["id"] for tab in checkout["tabs"] for row in tab["panes"]}
        self.send("create_tab", {"workspace_id": workspace["id"], "checkout_id": checkout["id"],
                                 "label": checkout.get("next_tab_label") or "Tab", "request_id": self.rid("tab")})
        pane = self.wait(lambda rest: next((row["id"] for tab in self.tabs(rest, False, str(CORE_REPO))
                                            for row in tab["panes"] if row["id"] not in before), None), "a new core pane")
        time.sleep(2)
        self.start_agent(pane, "core-b", str(STATE / "engine"), pane)
        # One direct change whose branch main already holds, which the
        # release reads in main and stores as proof, and one left to join.
        branch("feat/landed", CORE_REPO, False)
        subprocess.run(["git", "-C", str(CORE_REPO), "merge", "-q", "--ff-only", "feat/landed"], check=True)
        branch("feat/wait", CORE_REPO, False)
        waiting = mission("core-b", "States waiting", {"nodes": [
            {"key": "landed", "title": "Joined", "kind": "change", "delivery": "direct", "criteria": ["it works"]},
            {"key": "join", "title": "Join it", "kind": "change", "delivery": "direct", "criteria": ["it works too"]}]})
        met("core-b", "landed")
        self.checked("core-b", "hide mission node landed --status done --branch feat/landed")
        shown(waiting, lambda row: any(node.get("key") == "landed" and (node.get("landing") or {}).get("state") == "landed"
                                       for node in row.get("nodes") or []), "the joined branch read in main")
        met("core-b", "join")
        self.checked("core-b", "hide mission node join --status done --branch feat/wait")
        self.checked("core-b", "hide mission close --as merge_wait --report 'feat/wait is left to join.'")
        shown(waiting, lambda row: any((node.get("landing") or {}).get("state") == "left" for node in row.get("nodes") or []),
              "the waiting branch read as left to join")
        return {"done": done, "running": running, "waiting": waiting, "not_in_release": skipped}

    def mission_in_repositories(self):
        """A mission made in a plain folder whose nodes work in two Git
        repositories below it that no project row holds, each with a pull
        request numbered 12: a later build reads it with each node's pull
        request in its own repository (PRD mission-multi-repo). A release
        before repositories refuses the plan, and the step is not in it."""
        git = ["git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid"]
        for name in ("be-a", "fe-a"):
            script = (f"set -e; mkdir -p {{0}} && cd {{0}} && git init -q -b main && git remote add origin "
                      f"https://github.com/example/{name}.git && printf '{name}\\n' > README.md && git add ."
                      f" && {' '.join(git)} commit -q -m init")
            subprocess.run(["bash", "-c", script.format(SHOP / name)], check=True)
        self.send("create_workspace", {"path": str(SHOP), "label": "shop", "initialize_git": False})
        pane = self.wait(lambda rest: next((row["id"] for tab in self.tabs(rest, False, str(SHOP))
                                            for row in tab["panes"]), None), "the plain folder's first pane")
        # The new pane's shell draws its prompt after the pane is listed and
        # drops keys typed before it, as the other steps' new panes do.
        time.sleep(2)
        self.start_agent(pane, "core-c", str(STATE / "engine"), pane)
        created = self.checked("core-c", "hide mission create --title 'Two repositories'")
        mission = answered(created).get("mission", {}).get("id")
        plan = {"nodes": [
            {"key": "api", "title": "API", "kind": "change", "delivery": "pr", "repos": ["be-a"],
             "criteria": ["the contract test passes"]},
            {"key": "login", "title": "Login", "kind": "change", "delivery": "pr", "repos": ["fe-a"],
             "depends_on": ["api:c1"], "criteria": ["it logs in"]}]}
        planned = self.run("core-c", f"hide mission plan --inline '{json.dumps(plan)}'")
        # A release whose mission guide does not teach a node's `repos` has
        # no repositories, and refuses the plan; a release that does and
        # still refuses it is a failed scenario, which stops the run.
        if (planned.get("json") or {}).get("ok") is not True:
            guide = self.run("core-c", "hide mission help")
            if '"repos"' not in (guide.get("out") or ""):
                raise NotInRelease(f"no repositories: refused {refused_code(planned.get('json'))}")
            raise Stop(f"the plan failed: rc={planned['rc']} {(planned['err'] or planned['out'])[-300:]}")
        self.checked("core-c", "hide mission start")
        self.checked("core-c", "hide mission node api --status working --pr be-a#12 --branch feat/api")
        self.checked("core-c", "hide mission node login --status working --pr fe-a#12 --branch feat/login")
        return mission

    def published(self):
        """Each mission as the release publishes it to the shell, cut to
        what its record alone decides: the upgrade test compares a later
        build's reading of the same records with this."""
        return [published_mission(mission) for mission in
                ((self.daemon.snapshot() or {}).get("missions") or {}).get("items") or []]

    def sleep(self):
        pane, session = self.agents["dev-b"]["pane"], self.agents["dev-b"]["session"]
        self.send("agent_sleep", {"pane_id": pane})

        def answered(rest):
            error = (rest.get("status") or {}).get("last_error") or {}
            if error.get("kind") == "agent_sleep.refused":
                return error.get("message") or "refused"
            return all(row.get("session_id") != session for row in self.agent_rows(rest)) and "ended"
        answer = self.wait(answered, "the sleep's answer", 120)
        if answer != "ended":
            if "another device" in answer:
                raise NotInRelease(answer)
            raise Stop(answer)
        listed = self.checked("dev-a", "hide agent list --json")
        runtime = next((row.get("runtime") for row in _records(listed) if row.get("name") == "dev-b"), None)
        if runtime != "asleep":
            raise Stop(f"dev-b ended but is listed as {runtime}")
        return f"{pane} asleep"

    def dormant(self):
        """Pi on the core put to sleep, which closes its pane and keeps the
        session (`agent_sleep.dormant`): the record a later build adds the
        agent's profile to. Only the core's own machine sleeps an agent that
        way, and only once the release's own reader has proven the session
        from its file, which the stand-in Pi writes as Pi does (`agent.py`)."""
        rest = self.daemon.snapshot()
        workspace, checkout = self.checkout(rest, False, str(CORE_REPO))
        before = {row["id"] for tab in checkout["tabs"] for row in tab["panes"]}
        self.send("create_tab", {"workspace_id": workspace["id"], "checkout_id": checkout["id"],
                                 "label": checkout.get("next_tab_label") or "Tab", "request_id": self.rid("tab")})
        pane = self.wait(lambda rest: next((row["id"] for tab in self.tabs(rest, False, str(CORE_REPO))
                                            for row in tab["panes"] if row["id"] not in before), None), "a new core pane")
        time.sleep(2)
        sessions = HOME / ".pi/agent/sessions" / ("--" + str(CORE_REPO).lstrip("/").replace("/", "-") + "--")
        self.type(pane, "pi")
        native = self.wait(lambda rest: next((path.name.split("_", 1)[1].removesuffix(".jsonl")
                                              for path in sessions.glob("*.jsonl")), None), "Pi's session file")
        self.agents["core-pi"] = {"pane": pane, "session": native, "device": False, "seen": 0}
        self.type(pane, "Say hello")

        def at_rest(rest):
            row = next((row for row in self.agent_rows(rest) if row.get("pane_id") == pane), None)
            return row if row and row.get("session_id") == native and row.get("activity") == "stopped" else None
        row = self.wait(at_rest, "Pi proven by its session and at rest", 120)
        if row.get("agent_kind") != "pi":
            raise Stop(f"the pane's agent reads as {row.get('agent_kind')}")
        state = STATE / "core-state.json"
        last = None
        for _ in range(6):
            seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
            self.send("agent_sleep", {"pane_id": pane})

            def answered(rest):
                error = (rest.get("status") or {}).get("last_error") or {}
                if error != seen and str(error.get("kind")).startswith("agent_sleep."):
                    return error
                stored = json.loads(state.read_text()) if state.exists() else {}
                return next(("sleeping" for record in ((stored.get("agent_sleep") or {}).get("dormant") or {}).values()
                             if record.get("native_session_id") == native and record.get("phase") == "sleeping"
                             and record.get("closed")), None)
            answer = self.wait(answered, "the dormant sleep's answer", 120)
            if answer == "sleeping":
                return f"{pane} closed, Pi session {native} sleeping"
            last = answer
            if not answer.get("retryable", True):
                break
            time.sleep(5)
        raise Stop(f"the dormant sleep was refused: {last}")

    def remains(self):
        """A Remains card of the device project opened while dev-a's tab is
        in front: a release with the 보기 slot keeps it in the slot
        (`detail`), a later one as a card tab on that tab's desk (`trays`),
        both naming the device's project and checkout."""
        workspace, checkout = self.checkout(self.daemon.snapshot(), True, DEVICE_REPO)
        self.show(self.agents["dev-a"]["pane"])
        self.send("detail_open", {"item": {"kind": "remains", "workspace_id": workspace["id"], "checkout_id": checkout["id"]}})

        def kept(rest):
            if "remains" in json.dumps(((rest.get("ui_state") or {}).get("detail") or {}).get("items")):
                return "slot"
            return "desk" if "remains" in json.dumps((rest.get("workspace_view") or {}).get("layout")) else None
        return f"{checkout['id']} on the {self.wait(kept, 'the Remains card')}"

    def pair(self):
        """dev-a's tab drawn in pair view beside its desk: the tray keeps the
        device pane it pairs (`trays[].pair`). A release before desks has no
        pair view."""
        pane = self.agents["dev-a"]["pane"]
        self.show(pane)
        seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
        self.send("pair_view", {"pane_id": pane})

        def answered(rest):
            error = (rest.get("status") or {}).get("last_error") or {}
            if error != seen and error.get("kind") == "event.unknown_kind":
                raise NotInRelease(error.get("message"))
            if error != seen and str(error.get("kind")).startswith("pair_view."):
                raise Stop(f"pair view was refused: {error}")
            pairs = (rest.get("workspace_view") or {}).get("pairs") or []
            return next((row["tab_id"] for row in pairs if row.get("pane_id") == pane), None)
        return f"{pane} paired on tab {self.wait(answered, 'the pair view')}"

    def thread_desk(self):
        """A Hide Bot thread's own desk holding a page of dev-proj's HTML file
        on mini, as the operator's press in that thread opens one
        (`desk_view_open` of the file, naming its `thread`): the desk store keeps it under
        the thread (`thread_views[].views`), the page's `origin.device_id`
        naming the device that serves it. Desk is switched on first, as its
        settings switch does, and the thread is a post to Hide Bot; the press
        needs no reply from the bot. An opener on a thread's desk is the
        bot's own open, which no stand-in agent makes; the start renames it
        by the rule it renames the room desk's with (`DESK_MACHINE_FIELDS` in
        `hide-core/src/desk.rs`). A release before thread desks names no
        thread on its desk (`desk_view.thread`). Desk refuses into its log,
        not the snapshot, so each part waits for what it makes."""
        self.send("desk_settings_set", {"enabled": True})
        view = self.wait(lambda rest: rest.get("desk_view"), "Desk switched on with its desk")
        if "thread" not in view:
            raise NotInRelease("its desk names no thread")
        self.send("desk_thread_call", {"request_id": self.rid("thread"), "call": {"send": {
            "text": "release state thread", "mentions": [], "intent": "release-state-thread-desk"}}})
        thread = self.wait(lambda rest: next((row["number"] for row in ((rest.get("desk_threads") or {}).get("rows") or [])),
                                             None), "a Hide Bot thread")
        subprocess.run(["ssh", ALIAS, f"printf '<title>release state</title>\\n' > {DEVICE_REPO}/report.html"], check=True)
        workspace, checkout = self.checkout(self.daemon.snapshot(), True, DEVICE_REPO)
        self.desk_thread = thread
        # An HTML file pressed opens as its page, loading from its checkout on
        # mini, on the thread's desk, which comes in front.
        self.send("desk_view_open", {"thread": thread, "kind": "file", "workspace_id": workspace["id"],
                                     "checkout_id": checkout["id"], "path": f"{DEVICE_REPO}/report.html",
                                     "device_id": self.device})

        def placed(rest):
            view = rest.get("desk_view") or {}
            return view.get("thread") == thread and "report.html" in json.dumps(view.get("layout")) or None
        self.wait(placed, f"report.html on thread {thread}'s desk")
        return f"thread {thread}'s desk holds dev-proj's report.html as a page from mini"

    def bot_room_side(self):
        """Hide Bot's room left with dev-a's session beside it, a quick view
        out of the thread `thread_desk` made, as the window names its room
        to the core (`desk_front` with the room's bot and its right side):
        the desk store keeps it as that bot's side
        (`lane.bot_sides.<bot>.session`), the device's pane id spelling the
        device. A release before the rooms kept their sides takes a thread
        alone and refuses the rest of the payload."""
        if self.desk_thread is None:
            raise NotInRelease("no Hide Bot thread was made")
        pane = self.agents["dev-a"]["pane"]
        seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
        self.send("desk_front", {"bot": "hide", "thread": None, "session": pane, "from": self.desk_thread})

        def kept(rest):
            error = (rest.get("status") or {}).get("last_error") or {}
            if error != seen and error.get("kind") == "event.invalid_payload":
                raise NotInRelease(error.get("message"))
            side = (((rest.get("desk") or {}).get("lane") or {}).get("bot_sides") or {}).get("hide") or {}
            return side.get("session") == pane or None
        self.wait(kept, "Hide Bot's room keeping dev-a's session")
        return f"Hide Bot's room keeps dev-a's {pane} beside it, a quick view out of thread {self.desk_thread}"

    def connections(self):
        """Use each release's own connection flow and isolated program homes."""
        def program(name):
            home = HOME / f"tool-{name}"
            home.mkdir(exist_ok=True)
            env = {key: value for key, value in os.environ.items() if not key.upper().startswith("HIDE_")}
            env.update(HOME=str(home), HIDE_STATE_DIR=str(STATE))

            def run(*args):
                done = subprocess.run([HIDE, *args, "--json"], env=env, cwd=home,
                                      text=True, capture_output=True, timeout=COMMAND)
                if not done.stdout.strip().startswith("{"):
                    raise NotInRelease(f"the release does not answer hide {args[0]} as JSON")
                return json.loads(done.stdout)

            return run

        contract = program("rs-bot")("contract")
        bot = contract.get("bot") or {}
        if "bot" in bot.get("modes", []):
            # Only a release that still makes broad connections exercises
            # that older conversion. All newer releases keep a bot key.
            modes = [{"kind": "bot", "bot": "hide"}]
            if "full" in bot.get("current_modes", bot["modes"]):
                modes.append({"kind": "full"})
            for mode in modes:
                name = "rs-" + mode["kind"]
                invite = self.daemon.access_call(self.rid("invite"),
                                                 {"call": "invite", "name": name, "mode": mode}, WAIT)
                if not invite.get("ok"):
                    raise Stop(f"{name} invitation failed: {invite.get('code')}")
                joined = program(name)("bot", "join", invite["value"]["code"])
                if not joined.get("ok") or joined["value"].get("mode") != mode:
                    raise Stop(f"{name} did not join with the expected mode")
            return "joined " + ", ".join(mode["kind"] for mode in modes)

        # Schema 2 predates invitation codes. Its request did not name a mode.
        made = []
        for name, mode in (("rs-whole", "all"), ("rs-own", "own")):
            run = program(name)

            def ask():
                return run("bot", "request", "--name", name, "--no-wait")

            asked = ask()
            value = asked.get("value") or {}
            if value.get("state") != "pending":
                raise NotInRelease(f"{name}'s request answered {asked}")
            self.send("access_approve", {"id": value["id"], "mode": {"kind": mode}})
            end = time.monotonic() + WAIT
            while True:
                answer = ask().get("value") or {}
                if answer.get("state") == "connected":
                    break
                if time.monotonic() > end:
                    raise Stop(f"{name} was not connected: {answer}")
                time.sleep(1)
            if (answer.get("mode") or {}).get("kind") != mode:
                raise NotInRelease(f"{name} connected as {answer.get('mode')}")
            made.append(f"{name} ({mode})")
        return "connected " + ", ".join(made)

    def project_settings(self):
        """Project settings saved for a core and a device project, as the
        Project settings sheet saves them: the record a project default
        profile is added to. The base branch is set on the core only: a
        device's is refused until its branch list has been read."""
        for device, root, name, patch in (
                (CORE_ID, str(CORE_REPO), "Core project", {"base_branch": {"mode": "branch", "branch": "main"}}),
                (self.device, DEVICE_REPO, "Device project", {})):
            seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
            self.send("project_settings_set", {
                "device_id": device, "root": root, "request_id": self.rid("settings"),
                "patch": {"name": name, "new_work": "worktree", "auto_fetch": False, **patch}})

            def saved(rest):
                error = (rest.get("status") or {}).get("last_error") or {}
                if error != seen and "project_settings" in str(error.get("kind")):
                    raise Stop(f"{name} was refused: {error}")
                return any(workspace.get("path") == root and name in json.dumps(workspace) for workspace in self.workspaces(rest))
            self.wait(saved, f"{name} saved")
        return "core-proj and dev-proj named, new work in a worktree, no background fetch; core-proj based on main"

    def workspaces(self, rest):
        return ((rest.get("navigator") or {}).get("workspaces") or []) + (self.device_session(rest).get("workspaces") or [])

    def start_from_panel(self, name, device):
        """One agent started from the start panel with a model, on the core
        or the device; its launch choice is stored (`pane_launches`)."""
        path = DEVICE_REPO if device else str(CORE_REPO)
        before = {row["id"] for tab in self.tabs(self.daemon.snapshot(), device, path) for row in tab["panes"]}
        self.send("agent_start_in_checkout", {"checkout_path": path, "provider": "claude", "model": "sonnet",
                                              "request_id": self.rid("start"), **({"device_id": self.device} if device else {})})

        def started(rest):
            panes = {row["id"] for tab in self.tabs(rest, device, path) for row in tab["panes"]} - before
            return next((row for row in self.agent_rows(rest) if row.get("pane_id") in panes and row.get("session_id")), None)
        row = self.wait(started, f"{name}'s session on its row", 120)
        self.agents[name] = {"pane": row["pane_id"], "session": row["session_id"], "device": device, "seen": 0}
        return row["pane_id"]

    def old_home(self):
        """A Home started on the core and on the device, as the releases that
        kept one did: its registration (flagged `home`) is stored with each
        machine's id, which a later build reads once as a pending retirement
        and moves with the device. A release without a Home refuses the start.
        One start at a time: the core runs one task operation at once."""
        ids = []
        for device in (False, True):
            known = {row.get("id") for row in self.home_rows(self.daemon.snapshot())}
            rows = None
            # The core runs one task operation at once, so a start sent while
            # the one before is still opening its pane is refused as busy; it
            # is sent again until it is taken.
            for _ in range(12):
                seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
                self.send("agent_start_in_checkout", {"home": True, "provider": "claude", "request_id": self.rid("home"),
                                                      **({"device_id": self.device} if device else {})})

                def registered(rest):
                    fresh = [row for row in self.home_rows(rest) if row.get("id") not in known]
                    error = (rest.get("status") or {}).get("last_error") or {}
                    if fresh:
                        return fresh
                    if error == seen:
                        return None
                    if "busy" in str(error.get("kind")):
                        return "busy"
                    if "home" in str(error.get("kind")) or "invalid" in str(error.get("kind")):
                        return error
                    return None
                rows = self.wait(registered, "the Home registration", 30)
                if rows != "busy":
                    break
                time.sleep(5)
            if rows == "busy" or rows is None:
                raise Stop("the Home start stayed busy")
            if isinstance(rows, dict):
                raise NotInRelease(rows)
            ids.extend(row.get("id") for row in rows)
        return ids

    @staticmethod
    def home_rows(rest):
        return [row for row in ((rest or {}).get("ui_state") or {}).get("workspace_registrations") or [] if row.get("home")]

    def start_panel(self):
        """Agents started from the start panel on the core and the device,
        left running: the launch record a later build adds the profile to."""
        return {"core": self.start_from_panel("core-started", False),
                "device": self.start_from_panel("dev-started", True)}

    def archive(self):
        """The start-panel agent's session archived (세션 보관): the
        archive record a later build resumes with the agent's profile. An
        archive is refused until Hide knows the agent's conversation, which
        its first turn gives it."""
        name = "core-archived"
        self.start_from_panel(name, False)
        pane, session = self.agents[name]["pane"], self.agents[name]["session"]
        self.type(pane, "Say hello")
        last = None
        for _ in range(12):
            time.sleep(5)
            seen = ((self.daemon.snapshot() or {}).get("status") or {}).get("last_error") or {}
            self.send("archive_session", {"pane_id": pane, "confirmed": True})

            def answered(rest):
                if session in json.dumps((rest.get("navigator") or {}).get("archived_sessions") or []):
                    return "archived"
                error = (rest.get("status") or {}).get("last_error") or {}
                if error != seen and "archive" in str(error.get("kind")):
                    return error
                return None
            answer = self.wait(answered, "the archive's answer", 60)
            if answer == "archived":
                return f"{pane} archived"
            last = answer
            if answer.get("kind") != "archive.session_unknown":
                break
        raise Stop(f"the archive was refused: {last}")

    def main(self):
        try:
            self.step("projects and device", self.projects, required=True)
            self.step("Claude Code on for the device", self.claude_on)
            self.step("project settings for a core and a device project", self.project_settings)
            self.step("agents", self.agents_up, required=True)
            self.step("views opened from two device sessions and the core", self.views)
            self.step("device pane move", self.pane_move)
            self.step("letters to and from a device agent", self.letters)
            self.step("letter to an agent of a paired machine", self.paired_letter)
            self.step("project memory cards", self.memory)
            self.step("plan step spawned from a device session", self.plan_spawn)
            self.step("mission conducted on the device with its worker there", self.mission)
            self.step("decision View opened by a device agent and closed", self.decision_view)
            self.step("gate shown behind that decision", self.shown_gate)
            self.step("missions in each state a later build reads", self.mission_states)
            self.step("a mission whose nodes work in two repositories", self.mission_in_repositories)
            self.step("remains card beside a device agent", self.remains)
            self.step("pair view of a device agent's tab", self.pair)
            self.step("a Hide Bot thread's desk with a device page", self.thread_desk)
            self.step("a bot room's device session at its right", self.bot_room_side)
            self.step("a thread with a bot of a paired machine", self.away_bot)
            self.step("outside connections", self.connections)
            self.step("sleeping device agent", self.sleep)
            self.step("Pi on the core asleep with its pane closed", self.dormant)
            self.step("agent started from the start panel", self.start_panel)
            self.step("archived session", self.archive)
            self.step("a Home started on the core and the device", self.old_home)
            # Let the core write what it holds in memory before it stops.
            time.sleep(5)
            self.missions = self.published()
        except Stop:
            pass
        finally:
            self.daemon.close()
            self.save()
        needed = [step for step in self.steps if step["step"] in ("projects and device", "agents")]
        return 0 if len(needed) == 2 and all(step["ok"] for step in needed) else 1


# What a mission's record alone decides of how it is published; the upgrade
# test (`released_missions` in hide-core) cuts a later build's view the same way.
MISSION_FIELDS = ("id", "title", "status", "scope", "decision", "landing_order", "stack_waiting", "report")
# `preset` is what a general node is for (research, verify) from 1.2.8; a
# release before it published that as the node's kind and has no preset.
NODE_FIELDS = ("key", "kind", "preset", "delivery", "status", "depends_on", "branch", "base_pr", "commit", "verdict",
               "checks", "landing", "external", "line")


def published_mission(mission):
    cut = {field: mission.get(field) for field in MISSION_FIELDS}
    cut["nodes"] = []
    # Each pull request with its repository once the mission works in two or
    # more (the build's own rule for naming them), so two repositories' #12
    # that traded places would not read the same; a mission in one, and any
    # a release before repositories wrote, cut by number as before.
    named = sum(1 for repo in mission.get("repos") or [] if repo.get("worked")) > 1
    for node in mission.get("nodes") or []:
        row = {field: node.get(field) for field in NODE_FIELDS}
        row["prs"] = [[pull.get("repo"), pull.get("number")] if named else pull.get("number")
                      for pull in node.get("prs") or []]
        row["criteria"] = [[line.get("key"), line.get("kind"), line.get("state")] for line in node.get("criteria") or []]
        row["gate"] = (node.get("gate") or {}).get("state")
        row["hold"] = (node.get("hold") or {}).get("why")
        cut["nodes"].append(row)
    return cut


def answered(answer):
    """What a `hide` success answered: `value`, the one shape since contract
    format 2, or `result`, which a released core's own `hide` printed for
    missions and tasks before it (1.2.13), since this scenario runs both."""
    answer = answer or {}
    return answer.get("value") or answer.get("result") or {}


def refused_code(answer):
    """A `hide` refusal's code, in the one shape (`error.code`) or the one a
    released core's own `hide` printed for missions and tasks (`reason`)."""
    answer = answer or {}
    return (answer.get("error") or {}).get("code") or answer.get("reason")


def _records(value):
    """Every object inside a JSON answer, however it nests them."""
    if isinstance(value, dict):
        yield value
        for item in value.values():
            yield from _records(item)
    elif isinstance(value, list):
        for item in value:
            yield from _records(item)


def raw(pane):
    """A device pane's id as its own engine names it."""
    return pane.split(":pane:", 1)[1]


if __name__ == "__main__":
    sys.exit(Scenario(sys.argv[1]).main())
