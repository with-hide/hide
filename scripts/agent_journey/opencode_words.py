"""What Hide's OpenCode plugin leans on in an installed OpenCode, asked of that
OpenCode itself: every tool it has for a model or for `execute`, which the
guards judge or a person decided not to
(`hide-agent-hooks/src/guardrails/payload.rs`), and the names of the hooks, the
events and the terminal's own data the two halves read. A renamed hook or a new
tool breaks no turn of OpenCode's and no test of Hide's own: the plugin would
only be told less, or the tool would write past the guards.

`scripts/install-agent-clis.py` runs it for every OpenCode it installs, and
fails the install with what moved.

The tools are listed by a plugin of this check's own, loaded by a server of its
own in a home of its own; no model is asked and no account is read.
"""

import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

CHECKOUT = Path(__file__).resolve().parents[2]
GUARDS = CHECKOUT / "hide-agent-hooks/src/guardrails/payload.rs"
# What the halves name of OpenCode's, as its program carries it: the server's
# hooks and events, then what the terminal says of itself.
NAMES = (
    "execute.before", "execute.after", "create.before", "session.created", "session.inbox.delivered",
    "session.tool.success", "session.execution.started", "session.execution.succeeded", "session.execution.failed",
    "session.execution.interrupted", "session.compaction.ended", "session.revert.committed", "server.connected",
    "currentFocusedRenderable", "plainText", "codemode",
)
# How long a slow runner's server may take to load a folder's plugins.
LOADED_WITHIN = 60
# Lists the tools of the server it runs in, once every plugin of OpenCode's own
# has added its.
PLUGIN = """import { renameSync, writeFileSync } from "node:fs";
const OUT = %s;
export default {
  id: "hide.words",
  setup: async (ctx) => {
    const tools = (await ctx.tool.list()).map((tool) => tool.id);
    writeFileSync(`${OUT}.part`, JSON.stringify({ tools: tools.sort(), version: ctx.app.version }));
    renameSync(`${OUT}.part`, OUT);
  },
};
"""


def decided(text):
    """Every tool the guards judge, for any agent, and the ones of OpenCode's
    they do not on purpose."""
    lists = re.findall(r"const (?:\w+_TOOLS|OPENCODE_UNJUDGED): \[&str; \d+\] =\s*\[(.*?)\];", text, re.S)
    return {name for body in lists for name in re.findall(r'"([^"]+)"', body)}


def moved(tools, carried, text):
    """What of an OpenCode with `tools`, whose program carries the names
    `carried`, Hide does not fit, in words."""
    lines = [f"its program no longer names {name}" for name in NAMES if name not in carried]
    if not tools:
        lines.append("it listed no tool")
    if new := sorted(set(tools) - decided(text)):
        lines.append(f"tools neither judged nor in OPENCODE_UNJUDGED ({GUARDS.name}): {', '.join(new)}")
    return lines


def carried_by(program):
    """The names of `NAMES` the program holds; it carries its own source."""
    held = Path(program).resolve().read_bytes()
    return {name for name in NAMES if name.encode() in held}


def home_env(home, env):
    """`env` in a home of this check's own, with nothing that asks a network."""
    folders = {name: str(home / below) for name, below in
               (("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"),
                ("XDG_STATE_HOME", ".local/state"), ("XDG_CACHE_HOME", ".cache"))}
    return {**env, **folders, "HOME": str(home), "USERPROFILE": str(home), "DO_NOT_TRACK": "1",
            "OPENCODE_DISABLE_AUTOUPDATE": "1", "OPENCODE_DISABLE_MODELS_FETCH": "1",
            "OPENCODE_DISABLE_FREE_MODELS": "1", "OPENCODE_DISABLE_LSP_DOWNLOAD": "1",
            "OPENCODE_PTY_SOCKET_DIR": str(home / "pty")}


def listed(program, env):
    """The tools OpenCode lists for a plugin, or why it did not."""
    with tempfile.TemporaryDirectory(prefix="oc", ignore_cleanup_errors=True) as folder:
        home = Path(folder).resolve()
        out, project = home / "tools.json", home / "project"
        plugin = home / ".config/opencode/plugins/words/server.js"
        plugin.parent.mkdir(parents=True)
        project.mkdir()
        plugin.write_text(PLUGIN % json.dumps(str(out)), encoding="utf-8")
        env = home_env(home, env)

        def run(*words):
            return subprocess.run([str(program), *words], cwd=project, env=env, capture_output=True, text=True,
                                  encoding="utf-8", errors="replace", timeout=180, stdin=subprocess.DEVNULL)
        try:
            # Any call that names a folder starts the server and that folder's plugins.
            asked = run("api", "GET", f"/api/agent?location[directory]={project}")
            # It answers before the folder's plugins are up.
            until = time.monotonic() + LOADED_WITHIN
            while not out.is_file() and time.monotonic() < until:
                time.sleep(0.1)
            if not out.is_file():
                return None, (asked.stderr or asked.stdout).strip()[-600:]
            return json.loads(out.read_text(encoding="utf-8"))["tools"], ""
        finally:
            run("service", "stop")


def check(program, env=None):
    """What moved in the OpenCode at `program`; nothing when it fits."""
    tools, why = listed(program, dict(os.environ if env is None else env))
    if tools is None:
        return [f"its server listed no tools for a plugin: {why}"]
    return moved(tools, carried_by(program), GUARDS.read_text(encoding="utf-8"))
