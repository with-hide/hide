"""What Hide's Gajae-Code extension leans on in an installed gjc, asked of that
gjc itself: every tool it has for a model, which the guards judge or a person
decided not to (`hide-agent-hooks/src/guardrails/payload.rs`), and the names of
the events and of the context the extension reads. A renamed event or a new tool
breaks no turn of gjc's and no test of Hide's own: the extension would only be
told less, or the tool would write past the guards.

`scripts/install-agent-clis.py` runs it for every gjc it installs, and fails the
install with what moved.

The tools are listed by an extension of this check's own, in a home of its own,
which ends gjc as its session starts: no model is asked and no account is read.
Those it hides behind a setting or a platform and does not list are the lists'
alone, written from its source (`packages/coding-agent/src/tools`, 0.24.1).
"""

import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from . import fake_lane, local

CHECKOUT = Path(__file__).resolve().parents[2]
GUARDS = CHECKOUT / "hide-agent-hooks/src/guardrails/payload.rs"
# What the extension names of gjc's that Pi and omp do not have, and the marks
# of its shells, as its program carries them.
NAMES = ("session_branch", "session_context_clear", "agent_failed", "maintenanceOutcome", "sessionMetadata",
         "parentTaskPrefix", "currentAgentType", "GJCCODE")
EXTENSION = """import { writeFileSync } from "node:fs";
export default function (pi) {
  pi.on("session_start", () => {
    writeFileSync(%s, JSON.stringify(pi.getAllTools().map((tool) => tool?.name ?? tool)));
    process.exit(0);
  });
}
"""


def decided(text):
    """Every tool the guards judge, for any agent, the ones of gjc's the
    extension hands on as another, and the ones they do not judge on purpose."""
    lists = re.findall(r"const (?:\w+_TOOLS|GJC_UNJUDGED|GJC_READ_AS_ANOTHER): \[&str; \d+\] =\s*\[(.*?)\];", text, re.S)
    return {name for body in lists for name in re.findall(r'"([^"]+)"', body)}


def moved(tools, carried, text):
    """What of a gjc with `tools`, whose program carries the names `carried`,
    Hide does not fit, in words."""
    lines = [f"its program no longer names {name}" for name in NAMES if name not in carried]
    if not tools:
        lines.append("it listed no tool")
    if new := sorted(set(tools) - decided(text)):
        lines.append(f"tools neither judged nor in GJC_UNJUDGED ({GUARDS.name}): {', '.join(new)}")
    return lines


def carried_by(program):
    """The names of `NAMES` the program holds; it carries its own source."""
    held = Path(program).resolve().read_bytes()
    return {name for name in NAMES if name.encode() in held}


def listed(program, env):
    """The tools gjc lists for an extension, or why it did not. A model for
    pictures is named, since gjc has the tool that makes one only then."""
    with tempfile.TemporaryDirectory(prefix="gjc", ignore_cleanup_errors=True) as folder:
        home = Path(folder).resolve()
        out, project, agent = home / "tools.json", home / "project", home / ".gjc/agent"
        project.mkdir()
        (home / ".gjc").mkdir()
        # No address answers there, and none is asked.
        fake_lane.gjc_files(agent, "http://127.0.0.1:9")
        with (agent / "config.yml").open("a", encoding="utf-8") as settings:
            settings.write(f"  image: {fake_lane.PROVIDER}/{fake_lane.MODEL}\n")
        (agent / "extensions").mkdir()
        (agent / "extensions/words.ts").write_text(EXTENSION % json.dumps(str(out)), encoding="utf-8")
        env = {**env, **local.GJC_NO_BROKER, "HOME": str(home), "USERPROFILE": str(home),
               "GJC_CODING_AGENT_DIR": str(agent), "JOURNEY_FAKE_KEY": "none"}
        ran = subprocess.run([str(program), "-p", "--no-session", "x"], cwd=project, env=env, capture_output=True,
                             text=True, encoding="utf-8", errors="replace", timeout=180, stdin=subprocess.DEVNULL)
        if not out.is_file():
            return None, (ran.stderr or ran.stdout).strip()[-600:]
        return json.loads(out.read_text(encoding="utf-8")), ""


def check(program, env=None):
    """What moved in the gjc at `program`; nothing when it fits."""
    tools, why = listed(program, dict(os.environ if env is None else env))
    if tools is None:
        return [f"it listed no tools for an extension: {why}"]
    return moved(tools, carried_by(program), GUARDS.read_text(encoding="utf-8"))
