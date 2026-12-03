"""A turn the agent's provider refused, read where the agent shows or
records it, so the cell settles `not measured` with the provider's reason
instead of `fail` (with-hide/hide-private#38, with-hide/hide#3134).

Every agent shows a refused request on its own screen, in its own words:
Grok 1.0.52 a dialog over its composer ("You hit your free usage limit.",
or its per-minute "rate limit ... Requests per Minute (actual/limit): 21/21"),
Claude Code and Codex a line above theirs. `screen_limit` reads those words
with `USAGE_LIMIT`, the same words the daily run reads in what an agent said
outside Hide (daily.AGENT_STATES), from the screen the pane shows when the
cell fails.

Codex CLI also records a refused sampling request in its own log database in
CODEX_HOME (`logs_<schema>.sqlite`, table `logs`) while its screen still reads
Working: its session file keeps the prompt and nothing after it while Codex
waits to retry. On 2026-10-26 (codex-cli 0.164.0) OpenAI refused the sixth
turn of a few minutes on the operator's account, and Codex logged, under the
target `codex_core::responses_retry`, `stream disconnected - retrying
sampling request (1/5 in 500.99994175s) ... last status: 429 Too Many
Requests`, so the cell's 3-minute wait ended with no answer.

Each row names the conversation it belongs to (`thread_id`, the session id
the journey knows the agent by), so only the agent's own conversation is
read, and only rows written since the step began (`cursor`).

An account near its limit is still answered, but Codex then opens its own
offer of a cheaper model after a turn, once per process
(`codex_limit_offer`): Hide reads it as the agent asking
(with-hide/hide#3346), and the journey answers it as the operator does
(journey.py, `answer_limit_offer`).
"""

import contextlib
from pathlib import Path
import re
import sqlite3

RETRY_TARGET = "codex_core::responses_retry"
TOO_MANY_REQUESTS = "429 Too Many Requests"
LOGS = re.compile(r"logs_(\d+)\.sqlite")
RETRY = re.compile(r"retrying sampling request \((\d+)/(\d+) in ([\d.]+)(ms|s)\)")
# The words of an agent whose provider refused it for its usage: a plan's
# limit, a per-minute rate limit or a 429, spent credits.
USAGE_LIMIT = re.compile(r"usage limit|rate.?limit|\b429\b|quota|too many requests|limit reached|"
                         r"hit your (?:[\w-]+ ){0,3}limit|resource.?exhausted|"
                         r"out of credits|insufficient (?:credit|balance|funds)", re.I)
# A styled screen's escape sequences: CSI (colors, cursor), OSC (titles,
# links), and the two-byte ones.
ESCAPE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]")


# The offer's heading and footer as codex-cli 0.163.0 and 0.172.0 draw them
# (hide-agent-adapter/tests/fixtures/screens/codex/blocked-rate-limit-picker.txt).
LIMIT_OFFER_HEADING = "Approaching rate limits"
LIMIT_OFFER_FOOTER = "enter select · esc back"
CHOICE = re.compile(r"› [0-9]+\. ")


class Unreadable(Exception):
    """Codex's log database is there and could not be read."""


def codex_logs(codex_home):
    """Codex's log database under `codex_home`, the newest schema's, or None."""
    found = []
    for path in Path(codex_home).glob("logs_*.sqlite"):
        match = LOGS.fullmatch(path.name)
        if match and path.is_file() and not path.is_symlink():
            found.append((int(match.group(1)), path))
    return max(found)[1] if found else None


def cursor(codex_home):
    """Where Codex's log stands now: its database's name and newest row id,
    so a row read later against it is one Codex wrote after this moment,
    whatever its clock says. (None, 0) before Codex made the database.
    Raises Unreadable."""
    logs = codex_logs(codex_home)
    if logs is None:
        return None, 0
    try:
        with contextlib.closing(sqlite3.connect(f"file:{logs}?mode=ro", uri=True, timeout=2)) as db:
            newest = db.execute("SELECT max(id) FROM logs").fetchone()[0]
    except sqlite3.Error as error:
        raise Unreadable(f"{logs.name}: {error}") from error
    return logs.name, newest or 0


def codex_refusal(codex_home, mark, thread):
    """Why Codex got no answer from its provider for the conversation
    `thread` since `mark` (a `cursor`): its newest retry there waits on a
    429, or None when that thread retried nothing since or its newest retry
    had another cause. A database of a newer schema than the mark's is read
    from its start. Raises Unreadable, which leaves the cell's verdict
    standing."""
    logs = codex_logs(codex_home)
    if logs is None:
        return None
    name, after = mark
    if name != logs.name:
        after = 0
    try:
        with contextlib.closing(sqlite3.connect(f"file:{logs}?mode=ro", uri=True, timeout=2)) as db:
            row = db.execute(
                "SELECT feedback_log_body FROM logs WHERE target = ? AND thread_id = ? AND id > ?"
                " ORDER BY id DESC LIMIT 1",
                (RETRY_TARGET, thread, after)).fetchone()
    except sqlite3.Error as error:
        raise Unreadable(f"{logs.name}: {error}") from error
    body = (row or ("",))[0] or ""
    if TOO_MANY_REQUESTS not in body:
        return None
    retry = RETRY.search(body)
    wait = ""
    if retry:
        seconds = float(retry.group(3)) / (1000 if retry.group(4) == "ms" else 1)
        wait = f", retry {retry.group(1)} of {retry.group(2)} in {seconds:.0f} s"
    return f"provider rate limit: Codex's sampling request was refused with {TOO_MANY_REQUESTS}{wait}"


def screen_limit(screen):
    """Why the agent got no answer from its provider, when the screen its
    pane shows (styled or plain) says its usage limit, or None. Only the
    screen the pane shows now is read, never its scrollback: an older
    turn's words are not the agent's state at this failure. Codex's offer
    of a cheaper model (`codex_limit_offer`) says "rate limits" too, but it
    opens only after an answered turn, so it is no refusal: a cell that
    typed into it failed on Hide's reading of it."""
    plain = ESCAPE.sub("", screen)
    if codex_limit_offer(plain):
        return None
    if USAGE_LIMIT.search(plain):
        return "provider usage limit: the agent's screen shows its usage limit"
    return None


def codex_limit_offer(screen):
    """Whether the bottom of Codex's `screen` is its offer of a cheaper model
    as drawn: the heading on a line of its own, the selected choice `› N. `
    below it and the picker's footer last. A reply that quotes the words has
    the composer, not the footer, last."""
    lines = [line.strip() for line in screen.rstrip().splitlines()]
    if not lines or lines[-1] != LIMIT_OFFER_FOOTER:
        return False
    headings = [at for at, line in enumerate(lines) if line == LIMIT_OFFER_HEADING]
    return bool(headings) and any(CHOICE.match(line) for line in lines[headings[-1]:])
