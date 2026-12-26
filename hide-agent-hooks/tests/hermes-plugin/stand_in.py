"""The stand-in for the helper Hide's Hermes plugin starts: it logs the question with what its environment names, and
answers as the test's answers file says for the operation: its text, how long it holds it, and how it ends."""

import json
import os
import sys
import time

folder = os.path.dirname(os.path.abspath(__file__))
_, agent, operation, *route = sys.argv
if os.path.exists(os.path.join(folder, "deaf")):
    time.sleep(25)
question = json.loads(sys.stdin.read())
with open(os.path.join(folder, "answers.json"), encoding="utf-8") as file:
    answers = json.load(file)
answer = answers.get(question["session_id"], answers).get(operation, {})
record = {
    "agent": agent,
    "operation": operation,
    "route": route,
    "question": question,
    "hide": {name: value for name, value in os.environ.items() if name.startswith("HIDE_")},
}
# One write of one line, so calls at once never mix.
with open(os.path.join(folder, "calls.jsonl"), "ab", buffering=0) as file:
    file.write(json.dumps(record).encode() + b"\n")
time.sleep(answer.get("hold", 0))
sys.stdout.write(answer.get("said", "{}"))
sys.stdout.flush()
if answer.get("crash"):
    os.abort()
sys.exit(answer.get("exit", 0))
