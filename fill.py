"""The generated constants of the plugin, read from the Rust sources as the kit makes them."""
import json, re
from pathlib import Path
def constants(repo):
    R = Path(repo); read = lambda f: (R / f).read_text(encoding="utf-8"); q = lambda t: re.findall(r'"([^"]+)"', t)
    const = lambda t, n: q(re.search(r"const %s: [^=]*=\s*&?\[(.*?)\];" % n, t, re.S).group(1))
    pay, guard, opener = read("hide-agent-hooks/src/guardrails/payload.rs"), read("hide-agent-hooks/src/guardrails.rs"), read("hide-agent-hooks/src/opener_guard.rs")
    n = lambda x: const(pay, x)
    guarded = {"shell": {"tools": n("SHELL_TOOLS"), "keys": n("COMMAND_KEYS"), "patch": []}, "write": {"tools": n("WRITE_TOOLS"), "keys": n("PATH_KEYS"), "patch": n("PATCH_KEYS")}, "read": {"tools": n("READ_TOOLS"), "keys": n("PATH_KEYS"), "patch": []}}
    policy = {"path": const(guard, "POLICY_PARTS"), "protections": const(guard, "PROTECTIONS")}
    extensions = const(read("hide-platform/src/path.rs"), "HTML_EXTENSIONS") + const(opener, "EXTENSIONS")
    openers = {"words": const(opener, "OPENER_WORDS"), "schemes": const(opener, "SCHEMES"), "extensions": extensions}
    states = '[\n    installed_state(),\n    os.environ.get("HIDE_STATE_DIR") and os.path.join(os.environ["HIDE_STATE_DIR"]),\n    os.environ.get("XDG_STATE_HOME") and os.path.join(os.environ["XDG_STATE_HOME"], "hide"),\n    os.path.join(os.path.expanduser("~"), ".hide", "state"),\n]'
    dump = lambda v: json.dumps(v, separators=(",", ":"))
    return {"VERSION__": "1", "GUARDED__": dump(guarded), "POLICY__": dump(policy), "OPENERS__": dump(openers), "STATE_DIRS__": states,
            "GLOBAL_INSTRUCTION__": re.search(r'pub const FILE_NAME: &str = ("[^"]+");', read("hide-agent-hooks/src/global_guard.rs")).group(1)}
def fill(repo, helper, route, source=None):
    text = source if source is not None else (Path(repo) / "hide-agent-hooks/src/hermes_plugin/plugin.py").read_text(encoding="utf-8")
    for key, value in {"HELPER__": json.dumps(str(helper)), "ROUTE__": route, **constants(repo)}.items():
        assert text.count("__HIDE_" + key) == 1, (key, text.count("__HIDE_" + key)); text = text.replace("__HIDE_" + key, value)
    assert "__HIDE_" not in text; return text
