"""The keyless lane (`--fake-model`): each real CLI, with Hide's real kit,
pointed at the journey's fake model (fake_model.py) instead of a provider
(PRD agent-journey-check D-46, as the lead's 2026-10-18 decision changes it).

This table is the lane's only per-agent CLI knowledge: the environment and
the files under the run's daemon home that send the CLI's model requests to
`url`, in either mode. CI and guarded local fake runs use that private HOME;
real local logins keep the operator's HOME. No login is supplied to a fake agent.
"""

import json
import socket
from pathlib import Path

from agent_live_check.protection import private_directory, write_private

from . import ci, update_policy
from .local import HERMES_FOLDER, OMP_SET_UP, OPENCODE_FOLDERS, PI_STARTED, PROFILE_ROOT, profile_root
from .fake_model import MODEL

# Not a secret: the fake model takes any key, and a CLI needs one to start.
KEY = "journey-fake-key-0000000000000000"
PROVIDER = "journey"

# What a fake model's answer cannot show, said in its report.
LIMITS = [
    "The model is the journey's fake (scripts/agent_journey/fake_model.py): it answers each turn with the token "
    "the turn carries and never calls a tool, so it proves the CLI, Hide's kit and Herdr's integration, never a "
    "provider, its login or its quota.",
    "Usage is the fake's estimate in the provider's shape; a CLI's own accounting of a real answer is not seen.",
]

# Update policies come from the Rust adapters (update_policy.py). Telemetry
# stays off, and requests to the fake skip any proxy the runner has. Claude
# Code's CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC is not set: 2.1.332 (not
# 2.1.302) also turns off the session title Claude asks its model for, which
# the `title` cell measures and an operator's Claude, without it, writes;
# local.QUIET keeps Claude's telemetry and error reports off.
QUIET = {"NO_PROXY": "127.0.0.1,localhost", "no_proxy": "127.0.0.1,localhost",
         "PI_TELEMETRY": "0",
         "GROK_TELEMETRY_ENABLED": "0"}


def claude_config(root, key=KEY):
    """Claude's global config: onboarding done, the fake key accepted, and the
    measured repository trusted; the never-trusted repository is left out."""
    return {"hasCompletedOnboarding": True,
            "customApiKeyResponses": {"approved": [key[-20:]], "rejected": []},
            "projects": {ci.claude_project(root): {"hasTrustDialogAccepted": True}}}


def claude(home, url, root, local, key=KEY):
    """Claude Code takes the base URL and key from its environment. Locally its
    configuration folder is the daemon home's `.claude`, whose `.config.json`
    is the global config Claude reads there and the file Hide records its
    folder trust in (hide-agent-hooks runtime.rs, `trust_path`); in CI mode
    it is `~/.claude.json` of the disposable HOME, as a new machine's."""
    if local:
        claude_files(home / ".claude", root, key)
    else:
        private_directory(home)
        write_private(home / ".claude.json", json.dumps(claude_config(root, key)).encode())
    env = {"ANTHROPIC_BASE_URL": url, "ANTHROPIC_API_KEY": key}
    if local:
        env["CLAUDE_CONFIG_DIR"] = str(home / ".claude")
    return env


def claude_files(folder, root, key=KEY):
    """Claude's global config in the account `folder` (CLAUDE_CONFIG_DIR)."""
    private_directory(folder)
    write_private(folder / ".config.json", json.dumps(claude_config(root, key)).encode())


def codex(home, url, root, local, key=KEY):
    """Codex 0.163 reads no base URL from its environment: a provider of its
    own in CODEX_HOME's config.toml, whose key it reads from `env_key`."""
    del root, local
    codex_files(home / ".codex", url)
    return {"JOURNEY_FAKE_KEY": key}


def codex_files(folder, url):
    """The fake provider in the account `folder` (CODEX_HOME)."""
    private_directory(folder)
    write_private(folder / "config.toml", (f'model = "{MODEL}"\nmodel_provider = "{PROVIDER}"\n'
                           f'[model_providers.{PROVIDER}]\nname = "{PROVIDER}"\nbase_url = "{url}/v1"\n'
                           f'wire_api = "responses"\nenv_key = "JOURNEY_FAKE_KEY"\n').encode())


def grok(home, url, root, local, key=KEY):
    """Grok 1.0.52's custom model in GROK_HOME's config.toml
    (~/.grok/docs/user-guide/11-custom-models.md), its default."""
    del root, local
    grok_files(home / ".grok", url)
    return {"JOURNEY_FAKE_KEY": key}


def grok_files(folder, url):
    """The fake model in the account `folder` (GROK_HOME)."""
    private_directory(folder)
    write_private(folder / "config.toml", (f'[models]\ndefault = "{PROVIDER}"\n[model.{PROVIDER}]\nmodel = "{MODEL}"\n'
                           f'base_url = "{url}/v1"\nenv_key = "JOURNEY_FAKE_KEY"\napi_backend = "chat_completions"\n'
                           f'name = "Journey"\ncontext_window = 128000\n').encode())


def pi(home, url, root, local, key=KEY):
    """Pi 1.0.4's custom provider (`models.json`) and default model
    (`settings.json`) in its agent folder, whose settings are a used Pi's
    (local.PI_STARTED)."""
    del root, local
    pi_files(home / ".pi/agent", url)
    return {"JOURNEY_FAKE_KEY": key}


def pi_files(folder, url):
    """The fake provider and default model in the account `folder`
    (PI_CODING_AGENT_DIR)."""
    private_directory(folder)
    write_private(folder / "models.json", json.dumps({"providers": {PROVIDER: {
        "baseUrl": f"{url}/v1", "api": "openai-completions", "apiKey": "${JOURNEY_FAKE_KEY}",
        "models": [{"id": MODEL, "name": "Journey"}]}}}).encode())
    write_private(folder / "settings.json",
                  json.dumps({**PI_STARTED, "defaultProvider": PROVIDER, "defaultModel": MODEL}).encode())


def omp(home, url, root, local, key=KEY):
    """omp 18.7.0's custom provider (`models.yml`) and default model role
    (`config.yml`) in its agent folder; its key is read from the variable
    `apiKey` names. The model says it does not reason: omp 19 otherwise
    probes an undeclared model's thinking controls with eleven requests of
    its own at an account's first start, past the agent's request budget."""
    del root, local
    omp_files(home / ".omp/agent", url)
    return {"JOURNEY_FAKE_KEY": key}


def omp_files(folder, url):
    """The fake provider and default model role in omp's agent `folder`."""
    private_directory(folder)
    write_private(folder / "models.yml", (f"providers:\n  {PROVIDER}:\n    baseUrl: {url}/v1\n"
                                          f"    apiKey: JOURNEY_FAKE_KEY\n    api: openai-completions\n"
                                          f"    models:\n      - id: {MODEL}\n        name: Journey\n"
                                          f"        reasoning: false\n").encode())
    write_private(folder / "config.yml", (OMP_SET_UP + f"modelRoles:\n  default: {PROVIDER}/{MODEL}\n").encode())


def gjc(home, url, root, local, key=KEY):
    """gjc 0.24.1's custom provider (`models.yml`) and default model role
    (`config.yml`) in its agent folder, the files omp has; its key is read
    from the variable `apiKey` names."""
    del root, local
    gjc_files(home / ".gjc/agent", url)
    return {"JOURNEY_FAKE_KEY": key}


# What a used gjc keeps: its language, its onboarding answered, and no offer to
# import another agent's sign-in, for which its first start in an account
# otherwise looks in the files of Claude Code, Codex and Kiro and, on macOS, in
# the keychain. Its background broker ends a minute after its last pane, the
# least it takes, rather than two.
GJC_SET_UP = "ui:\n  language: en\nsdk:\n  brokerAbandonedGraceMs: 60000\n"


def gjc_files(folder, url):
    """The fake provider, the default model role and a used gjc's answers in
    gjc's agent `folder` (GJC_CODING_AGENT_DIR)."""
    private_directory(folder)
    private_directory(folder / "onboarding")
    write_private(folder / "onboarding/frictionless.json", b'{"version":1,"decision":"skipped"}\n')
    write_private(folder / "credential-auto-import-state.json", b'{"initialImportResolution":"declined"}\n')
    write_private(folder / "models.yml", (f"providers:\n  {PROVIDER}:\n    baseUrl: {url}/v1\n"
                                          f"    apiKey: JOURNEY_FAKE_KEY\n    api: openai-completions\n"
                                          f"    models:\n      - id: {MODEL}\n        name: Journey\n"
                                          f"        reasoning: false\n").encode())
    write_private(folder / "config.yml", (GJC_SET_UP + f"modelRoles:\n  default: {PROVIDER}/{MODEL}\n").encode())


def agy(home, url, root, local, key=KEY):
    """agy 1.4.0 signs in with GEMINI_API_KEY once its settings name the
    Gemini provider (ci.py); its base URL variable is the Gemini SDK's."""
    del root, local
    ci.agy_set_up(home)
    return {"GEMINI_API_KEY": key, "GOOGLE_GEMINI_BASE_URL": url}


def hermes(home, url, root, local, key=KEY):
    """Hermes's custom provider in its settings file: its background process
    makes the model requests, and takes no variable of a pane."""
    del root, local
    hermes_files(home / HERMES_FOLDER, url, key)
    return {}


# What no Hermes a check starts does: tell its maker anything, update the
# plugins beside it by itself once a day, or fetch the plugins its maker gives
# every new home, by a program of its own that outlives the gateway and writes
# into the home while a check removes it (2026-12-28).
HERMES_QUIET = {
    "telemetry": {"shared_metrics": {"enabled": False, "send": False, "offer_version": 2}},
    "plugins": {"auto_apply": False, "auto_update_check_hours": 0},
    "security": {"allow_lazy_installs": False},
}


def hermes_settings(folder, settings):
    """Writes the settings file of the account `folder` (HERMES_HOME). Each
    section stands on lines of its own, as Hermes writes them: Hide adds its
    plugin's name to `plugins` by line and leaves a section on one line for
    the person to edit. JSON is YAML."""
    private_directory(folder)
    write_private(folder / "config.yaml", "".join(
        f"{section}:\n" + "".join(f"  {name}: {json.dumps(value)}\n" for name, value in values.items())
        for section, values in settings.items()).encode())


def hermes_quiet(home):
    """The settings a Hermes put into the empty `home` stands on before it
    first runs there: its installer keeps a file that is there already, and a
    Hermes with none asks GitHub for a newer one at its first command."""
    hermes_settings(home / HERMES_FOLDER, HERMES_QUIET)
    update_policy.apply(fake_home("hermes")["auto_update"], home)


def hermes_files(folder, url, key=KEY):
    """The fake model and a used Hermes's answers in the account `folder`
    (HERMES_HOME). What it asks before its chat is answered as declining does:
    nothing is shared with its maker and no session is deleted. The tools that
    reach the internet by themselves are off, a dangerous command asks the
    person rather than the model, and it reviews no turn on its own, which
    would be a request of no cell's."""
    hermes_settings(folder, {
        **HERMES_QUIET,
        "model": {"provider": "custom", "base_url": f"{url}/v1", "api_key": key, "default": MODEL,
                  "context_length": 200000},
        "sessions": {"auto_prune": False},
        "approvals": {"mode": "manual"},
        "agent": {"disabled_toolsets": ["tts", "web", "x_search", "image_gen", "video_gen", "browser", "browser-use",
                                        "browser-cdp", "connections", "catalog", "discord", "discord_admin", "a2a",
                                        "computer_use"]},
        "memory": {"nudge_interval": 0},
        "skills": {"creation_nudge_interval": 0},
    })


# The model the journey asks an OpenCode for by its name, beside the fake
# model its settings name: OpenCode takes none on its command line, so every
# start of its cells proves that the one Hide hands to the plugin reaches the
# first request (cells.model_verdict).
PICKED = MODEL + "-picked"
# What opens a new conversation in the pane of an agent that could send its
# start's prompt once more there (Journey.sent_once).
NEW_CONVERSATION = {"opencode": "/new"}


def opencode(home, url, root, local, key=KEY):
    """OpenCode 2's custom provider in its settings file, the only one its
    policy lets it use, so nothing it does can reach a hosted model. Its server
    has the variables of the terminal that started it, the key's among them."""
    del root, local
    opencode_files(home / ".config/opencode", url)
    return {"JOURNEY_FAKE_KEY": key, "OPENCODE_DISABLE_MODELS_FETCH": "1", "OPENCODE_DISABLE_FREE_MODELS": "1",
            "OPENCODE_DISABLE_LSP_DOWNLOAD": "1"}


def opencode_files(folder, url):
    """The fake provider in OpenCode's configuration `folder`, and a free port
    for the account's server: two accounts at once cannot both have the one it
    takes by itself (2.6.7)."""
    private_directory(folder)
    write_private(folder / "opencode.json", json.dumps({
        "model": f"{PROVIDER}/{MODEL}", "share": "disabled",
        "policies": [{"action": "provider.use", "resource": "*", "effect": "deny"},
                     {"action": "provider.use", "resource": PROVIDER, "effect": "allow"}],
        "providers": {PROVIDER: {"name": "Journey", "env": ["JOURNEY_FAKE_KEY"],
                                 "package": "@opencode/ai/providers/openai-compatible",
                                 "settings": {"baseURL": f"{url}/v1"},
                                 "models": {MODEL: {"name": "Journey"}, PICKED: {"name": "Journey picked"}}}},
    }).encode())
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    write_private(folder / "service.json", json.dumps({"port": port}).encode())


# What an agent runs once in a new home before its first start there, and what
# ends the process it leaves in the background when its cells are done. Hermes
# puts its packages in a home at the first command there that needs them, and a
# pane opened meanwhile ends at its shell; and one process of its own runs every
# conversation of a home, under no pane (on macOS a launchd job). OpenCode has a
# server for each account, which outlives every terminal.
FIRST_RUN = {"hermes": ["plugins", "list"]}
LAST_RUN = {"hermes": ["gateway", "stop", "--yes"], "opencode": ["service", "stop"]}
# The variables that put such a command in the account whose folder is given.
LAST_RUN_ACCOUNT = {
    "hermes": lambda folder: {"HERMES_HOME": folder},
    "opencode": lambda folder: {name: str(Path(folder) / name.split("_")[1].lower()) for name in OPENCODE_FOLDERS},
}
# The model a kind's cells start it with (`hide agent spawn --model`).
MODELS = {"opencode": f"{PROVIDER}/{PICKED}"}


# The account a profile of each agent runs in for the `profile` cell, under
# the run's HOME: a folder its account variable names, or omp's profile name
# with the agent folder omp keeps for it (hide-agent-adapter/agents/*.toml,
# `[account]`), and the files that point the agent at the fake model there.
# An agent whose update check is a setting in a file (`auto_update` of kind
# `config` in contracts/agent-journey.json) gets it in that account's own
# file too: Codex's update notice in a profile account otherwise stood in
# front of its resume (run 42586901056).
PROFILE_NAME = "journey"
PROFILE_ACCOUNTS = {
    "claude": (PROFILE_ROOT + "/claude", lambda folder, url, root, key: claude_files(folder, root, key)),
    "codex": (PROFILE_ROOT + "/codex", lambda folder, url, root, key: codex_files(folder, url)),
    "grok": (PROFILE_ROOT + "/grok", lambda folder, url, root, key: grok_files(folder, url)),
    "pi": (PROFILE_ROOT + "/pi", lambda folder, url, root, key: pi_files(folder, url)),
    # Its key and address are variables of every start's.
    "agy": (PROFILE_ROOT + "/agy", lambda folder, url, root, key: ci.agy_files(folder)),
    "hermes": (profile_root("hermes") + "/journey", lambda folder, url, root, key: hermes_files(folder, url, key)),
    "opencode": (PROFILE_ROOT + "/opencode", lambda folder, url, root, key: opencode_files(folder / "config/opencode", url)),
    "gjc": (PROFILE_ROOT + "/gjc", lambda folder, url, root, key: gjc_files(folder, url)),
}
# The file of a profile's account that holds what `auto_update`'s `path`
# names in the default account, relative to the folder the account names.
PROFILE_UPDATE_FILES = {
    "codex": "config.toml",
    "omp": "config.yml",
    "hermes": "config.yaml",
    "opencode": "config/opencode/opencode.json",
    "gjc": "config.yml",
}


def profile_update(kind, home, folder):
    """Turns off `kind`'s update check in its profile account `folder`, when
    its declaration keeps that switch in a file."""
    declaration = fake_home(kind)
    if declaration.get("auto_update", {}).get("kind") == "config":
        update_policy.apply(declaration["auto_update"], home, folder / PROFILE_UPDATE_FILES[kind])


def profile_account(kind, home, url, root, key=KEY):
    """Writes the files that point `kind` at the fake model at `url` in the
    account its journey profile runs in, and answers that account: the
    profile file's `account`, the reader's spelling of it, and the folder its
    sessions lie under."""
    if kind == "omp":
        folder = home / ".omp/profiles" / PROFILE_NAME / "agent"
        omp_files(folder, url)
        profile_update(kind, home, folder)
        return {"account": {"name": PROFILE_NAME}, "reader": "name:" + PROFILE_NAME, "folder": str(folder)}
    relative, write = PROFILE_ACCOUNTS[kind]
    folder = home / relative
    write(folder, url, root, key)
    profile_update(kind, home, folder)
    return {"account": {"folder": str(folder)}, "reader": "folder:" + str(folder), "folder": str(folder)}


PROVIDERS = {"claude": claude, "codex": codex, "grok": grok, "pi": pi, "omp": omp, "agy": agy, "hermes": hermes,
             "opencode": opencode, "gjc": gjc}


def fake_home(kind):
    """`kind`'s fake-home declaration in contracts/agent-journey.json."""
    rows = json.loads((Path(__file__).resolve().parents[2] / "contracts/agent-journey.json").read_text())
    return next(row.get("fake_home", {}) for row in rows if row["agent_cli"] == kind)


def configure(kind, home, url, root, local, key=KEY):
    """Writes the files that point `kind` at the fake model at `url` and
    returns the environment it runs with."""
    env = {**QUIET, **PROVIDERS[kind](home, url, root, local, key)}
    declaration = fake_home(kind)
    if declaration.get("auto_update"):
        # After the provider's files, which a key in one of them goes into.
        env.update(update_policy.apply(declaration["auto_update"], home))
    return env


def requests(log):
    """The model requests the fake answered, from its log: what a provider
    would have been asked, a models listing or a token count left out."""
    if not log.is_file():
        return 0
    return sum(1 for line in log.read_text().splitlines() if json.loads(line).get("generation"))
