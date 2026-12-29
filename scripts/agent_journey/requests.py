"""The number of model requests an agent's sessions made, which a run
compares with the agent's request budget (PRD agent-journey-check B29).
"""

import contextlib
import json
from pathlib import Path
import sqlite3


def records(path):
    """The session file's JSON records; a line that is not one is skipped,
    as a reader of a file still being written must."""
    try:
        with open(path, encoding="utf-8", errors="replace") as stream:
            lines = stream.read().splitlines()
    except OSError:
        return []
    found = []
    for line in lines:
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            found.append(value)
    return found


def model_requests(kind, paths):
    """Model requests an agent's sessions made: Claude Code writes one
    assistant record per response, several for one response sharing its
    message id, and a forked session repeats the responses it copied under
    their ids, so each id counts once across `paths`; Codex writes one token
    count event per response, and a forked rollout repeats none of its
    source's; Grok counts its model calls on each prompt's `turn_completed`
    usage, each prompt once across `paths`; Pi and omp write one assistant
    message per response, which a fork copies under its id; agy one `PLANNER_RESPONSE` step;
    Hermes counts each session's calls itself, in the database its path lies below;
    OpenCode writes one assistant message per response there, which a fork copies."""
    if kind == "grok":
        calls = {}
        for path in paths:
            for record in records(path):
                params = record.get("params") if isinstance(record.get("params"), dict) else {}
                update = params.get("update")
                if isinstance(update, dict) and update.get("sessionUpdate") == "turn_completed":
                    usage = update.get("usage") if isinstance(update.get("usage"), dict) else {}
                    if isinstance(usage.get("modelCalls"), int):
                        calls[update.get("prompt_id")] = usage["modelCalls"]
        return sum(calls.values())
    if kind in ("pi", "omp", "gjc"):
        return len({record.get("id") for path in paths for record in records(path) if record.get("type") == "message"
                    and isinstance(record.get("message"), dict) and record["message"].get("role") == "assistant"})
    if kind == "agy":
        return sum(1 for path in paths for record in records(path) if record.get("type") == "PLANNER_RESPONSE")
    if kind == "claude":
        ids = set()
        for path in paths:
            for record in records(path):
                message = record.get("message") if isinstance(record.get("message"), dict) else {}
                if record.get("type") == "assistant" and record.get("isApiErrorMessage") is not True and message.get("id"):
                    ids.add(message["id"])
        return len(ids)
    if kind == "codex":
        return sum(1 for path in paths for record in records(path) if record.get("type") == "event_msg"
                   and isinstance(record.get("payload"), dict) and record["payload"].get("type") == "token_count")
    if kind == "hermes":
        return sum(hermes_calls(Path(path)) for path in dict.fromkeys(paths))
    if kind == "opencode":
        return sum(opencode_answers(Path(path)) for path in dict.fromkeys(paths))
    raise ValueError("no_request_count_for:" + kind)


def opencode_answers(path):
    """The assistant messages of the session `path` names, the database, then
    the session's id, without the ones a fork took from its source, whose ids
    end in the place each had there (`msg_<..>_<place>`)."""
    try:
        with contextlib.closing(sqlite3.connect(path.parent.as_uri() + "?mode=ro", uri=True)) as connection:
            found = connection.execute(
                "SELECT count(*) FROM session_message WHERE session_id = ? AND type = 'assistant' "
                "AND id NOT GLOB 'msg_*_*'", [path.name]).fetchone()
    except sqlite3.Error:
        return 0
    return found[0]


def hermes_calls(path):
    """The model calls Hermes counted for the session `path` names: the
    database, then the session's id. None written yet is none."""
    try:
        with contextlib.closing(sqlite3.connect(path.parent.as_uri() + "?mode=ro", uri=True)) as connection:
            found = connection.execute("SELECT sum(api_call_count) FROM session_model_usage WHERE session_id = ?",
                                       [path.name]).fetchone()
    except sqlite3.Error:
        return 0
    return found[0] or 0
