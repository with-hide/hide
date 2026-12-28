"""The stand-in for the helper Hide's Hermes plugin starts: it logs the question with what its environment names, and
answers as the test's answers file says for the operation: its text, how long it holds it, and how it ends."""

import json
import os
import sys
import time

folder = os.path.dirname(os.path.abspath(__file__))


def hold(seconds):
    """Hangs this long, or until the test that hangs it is over."""
    until = time.monotonic() + seconds
    while time.monotonic() < until and not os.path.exists(os.path.join(folder, "let-go")):
        time.sleep(0.05)


def answers_file():
    """The answers, which Windows refuses while the test puts others in their place."""
    until = time.monotonic() + 10
    while True:
        try:
            with open(os.path.join(folder, "answers.json"), encoding="utf-8") as file:
                return json.load(file)
        except PermissionError:
            if time.monotonic() > until:
                raise
            time.sleep(0.02)


_, agent, operation, *route = sys.argv
if os.path.exists(os.path.join(folder, "deaf")):
    hold(25)
question = json.loads(sys.stdin.read())
answers = answers_file()
answer = answers.get(question["session_id"], answers).get(operation, {})
record = {
    "agent": agent,
    "operation": operation,
    "route": route,
    "question": question,
    "hide": {name: value for name, value in os.environ.items() if name.startswith("HIDE_")},
}
# A file for each call, whole when it takes its name: no system appends to one file from several programs alike.
call = os.path.join(folder, "calls", f"{time.time_ns():020}-{os.getpid()}")
os.makedirs(os.path.dirname(call), exist_ok=True)
with open(call + ".new", "w", encoding="utf-8") as file:
    json.dump(record, file)
os.replace(call + ".new", call + ".json")
hold(answer.get("hold", 0))
sys.stdout.write(answer.get("said", "{}"))
sys.stdout.flush()
if answer.get("crash"):
    os.abort()
sys.exit(answer.get("exit", 0))
