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
config.write_text(text, encoding="utf-8")
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
class Model(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def do_GET(self): self.say({"object": "list", "data": [{"id": "journey-model", "object": "model", "context_length": 200000}]})
    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        base = {"id": "c", "created": int(time.time()), "model": "journey-model"}
        if not asked.get("stream"): return self.say({**base, "object": "chat.completion", "choices": [{"index": 0, "message": {"role": "assistant", "content": "OK"}, "finish_reason": "stop"}]})
        self.send_response(200); self.send_header("content-type", "text/event-stream"); self.send_header("connection", "close"); self.end_headers()
        for delta, end in (({"role": "assistant", "content": "OK"}, None), ({}, "stop")):
            self.wfile.write(b"data: " + json.dumps({**base, "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": delta, "finish_reason": end}]}).encode() + b"\n\n")
        self.wfile.write(b"data: [DONE]\n\n"); self.close_connection = True
    def say(self, value):
        data = json.dumps(value).encode(); self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(data))); self.end_headers(); self.wfile.write(data)
threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", 47331), Model).serve_forever, daemon=True).start()
env = {**os.environ, "TERM": "xterm-256color"}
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
records = root / "terminal-sessions"; until = time.time() + 240
while time.time() < until and not (records.exists() and any(records.iterdir())): time.sleep(1)
time.sleep(6); write("hello\r"); time.sleep(12)
plain = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07]*\x07", "", "".join(screen)); print("SCREEN", plain[-1500:].encode("ascii", "replace").decode(), flush=True)
def cut(words): return [w if len(w) < 160 else w[:60] + " ... " + " ".join(re.findall(r"[^\n]{0,30}hermes_cli\.main[^\n]{0,20}", w)[:3]) for w in words]
def tree(p, depth=0):
    try: print("  " * depth, p.pid, p.name(), p.exe(), cut(p.cmdline()), flush=True)
    except psutil.Error as error: print("  " * depth, p.pid, error)
    for child in p.children(): tree(child, depth + 1)
print("SHELL TREE"); tree(psutil.Process(shell))
lock = json.loads((root / "gateway.lock").read_bytes().decode("utf-8", "ignore")); served = psutil.Process(lock["pid"])
print("LOCK", lock, "mtime - started", (root / "gateway.lock").stat().st_mtime - served.create_time()); print("GATEWAY parents", [(p.pid, p.name()) for p in served.parents()]); tree(served)
names = {p.name: json.loads(p.read_text()) for p in records.iterdir()}; print("RECORDS", names, flush=True)
if not WIN: print("front", os.tcgetpgrp(fd))
conversation = next(iter(names.values()))["session_id"]
# The chat process itself, which is what runs a plugin in the pane.
served_tree = {served.pid} | {p.pid for p in served.children(recursive=True)}
chats = [p for p in psutil.Process(shell).children(recursive=True) if p.pid not in served_tree and p.name().lower().startswith("python") and "chat" in p.cmdline()]
print("CHAT", [(p.pid, p.name()) for p in chats]); inside = chats[-1].pid
bash = r"C:\Program Files\Git\bin\bash.exe" if WIN else "bash"
code = subprocess.run([bash, "scripts/verify-cargo.sh", "nextest", "-p", "hide-host", "real_agent", "--run-ignored", "all", "--no-capture"],
    env={**os.environ, "REAL_SHELL": str(shell), "REAL_PEER": str(lock["pid"]), "REAL_INSIDE": str(inside), "REAL_CONVERSATION": conversation, "REAL_HOME": str(home)}).returncode
print("RULE", "passed" if code == 0 else "failed", flush=True)
sys.stdout.flush(); os._exit(code)
