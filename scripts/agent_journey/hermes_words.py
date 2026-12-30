"""What Hide's Hermes plugin leans on in an installed Hermes, asked of that
Hermes itself: each hook it registers with the arguments it reads, what it
asks of its context, the names no plugin is promised (`psutil`,
`read_breadcrumb` and the gateway's lock file), and every tool
of Hermes's own, which the guards judge or a person decided not to
(`hide-agent-hooks/src/guardrails/payload.rs`); one of a plugin Hermes
installs beside itself is another program's, which no guard judges. A renamed hook, argument or
tool breaks no turn of Hermes's and no test of Hide's own: the plugin would
only be told less, or a new tool would write past the guards.

`scripts/install-agent-clis.py` runs it for every Hermes it installs, the
pinned one of each pull request and the newest one of the nightly's agent
canary, and fails the install with what moved. What a hook does and that
`HERMES_SESSION_ID` follows a chat to its fork are the agent journey's cells.

Run by Hermes's own Python in its checkout, this file prints what is there.
"""

import ast
import json
import os
from pathlib import Path
import re
import subprocess

CHECKOUT = Path(__file__).resolve().parents[2]
GUARDS = CHECKOUT / "hide-agent-hooks/src/guardrails/payload.rs"
# Each hook the plugin registers and the arguments it reads there, but the ones
# a call may leave out (`error` and `streaming`, of an auxiliary call alone).
HOOKS = {
    "on_session_open": {"session_id", "platform"},
    "pre_llm_call": {"session_id", "platform", "user_message", "conversation_history", "parent_session_id"},
    "pre_tool_call": {"tool_name", "args", "session_id"},
    "transform_tool_result": {"session_id", "result"},
    "pre_api_request": {"session_id", "api_request_id", "request_messages"},
    "post_api_request": {"session_id", "api_request_id", "started_at", "ended_at", "model", "provider", "usage"},
    "api_request_error": {"session_id", "error"},
    "post_auxiliary_call": {"session_id", "api_request_id", "started_at", "ended_at", "model", "provider", "usage",
                            "error", "streaming"},
    "subagent_start": {"parent_session_id", "child_session_id", "child_role", "child_goal"},
    "subagent_stop": {"child_session_id"},
    "on_session_end": {"session_id", "platform", "interrupted", "failed", "failure_class"},
}


# What the plugin asks of the context `register` is handed.
CONTEXT = ("register_hook", "register_session_env", "session_cwd", "in_delegated_child", "fork_origin")
# The file in an account's folder that names its running gateway's process.
GATEWAY_LOCK = "gateway.lock"


def fired(sources):
    """The arguments each hook is fired with, from the calls that name it.
    Hermes builds three of them elsewhere: an auxiliary call's, whose shape its
    own `hermes hooks test` keeps, the ids of a tool's result, and why a turn
    that failed did."""
    found = {}
    for path, text in sources:
        if not any(name in text for name in HOOKS):
            continue
        for node in ast.walk(ast.parse(text, path)):
            if not (isinstance(node, ast.Call) and node.args and isinstance(node.args[0], ast.Constant)):
                continue
            called = node.func.attr if isinstance(node.func, ast.Attribute) else getattr(node.func, "id", "")
            if node.args[0].value in HOOKS and "invoke" in called:
                words = {word.arg for word in node.keywords if word.arg}
                found.setdefault(node.args[0].value, set()).update(words)
    return found


def there():
    """What the Hermes this runs in has."""
    root = Path.cwd()
    aside = {"tests", "node_modules", "skills", "optional-skills", "apps", "evals", "contributors"}
    files = [path for path in root.rglob("*.py") if not aside & set(path.relative_to(root).parts)]
    hooks = fired((str(path), path.read_text(encoding="utf-8", errors="replace")) for path in files)
    from agent.turn_observer_lifecycle import turn_failure_fields
    from hermes_cli.hooks import _DEFAULT_PAYLOADS
    from hermes_cli.plugins import PluginContext, VALID_HOOKS
    from tools.context import CallIds
    import tools.schemas  # noqa: F401  loads the tools
    from tools.registry import registry
    hooks.setdefault("post_auxiliary_call", set()).update(_DEFAULT_PAYLOADS["post_auxiliary_call"])
    hooks.setdefault("transform_tool_result", set()).update(CallIds().hook_kwargs())
    hooks.setdefault("on_session_end", set()).update(turn_failure_fields(None, interrupted=False))
    missing = []
    try:
        import psutil
        psutil.Process().create_time()
    except Exception as error:
        missing.append(f"psutil: {error}")
    try:
        from hermes_cli.terminal_breadcrumbs import read_breadcrumb
        read_breadcrumb()
    except Exception as error:
        missing.append(f"read_breadcrumb: {error}")
    missing.extend(f"the plugin's context has no {name}" for name in CONTEXT if not hasattr(PluginContext, name))
    from gateway import status
    if getattr(status, "_GATEWAY_LOCK_FILENAME", None) != GATEWAY_LOCK:
        missing.append(f"the gateway's lock is no longer {GATEWAY_LOCK}")
    return {"hooks": {name: sorted(words) for name, words in hooks.items() if name in VALID_HOOKS},
            "tools": sorted(entry.name for entry in registry.get_all_entries() if own(entry.handler, root)),
            "missing": missing}


def own(handler, root):
    """Whether Hermes's checkout holds a tool's code; one that names no file
    of its own is taken for Hermes's."""
    code = getattr(handler, "__code__", None)
    return code is None or Path(code.co_filename).resolve().is_relative_to(root.resolve())


def decided(text):
    """Every tool the guards judge, for any agent, and the ones of Hermes's
    they do not on purpose."""
    lists = re.findall(r"const (?:\w+_TOOLS|HERMES_UNJUDGED): \[&str; \d+\] = \[(.*?)\];", text, re.S)
    return {name for body in lists for name in re.findall(r'"([^"]+)"', body)}


def moved(found, text):
    """What of `found` (`there`) Hide does not fit, in words."""
    lines = list(found["missing"])
    for hook, words in HOOKS.items():
        if hook not in found["hooks"]:
            lines.append(f"the hook {hook} is gone")
        elif lacking := sorted(words - set(found["hooks"][hook])):
            lines.append(f"the hook {hook} no longer gives {', '.join(lacking)}")
    if new := sorted(set(found["tools"]) - decided(text)):
        lines.append(f"tools neither judged nor in HERMES_UNJUDGED ({GUARDS.name}): {', '.join(new)}")
    return lines


def python_of(folder):
    """The Python Hermes runs on, of the account folder its installer filled:
    the newest environment, since an update leaves the one before it."""
    name = "Scripts/python.exe" if os.name == "nt" else "bin/python"
    found = sorted(folder.glob(f"installs/*/environments/*/venv/{name}"), key=lambda path: path.lstat().st_mtime)
    if not found:
        raise SystemExit(f"hermes: no Python of its own below {folder}")
    return found[-1]


def check(folder, env):
    """What moved in the Hermes installed in `folder`; nothing when it fits."""
    env = {**env, "HERMES_HOME": str(folder), "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"}
    asked = subprocess.run([str(python_of(folder)), str(Path(__file__).resolve())], cwd=folder / "hermes-agent",
                           env={**env, "PYTHONPATH": str(folder / "hermes-agent")}, capture_output=True, text=True,
                           encoding="utf-8", errors="replace", timeout=300, stdin=subprocess.DEVNULL)
    lines = asked.stdout.strip().splitlines()
    if asked.returncode or not lines:
        return [f"its own Python could not be asked: {asked.stderr.strip()[-600:]}"]
    return moved(json.loads(lines[-1]), GUARDS.read_text(encoding="utf-8"))


if __name__ == "__main__":
    print(json.dumps(there()))
