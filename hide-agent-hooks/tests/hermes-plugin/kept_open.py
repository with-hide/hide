"""Runs a plugin of an earlier Hide as Hermes keeps running it after an update, with the hooks Hermes calls, and prints
what Hermes was given (`tests/it/kept_open.rs` reads it)."""

import importlib.util
import json
import sys
import time

SCRIPT, PROJECT, LETTER = sys.argv[1:]


class Context:
    def __init__(self):
        self.hooks = {}

    def register_hook(self, event, callback):
        self.hooks[event] = callback

    def register_session_env(self, names, resolver):
        pass

    def session_cwd(self):
        return PROJECT

    def in_delegated_child(self):
        return False

    def fork_origin(self):
        return ""


spec = importlib.util.spec_from_file_location("hermes_plugins_hide", SCRIPT)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
sys.argv = ["hermes", "gateway", "run", "--quiet"]
context = Context()
made, plugin = [], module.Plugin
module.Plugin = lambda ctx: made.append(plugin(ctx)) or made[-1]
module.register(context)
SESSION = {"session_id": "shown-1", "conversation_id": "shown-1", "turn_id": "t1"}


def fire(event, **arguments):
    return context.hooks[event](**{**SESSION, **arguments})


def tool(name, args):
    """The refusal's reason, None when the call may run."""
    refused = fire("pre_tool_call", tool_name=name, args=args, tool_call_id="call_1")
    return refused and refused["message"]


prompt = fire(
    "pre_llm_call",
    user_message="Fix it",
    platform="cli",
    is_first_turn=True,
    conversation_history=[],
    parent_session_id="",
    task_id="shown-1",
)
prompt = prompt and prompt["context"]
fire("pre_api_request", api_request_id="api:1", request_messages=[{"role": "user", "content": prompt or ""}])
fire("post_api_request", api_request_id="api:1", usage={})
given = {
    "prompt": prompt,
    "guarded": tool("read_file", {"path": ".env"}),
    "opened": tool("terminal", {"command": "open report.html"}),
    "free": tool("read_file", {"path": "README.md"}),
    "written": tool("write_file", {"path": ".env", "content": "KEY=2"}),
    "several": tool("patch", {"patch": "*** Update File: a.txt\n*** Update File: b.txt"}),
}
fire("subagent_start", parent_session_id="shown-1", child_session_id="one", child_role="explore", child_goal="look")
# Another letter comes while the agent works.
with open(LETTER, "w", encoding="utf-8") as file:
    file.write("letter-2")
given["work"], until = None, time.monotonic() + 60
# A result that comes before the prompt's letters are confirmed takes none, and a later one does.
while given["work"] is None and time.monotonic() < until:
    given["work"] = fire(
        "transform_tool_result", tool_name="terminal", args={}, result="{}", tool_call_id="call_1", status="ok"
    )
    time.sleep(0.02)
messages = [{"role": "user", "content": text or ""} for text in (prompt, given["work"])]
fire("pre_api_request", api_request_id="api:2", request_messages=messages)
fire("post_api_request", api_request_id="api:2", usage={})
# What it still tells Hide on threads of its own ends with this process.
while made[0].running or any(each.reporting for each in made[0].conversations.values()):
    time.sleep(0.02)
print(json.dumps(given))
