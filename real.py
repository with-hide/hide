"""A real Hermes in front of a terminal on this runner: what stands in front, what serves, what is recorded, and the rule's own answer."""
import json, os, re, subprocess, sys, threading, time
from pathlib import Path
import psutil
WIN = os.name == "nt"
home = Path.home(); root = Path(os.environ["LOCALAPPDATA"]) / "hermes" if WIN else home / ".hermes"
print("root", [p.name for p in root.iterdir()] if root.exists() else "missing", flush=True)
config = root / "config.yaml"; text = config.read_text(encoding="utf-8")
text = re.sub(r'(?m)^  default: ".*"$', '  default: "journey-model"', text, count=1); text = re.sub(r'(?m)^  provider: "auto"$', '  provider: "custom"', text, count=1)
text = re.sub(r'(?m)^  base_url: "https://openrouter.ai/api/v1"$', '  base_url: "http://127.0.0.1:47331/v1"\n  api_key: "fake"', text, count=1)
if "\ntelemetry:" not in text: text = text.rstrip("\n") + "\ntelemetry:\n  shared_metrics:\n    enabled: false\n    send: false\n    offer_version: 2\n"
# Hide's plugin as the kit writes it, with a stand-in for its helper that answers for one pane.
src = Path("hide-agent-hooks/src/hermes_plugin"); kit = home / "hide-kit"; kit.mkdir(); folder = root / "plugins/hide"; folder.mkdir(parents=True)
(kit / "stand_in.py").write_text(Path("hide-agent-hooks/tests/hermes-plugin/stand_in.py").read_text(encoding="utf-8"), encoding="utf-8")
say = lambda value: {"said": json.dumps(value)}
(kit / "answers.json").write_text(json.dumps({"session": say({"pane": "w1:p1", "reported": True}), "start": say({"pane": "w1:p1", "context": "MARK-GUIDE"}),
    "prompt": say({"pane": "w1:p1", "context": "MARK-LETTER", "letters": ["l1"]}), "confirm": say({"pane": "w1:p1", "confirmed": ["l1"]}), "tool": say({"pane": "w1:p1", "deny": "MARK-DENY"})}))
helper = kit / ("hide-agent-hooks.cmd" if WIN else "hide-agent-hooks")
helper.write_text(f'@"{sys.executable}" "{kit / "stand_in.py"}" %*\n' if WIN else f"#!/bin/sh\nexec '{sys.executable}' '{kit / 'stand_in.py'}' \"$@\"\n"); helper.chmod(0o755)
module = (src / "plugin.py").read_text(encoding="utf-8")
for name, value in (("__HIDE_HELPER__", json.dumps(str(helper))), ("__HIDE_ROUTE__", '["--state-dir-b64", "eA"]'), ("__HIDE_VERSION__", "1")): module = module.replace(name, value)
pay = Path("hide-agent-hooks/src/guardrails/payload.rs").read_text(encoding="utf-8")
names = lambda n: re.findall(r'"([^"]+)"', re.search(r"const %s: \[&str; \d+\] =\s*\[(.*?)\];" % n, pay, re.S).group(1))
guarded = {"shell": {"tools": names("SHELL_TOOLS"), "keys": names("COMMAND_KEYS"), "patch": []}, "write": {"tools": names("WRITE_TOOLS"), "keys": names("PATH_KEYS"), "patch": names("PATCH_KEYS")}, "read": {"tools": names("READ_TOOLS"), "keys": names("PATH_KEYS"), "patch": []}}
instruction = re.search(r'pub const FILE_NAME: &str = ("[^"]+");', Path("hide-agent-hooks/src/global_guard.rs").read_text(encoding="utf-8")).group(1)
for name, value in (("GUARDED__", json.dumps(guarded)), ("GLOBAL_INSTRUCTION__", instruction), ("STATE_DIRS__", "[installed_state()]")): module = module.replace("__HIDE_" + name, value)
assert "__HIDE_" not in module
(folder / "__init__.py").write_text(module, encoding="utf-8"); (folder / "plugin.yaml").write_text("name: hide\nversion: 1\ndescription: x\n")
listed = re.search(r"(?m)^  enabled:[^\n]*\n(?:    - [^\n]*\n)*(?=  disabled:)", text); print("plugins section", bool(listed), bool(re.search(r"(?m)^plugins:", text)))
if listed: text = text[:listed.start()] + listed.group(0).replace(" []", "") + "    - hide\n" + text[listed.end():]
elif re.search(r"(?m)^plugins:", text): text = re.sub(r"(?m)^plugins:[^\n]*\n", "plugins:\n  enabled:\n    - hide\n", text, count=1)
else: text += "plugins:\n  enabled:\n    - hide\n"
config.write_text(text, encoding="utf-8")
def calls():
    folder = kit / "calls"
    return [json.loads(each.read_text(encoding="utf-8")) for each in sorted(folder.glob("*.json"))] if folder.exists() else []
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
bodies = []
class Model(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def do_GET(self): self.say({"object": "list", "data": [{"id": "journey-model", "object": "model", "context_length": 200000}]})
    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        bodies.append(json.dumps(asked))
        base = {"id": "c", "created": int(time.time()), "model": "journey-model"}
        if not asked.get("stream"): return self.say({**base, "object": "chat.completion", "choices": [{"index": 0, "message": {"role": "assistant", "content": "OK"}, "finish_reason": "stop"}]})
        self.send_response(200); self.send_header("content-type", "text/event-stream"); self.send_header("connection", "close"); self.end_headers()
        for delta, end in (({"role": "assistant", "content": "OK"}, None), ({}, "stop")):
            self.wfile.write(b"data: " + json.dumps({**base, "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": delta, "finish_reason": end}]}).encode() + b"\n\n")
        self.wfile.write(b"data: [DONE]\n\n"); self.close_connection = True
    def say(self, value):
        data = json.dumps(value).encode(); self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(data))); self.end_headers(); self.wfile.write(data)
threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", 47331), Model).serve_forever, daemon=True).start()
env = {**os.environ, "HIDE_PANE_ID": "w1:p1", "TERM": "xterm-256color"}
if WIN: env["TERM_SESSION_ID"] = "w1:p1"  # as Hide starts a pane there
for name in ("CI", "GITHUB_ACTIONS", "WT_SESSION"): env.pop(name, None)
places = [root / "bin", root / "hermes-agent/.hermes/bin", root / "hermes-agent/venv/Scripts", home / ".local/bin"]
found = [str(p / n) for p in places for n in ("hermes.exe", "hermes.cmd", "hermes") if (p / n).exists()]; print("programs", found, flush=True)
env["PATH"] = os.pathsep.join([str(p) for p in places if p.exists()] + [env["PATH"]])
screen = []
if WIN:
    from winpty import PtyProcess
    pty_ = PtyProcess.spawn(["powershell.exe", "-NoLogo", "-NoProfile"], env=env, dimensions=(40, 120)); shell = pty_.pid
    def read():
        while pty_.isalive():
            try: screen.append(pty_.read(4096))
            except EOFError: return
    write = pty_.write
else:
    import pty
    pid, fd = pty.fork()
    if pid == 0: os.execvpe("bash", ["bash", "--noprofile", "--norc", "-i"], env)
    shell = pid
    import fcntl, struct, termios; fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    def read():
        while True:
            try: screen.append(os.read(fd, 4096).decode("utf-8", "replace"))
            except OSError: return
    write = lambda text: os.write(fd, text.encode())
threading.Thread(target=read, daemon=True).start()
time.sleep(4); write("hermes chat\r")
plain = lambda: re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07]*\x07", "", "".join(screen))
def wait(what, ready, secs):
    until = time.time() + secs
    while time.time() < until:
        if found := ready(): print("OK", what, flush=True); return found
        time.sleep(.5)
    print("NOT SEEN", what); print("SCREEN", plain()[-2500:].encode("ascii", "replace").decode()); print("CALLS", json.dumps(calls())[-3000:])
    for log in (root / "logs").glob("*.log"): print("LOG", log.name, "\n".join(l for l in log.read_text(errors="replace").splitlines() if "hide" in l.lower())[-900:])
    sys.stdout.flush(); os._exit(1)
said = lambda: [c for c in calls() if c["operation"] == "session" and c["hide"].get("HIDE_PANE_ID")]
def go(words):
    write(words); time.sleep(1.5); write("\r")
first = wait("the chat told Hide what the pane shows", said, 300)[-1]
a = first["hide"]["HIDE_SESSION"]; print("  by", sorted(first["hide"]), a[:24]); time.sleep(6)
go("hello"); prompt = wait("the background process asked for the prompt", lambda: [c for c in calls() if c["operation"] == "prompt"], 60)[-1]
print("  by", prompt["hide"], "same conversation", prompt["hide"].get("HIDE_SESSION") == a)
ok = prompt["hide"] == {"HIDE_SESSION": a}
wait("the letter and the guidance reached the model", lambda: any("MARK-LETTER" in b and "MARK-GUIDE" in b for b in bodies), 60)
wait("the letter was confirmed", lambda: [c for c in calls() if c["operation"] == "confirm"], 30)
time.sleep(4); go("/branch other"); b = wait("told again after /branch", lambda: said()[-1]["hide"]["HIDE_SESSION"] != a and said()[-1]["hide"]["HIDE_SESSION"], 60); print("  ", b[:24])
time.sleep(3); go("/resume " + a); wait("told again after /resume", lambda: said()[-1]["hide"]["HIDE_SESSION"] == a, 60)
time.sleep(2); print("words told", len(said()), "from the background process", len([c for c in calls() if c["operation"] == "session" and not c["hide"].get("HIDE_PANE_ID")]))
print("PLUGIN", "passed" if ok else "failed", flush=True); sys.stdout.flush(); os._exit(0 if ok else 1)
