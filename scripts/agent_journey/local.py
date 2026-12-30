"""Local mode: how each agent reaches the candidate's private configuration.

This table is the only per-agent CLI knowledge the journey has (PRD
agent-journey-check D-24). Everything else an agent is started with comes from
the product's own spawn. The report prints each agent's route beside its spawn
arguments, so what the journey added is visible.

The candidate daemon's kit installs Hide's hooks and Herdr's integration into
the private daemon home as on a new machine. Every agent keeps the operator's
HOME and is pointed at its own folder in the private daemon home by the
variable it documents for that (CLAUDE_CONFIG_DIR, CODEX_HOME, GROK_HOME,
PI_CODING_AGENT_DIR), which holds the candidate's hooks or extension and, but
for Claude, whose login stays the operator's keychain entry, a copy of the
operator's login. omp and agy have no such
variable, so they run in the private daemon home itself, as hided and each
share one HOME in the product; agy finds its keychain sign-in through that
HOME's `Library/Keychains`, which is linked to the operator's.
"""

import contextlib
import datetime
import json
import os
from pathlib import Path
import re
import shlex
import sqlite3
import sys
import time
import tomllib

from agent_live_check.protection import KEYCHAINS, ProtectionError, private_directory, write_private
from agent_live_check.system import WINDOWS

from . import update_policy
from .contract import home_folder, load_contract

# A Codex login copy older than this is not used: a refresh inside the copy
# would rotate the operator's token (PRD D-32; Codex was seen refreshing every
# 8 days, which it does not document).
CODEX_LOGIN_DAYS = 7
# An OAuth login copy whose access token expires before the run's deadline,
# or within this lead of it, is not used, for the same reason: the agent
# would refresh it inside the copy, and a refresh that rotates the refresh
# token signs the operator's own agent out. Pi 1.0.4 refreshes five minutes
# before expiry (DEFAULT_OAUTH_MINIMUM_VALIDITY_MS); the lead doubles that for
# an agent whose window is not read. A fixed hour refused Pi's OpenAI login
# always, whose access token lasts one hour.
REFRESH_LEAD_SECONDS = 10 * 60

# The folders OpenCode keeps an account in, moved together, by the variable of
# each: its default ones under a home.
OPENCODE_FOLDERS = {"XDG_CONFIG_HOME": ".config", "XDG_DATA_HOME": ".local/share", "XDG_STATE_HOME": ".local/state"}

# gjc starts a broker for its account, which no command of its own ends and which
# outlives the run by its grace of two minutes. Told to attach alone, gjc 0.24.1
# starts none, so a run leaves no process of gjc's behind however it ends, and
# has none to tell from the operator's. Nothing Hide does goes through it.
GJC_NO_BROKER = {"GJC_SDK_BROKER_AUTOSTART": "0"}

ROUTES = {
    "claude": {
        "args": lambda home: [],
        # Claude Code 2.1.307 reads its settings, plugins, sessions and global
        # config, the folder trust Hide records included, from
        # CLAUDE_CONFIG_DIR: the daemon home's `.claude`, where the
        # candidate's kit and trust write as they write `~/.claude` on a
        # machine. Its keychain entry is named after that folder too, unless
        # CLAUDE_SECURESTORAGE_CONFIG_DIR names another, which empty names the
        # default `~/.claude` (its secure-storage naming, read in the 2.1.307
        # bundle; `claude auth status` reads loggedIn through it), so the
        # login stays the operator's own entry and is never copied.
        "env": lambda home: {"CLAUDE_CONFIG_DIR": str(home / ".claude"), "CLAUDE_SECURESTORAGE_CONFIG_DIR": ""},
        "unset": [],
        "sessions": lambda operator, home: home,
        "known": [".claude.json", ".claude/settings.json", ".claude/settings.local.json"],
        "shared": {".claude.json": "json"},
        "roots": [".claude.json", ".claude"],
        "untrusted": None,
        "config": None,
        "copies": [],
        "login": lambda root, status, margin: claude_login_refusal(*status(["auth", "status"])),
    },
    "codex": {
        "args": lambda home: [],
        "env": lambda home: {"CODEX_HOME": str(home / ".codex")},
        "unset": [],
        "sessions": lambda operator, home: home,
        "known": [".codex/config.toml", ".codex/hooks.json"],
        "shared": {".codex/config.toml": "toml"},
        "roots": [".codex"],
        "untrusted": None,
        "config": ".codex",
        "copies": [[".codex/auth.json", "auth.json"]],
        "provenance": "A private CODEX_HOME holding a copy of the login (docs/AI_PROVIDERS.md); a refresh stays in the copy.",
        "login": lambda root, status, margin: codex_login_refusal(root / "auth.json", window=margin is not None),
    },
    "grok": {
        "args": lambda home: [],
        # Grok 1.0.52 reads its configuration, hooks, folder trust, login and
        # sessions from GROK_HOME (Herdr's integration named it too).
        "env": lambda home: {"GROK_HOME": str(home / ".grok")},
        "unset": [],
        "sessions": lambda operator, home: home,
        "known": [".grok/config.toml", ".grok/trusted_folders.toml"],
        "shared": {},
        "roots": [".grok"],
        "untrusted": None,
        "config": ".grok",
        "copies": [[".grok/auth.json", "auth.json"]],
        "provenance": "A private GROK_HOME holding a copy of the login; a refresh stays in the copy.",
        "login": lambda root, status, margin: grok_login_refusal(root / "auth.json", margin),
    },
    "pi": {
        "args": lambda home: [],
        # Pi 1.0.4's agent folder (`pi --help`: PI_CODING_AGENT_DIR) holds its
        # login, settings, extensions and sessions.
        "env": lambda home: {"PI_CODING_AGENT_DIR": str(home / ".pi/agent")},
        "unset": ["PI_CODING_AGENT_SESSION_DIR"],
        "sessions": lambda operator, home: home,
        "known": [".pi/agent/settings.json"],
        "shared": {},
        "roots": [".pi/agent"],
        "untrusted": None,
        "config": ".pi/agent",
        "copies": [[".pi/agent/auth.json", "auth.json"]],
        "provenance": "A private PI_CODING_AGENT_DIR holding a copy of the login; a refresh stays in the copy.",
        "login": lambda root, status, margin: pi_login_refusal(root / "auth.json", margin),
        "update_check": "left on: Pi's declared switch, PI_OFFLINE, also stops the model catalog refresh a signed-in "
                        "Pi makes, and its version check only prints a notice",
    },
    "omp": {
        "args": lambda home: [],
        # omp 18.7.0 names a checkout's session folder from its own HOME and
        # no variable moves it, so it runs in the daemon's private HOME, where
        # Hide's reader names the same folder, as hided and omp share one HOME
        # in the product. Its agent folder holds its login database and the
        # operator's model roles (`config.yml`).
        "env": lambda home: {"HOME": str(home)},
        "unset": [],
        "sessions": lambda operator, home: home,
        "known": [],
        "shared": {},
        "roots": [".omp/agent"],
        "untrusted": None,
        "config": ".omp/agent",
        "copies": [[".omp/agent/agent.db", "agent.db"], [".omp/agent/config.yml", "config.yml"]],
        "provenance": "The daemon's private HOME holding a copy of the login database and model roles; a refresh "
                      "stays in the copy.",
        "login": lambda root, status, margin: omp_login_refusal(root / "agent.db", margin),
        "update_check": "left on: omp keeps the switch in config.yml, which this route copies from the account and "
                        "never edits, and its version check only prints a notice",
    },
    "agy": {
        "args": lambda home: [],
        # agy 1.5.18 reads its hooks, folder trust and sessions only under
        # ~/.gemini in its HOME: no variable moves them, and `--settings`
        # takes settings.json keys, not a hooks file (measured 2026-11-28).
        # So it runs in the daemon's private HOME, as omp does, where the kit
        # writes its hooks and Hide's reader reads its sessions, and the
        # operator's own hooks file is never read; agy_home reaches its
        # sign-in from there.
        "env": lambda home: {"HOME": str(home)},
        "unset": [],
        "sessions": lambda operator, home: home,
        "known": [".gemini/config/hooks.json", ".gemini/antigravity-cli/settings.json"],
        "shared": {},
        "roots": [".gemini/config", ".gemini/antigravity-cli/settings.json"],
        "untrusted": None,
        "config": None,
        "copies": [],
        "login": lambda root, status, margin: agy_login_refusal(*status(["models"])),
    },
    "hermes": {
        "args": lambda home: [],
        # Hermes keeps everything of an account in one folder, HERMES_HOME.
        "env": lambda home: {"HERMES_HOME": str(home / ".hermes")},
        "unset": [],
        "sessions": lambda operator, home: home,
        # Nothing of the operator's own Hermes is read, copied or linked.
        "known": [],
        "shared": {},
        "roots": [],
        "untrusted": None,
        "config": ".hermes",
        "copies": [],
        "login": None,
    },
    "opencode": {
        "args": lambda home: [],
        "env": lambda home: {name: str(home / folder) for name, folder in OPENCODE_FOLDERS.items()},
        "unset": ["OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR", "OPENCODE_CONFIG_CONTENT", "OPENCODE_DB"],
        "sessions": lambda operator, home: home,
        # Nothing of the operator's own OpenCode is read, copied or linked.
        "known": [],
        "shared": {},
        "roots": [],
        "untrusted": None,
        "config": ".config/opencode",
        "copies": [],
        "login": None,
    },
    "gjc": {
        "args": lambda home: [],
        # gjc names a checkout's session folder the same in every home, and its
        # agent folder by one variable, so both name the daemon's private HOME.
        "env": lambda home: {"HOME": str(home), "GJC_CODING_AGENT_DIR": str(home / ".gjc/agent"), **GJC_NO_BROKER},
        "unset": ["PI_CODING_AGENT_DIR", "GJC_CONFIG_DIR", "PI_CONFIG_DIR"],
        "sessions": lambda operator, home: home,
        # Nothing of the operator's own gjc is read, copied or linked.
        "known": [],
        "shared": {},
        "roots": [],
        "untrusted": None,
        "config": ".gjc/agent",
        "copies": [],
        "login": None,
    },
}

# The agents no run on a person's machine or on the journey account starts,
# each with why; the fake model lane on CI measures them. Hermes signs in to
# whichever of many model providers its operator chose and keeps that sign-in
# in places the journey does not know, and its program, started for another
# home, rewrites its own launcher for that home (macOS, 1.1.1, 2026-12-26).
# Gajae-Code signs in to any of many providers too, in its `agent.db`.
UNSTARTED = {
    "hermes": "never started outside CI: its sign-in is one of many providers', kept in places the journey does not "
              "know, and a start in another home changes the installed program; CI's fake model lane measures it",
    "opencode": "never started outside CI: its sign-in is one of many providers', kept in the database that holds the "
                "person's conversations; CI's fake model lane measures it",
    "gjc": "never started with a login: its sign-in is one of many providers', in a database the journey does not read; "
           "the fake model measures it",
}

# Hermes's own folder in a home, as its adapter declares it for this system.
HERMES_FOLDER = "/".join(next(home_folder(row) for row in load_contract(Path(__file__).resolve().parents[2])
                              if row["agent_cli"] == "hermes"))

# Telemetry stays off in every measured agent. An agent's own update check is
# not here: its adapter declares that switch (update_policy.py, `update_check`).
QUIET = {"DISABLE_TELEMETRY": "1", "DISABLE_ERROR_REPORTING": "1"}
# The folder under the run's HOME that holds every profile account the
# `profile` cell makes (fake_lane.profile_account). An agent's wrapper keeps
# an account variable a start set only when it names a folder here: a start
# with the built-in default profile names none, and a value the pane carried
# from elsewhere under HOME (the daemon's own XDG folders) would point the
# agent at a configuration the run never wrote.
PROFILE_ROOT = ".journey-profile"


def profile_root(kind):
    """The folder under the run's HOME that holds `kind`'s profile account.
    Hermes's is one of its own profiles: a folder anywhere else is another
    installation to it, whose packages it puts in at the first start (1.2 GB
    and 20 to 35 s on macOS, 1.1.1, 2026-12-27)."""
    return HERMES_FOLDER + "/profiles" if kind == "hermes" else PROFILE_ROOT


def route(kind, home):
    """What the journey adds to an agent of `kind`: arguments and environment."""
    if kind not in ROUTES:
        raise ProtectionError("no_local_route:" + kind)
    entry = ROUTES[kind]
    return {"args": entry["args"](home), "env": entry["env"](home), "unset": list(entry["unset"])}


def update_check(kind, home, update):
    """Turns a signed-in `kind`'s own update check off before it first runs,
    as its adapter declares it (`update`, update_policy.py), and returns the
    variables its starts carry for it and None; or leaves it on and returns
    no variable and why (ROUTES, `update_check`). The pinned Codex 0.163.0
    with its check on stopped every start without a prompt (`resume`, `fork`)
    at its "Update available" question once an earlier start of the run had
    recorded a newer release (the daily real-login run of 2026-11-30)."""
    reason = ROUTES[kind].get("update_check")
    if reason:
        return {}, reason
    if update["kind"] == "config" and not update_policy.config_file(update, home).exists():
        # A file of the run's own that nothing has written yet: Codex's private config.toml,
        # which holds only what the run puts there. An empty JSON file is none.
        path = update_policy.config_file(update, home)
        private_directory(path.parent)
        write_private(path, b"{}" if path.suffix == ".json" else b"")
    return update_policy.apply(update, home), None


def wrapper(directory, executable, operator, state, kind, home, sandbox, path, extra=None, account_vars=()):
    """The program a pane's `claude` or `codex` runs: the agent with the
    operator's HOME, the operator's PATH behind the candidate's `hide`, and
    its route, inside the write sandbox. A spawned pane has the private
    Herdr's environment, whose PATH reaches neither node nor the account's tools.
    An account variable a start with a profile set to an account under `home`'s
    `profile_root` keeps the start's value over the route's (the `profile`
    cell)."""
    private_directory(directory)
    target = directory / Path(executable).name
    # The route goes on every start, the product's own restarts (Wake's
    # `--resume`, Fork's `--fork-session`) included, not only the spawn.
    command = [str(executable), *route(kind, home)["args"]]
    if sandbox:
        command = sandbox.command(command)
    environment = {"HOME": str(operator), "HIDE_STATE_DIR": str(state), "PATH": os.pathsep.join((str(directory), path)),
                   **QUIET, **route(kind, home)["env"], **(extra or {})}
    lines = ["#!/bin/sh"]
    lines.extend(f'hide_kept_{name}="${{{name}-}}"' for name in account_vars)
    lines.extend("unset " + name for name in route(kind, home)["unset"])
    lines.append("export " + " ".join(f"{key}={shlex.quote(value)}" for key, value in environment.items()))
    prefix = shlex.quote(str(home / profile_root(kind)) + "/")
    lines.extend(f'case "$hide_kept_{name}" in {prefix}*) {name}="$hide_kept_{name}"; export {name};; esac'
                 for name in account_vars)
    lines.append("exec " + " ".join(shlex.quote(value) for value in command) + ' "$@"')
    write_private(target, ("\n".join(lines) + "\n").encode())
    target.chmod(0o700)
    return target


def agy_used(home):
    """What an account's own agy keeps in `home` once it has been used, made
    before the candidate's kit first reads it and before agy first runs.

    Its first-run onboarding (a color scheme, then a security notice)
    finished, the status it saves in `cache/onboarding.json`. In a HOME
    without it the onboarding opens over the first prompt and can hold it,
    so the start answers nothing (agy 1.5.18 writes it unfinished in a new
    HOME, and its notice then took a signed-in journey's later input,
    2026-11-28).

    Its settings folder, `~/.gemini/config`, which agy makes on its first
    real run (not on `--version`) and the kit puts Hide's hook and skill in
    only once it is there (`not_created_yet`). Without it the run depended
    on the candidate's own first `agy -p /usage` usage read making it before
    the first-run answer's kit pass: on 2026-12-20 the pass came first, the
    hook stayed absent and the whole run timed out (#4221). agy 1.4.8's first
    run keeps a hooks.json and a skill already in the folder and adds its own
    files beside them (measured 2026-12-20)."""
    agy_used_in(home / ".gemini")


def agy_used_in(account):
    """The same in the folder of one account (`--gemini_dir`)."""
    private_directory(account / "config")
    folder = account / "antigravity-cli/cache"
    private_directory(folder)
    write_private(folder / "onboarding.json", json.dumps({
        "onboardingComplete": True, "consumerOnboardingComplete": True,
        "enterpriseOnboardingComplete": False}).encode())


# What a used Pi keeps in its agent folder's `settings.json` once it has
# started interactively. Pi 1.9.1 plays a one-time intro of its Radius
# service over a new folder's first interactive start: it takes every key
# until it is dismissed, and its Enter starts Radius's sign-in, so a brief
# typed there was lost and the sign-in's method question stood in its place
# (nightly 48745998868). Pi 1.10.0 no longer plays it; earlier Pis ignore the
# key.
PI_STARTED = {"radiusIntroShown": True}


def pi_started(folder):
    """Pi's agent `folder` (PI_CODING_AGENT_DIR) with the settings a used Pi
    keeps (PI_STARTED), made before Pi first runs; a signed-in run's folder
    holds a copy of the login and none of the operator's settings."""
    private_directory(folder)
    write_private(folder / "settings.json", json.dumps(PI_STARTED).encode())


# The settings omp runs with in every journey account, the fake model's and
# a signed-in one. omp's setup wizard asks its new onboarding steps over the
# first prompt of a start, once per setup version, and a release that adds a
# step raises the version (19.0 raised it to 3 with its update question), so
# the wizard is off instead of a version named (`startup.setupWizard`, which
# 18.7.0 reads too) and a release that adds a step still starts on the
# prompt. omp 19 turns composer predictions on by default: after each turn
# it asks the model for the next prompt and draws it as ghost text in the
# empty composer, in a colour a theme may give typed text too, so Hide reads
# it as a draft (docs/delivery/bell-and-composer.md, Reading the composer).
# They are off, so the composer cell measures drafts; 18.7.0 has no such
# setting and ignores the key.
OMP_SET_UP = "startup:\n  setupWizard: false\ncomposer:\n  predictions: false\n"
# The file of the run's own that holds OMP_SET_UP for a signed-in omp.
OMP_SETTINGS = ".omp/journey-settings.yml"


def omp_set_up(home):
    """Writes OMP_SET_UP for a signed-in omp in the daemon `home`, before omp
    first runs, and returns the variable every start carries for it. The
    route copies the account's own `config.yml` for its model roles, and on
    the journey account writes the copy back after the run, so the settings
    go in a file of the run's own that omp reads over it (`PI_CONFIG_FILES`,
    an overlay of `config.yml` keys) and the copy stays the account's. With the
    account's predictions on, omp 19.4.11's guess at the next prompt came
    back after the composer cell erased its draft, which kept the composer
    from reading empty (the daily real-login runs of 2026-12-14,
    with-hide/hide#3967)."""
    path = home / OMP_SETTINGS
    private_directory(path.parent)
    write_private(path, OMP_SET_UP.encode())
    return {"PI_CONFIG_FILES": str(path)}


def agy_home(home, operator):
    """The daemon home a signed-in agy runs in (ROUTES), made before agy
    first runs: what the operator's own used agy keeps (agy_used), and HOME's `Library/Keychains`, where agy finds its sign-in
    (one keychain item), linked to the operator's, so the login stays the
    operator's own item, read and refreshed in place and never copied."""
    agy_used(home)
    keychains = home / KEYCHAINS
    private_directory(keychains.parent)
    keychains.symlink_to(operator / KEYCHAINS, target_is_directory=True)


def disable_hide_ai(home):
    """The candidate's Hide AI switched off in its private home: on, it would
    run the operator's signed-in CLI with the private HOME and spend requests
    outside the agent's budget, or, with the fake model, ask it for labels
    the native titles are judged without (docs/AI_PROVIDERS.md, `enabled`).
    The folder is the system's state folder under that home
    (hide_platform::host::state_dir_under)."""
    state = ("Library/Application Support" if sys.platform == "darwin" else
             "AppData/Local" if os.name == "nt" else ".local/state")
    folder = home / state / "hide"
    private_directory(folder)
    write_private(folder / "ai.json", b'{"enabled": false}\n')


def codex_login_age(auth, now=None):
    """Days since the Codex login was last refreshed, or None when it cannot be read."""
    try:
        refreshed = json.loads(auth.read_text()).get("last_refresh")
        when = datetime.datetime.fromisoformat(refreshed.replace("Z", "+00:00"))
    except (OSError, ValueError, AttributeError, TypeError):
        return None
    now = now or datetime.datetime.now(datetime.timezone.utc)
    return (now - when).total_seconds() / 86400


def claude_login_refusal(code, output):
    """Why Claude cannot be measured from `claude auth status`'s answer, or None."""
    try:
        logged_in = json.loads(output).get("loggedIn") is True
    except (ValueError, AttributeError):
        logged_in = False
    return None if not code and logged_in else "not logged in: run claude auth login yourself; the journey never logs in"


def agy_login_refusal(code, output):
    """Why agy cannot be measured from `agy models`' answer, or None: signed
    in, it prints a line per model, its id and its name split by a tab, and
    runs no model turn (hide-ai's agy probe reads it the same way)."""
    signed_in = not code and any("\t" in line for line in output.splitlines())
    return None if signed_in else "not logged in: start agy yourself and sign in; the journey never logs in"


def expiry_refusal(cli, expiries, margin, now=None):
    """Why an OAuth login copy whose access tokens expire at `expiries` (Unix
    seconds) must not be used by a run that ends within `margin` seconds, or None.
    A `margin` of None is the journey account's, whose copies go back to the
    account after the run (account.py): a refresh inside the run is its own."""
    if margin is None:
        return None
    if not expiries:
        return f"login expiry unreadable; run {cli} once yourself, then rerun"
    left = min(expiries) - (now if now is not None else time.time())
    if left >= margin + REFRESH_LEAD_SECONDS:
        return None
    state = "expired" if left <= 0 else f"near refresh ({left / 3600:.1f} h left, the run needs {margin / 3600:.1f} h)"
    return (f"login {state}: its copy would refresh inside the run and could sign your own {cli} out; "
            f"run {cli} once yourself (sign in again if it asks), then rerun")


def json_expiries(auth, field, scale):
    """The `field` of each entry of a JSON login file, in Unix seconds; None
    when the file is not there."""
    if not auth.is_file():
        return None
    try:
        entries = json.loads(auth.read_text()).values()
        values = [entry[field] for entry in entries if isinstance(entry, dict) and field in entry]
    except (OSError, ValueError, AttributeError):
        return []
    expiries = []
    for value in values:
        try:
            expiries.append(datetime.datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp()
                            if isinstance(value, str) else float(value) / scale)
        except (ValueError, TypeError):
            return []
    return expiries


def grok_login_refusal(auth, margin, now=None):
    """Grok keeps one entry per account, each with an ISO `expires_at`."""
    expiries = json_expiries(auth, "expires_at", 1)
    if expiries is None:
        return "not logged in: run grok login yourself; the journey never logs in"
    return expiry_refusal("grok", expiries, margin, now)


def pi_login_refusal(auth, margin, now=None):
    """Pi keeps one entry per provider; an OAuth one has `expires` in ms."""
    expiries = json_expiries(auth, "expires", 1000)
    if expiries is None:
        return "not logged in: sign in with /login in pi yourself; the journey never logs in"
    return expiry_refusal("pi", expiries, margin, now)


def omp_login_refusal(database, margin, now=None):
    """omp keeps its logins in its agent database (`auth_credentials`): an
    OAuth login whose `expires` is in ms, or a key, which never refreshes.
    `database` is the run's copy, never the operator's original."""
    if not database.is_file():
        return "not logged in: sign in with /login in omp yourself; the journey never logs in"
    try:
        with contextlib.closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as connection:
            rows = connection.execute(
                "SELECT credential_type, data FROM auth_credentials WHERE disabled_cause IS NULL").fetchall()
        logins = [(kind, json.loads(data)) for kind, data in rows]
        expiries = [entry.get("expires") for kind, entry in logins if kind == "oauth"]
    except (sqlite3.Error, ValueError, TypeError, AttributeError):
        return expiry_refusal("omp", [], margin, now)
    if not logins:
        return "not logged in: sign in with /login in omp yourself; the journey never logs in"
    if not expiries:
        return None
    if not all(isinstance(value, (int, float)) and not isinstance(value, bool) for value in expiries):
        return expiry_refusal("omp", [], margin, now)
    return expiry_refusal("omp", [value / 1000 for value in expiries], margin, now)


def codex_login_refusal(auth, now=None, window=True):
    """Why the Codex login copy must not be used, or None; without `window`,
    the journey account's, its refresh age does not matter."""
    if not auth.is_file():
        return "not logged in: run codex login yourself; the journey never logs in"
    if not window:
        return None
    age = codex_login_age(auth, now)
    if age is None:
        return "login refresh time unreadable; run Codex once, then rerun"
    if age > CODEX_LOGIN_DAYS:
        return f"login near refresh ({age:.1f} days old); run Codex once, then rerun"
    return None


def trust_codex(config, repository):
    """One trust entry for the disposable repository in the private Codex config.

    Codex reads a linked worktree under its main repository's trust, so the
    worktrees the spawns make start at the composer. The resolved path is the
    one Codex compares (/private/... on macOS, in lower case on Windows,
    where Codex compares folders without case; docs/agent-hooks.md).
    """
    text = config.read_text() if config.is_file() else ""
    path = str(repository.resolve())
    entry = f'\n[projects.{json.dumps(path.lower() if WINDOWS else path)}]\ntrust_level = "trusted"\n'
    if entry in text:
        return
    replacement = config.with_name(config.name + ".journey")
    replacement.unlink(missing_ok=True)
    write_private(replacement, (text + entry).encode())
    replacement.replace(config)


def trust_grok(trusted, repository):
    """One trust entry for the measured repository in the private Grok
    folder trust (`trusted_folders.toml`), the form Grok 1.0.52 writes when
    the operator trusts a folder: the operator's own Grok trusts the
    measured repository the same way."""
    text = trusted.read_text() if trusted.is_file() else ""
    key = json.dumps(str(repository.resolve()))
    if f"[folders.{key}]" in text:
        return
    entry = f"\n[folders.{key}]\ntrusted = true\ndecided_at = {int(time.time())}\n"
    replacement = trusted.with_name(trusted.name + ".journey")
    replacement.unlink(missing_ok=True)
    write_private(replacement, (text + entry).encode())
    replacement.replace(trusted)


def claude_config(home, repository):
    """Claude's global config in its private folder, written before its first
    run: onboarding finished and the measured repository trusted, as the
    operator's own Claude trusts a project they work in. It is `.config.json`,
    the file Claude Code and Hide both take while it holds anything
    (hide-agent-hooks runtime.rs, `trust_path`), so the trust Hide records for
    each worktree it spawns into is the trust Claude reads."""
    folder = home / ".claude"
    private_directory(folder)
    write_private(folder / ".config.json", json.dumps({
        "hasCompletedOnboarding": True,
        "projects": {str(repository.resolve()): {"hasTrustDialogAccepted": True}}}).encode())


# The trust each agent's own file holds for the measured repository, written
# in the run's private folder of that agent in either mode (PRD D-25).
TRUST = {"codex": (".codex/config.toml", trust_codex), "grok": (".grok/trusted_folders.toml", trust_grok)}


def allow_one_shot_references(sandbox, runtime):
    """Let a `hide` command inside the sandbox read the one-shot credential the
    candidate daemon writes for it.

    A spawned agent's pane holds no persistent reference, so each `hide` it
    runs bootstraps a one-shot
    reference that the daemon writes as `<nonce>.json` under the private
    state and the command then reads. The bell check's profile hides the
    whole run, so without this every such command answers credential_expired.
    The rule opens those reference files of this run's own candidate and
    nothing else of its state; the operator's daemon stays denied.
    """
    folder = (runtime.state / "pane-capabilities").resolve()
    # The profile's regular expressions take a backslash before a
    # metacharacter and no other escape and no counted repetition.
    escaped = "".join("\\" + char if char in ".^$*+?()[]{}|\\" else char for char in str(folder))
    pattern = "^" + escaped + "/" + "[0-9a-f]" * 32 + "[.]json$"
    sandbox.rules.append(f"(allow file-read* (regex {json.dumps(pattern)}))")
    replacement = sandbox.profile.with_suffix(".next")
    write_private(replacement, ("\n".join(sandbox.rules) + "\n").encode())
    replacement.replace(sandbox.profile)


def operator_trust(operator, run):
    """The folder trust the operator's own agent files hold for a path of this
    run, by file and key (PRD B14): the candidate records trust for each
    worktree it spawns into, and must record Codex's only in the private
    CODEX_HOME the agent reads. A file that is there and cannot be read is a
    failure, never an empty answer."""
    run = run.resolve()

    def ours(key):
        try:
            return Path(key).resolve().is_relative_to(run)
        except (OSError, ValueError):
            return False
    found = {}
    codex = operator / ".codex/config.toml"
    if codex.is_file():
        try:
            projects = tomllib.loads(codex.read_text()).get("projects", {})
        except (OSError, ValueError) as error:
            raise ProtectionError(f"operator_codex_config_unreadable: {error}", path=codex) from error
        found[str(codex)] = [f"projects.{json.dumps(key)}" for key in projects if ours(key)]
    claude = operator / ".claude.json"
    if claude.is_file():
        try:
            projects = json.loads(claude.read_text()).get("projects", {})
        except (OSError, ValueError) as error:
            raise ProtectionError(f"operator_claude_json_unreadable: {error}", path=claude) from error
        found[str(claude)] = [f"projects.{json.dumps(key)}.hasTrustDialogAccepted" for key, entry in projects.items()
                              if ours(key) and isinstance(entry, dict) and "hasTrustDialogAccepted" in entry]
    return found


def claude_session_folders(operator, run):
    """The folders Claude keeps in the operator's ~/.claude/projects for a
    path of this run, by exact path: Claude names each after its working
    folder with every character but a letter or digit as `-`, and an agent
    works in the run's probe."""
    projects = operator / ".claude/projects"
    if not projects.is_dir():
        return []
    prefixes = {re.sub(r"[^A-Za-z0-9]", "-", str(path)) for path in (run.absolute(), run.resolve())}
    return sorted(str(entry) for entry in projects.iterdir()
                  if any(entry.name == prefix or entry.name.startswith(prefix + "-probe-") for prefix in prefixes))
