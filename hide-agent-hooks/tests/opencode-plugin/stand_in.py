#!/usr/bin/env -S python3 -I
"""The stand-in for the helper Hide's OpenCode plugin starts, with a daemon of its own in the folder beside it: it keeps
which pane shows which conversation as the panes said it, the later word first, writes down each question with what its
environment names, and answers as Hide does for that pane, or as the test's `answers.json` says for the operation."""

import fcntl
import json
import os
import sys
import time

folder = os.path.dirname(os.path.abspath(__file__))


def kept(name, missing):
    try:
        with open(os.path.join(folder, name), encoding="utf-8") as file:
            return json.load(file)
    except FileNotFoundError:
        return missing


def keep(name, value):
    with open(os.path.join(folder, name + ".new"), "w", encoding="utf-8") as file:
        json.dump(value, file)
    os.replace(os.path.join(folder, name + ".new"), os.path.join(folder, name))


agent, operation, *route = sys.argv[1:]
question = json.loads(sys.stdin.read())
conversation, own = os.environ.get("HIDE_SESSION"), os.environ.get("HIDE_PANE_ID")
time.sleep(kept("answers.json", {}).get(operation, {}).get("late", 0))
with open(os.path.join(folder, "daemon.lock"), "w") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    said = kept("answers.json", {}).get(operation, {})
    shown, due = kept("shown.json", []), kept("letters.json", {})
    # What a pane says it shows is not heard where the test's Hide is closed.
    if own and conversation and not said.get("closed") and "say" not in said:
        shown = [each for each in shown if each[0] != own] + [[own, conversation]]
        keep("shown.json", shown)
    pane = own or next((pane for pane, each in reversed(shown) if each == conversation), None)
    letters = due.get(pane, [])
    answer = {"pane": None if said.get("closed") else pane}
    if answer["pane"] is None:
        pass
    elif operation == "start":
        answer["context"] = "HIDE-GUIDANCE"
    elif operation in ("prompt", "letters"):
        index = '<hide-memory-receipt event="SessionStart"/> ' if question.get("memory_first") else ""
        answer |= {"context": index + "".join(f"LETTER-{each}." for each in letters), "letters": letters}
        if operation == "prompt":
            answer |= {"memory_start": True, "plan_record": os.path.join(folder, "plan.json")}
    elif operation == "confirm":
        due[pane] = [each for each in letters if each not in question["letters"]]
        keep("letters.json", due)
        answer["confirmed"] = question["letters"]
    else:
        answer["reported"] = True
    if operation == "tool" and any(word in json.dumps(question) for word in ("report.html", ".env", "/w/other")):
        answer["deny"] = f"Not run: refused for {pane}"
    names = ("HIDE_PANE_ID", "HIDE_SESSION", "HIDE_INSTALL", "HIDE_CAP_REF", "HIDE_STATE_DIR")
    hide = {name: os.environ[name] for name in names if name in os.environ}
    record = {"operation": operation, "agent": agent, "pane": answer["pane"], "hide": hide, "question": question, "pid": os.getpid()}
    with open(os.path.join(folder, "calls.jsonl"), "a", encoding="utf-8") as calls:
        calls.write(json.dumps(record) + "\n")
time.sleep(said.get("hold", 0))
sys.stdout.write(said.get("say", json.dumps(answer)))
sys.stdout.flush()
sys.exit(said.get("exit", 0))
