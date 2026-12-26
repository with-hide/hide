"""The plugin's Python tests with the module filled as the kit fills it, each class in a process of its own.
python winplug.py [repo] [patience]; a planted defect: PLANT_OLD / PLANT_NEW, ONLY=<class>"""
import json, os, re, subprocess, sys, tempfile, time
from pathlib import Path
W = Path(sys.argv[1] if len(sys.argv) > 1 else "."); R = W / "hide-agent-hooks"; PATIENCE = sys.argv[2] if len(sys.argv) > 2 else "60"
read = lambda f: (R / f).read_text(encoding="utf-8")
src, pay = read("src/hermes_plugin/plugin.py"), read("src/guardrails/payload.rs")
if os.environ.get("PLANT_OLD"):
    assert src.count(os.environ["PLANT_OLD"]) == 1, ("plant", src.count(os.environ["PLANT_OLD"])); src = src.replace(os.environ["PLANT_OLD"], os.environ["PLANT_NEW"])
names = lambda n: re.findall(r'"([^"]+)"', re.search(r"const %s: \[&str; \d+\] =\s*\[(.*?)\];" % n, pay, re.S).group(1))
guarded = {"shell": {"tools": names("SHELL_TOOLS"), "keys": names("COMMAND_KEYS"), "patch": []}, "write": {"tools": names("WRITE_TOOLS"), "keys": names("PATH_KEYS"), "patch": names("PATCH_KEYS")}, "read": {"tools": names("READ_TOOLS"), "keys": names("PATH_KEYS"), "patch": []}}
instruction = re.search(r'pub const FILE_NAME: &str = ("[^"]+");', read("src/global_guard.rs")).group(1)
states = '[installed_state(), os.path.join(os.path.expanduser("~"), ".hide", "state")]'
def begin(name):
    d = Path(tempfile.mkdtemp())
    for each in ("plugins/hide", "helper", "tests/fixtures", "tests/h", "home"): (d / each).mkdir(parents=True)
    s = d / "helper/stand_in.py"; s.write_text(read("tests/hermes-plugin/stand_in.py"), encoding="utf-8")
    corpus = "tests/fixtures/global-guard-corpus.json"; (d / corpus).write_text(read(corpus), encoding="utf-8")
    h = d / "helper" / ("hide-agent-hooks.cmd" if os.name == "nt" else "h")
    h.write_text(f'@"{sys.executable}" "{s}" %*\r\n' if os.name == "nt" else f"#!/bin/sh\nexec '{sys.executable}' '{s}' \"$@\"\n"); h.chmod(0o755)
    m = src
    for k, v in (("HELPER__", json.dumps(str(h))), ("ROUTE__", '["--state-dir-b64", "eA"]'), ("VERSION__", "1"), ("GUARDED__", json.dumps(guarded)), ("GLOBAL_INSTRUCTION__", instruction), ("STATE_DIRS__", states)): m = m.replace("__HIDE_" + k, v, 1)
    (d / "plugins/hide/__init__.py").write_text(m, encoding="utf-8")
    t = d / "tests/h/t.py"; t.write_text(read("tests/hermes-plugin/test_plugin.py").replace("PATIENCE = 60", "PATIENCE = " + PATIENCE), encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.startswith("HIDE_")}
    env.update(HOME=str(d / "home"), USERPROFILE=str(d / "home"), HIDE_TEST_PLUGIN=str(d / "plugins/hide"), HIDE_TEST_HELPER=str(h), HIDE_TEST_ROUTE='["--state-dir-b64", "eA"]')
    return subprocess.Popen([sys.executable, str(t), "-v", *(["--durations", "3"] if sys.version_info >= (3, 12) else []), *([name] if name else [])], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
classes = [l.split()[1].split("(")[0] for l in read("tests/hermes-plugin/test_plugin.py").splitlines() if l.startswith("class ") and "(Case)" in l]
if os.environ.get("ONLY"): classes = [os.environ["ONLY"]]
if os.environ.get("TOGETHER"): classes = [""]
at = time.time(); running = [(n, begin(n)) for n in classes]; bad = []
for n, p in running:
    out = p.communicate(timeout=500)[0].decode("utf-8", "replace"); print(f"== {n} {p.returncode} {time.time()-at:.1f}s")
    if p.returncode: bad.append(n); print(out[-7000:])
print("BAD", bad); sys.exit(bool(bad))
