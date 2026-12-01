"""One command: every adapter's journey cells on one isolated candidate.

The candidate is this checkout's hided on private state, with
its own pane holders, under the runtime's process guardian.
Local agents run inside its write sandbox. See docs/VERIFICATION.md,
Agent journey.
"""

import argparse
import datetime
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

from agent_live_check.credential_snapshot import CredentialSnapshotUnavailable
from agent_live_check.overlay import prepare as prepare_overlay
from agent_live_check.processes import Cancelled, OwnedProcesses
from agent_live_check.protection import (ConfigGuard, ProtectionError, beneath, private_directory,
                                         write_private)
from agent_live_check.runtime import clean_env
from agent_live_check.sandbox import WriteSandbox
from agent_live_check.system import STOP_SIGNALS, WINDOWS, exe, git as git_program, launcher, tool_path

from . import (ci, clis, cells, fake_lane, fake_model, fake_private, cli_cache, hook_records, memory, opencode_service,
               profiles, update_policy)
from .controller import Controller
from .contract import load_contract
from .failure import FailureLogs, drop_on_pass
from . import scene
from .journey import STEPS, Journey, token
from .own_runtime import OwnRuntime
from .routes import allow_hook_records, allow_hook_route, operator_routing
from .local import (ROUTES, TRUST, agy_home, allow_one_shot_references, claude_config, claude_session_folders,
                    disable_hide_ai, opencode_model, operator_trust, route, update_check, wrapper)
from .account import WriteBack, dedicated as journey_account, write_back
from .report import save, table_lines

KIT_SECONDS = 90
# The whole run's cap, every process under it included: the candidate's start
# and kit, then each measured agent's cells. Keyless, on the fake model or the
# stand-ins, an agent took 4 to 7 minutes on macOS and up to 9 on Windows,
# whose failing cells wait out their windows (seven took 60 minutes in run
# 39099935719 and ran past 61 in 39104633599), so seven get 75 minutes,
# inside the CI step's 85. A real provider's turns are slower and
# the journey waits up to 120 s for a title, so a local run on the operator's
# logins gives each agent 15 minutes: seven make 110 minutes. In CI the
# journey ends itself, writes its report and cleans up before its step would
# (scripts/tests/test_agent_journey_workflow.py).
SETUP_SECONDS = 5 * 60
AGENT_SECONDS = {"keyless": 10 * 60, "provider": 15 * 60}
SYSTEM_NAMES = {"darwin": "macOS", "linux": "Linux", "win32": "Windows"}


def run_seconds(keyless, agents):
    """The whole run's cap for `agents` measured agents."""
    return SETUP_SECONDS + AGENT_SECONDS["keyless" if keyless else "provider"] * max(1, agents)


def systems(mode):
    """What this run says about each system: it measures its own."""
    this = SYSTEM_NAMES.get(sys.platform, sys.platform)
    return {name: (f"{mode} mode, this run" if name == this else
                   "not measured: local mode runs on macOS only; the CI layer measures it" if mode == "local" else
                   "not measured: another CI leg measures it")
            for name in SYSTEM_NAMES.values()}


def parser():
    value = argparse.ArgumentParser(description="Every agent's journey through hide agent spawn on an isolated candidate.")
    value.add_argument("--agents", help="Comma-separated adapter IDs; default is every adapter")
    value.add_argument("--model", action="append", default=[], metavar="ID=MODEL",
                       help="Passed through the product's own model flag; default is the account's model")
    value.add_argument("--mode", choices=("local", "ci"), default="local")
    value.add_argument("--run-dir", type=Path, help="New directory below this checkout's agents/runs")
    value.add_argument("--fixture-bin", type=Path,
                       help="CI only: folder holding the compiled claude and codex stand-ins (web/e2e/shims)")
    value.add_argument("--controller-provider", type=Path,
                       help="The controller's spawn provider (web/e2e/shims/spawn-provider.c) already built; "
                            "by default the run builds it")
    value.add_argument("--scenes", choices=scene.MODES, default=scene.CHECK,
                       help="check (default): the scene cells the ordinary run proves, the rest not measured; "
                            "survey: watch every scene the journey can open and record a finding candidate, "
                            "judging nothing (docs/VERIFICATION.md#agent-scenes)")
    value.add_argument("--scene-repetitions", type=int, metavar="N",
                       help=f"repetitions of each scene a survey makes (default {scene.SURVEY_REPETITIONS})")
    value.add_argument("--fake-model", action="store_true",
                       help="The real CLIs answered by the journey's fake model (fake_model.py), with no key or login")
    return value


def refuse(reason):
    raise ProtectionError(reason)


def require_new_report_folder(run, runs):
    """The report folder is this run's own: one that exists is another run's or a caller's, never reused."""
    if run.exists() or run.is_symlink() or not beneath(run, runs):
        refuse("report_directory_must_be_new_and_local_only")


def leftover_copies(checkout, run):
    """Login copies an uncatchable kill left in earlier runs: named, never reused."""
    found = []
    for folder in sorted((checkout / "agents/runs").iterdir()):
        if folder == run or folder.is_symlink() or not folder.is_dir():
            continue
        for relative in ("probe/daemon-home/.codex/auth.json", "watch-private"):
            copy = folder / relative
            if copy.exists() or copy.is_symlink():
                found.append(str(copy))
    return found


def measured_source(checkout):
    """The commit of the checkout the journey runs from, which the measured
    repository is a clone of (PRD D-43)."""
    common = subprocess.run([git_program(), "-C", str(checkout), "rev-parse", "--path-format=absolute",
                             "--git-common-dir"], capture_output=True, text=True, timeout=15)
    if common.returncode:
        refuse("measured_repository_unreadable: run the journey from a Git checkout")
    if Path(common.stdout.strip()).name != ".git":
        refuse("measured_repository_is_bare: run the journey from a non-bare checkout")
    head = subprocess.run([git_program(), "-C", str(checkout), "rev-parse", "--verify", "HEAD"],
                          capture_output=True, text=True, timeout=15)
    if head.returncode:
        refuse("measured_repository_has_no_commit: run the journey from a checkout with a commit")
    return head.stdout.strip()


def measured_clone(runtime, checkout, commit):
    """The measured repository: a shared clone of the checkout's commit in the
    candidate's HOME, on `main`, as an operator's project is in theirs. Hide
    adds a project only inside its HOME (hided refuses another as
    `outside_home`), and a Wake after a Sleep that closed the pane finds the
    agent's checkout among the registered project's. The clone reads the
    checkout's objects and writes only its own, so the run's branches and
    worktrees never reach the operator's repository and go with the probe."""
    path = runtime.home / "projects/measured"
    private_directory(path.parent)
    git(runtime, ["clone", "-q", "--shared", "--no-checkout", str(checkout), str(path)], runtime.home, tree_write=True)
    git(runtime, ["checkout", "-q", "-B", "main", commit], path, tree_write=True)
    return path.resolve()


def register_measured(daemon, root):
    """Adds the measured repository as a project, as Add project does, and
    waits until the navigator lists it as a registered Git project."""
    daemon.dispatch("create_workspace", {"path": str(root), "label": "measured", "initialize_git": False})
    wanted = os.path.normcase(str(root))

    def registered(rest):
        for project in (rest.get("navigator") or {}).get("workspaces", []):
            if (os.path.normcase(str(Path(project.get("path") or ""))) == wanted
                    and project.get("registered") and project.get("is_git")):
                return project
        return None

    project = daemon.wait(registered, KIT_SECONDS, "the measured repository added as a project")
    return {"path": str(root), "checkouts": [checkout.get("path") for checkout in project.get("checkouts") or []]}


def check_operator_trust(report, operator, run, when):
    """Records the operator files' trust entries for this run's paths at
    `when`: a Codex entry there is an isolation failure, a Claude one is
    reported by key, and one left after the cleanup is a product finding."""
    trust = report.setdefault("operator_trust", {})
    if when == "after":
        # Claude's own session folders for the run's paths: listed, left alone.
        report["operator_session_folders"] = claude_session_folders(operator, run)
    try:
        found = trust[when] = operator_trust(operator, run)
    except ProtectionError as error:
        report["failures"].append({"type": "ProtectionError", "reason": str(error)})
        return
    for path, keys in found.items():
        if not keys:
            continue
        if path.endswith("config.toml"):
            report["failures"].append({"type": "IsolationError", "path": path,
                                       "reason": f"operator_codex_trust_written: {', '.join(keys)}"})
        elif when == "after":
            report.setdefault("product_findings", []).append(
                f"the candidate left Claude trust in the operator's {path} after its worktrees were removed: {', '.join(keys)}")


def provider_keys(runtime, kind, names, environment=None):
    """Private files holding the values of the variables `names` (by
    provider) from the journey's own environment, for an agent's wrapper to
    read at each start; under the probe, which the cleanup removes even when
    it is unconfirmed. Returns the files by variable and the refusal of a
    variable the environment does not carry, or None."""
    environment = os.environ if environment is None else environment
    for provider, variables in names.items():
        missing = [name for name in variables if not environment.get(name)]
        if missing:
            return {}, (f"{kind}'s chosen provider {provider} reads {', '.join(missing)} from the environment, which "
                        "the shell running the journey does not set; set it there and rerun")
    variables = sorted({name for values in names.values() for name in values})
    if not variables:
        return {}, None
    folder = runtime.probe / "keys" / kind
    runtime.credential_roots.add(folder)
    private_directory(folder)
    for name in variables:
        write_private(folder / name, environment[name].encode())
    return {name: folder / name for name in variables}, None


def git(runtime, args, cwd, tree_write=False):
    env = {**runtime.env, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
    runtime.owner.run([git_program(), *args], env=env, cwd=cwd, tree_write=tree_write)


def repository(runtime, name):
    """A disposable repository nobody ever trusted, for the never-trusted start cell."""
    path = runtime.probe / name
    private_directory(path)
    git(runtime, ["init", "-q", "-b", "main"], path)
    write_private(path / "README.md", b"Disposable repository of one agent journey run.\n")
    # A project file Pi 1.0.4 loads, so Pi asks whether to trust a folder of
    # this repository unless Hide recorded its trust (docs/agent-hooks.md).
    private_directory(path / ".pi")
    write_private(path / ".pi/settings.json", b"{}\n")
    git(runtime, ["add", "README.md", ".pi/settings.json"], path)
    git(runtime, ["-c", "user.name=Journey", "-c", "user.email=journey@invalid", "commit", "-qm", "Journey baseline"], path)
    return path


def package(runtime):
    """The candidate as an app package the kit installs from.

    Only a daemon running from a package installs the kit (hide-kit
    `bundled_kit_dir`), so this run's binaries are cloned into a private
    `hide.app/Contents/Resources` under the probe, which goes with the run.
    The operator's installed app is never read or started. On Windows the
    pane holder's pinned ConPTY runtime goes beside it, as the package carries it.
    """
    resources = runtime.probe / "package/hide.app/Contents/Resources"
    private_directory(resources)
    terminal = ("hide-holder", runtime.checkout / "target/debug" / exe("hide-holder"))
    for name, source in (("hided", runtime.hided), ("hide", runtime.hide),
                         ("hide-agent-hooks", runtime.checkout / "target/debug" / exe("hide-agent-hooks")),
                         terminal):
        if not source.is_file():
            refuse(f"build_this_worktrees_{name.replace('-', '_')}_first")
        # On macOS an APFS clone: the probe's copy can change without touching the build.
        if sys.platform == "darwin":
            runtime.owner.run(["/bin/cp", "-c", str(source), str(resources / name)], env=runtime.env)
        else:
            shutil.copyfile(source, resources / exe(name))
            (resources / exe(name)).chmod(0o700)
    if WINDOWS:
        source = runtime.checkout / "target/debug/holder-conpty"
        shutil.copytree(source, resources / source.name)
    runtime.hided, runtime.hide = resources / exe("hided"), resources / exe("hide")
    return resources


def wait_kit(daemon, ids):
    """The candidate kit's own report, as Settings reads it: Hide's hook for
    each agent in the private home, once each is installed or failed.
    Returns each failed piece's reason by agent."""
    def report(rest):
        devices = (rest.get("navigator") or {}).get("devices") or []
        device = next((device for device in devices if device.get("kind") == "local"), None)
        rows = {row.get("id"): row for row in ((device or {}).get("kit") or {}).get("agents") or []}
        failed = {}
        for key in ids:
            row = rows.get(key)
            if not row:
                return None
            piece = row.get("hook")
            # No hook: the agent takes the skill only.
            if piece is None:
                continue
            if piece.get("state") == "failed":
                failed.setdefault(key, []).append(f"hook: {piece.get('reason')}")
            elif piece.get("state") != "installed":
                return None
        return {"failed": failed}
    return daemon.wait(report, KIT_SECONDS, "the kit to install each agent's hook")["failed"]


def prepare_local(runtime, report, table, rows, measured, operator, root, fake, services, fake_key, dedicated=False):
    """Local mode's guard, write sandbox and each agent's route; the agents
    ready to measure. With `fake` (each agent's fake model URL) no login is
    read or copied: each agent's private folder points it at the fake, with
    the key the run's fake models take (`fake_key`). On the journey account
    (`dedicated`, account.py) each login copy goes back to the account after
    the run, so no refresh window refuses one, and no reading of a login's
    files refuses an agent: whether it is signed in is its CLI's answer."""
    run, owner = runtime.run, runtime.owner
    report["agents"].extend({"id": key} for key in measured)
    kinds = [rows[key]["agent_cli"] for key in measured]
    known = list(dict.fromkeys(operator / rel for kind in kinds for rel in ROUTES[kind]["known"]))
    roots = list(dict.fromkeys(operator / rel for kind in kinds for rel in ROUTES[kind]["roots"]))
    shared = {operator / rel: form for kind in kinds for rel, form in ROUTES[kind]["shared"].items()}
    guard = ConfigGuard(run / "configuration-backup", known, roots, shared=shared)
    executables = {key: shutil.which(rows[key]["agent_cli"]) for key in measured}
    sandbox = WriteSandbox(run, runtime.short, operator, runtime.state, checkout=runtime.checkout,
                           routing=operator_routing(os.environ),
                           executables=[runtime.hided.with_name(exe("hide-holder")),
                                        Path(sys.executable),
                                        *(Path(value) for value in executables.values() if value)],
                           protected=[path for path in known if path not in shared])
    runtime.sandbox = sandbox
    with tempfile.TemporaryDirectory(prefix="ajc-guard-", dir="/tmp") as outside:
        sandbox.verify(owner, {**clean_env(), "TMPDIR": str(run / "agent-tmp")}, Path(outside).resolve())
    ready = []
    for key in measured:
        kind = rows[key]["agent_cli"]
        entry = ROUTES[kind]
        agent = next(row for row in report["agents"] if row["id"] == key)
        if not executables[key]:
            cells.settle_agent(table, key, f"CLI not installed: {kind} is not on PATH")
            continue
        extra = fake_lane.configure(kind, runtime.home, fake[key], root, local=True, key=fake_key) if fake else None
        keys = {}
        if extra is not None:
            agent["fake_env"] = sorted(extra)
        elif kind == "claude":
            claude_config(runtime.home, root)
        elif kind == "agy":
            agy_home(runtime.home, operator)
        elif kind == "opencode":
            keys, refusal = provider_keys(runtime, kind, opencode_model(operator, runtime.home / opencode_service.CONFIG))
            agent["key_env"] = sorted(keys)
            if refusal:
                agent["login"] = refusal
                cells.settle_agent(table, key, refusal)
                continue
        private = runtime.home / entry["config"] if entry["config"] else None
        if private is not None and entry["copies"] and not fake:
            # Made before the CLI's first run: any run, `--version` included,
            # makes its folders with the account's umask (OpenCode 2.0.29
            # makes its XDG data folder 0755), and the login copy below
            # refuses a folder that is not private.
            private_directory(private)
        if not fake:
            # A fake's account carries the switch already (fake_lane.configure). After the agent's own
            # files above, which a key in one of them goes into, and before the agent first runs.
            extra, left_on = update_check(kind, runtime.home, rows[key]["fake_home"]["auto_update"])
            if left_on:
                agent["update_check"] = left_on
        launch = wrapper(runtime.bin, executables[key], operator, runtime.state, kind, runtime.home, sandbox,
                         os.environ.get("PATH", ""), extra, keys, rows[key]["account_vars"])
        environment = {**clean_env(), "HOME": str(operator), "TMPDIR": str(run / "agent-tmp")}
        if kind == "opencode":
            agent["service_port"] = opencode_service.configure(runtime.home / opencode_service.CONFIG)
            services[key] = (launch, environment, agent["service_port"])
        _, version, _ = owner.run([str(launch), "--version"], env=environment, check=False)
        agent["version"] = version.strip()[:120]
        agent["pin"] = clis.pin(kind, agent["version"])
        if fake:
            ready.append(key)
            continue
        if entry["copies"]:
            runtime.credential_roots.add(private)
            recipe = {"id": key, "overlay": {"env": {}, "copies": entry["copies"], "settings": [],
                                             "provenance": entry["provenance"]}}
            try:
                write_backs = [WriteBack(operator / source, private / name) for source, name in entry["copies"]
                               if source not in entry.get("not_written_back", ())] if dedicated else []
                agent["private_configuration"] = prepare_overlay(recipe, runtime.probe, operator, owner=owner,
                                                                 env=clean_env(), root=private)["copies"]
                runtime.write_backs.extend(write_backs)
                runtime.kept_login_paths.extend(entry.private for entry in write_backs)
            except CredentialSnapshotUnavailable as error:
                # Another process has the login open; it is never ended for the journey.
                agent["login"] = (f"{kind}'s login is open in another process ({error}); close that {kind} "
                                  "yourself, then rerun; the journey never ends another session's agent")
                agent["login_in_use"] = True
                cells.settle_agent(table, key, agent["login"])
                continue

        def status(args, launch=launch, environment=environment):
            code, output, _ = owner.run([str(launch), *args], env=environment, check=False)
            return code, output
        # A copy must outlast what is left of the run, whose deadline ends every process in it. On the
        # journey account the agent's own CLI has already said whether it is signed in (daily.py), so a
        # reading of its files, which can be wrong, never keeps it from being measured.
        refusal = None if dedicated else entry["login"](private, status, owner.deadline - time.monotonic())
        if refusal:
            agent["login"] = refusal
            cells.settle_agent(table, key, refusal)
            # A login the run will not use leaves no copy behind.
            for _, name in entry["copies"]:
                for suffix in ("", "-wal", "-shm"):
                    (private / (name + suffix)).unlink(missing_ok=True)
            continue
        ready.append(key)
    return sandbox, guard, ready


def prepare_fake_local(runtime, report, table, rows, measured, operator, root, urls, services, fake_key):
    """Only pinned, declared key-only CLIs may enter a private local HOME."""
    helper = runtime.checkout / "target/debug/examples/journey_cache"
    if not helper.is_file():
        refuse("build_cache_layout_first: bash scripts/verify-cargo.sh build -p hide-kit --example journey_cache")
    _, output, _ = runtime.owner.run([str(helper), str(operator)], env=clean_env(private=True))
    layout = json.loads(output)
    cache = cli_cache.Cache(Path(layout["path"]), layout["cap_bytes"])
    runtime.journey_cache = cache
    report["cli_cache"] = {**layout, "bytes_before": cache.check()}
    sandbox = WriteSandbox(runtime.run, runtime.short, operator, runtime.state, checkout=runtime.checkout,
                           routing=operator_routing(os.environ), fake_private=True)
    runtime.sandbox = sandbox
    report["fake_model_limits"].append(
        "The private fake sandbox denies reads, including metadata, of the operator's .agents folder: "
        "ancestor skills must not enter the run or create Pi's project-trust question.")
    # A controlled PATH exposes the runtime, never an operator agent binary.
    with tempfile.TemporaryDirectory(prefix="ajc-fake-guard-", dir="/tmp") as outside:
        sandbox.verify_private(runtime.owner, clean_env(private=True), Path(outside).resolve())
    node = shutil.which("node")
    if node:
        (runtime.bin / "node").symlink_to(Path(node).resolve())
    fallback = [key for key in measured if fake_private.exception(rows[key], clis.table().get(rows[key]["agent_cli"]))]
    guard = None
    legacy_ready = []
    if fallback:
        legacy_sandbox, guard, legacy_ready = prepare_local(runtime, report, table, rows, fallback, operator,
                                                           root, urls, services, fake_key)
        runtime.journey_sandboxes = [legacy_sandbox, sandbox]
        runtime.sandbox = sandbox
        for key in fallback:
            agent = next(agent for agent in report["agents"] if agent["id"] == key)
            agent["private_home"] = {"enabled": False,
                                     "exception": fake_private.exception(rows[key], clis.table().get(rows[key]["agent_cli"]))}
    ready = []
    for key in measured:
        if key in fallback:
            continue
        row = rows[key]
        kind = row["agent_cli"]
        pin = clis.table().get(kind)
        agent = {"id": key}
        report["agents"].append(agent)
        declaration = row["fake_home"]
        private_directory(runtime.home.joinpath(*row["home_folder"]))
        extra = fake_lane.configure(kind, runtime.home, urls[key], root, local=False, key=fake_key)
        if not extra.get(declaration["key_env"]):
            refuse("fake_api_key_environment_missing: " + kind)
        # Installation runs under its own private HOME and write sandbox too.
        program = cache.install(runtime, kind, pin, update_policy.environment(declaration["auto_update"]))
        launch = ci.wrapper(runtime, program, kind, tool_path(None), fake_env=extra, sandbox=sandbox,
                            account_vars=row["account_vars"])
        environment = {**clean_env(private=True), "HOME": str(runtime.home), "TMPDIR": runtime.env["TMPDIR"]}
        if kind == "opencode":
            agent["service_port"] = opencode_service.configure(runtime.home / opencode_service.CONFIG)
            services[key] = (launch, environment, agent["service_port"])
        _, version, _ = runtime.owner.run([str(launch), "--version"], env=environment)
        agent["version"] = version.strip()[:120]
        agent["pin"] = clis.pin(kind, agent["version"])
        if not agent["pin"]["matches"]:
            refuse("cached_cli_version_mismatch: " + kind)
        agent["fake_env"] = sorted(extra)
        agent["private_home"] = {"enabled": True, "program": str(program),
                                 "key_env": declaration["key_env"], "auto_update": declaration["auto_update"],
                                 "evidence": declaration["evidence"]}
        ready.append(key)
    report["cli_cache"]["bytes_after"] = cache.check()
    return sandbox, guard, ready + legacy_ready


def prepare_ci(runtime, report, table, rows, measured, fixture_bin, root, fake, services, diagnostics=None):
    """CI mode's agents in the disposable HOME, pointed at the fake model
    (`fake`, each agent's URL) or replaced by the fixture stand-ins; the
    agents ready to measure."""
    ready = []
    for key in measured:
        kind = rows[key]["agent_cli"]
        agent = {"id": key}
        report["agents"].append(agent)
        program = ci.executable(fixture_bin, kind)
        if not program:
            agent["cli_missing"] = kind
            cells.settle_agent(table, key, f"CLI not installed: {kind} is not on PATH")
            continue
        # The kit installs an agent's hooks only where its own folder is, as
        # a CLI that has run once leaves it; a new runner has none. Made
        # before the CLI first runs, as Codex writes into it (CODEX_HOME).
        private_directory(runtime.home.joinpath(*rows[key]["home_folder"]))
        fake_env = fake_lane.configure(kind, runtime.home, fake[key], root, local=False) if fake else None
        if fake_env is not None:
            agent["fake_env"] = sorted(fake_env)
        if fake and kind == "grok" and sys.platform == "darwin" and diagnostics is not None:
            from .grok_diagnostic import Diagnostic
            diagnostic = Diagnostic(runtime)
            diagnostics.append((agent, diagnostic))
            program = diagnostic.launcher(runtime, program)
        journey_config = runtime.probe / f"fixture-{kind}.config" if fixture_bin else None
        installed = ci.runs_as_installed(rows[key], fixture_bin)
        # The journey's own runs of an agent run as installed (`--version`,
        # OpenCode's service) go through a wrapper no pane finds.
        launch = ci.wrapper(runtime, program, kind, os.environ.get("PATH", ""), journey_config, fake_env,
                            folder=runtime.run / "launchers" if installed else None,
                            account_vars=rows[key]["account_vars"])
        if installed:
            ci.share_with_daemon(runtime, ci.agent_environment(runtime, kind, os.environ.get("PATH", ""),
                                                                journey_config, fake_env))
            agent["started_as"] = "installed"
        environment = {**clean_env(), "HOME": str(runtime.home), "TMPDIR": runtime.env["TMPDIR"]}
        if kind == "opencode":
            agent["service_port"] = opencode_service.configure(runtime.home / opencode_service.CONFIG)
            services[key] = (launch, environment, agent["service_port"])
        _, version, _ = runtime.owner.run([str(launch), "--version"], env=environment, check=False)
        agent["version"] = version.strip()[:120]
        agent["pin"] = None if fixture_bin else clis.pin(kind, agent["version"])
        ready.append(key)
    return ready


def hide_ai_requests(log):
    """The candidate's Hide AI model requests by provider, one per attempt
    its log records with a duration; none when it never ran."""
    found = {}
    if not log.is_file():
        return found
    for line in log.read_text(errors="replace").splitlines():
        try:
            record = json.loads(line)
        except ValueError:
            continue
        if isinstance(record, dict) and "feature_id" in record and "duration_ms" in record:
            found[record.get("provider")] = found.get(record.get("provider"), 0) + 1
    return found


def request_budget(row, args):
    """The model requests an agent's run may make: the contract's, and in a
    survey the requests of the scenes it watches (scene.survey_requests)."""
    budget = row.get("request_budget")
    if budget is None or args.scenes != scene.SURVEY:
        return budget
    return budget + scene.survey_requests(row, args.scene_repetitions)


def budget_failures(agents):
    """A fake model run's agents over their request budget, by name (PRD B29)."""
    return [f"request_budget_exceeded: {agent['id']} made {agent['requests']} model requests, "
            f"budget {agent['request_budget']}"
            + (f", and the fake model refused {agent['refused_past_budget']} past it"
               if agent.get("refused_past_budget") else "")
            for agent in agents
            if agent.get("request_budget") is not None
            and (agent.get("requests", 0) > agent["request_budget"] or agent.get("refused_past_budget"))]


def main(argv=None):
    args = parser().parse_args(argv)
    checkout = Path(__file__).resolve().parents[2]
    operator = Path.home().resolve()
    local = args.mode == "local"
    if local and args.fixture_bin:
        refuse("fixture_bin_is_ci_only: the stand-ins run with --mode ci")
    if args.fake_model and args.fixture_bin:
        refuse("fake_model_or_fixture_bin: the stand-ins answer for themselves")
    fake = args.fake_model
    dedicated = local and not fake and journey_account()
    if not local and not fake and not args.fixture_bin:
        # CI signs no agent in (operator decision, 2026-10-27); local mode
        # measures the operator's logins on the Mac.
        refuse("ci_mode_needs_fixture_bin_or_fake_model: CI signs no agent in; run the signed-in journey with --mode local")
    if local and sys.platform != "darwin":
        refuse("local_mode_runs_on_macos_only: it needs sandbox-exec and the keychain logins; the CI layer measures other systems")
    fixture_bin = args.fixture_bin.resolve() if args.fixture_bin else None
    if args.controller_provider and not args.controller_provider.is_file():
        refuse(f"controller_provider_missing: {args.controller_provider}")
    contract = load_contract(checkout)
    known_ids = [row["id"] for row in contract]
    selected = args.agents.split(",") if args.agents else [key for key in known_ids if key not in cells.EXCLUDED_AGENTS]
    if not selected or len(set(selected)) != len(selected) or set(selected) - set(known_ids):
        refuse("invalid_agent_selection")
    for key in selected:
        if key in cells.EXCLUDED_AGENTS:
            refuse(f"agent_excluded: {key} is excluded from the journey ({cells.EXCLUDED_AGENTS[key]})")
    models = {}
    for entry in args.model:
        key, separator, model = entry.partition("=")
        if (not separator or key not in selected or not model or key in models or model.startswith("-")
                or not next(row for row in contract if row["id"] == key)["model_flag"]):
            refuse("invalid_model_override")
        models[key] = model
    unmeasured = {}
    if fixture_bin:
        # The stand-ins imitate Claude Code and Codex only (web/e2e/shims/live-check.h).
        for key in selected:
            if key not in ci.FIXTURE_AGENTS:
                if args.agents:
                    refuse(f"fixture_bin_imitates_claude_code_and_codex_only: {key}")
                unmeasured[key] = ci.FIXTURE_ONLY
    reader = checkout / "target/debug/examples" / exe("journey_conversation")
    if not reader.is_file():
        refuse("build_the_reader_first: bash scripts/verify-cargo.sh build -p hide-session --example journey_conversation")
    card_writer = checkout / "target/debug/examples" / exe("journey_memory")
    if not card_writer.is_file():
        refuse("build_the_memory_card_writer_first: bash scripts/verify-cargo.sh build -p hide-memory --example journey_memory")
    composer_judge = checkout / "target/debug/examples" / exe("journey_composer")
    if not composer_judge.is_file():
        refuse("build_the_composer_judge_first: bash scripts/verify-cargo.sh build -p hide-agent-adapter --example journey_composer")
    slug = ("agent-journey-" + datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S")
            + "-" + os.urandom(3).hex())
    run = (args.run_dir or checkout / "agents/runs" / slug).absolute()
    require_new_report_folder(run, checkout / "agents/runs")
    commit = measured_source(checkout)
    run_id = slug.removeprefix("agent-journey-") if not args.run_dir else run.name
    excluded = cells.excluded_agents(fake)
    measured = [key for key in selected if key not in unmeasured and key not in excluded]
    private_directory(run)
    rows = {row["id"]: row for row in contract}
    table = cells.plan(contract, selected, fake_model=fake)
    report = {"format": 1, "mode": args.mode, "fixture": bool(fixture_bin), "selected": selected, "models": models,
              "holders": {}, "agents": [], "table": table, "systems": systems(args.mode), "configuration": {},
              **({"fixture_limits": ci.FIXTURE_LIMITS} if fixture_bin else {}),
              **({"fake_model": True, "fake_model_limits": fake_lane.LIMITS} if fake else {}),
              "leftover_copies": leftover_copies(checkout, run), "measured_commit": commit, "created": [],
              "journey_account": dedicated,
              "cleanup": {"confirmed": False}, "failures": []}
    report["agents"].extend({"id": key, "excluded": excluded[key]} for key in selected if key in excluded)
    for key, reason in unmeasured.items():
        report["agents"].append({"id": key, "unmeasured": reason})
        cells.settle_agent(table, key, reason)
    owner = OwnedProcesses(diagnostics=run / "process-diagnostics",
                           run_seconds=run_seconds(fake or fixture_bin, len(measured)))
    previous = {signum: signal.signal(signum, lambda *_: owner.cancelled.set())
                for signum in STOP_SIGNALS}
    runtime = guard = daemon = None
    watch = None
    # One fake model per agent, so each one's log counts that agent's requests alone.
    servers = {}
    # Each OpenCode agent's program, environment and private server port, whose server the run ends.
    services = {}
    diagnostics = []
    try:
        home = run / "probe/daemon-home"
        # The macOS sandbox opens the probe to agents, so a local run keeps the
        # state outside it. A CI run keeps it where an operator's is, under
        # HOME, which the kit trusts as its anchor: a state folder elsewhere it
        # inspects from the drive root, and a Windows runner's D:\ lets every
        # account change its entries.
        runtime = OwnRuntime(checkout, run, operator, owner, home=home,
                          state=None if local else home / ".hide/state", private_env=local and fake)
        fake_key = "journey-fake-key-" + os.urandom(24).hex() if local and fake else fake_lane.KEY
        if fake:
            for key in measured:
                servers[key] = fake_model.serve(run / f"fake-model-{key}.jsonl", request_budget(rows[key], args),
                                                api_key=fake_key if local else None)[0]
        urls = {key: f"http://127.0.0.1:{server.server_address[1]}" for key, server in servers.items()}
        if local and fake:
            watch = fake_private.OperatorWatch(operator, run / "watch-private", run,
                                                markers=(fake_key, fake_key[-20:], *urls.values()))
            watch.check(watch.result(watch.before))
        report["package"] = str(package(runtime))
        # Codex's and Claude's sessions belong in their private folders, never
        # the operator's: each writes them there in every mode.
        for relative in (".codex/sessions", ".claude/projects"):
            sessions = runtime.home / relative
            if sessions.is_symlink():
                sessions.unlink()
        launcher(runtime.bin / "hide", [runtime.hide])
        root = measured_clone(runtime, checkout, commit)
        report["measured_repository"] = str(root)
        if local or fake:
            # Before hided starts, which reads the file once.
            disable_hide_ai(runtime.home)
        if local and fake:
            sandbox, guard, ready = prepare_fake_local(runtime, report, table, rows, measured, operator, root, urls, services, fake_key)
        elif local:
            sandbox, guard, ready = prepare_local(runtime, report, table, rows, measured, operator, root, urls, services,
                                                  fake_key, dedicated)
        else:
            sandbox, ready = None, prepare_ci(runtime, report, table, rows, measured, fixture_bin, root, urls,
                                              services, diagnostics)
        # Each agent's profile in an account of its own, in the profile file
        # before hided starts, so its first kit pass reaches that account.
        accounts = profiles.prepare(runtime, table, rows, ready, root, urls, fake_key) if fake else {}
        if not fake and not fixture_bin:
            for key in ready:
                cells.settle(table, key, "profile", cells.NOT_MEASURED, cells.REAL_LOGIN_PROFILE)
        for key, account in accounts.items():
            next(row for row in report["agents"] if row["id"] == key)["profile"] = account
        report["holders"] = runtime.start()
        failure_logs = FailureLogs(runtime.output("hided"))
        if sandbox:
            for current in getattr(runtime, "journey_sandboxes", [sandbox]):
                allow_hook_records(current, runtime)
                allow_hook_route(current, runtime)
                allow_one_shot_references(current, runtime)
        if ready:
            daemon = runtime.control
            # The operator's first-run answer, once the daemon asks for it.
            daemon.wait(lambda rest: (rest.get("ui_state") or {}).get("agent_onboarding") == "pending",
                        KIT_SECONDS, "the first-run agent question")
            daemon.dispatch("agent_onboarding_apply", {"agents": ready, "finish": True})
            for key, pieces in wait_kit(daemon, ready).items():
                # The product's own answer: the agent cannot start as Hide sets it up.
                cells.settle(table, key, "start", cells.FAIL, "the kit did not install " + "; ".join(pieces))
                ready.remove(key)
            report["measured_project"] = register_measured(daemon, root)
            untrusted = repository(runtime, "repo-untrusted")
            for kind in {rows[key]["agent_cli"] for key in ready} & TRUST.keys():
                path, write = TRUST[kind]
                write(runtime.home / path, root)
            if fixture_bin:
                for key in ready:
                    ci.fixture_config(runtime, rows[key]["agent_cli"])
                    for name, reason in ci.FIXTURE_UNIMITATED.items():
                        cells.settle(table, key, name, cells.NOT_MEASURED, reason)
            controller = Controller(runtime, args.controller_provider.resolve() if args.controller_provider else None)
            report["controller"] = controller.start()
            # Before any agent starts, so each start's guidance carries it.
            card = report["memory"] = (memory.seed(runtime, daemon, root, card_writer, token())
                                       if any(table[key][memory.CELL]["status"] == cells.PENDING for key in ready)
                                       else None)
            for key in ready:
                agent = next(row for row in report["agents"] if row["id"] == key)
                legacy = local and not agent.get("private_home", {}).get("enabled", False)
                if local:
                    runtime.sandbox = (runtime.journey_sandboxes[0]
                                       if legacy and hasattr(runtime, "journey_sandboxes") else sandbox)
                journey = Journey(runtime, daemon, controller, table, rows[key], root, agent, reader,
                                  branch=f"journey/{run_id}-{key}", created=report["created"],
                                  sessions=(ROUTES[rows[key]["agent_cli"]]["sessions"](operator, runtime.home)
                                            if legacy else runtime.home),
                                  route=({**route(rows[key]["agent_cli"], runtime.home),
                                          **({"fake_env": agent["fake_env"]} if fake else {}),
                                          **({"key_env": agent["key_env"]} if agent.get("key_env") else {})} if legacy
                                         else {"args": [], "env": ci.route_names(rows[key]["agent_cli"], fixture_bin,
                                                                                 agent.get("fake_env"))}),
                                  composer_judge=composer_judge,
                                  model=rows[key]["model_flag"] and models.get(key), brief_start=not fixture_bin,
                                  failure_logs=failure_logs, scene_mode=args.scenes,
                                  scene_repetitions=args.scene_repetitions)
                for step in STEPS:
                    journey.step(step, *((card,) if step == memory.CELL else ()))
                    if watch and agent.get("private_home", {}).get("enabled") and step == "start":
                        agent["private_home"]["authenticated_requests"] = servers[key].authenticated
                        if not servers[key].authenticated or servers[key].auth_failures:
                            refuse("fake_api_key_route_not_proven: " + key)
                    journey.close(keep=journey.pane)
                if key in services:
                    # Its pane closed at Sleep and opened again at Wake: one server must still serve it.
                    running = opencode_service.ours(str(runtime.home))
                    agent["opencode_servers_after_wake"] = running
                    if running is not None and len(running) > 1:
                        report.setdefault("product_findings", []).append(
                            f"{len(running)} OpenCode servers of the run ran after Sleep and Wake: {running}")
                untrusted_reason = (ROUTES[rows[key]["agent_cli"]]["untrusted"] if legacy else
                                    ci.FIXTURE_UNTRUSTED if fixture_bin else None)
                if untrusted_reason:
                    cells.settle(table, key, "start_untrusted", cells.NOT_MEASURED,
                                 untrusted_reason.removeprefix("not measured: "))
                else:
                    # No later cell types into the agent's earlier panes.
                    journey.close()
                    journey.step("untrusted", untrusted)
                # A start of its own; no later cell types into it.
                journey.close()
                journey.step("launch_brief", untrusted)
                # The profile's journey, in its own account and panes.
                journey.close()
                journey.step("profile_cell", accounts.get(key))
                agent["requests"] = journey.requests()
                if fake:
                    # What a provider would have been asked; the session files may not show each one.
                    agent["session_requests"] = agent["requests"]
                    agent["requests"] = fake_lane.requests(run / f"fake-model-{key}.jsonl")
                    agent["refused_past_budget"] = servers[key].refused
                agent["request_budget"] = request_budget(rows[key], args)
                journey.close()
                if key in services:
                    # Its panes are closed and no later agent uses it: ended now, so the
                    # server, which outlives every terminal, holds no memory under the
                    # run's cap while the next agents run.
                    launch, environment, port = services[key]
                    try:
                        with owner.teardown():
                            agent["opencode_service"] = opencode_service.stop(launch, environment, port,
                                                                              str(runtime.home), runtime.owner)
                    except Exception as error:
                        agent["opencode_service"] = {"port": port, "left": [f"stop failed: {error}"]}
    except Exception as error:
        # A stop the operator asked for is not a failure; the cells say "interrupted".
        if not isinstance(error, Cancelled):
            report["failures"].insert(0, {"type": type(error).__name__, "reason": str(error),
                                          "at": [f"{Path(frame.filename).name}:{frame.lineno} {frame.name}"
                                                 for frame in traceback.extract_tb(error.__traceback__)[-4:]],
                                          **({"path": error.path} if isinstance(error, ProtectionError) and error.path else {})})
    finally:
        for server in servers.values():
            server.shutdown()
            server.server_close()
        for key, (launch, environment, port) in services.items():
            # Before the owner closes: the server outlives every terminal, and the run started it.
            # Its own stop runs past the run's deadline too, as the rest of the teardown does.
            agent = next(row for row in report["agents"] if row["id"] == key)
            if "opencode_service" in agent and not agent["opencode_service"]["left"]:
                # Already ended once its agent's cells settled.
                continue
            try:
                with owner.teardown():
                    agent["opencode_service"] = opencode_service.stop(launch, environment, port,
                                                                      str(runtime.home), runtime.owner)
            except Exception as error:
                agent["opencode_service"] = {"port": port, "left": [f"stop failed: {error}"]}
        if runtime:
            # The hooks' records, read where the candidate keeps them beside its
            # own state folder (`hook_records.folder`), in local mode too: HOME
            # is the operator's here, and reading that home's records would read
            # the operator's own Hide rather than the one measured.
            records = hook_records.folder(runtime)
            for name in ("delivery-diagnostics.json", "last-report-failure.json"):
                source = records / name
                if source.is_file() and not source.is_symlink():
                    with open(source, "rb") as stream:
                        write_private(run / f"hook-{name}", stream.read(64 * 1024))
            # The hook's own last outcome, named in the report itself so a run
            # whose agent never read idle says which hook outcome explains it
            # instead of leaving it to a file the reader must go looking for.
            failure = hook_records.last_failure(runtime)
            if failure is not None:
                report["hook_records"] = {"last_failure": failure,
                                          "cause": hook_records.cause(failure) or "the hook's record carries no cause"}
        if local and not fake:
            # Before the cleanup, which removes the trust the candidate recorded with its worktrees.
            check_operator_trust(report, operator, run, "during")
        try:
            if runtime:
                report["cleanup"] = runtime.close()
            else:
                owner.close()
                report["cleanup"] = {"confirmed": True}
        except Exception as error:
            report["cleanup"] = {"confirmed": False, "failures": [str(error)]}
            try:
                owner.close()
            except Exception as cleanup_error:
                report["cleanup"]["failures"].append(str(cleanup_error))
        for agent, diagnostic in diagnostics:
            try:
                agent["authentication_diagnostic"] = diagnostic.close()
                if diagnostic.result.get("failure"):
                    report["failures"].append({"type": "DiagnosticError", "reason": diagnostic.result["failure"]})
            except Exception as error:
                report["failures"].append({"type": "DiagnosticError", "reason": type(error).__name__})
        for key, (_, _, port) in services.items():
            # The owner's close ended every process the run owns, the server
            # included; one still answering now outlived the run.
            service = next(row for row in report["agents"] if row["id"] == key)["opencode_service"]
            if service["left"]:
                service["left"] = opencode_service.left(port, str(runtime.home))
                if not service["left"]:
                    service["stopped_by"] = "the run's close"
            if service["left"]:
                report["failures"].append({"type": "CleanupError", "reason": "opencode_server_left: "
                                           + json.dumps(service["left"])})
        # Hide AI's model requests, apart from the agents' budget: none in
        # local mode, where it is off, and counted in CI mode, where it is on.
        try:
            report["hide_ai_requests"] = hide_ai_requests(run / "hided.log")
        except OSError as error:
            report["hide_ai_requests"] = {}
            report["failures"].append({"type": "OSError", "reason": f"hided_log_unreadable: {error}"})
        if local and report["hide_ai_requests"]:
            report["failures"].append({"type": "IsolationError", "reason": "hide_ai_ran_in_local_mode: "
                                       + json.dumps(report["hide_ai_requests"])})
        if guard:
            try:
                report["configuration"] = guard.finish()
            except Exception as error:
                report["configuration"] = {"failures": [{"reason": str(error)}]}
        if local and not fake:
            check_operator_trust(report, operator, run, "after")
        if dedicated and runtime:
            # After the configuration check read the account's files as the run left them.
            report["logins_written_back"] = write_back(runtime.write_backs, runtime.kept_logins)
        if watch:
            try:
                report["operator_watch"] = watch.compare()
                watch.check(report["operator_watch"])
            except Exception as error:
                report["failures"].append({"type": "ProtectionError", "reason": str(error)})
        if local and fake:
            # Runs even if the initial snapshot failed before assigning watch.
            try:
                shutil.rmtree(run / "watch-private", ignore_errors=False)
                report["cleanup"]["watch_copies_removed"] = True
            except FileNotFoundError:
                report["cleanup"]["watch_copies_removed"] = True
            except OSError as error:
                report["cleanup"]["confirmed"] = False
                report["cleanup"]["watch_copies_removed"] = False
                report["failures"].append({"type": "CleanupError", "reason": str(error)})
        if runtime and getattr(runtime, "journey_cache", None):
            try:
                report["cli_cache"]["bytes_after"] = runtime.journey_cache.check()
            except Exception as error:
                report["failures"].append({"type": "ProtectionError", "reason": str(error)})
            finally:
                try:
                    runtime.journey_cache.close(confirmed=report["cleanup"].get("processes_confirmed", False))
                except Exception as error:
                    report["failures"].append({"type": "ProtectionError", "reason": str(error)})
        for signum, handler in previous.items():
            signal.signal(signum, handler)
    interrupted = owner.cancelled.is_set()
    cells.close(table, interrupted)
    setup_failed = bool(report["failures"] or report["configuration"].get("failures")
                        or not report["cleanup"].get("confirmed"))
    # An interrupted run says so with 3 whatever it measured, or 2 when its cleanup is unconfirmed.
    code = (2 if setup_failed else 3) if interrupted else cells.exit_code(table, selected, setup_failed=setup_failed)
    report["budget_failures"] = budget_failures(report["agents"]) if fake else []
    if report["budget_failures"] and code in (0, 3):
        code = 1
    report["exit_code"] = code
    save(run, report)
    drop_on_pass(run, code, interrupted)
    print("\n".join(table_lines(report)))
    print(f"{run / 'report.md'}\n{run / 'report.json'}\nexit={code}")
    return code
