import json, os, subprocess, sys, tempfile, time, threading
from pathlib import Path
R = Path("hide-agent-hooks"); src = (R / "src/hermes_plugin/plugin.py").read_text(encoding="utf-8")
names = [l.split()[1].split("(")[0] for l in (R / "tests/hermes-plugin/test_plugin.py").read_text(encoding="utf-8").splitlines() if l.startswith("class ") and "(Case)" in l]
def one(name):
    d = Path(tempfile.mkdtemp()); (d / "plugins/hide").mkdir(parents=True); (d / "helper").mkdir()
    (d / "helper/stand_in.py").write_text((R / "tests/hermes-plugin/stand_in.py").read_text(encoding="utf-8"), encoding="utf-8")
    h = d / "helper" / ("hide-agent-hooks.cmd" if os.name == "nt" else "h")
    h.write_text(f'@"{sys.executable}" "{d / "helper/stand_in.py"}" %*\r\n' if os.name == "nt" else f"#!/bin/sh\nexec '{sys.executable}' '{d / 'helper/stand_in.py'}' \"$@\"\n"); h.chmod(0o755)
    m = src
    for k, v in (("__HIDE_HELPER__", json.dumps(str(h))), ("__HIDE_ROUTE__", '["--state-dir-b64", "eA"]'), ("__HIDE_VERSION__", "1")): m = m.replace(k, v)
    (d / "plugins/hide/__init__.py").write_text(m, encoding="utf-8")
    t = d / "t.py"; t.write_text((R / "tests/hermes-plugin/test_plugin.py").read_text(encoding="utf-8").replace("PATIENCE = 60", "PATIENCE = 60"), encoding="utf-8")
    at = time.time()
    p = subprocess.run([sys.executable, str(t), "-v", "--durations", "0", name], env={**os.environ, "HIDE_TEST_PLUGIN": str(d / "plugins/hide"), "HIDE_TEST_HELPER": str(h), "HIDE_TEST_ROUTE": '["--state-dir-b64", "eA"]'}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=400)
    print(f"== {name} {p.returncode} {time.time()-at:.1f}s\n" + p.stdout.decode("utf-8", "replace")[-6000:], flush=True); return p.returncode
bad = [n for n in names if one(n)]; print("BAD", bad); sys.exit(bool(bad))
