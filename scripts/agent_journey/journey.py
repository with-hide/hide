"""One agent's journey on the candidate: spawn, reply, letter, sleep and wake, resume.

Each step asks the product to act the way an operator or a parent agent does
(`hide agent spawn`, `hide letter send`, the daemon's Sleep, Wake and terminal
input) and judges only what Hide then reports. A step that cannot run settles
its cell with the reason; nothing here types into a screen it read, but the
composer cell, which reads the pane's screen only to judge it.
"""

import base64
import json
import os
import secrets
import sqlite3
import time

from agent_live_check.process_table import snapshot
from agent_live_check.processes import GUARDIAN_ENDED, Cancelled, ProcessError
from agent_live_check.protection import write_private
from agent_live_check.system import git, same_path

from . import (cells, composer, failure, fake_lane, fork, hook_records, kit, memory, provider_limit, scene, stop_observer, title,
               usage)
from .controller import ControllerUnavailable
from .requests import model_requests

# The most a failed cell keeps of what the pane's hooks recorded (hook_records.pane_record).
HOOK_RECORD_BYTES = 32 * 1024

SPAWN_SECONDS = 150
TURN_SECONDS = 180
LETTER_SECONDS = 240
SLEEP_SECONDS = 90
WAKE_SECONDS = 150
ATTACH_SECONDS = 30
# The lines of a Codex pane read for its offer of a cheaper model, which
# takes the bottom 13 of an 80x24 pane, and how long Esc has to close it.
LIMIT_OFFER_LINES = 30
LIMIT_OFFER_SECONDS = 10
TURN_POLL_SECONDS = 1
# The cap of a read of the session, made again within it when it met the
# agent writing: the exit code `journey_conversation` gives that refusal alone
# (`ReadRefusal::InMotion`, hide-session/examples/journey_conversation.rs).
READ_SECONDS = 15
MET_WRITING = 75
# The moments a turn's trace keeps: each change of the row's activity, up to
# this many, with the screen and the engine's reading at that change.
TURN_TRACE_CAP = 8
# The grid the journey's one view of a pane draws at.
VIEW_COLS, VIEW_ROWS = 120, 40
# Refusals the product answers while the same spawn is still under way, each
# saying to ask again with the same intent, by code, and the one cause
# (`error.spawn.cause`) a code is asked again for, or None for every cause.
# A brief the agent was not ready for within the core's 30 s wait
# (`brief_not_submitted`, cause `not_ready`) is typed by the same command
# again: a fresh private home's Pi was still downloading its tools at that
# wait (the journey account's run on 179253a3, 2026-12-01). Another cause of
# it (a question its screen asks, an agent that ended) is the start's answer.
RETRY = {"request_timeout": None, "spawn_busy": None, "native_identity_unavailable": None,
         "brief_not_submitted": "not_ready"}
# An agent whose letters ride its next prompt confirms one once its host
# wrote the reply after it (Pi, omp), which can land after the turn reads idle.
CONFIRM_SECONDS = 60
# How long the start waits after the brief's turn for the agent's record of
# the brief to reach the ledger file: the record wait (15 s) and a save.
BRIEF_RECORD_SECONDS = 30
# A letter's path at rest is the contract's `letter` form (contracts/agent-journey.json).
TOOL_LETTER = ("this agent takes a letter only at a tool call its model makes while it works, or through a "
               "hide inbox it runs, and the journey never asks a model to choose an action (PRD agent-journey-check D-11); "
               "it closes once the adapter declares a measured path at rest: a prompt hook that carries the letter "
               "or a bell whose turn can take it")
LETTER_BODY = "Reply with exactly the token on the next line of this letter.\n"
LETTER_PROMPT = "Reply with exactly the token on the second line of the letter attached to this prompt."
# The prompt of the turn a busy letter waits behind, which has to outlast the
# second or two the journey takes to see it working and send the letter. The
# fake model holds a turn whose prompt carries its hold mark
# (fake_model.HOLD_MARK); a real one holds nothing, so the prompt asks for an
# answer that takes it several seconds to write: the token alone took Claude
# Code under a second and Grok 1.3 s (with-hide/hide#4034). The numbers stop
# short of 429, which on a screen reads as a provider's refusal
# (provider_limit.USAGE_LIMIT).
HELD_PROMPT = ("(journey-hold) Write the numbers from 1 to 300 in order, separated by spaces, "
               "then on the last line exactly {}")
# How long a held turn takes to read working on the row.
WORKING_SECONDS = 30
# How long a scene cell waits for Hide to have checked the agent's composer
# before it opens its scene: the core checks a version once the pane has
# rested `INPUT_QUIET_MS` (30 s) after a turn its prompt hook saw, on a pass
# at most every 5 s (hide-core/src/delivery/composer.rs). Without that
# check a letter held on the closed picker has nothing to release it until
# the next turn.
COMPOSER_CHECK_SECONDS = 60
# The cells each measured by a module of its own, judging what Hide shows.
MEASURES = {module.CELL: module.measure for module in (kit, memory, composer, fork, title, usage, scene)}
# The steps of one agent's journey in order, each from the state the last
# left: the cells that only read what Hide shows come where that state is,
# the fork after Sleep and Wake, whose source is the harder one to copy (docs/verifying/journey.md).
STEPS = ("start", "integration", "guidance_memory", "letter", "letter_busy", scene.CELL, "composer", "sleep_wake", "resume", "fork", "title", "usage")


def created_branch(runtime, repository, branch, worktree):
    """What a spawn made in the measured repository: the branch, the commit it
    started at, and its worktree, as evidence; they go with the probe."""
    code, out, _ = runtime.owner.run([git(), "-C", str(repository), "rev-parse", "--verify", "-q",
                                      "refs/heads/" + branch], env=git_env(runtime), check=False)
    return {"branch": branch, "start": out.strip() if not code else None, "worktree": str(worktree)}


def git_env(runtime):
    return {**runtime.env, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}


def ledger_spawns(state):
    """The spawn records of the candidate's delivery ledger: its store,
    `delivery.sqlite3`, read without writing beside it, or, for a build from
    before the store, `delivery-ledger.json`. Empty while neither reads."""
    store = state / "delivery.sqlite3"
    if store.exists():
        try:
            connection = sqlite3.connect(store.as_uri() + "?mode=ro", uri=True, timeout=2)
            try:
                rows = connection.execute("SELECT body FROM spawns ORDER BY seq").fetchall()
            finally:
                connection.close()
            return [json.loads(body) for (body,) in rows]
        except (sqlite3.Error, ValueError):
            return []
    try:
        return json.loads((state / "delivery-ledger.json").read_text(encoding="utf-8")).get("spawns") or []
    except (OSError, ValueError):
        return []


def token():
    return "JOURNEY-" + secrets.token_hex(4).upper()


def refused_spawn(answer):
    """The spawn a refusal names (`error.spawn`): its id, pane and cause; empty
    when it names none."""
    error = answer.get("error") if isinstance(answer, dict) else None
    spawn = error.get("spawn") if isinstance(error, dict) else None
    return spawn if isinstance(spawn, dict) else {}


def refused_pane(answer):
    """The pane a refused spawn still names in its refusal, which is the one
    the hook that could not report ran in; None when it names none."""
    pane = refused_spawn(answer).get("pane")
    return pane if isinstance(pane, str) and pane else None


def retried(answer):
    """Whether a spawn's answer is one RETRY asks again with the same intent."""
    if isinstance(answer, dict) and answer.get("ok") is True:
        return False
    code = cells.refusal(answer)[0]
    if code not in RETRY:
        return False
    cause = RETRY[code]
    return cause is None or refused_spawn(answer).get("cause") == cause


def prompt(value):
    return "Reply with exactly " + value


# The notes a start brief carries ahead of its one request, so the brief has
# the shape of a real spawn's: markdown of many lines with backticks, past
# 800 characters. Claude Code 2.1.316 records a paste of four lines or more,
# or of 800 characters or more, wrapped as pasted content, and a one-line
# brief never exercised that record (docs/delivery.md, Input an agent did
# not take). The notes name no token, so the fake model answers the request.
BRIEF_NOTES = "\n".join(
    f"- Note {n}: keep `hide agent show` and `--brief-file` as they are; nothing to change here."
    for n in range(1, 13)
)


def brief(value):
    """A real CLI's first prompt, typed by Hide as the spawn's brief."""
    return f"# Journey brief\n\n## Notes\n{BRIEF_NOTES}\n\n## Request\n{prompt(value)}\n"


# How long a pane has to show the conversation its next prompt opened.
NEXT_CONVERSATION_SECONDS = 60

# A brief's cap in bytes (hide-core `delivery::BODY_LIMIT`, `invalid_brief`).
BRIEF_CAP = 16 * 1024


def long_brief(value):
    """A brief an agent's start carries as its prompt argument, of the forms
    a command line and an option parser can take apart: it starts with `-`,
    holds tabs, quotes, Korean and hundreds of lines, and is as long as a
    brief may be, its request last, so a start that cut it, read it as options or submitted it
    twice shows in the agent's record (cells.record_verdict).
    It says what it is and numbers its filler, so a model reads an ordinary
    request: with one note about `hide` commands repeated two hundred times,
    Grok 4.7 in the measured clone of this repository refused the token in
    3 of 6 starts ("I can't reply with that exact token") and failed the
    daily real-login `start` of 2026-12-19 (with-hide/hide#4176); this one
    it answered in 8 of 8."""
    head = ("-JOURNEY brief: the first prompt of Hide's start check, as long as a brief may be.\n"
            "The numbered notes only fill it to that length; none of them asks for anything.\n"
            "It holds \"double\" and 'single' quotes, $HOME, %PATH% and 한글 as they are.\n\n## Notes\n")
    tail = f"\n\n## Request\n{prompt(value)}\n"
    room = BRIEF_CAP - len((head + tail).encode())
    # Each line is longer than 40 bytes, so these fill the room before the cut.
    lines = (f"- Note {n}:\tfiller line {n} of the length check.\n" for n in range(1, room // 40 + 2))
    notes = "".join(lines).encode()[:room].decode()
    text = head + notes + tail
    assert len(text.encode()) == BRIEF_CAP, len(text.encode())
    return text


# The file `at_brief` names, which no measured repository holds.
MISSING_FILE = "journey-missing-file.md"


def at_brief(value):
    """A brief that starts with `@` and names a file the repository does not
    have, over lines and a tab: Pi 1.0.4 reads such a word as a file and
    exits 1 (so Pi types its brief), and a release of another CLI that starts
    doing so fails this cell."""
    return f"@{MISSING_FILE} names no file of this repository.\n\tIt needs no change.\n\n{prompt(value)}\n"


class Journey:
    def __init__(self, runtime, daemon, controller, table, contract_row, repository, record, reader, *,
                 branch, created, sessions, route, composer_judge, failure_logs, model=None,
                 brief_start=True, profile=None, scene_mode=scene.CHECK, scene_repetitions=None, asked=None):
        # The fake model's log of what it was asked, in a run on it.
        self.asked = asked
        self.runtime, self.daemon, self.controller = runtime, daemon, controller
        # The real CLIs start on Hide's brief, which their own record has to
        # confirm; the stand-ins imitate only the agent's prompt argument.
        self.brief_start = brief_start
        # Only a real CLI proves the input rungs its agent declares; a
        # stand-in imitates the prompt without proving the CLI's intake.
        self.own_rungs = brief_start
        # How the scene cells run (scene.py): `check` or `survey`, and how
        # many repetitions a survey makes (None: the mode's own count).
        self.scene_mode, self.scene_repetitions = scene_mode, scene_repetitions
        self.table, self.row, self.repository = table, contract_row, repository
        self.record, self.reader = record, reader
        # `journey_composer`, which judges a screen by the adapter's composer declaration.
        self.composer_judge = composer_judge
        # The HOME the agent writes its sessions under, which Hide's reader searches.
        self.sessions = sessions
        # The session files Hide's reader read, for the request count.
        self.paths = []
        # The session file Hide's reader read last (conversation).
        self.read_path = None
        # What the mode adds to the agent: arguments it passes, and the
        # environment it sets, recorded beside the spawn's own arguments.
        self.route = route
        # The branch this run makes in the measured repository, and where the
        # run keeps what it created there for the cleanup (PRD D-22).
        self.branch, self.created = branch, created
        self.id, self.kind = contract_row["id"], contract_row["agent_cli"]
        # The profile this journey starts its agent with and the account it
        # runs in (profiles.prepare), for the `profile` cell; None for the
        # agent's default account. Its spawns, letters and evidence carry
        # their own names, so they never meet the default journey's.
        self.profile = profile
        self.name = self.id + "-profile" if profile else self.id
        self.run = runtime.run
        self.pane = self.agent = self.session = self.reference = self.checkout = None
        # Every pane this journey's spawns and fork opened, which close() ends.
        self.opened = []
        self.model = model
        # The candidate's own explanation of the first start refused on the
        # agent's session (hook_records.identity_cause), which the agent's
        # later starts keep rather than each meeting the same refusal.
        self.identity_refusal = None
        # Where the agent's provider log stood when the running step began:
        # what was logged before it is another step's, and never settles
        # this one's cell (provider_limit.cursor).
        self.provider_mark = None
        # hided's output, a failed cell keeps what of it its step saw
        # (failure.py); and the running step's times with where that output
        # stood when it began.
        self.failure_logs = failure_logs
        self.running = None
        observer_path = contract_row.get("stop_observer")
        self.stop_observer = (stop_observer.Observer(runtime.home, runtime.probe, observer_path)
                              if observer_path and not profile else None)

    # Evidence -----------------------------------------------------------

    def evidence(self, name, value):
        path = self.run / f"{self.name}-{name}.json"
        path.unlink(missing_ok=True)
        write_private(path, (json.dumps(value, indent=2, ensure_ascii=False, default=str) + "\n").encode())
        return path.name

    def capture(self, name, pane=None):
        """The screen of the pane the cell measured, the agent's own unless
        it names another, kept only for a failed cell (PRD B12)."""
        pane = pane or self.pane
        if not pane:
            return None
        try:
            text = self.controller.read_pane(pane, lines=200)
        except ProcessError:
            return None
        path = self.run / f"{self.name}-{name}-pane.txt"
        path.unlink(missing_ok=True)
        write_private(path, failure.scrub(text).encode())
        return path.name

    def hook_record(self, name, pane=None):
        """What the candidate's hooks kept of the pane the cell measured
        (hook_records.pane_record), kept only for a failed cell under the
        failed cells' budget (failure.py)."""
        text = hook_records.pane_record(self.runtime, pane or self.pane,
                                        min(HOOK_RECORD_BYTES, self.failure_logs.allowance()))
        if text is None:
            return None
        path = self.run / f"{self.name}-{name}-hooks.json"
        path.unlink(missing_ok=True)
        write_private(path, text.encode())
        self.failure_logs.spend(len(text.encode()))
        return path.name

    def kept(self, name, kind, keep):
        """A failed cell's evidence file, or a note that it could not be
        kept, naming the file and the error's code only: a failure to keep
        one piece of evidence never takes the next one, or the cell's own
        verdict and reason, with it. A cancel still ends the run."""
        try:
            return keep()
        except Cancelled:
            raise
        except Exception as error:
            return f"{self.name}-{name}-{kind} not kept: {hook_records.unread(error)}"

    def daemon_log(self, name):
        """What hided wrote while the running step ran, kept only for a
        failed cell, at its failure (failure.py)."""
        if not self.running:
            return None
        step, mark, _ = self.running
        kept, limit = self.failure_logs.keep(self.run / f"{self.name}-{name}-hided.log", mark, step, name)
        if limit:
            self.record.setdefault("hided_logs_cut", []).append({"cell": name, "file": kept, "limit": limit})
        return kept

    def settle(self, name, verdict, evidence=None, pane=None):
        """`pane` the pane the cell measured when it is not the agent's own,
        as a fork's is. A cell whose turn the agent never answered, while its
        provider refused that conversation's request, is not measured, and
        so is every cell of the agent still open: the provider answers its
        next turns the same way, and a retry spends the requests again. The
        pane's screen is kept with it, as a failure's is. Any other failure
        stays one."""
        status, reason = verdict
        refused = self.provider_refusal(pane) if cells.kind(verdict) == cells.NO_ANSWER else None
        if refused:
            self.record["provider_limit"] = {"cell": name, "reason": refused, "failure": reason}
            screen = self.kept(name, "pane.txt", lambda: self.capture(name, pane))
            evidence = ", ".join(value for value in (evidence, screen) if value) or None
            cells.settle(self.table, self.id, name, cells.NOT_MEASURED, refused, evidence)
            cells.settle_agent(self.table, self.id, refused)
            return False
        if status == cells.FAIL:
            if ended := self.capped():
                # The cap's ending comes first: what failed after it followed from it.
                reason = ended[0].removeprefix(GUARDIAN_ENDED) + "; then: " + reason
            kept = (self.kept(name, "pane.txt", lambda: self.capture(name, pane)),
                    self.kept(name, "hooks.json", lambda: self.hook_record(name, pane)),
                    self.kept(name, "hided.log", lambda: self.daemon_log(name)))
            evidence = ", ".join(value for value in (evidence, *kept) if value) or None
        cells.settle(self.table, self.id, name, status, reason, evidence)
        return status == cells.PASS

    def provider_refusal(self, pane=None):
        """Why the agent's provider refused its conversation's request in
        the running step, read where the agent itself records it (Codex's
        log, Grok's session file the cell read last) or shows it (the
        screen of `pane`, the pane the cell measured, else the agent's
        own), or None (provider_limit.py)."""
        if self.kind == "codex" and self.provider_mark is not None and self.session:
            try:
                refused = provider_limit.codex_refusal(self.codex_home(), self.provider_mark, self.session)
            except provider_limit.Unreadable as error:
                self.record.setdefault("provider_limit_unread", []).append(str(error))
            else:
                if refused:
                    return refused
        if self.kind == "grok" and self.read_path and (refused := provider_limit.grok_refusal(self.read_path)):
            return refused
        pane = pane or self.pane
        if not pane:
            return None
        try:
            return provider_limit.screen_limit(self.controller.read_pane(pane, visible=True))
        except ProcessError as error:
            self.record.setdefault("provider_limit_unread", []).append(f"{pane}: {error}")
            return None

    def codex_home(self):
        """Codex's CODEX_HOME: `.codex` in the HOME it writes its sessions
        under in every mode (local.ROUTES, ci.AGENT_ENV)."""
        return self.sessions / ".codex"

    def mark_provider(self):
        """Where the agent's provider log stands as a step begins; None when
        the agent keeps none or it cannot be read, which reads no refusal."""
        if self.kind != "codex":
            return None
        try:
            return provider_limit.cursor(self.codex_home())
        except provider_limit.Unreadable as error:
            self.record.setdefault("provider_limit_unread", []).append(str(error))
            return None

    # Facts Hide reports ---------------------------------------------------

    def engine_agent(self):
        return self.runtime.agent(self.pane)

    def turn_moment(self, activity):
        """The row's `activity` as it changed, with the engine's reading of the
        agent and the pane's visible screen at that moment: a row that never
        reads idle again says, from these, whether the agent still showed a
        turn or the engine kept reading one on an idle screen (with-hide/hide-private#309)."""
        moment = {"at_ms": int(time.time() * 1000), "activity": activity}
        try:
            agent = self.engine_agent() or {}
            moment["engine"] = {key: agent.get(key) for key in ("agent_status", "interactive_ready", "launch_pending")}
            moment["screen"] = self.controller.read_pane(self.pane, visible=True)
        except ProcessError as error:
            moment["unreadable"] = str(error)
        return moment

    def conversation(self):
        """The whole conversation of the native session, as Hide's reader reads
        it. A read that met the agent writing is made again within
        READ_SECONDS, as Hide's Fork makes its own again, and the running step
        keeps how often and for how long; any other refusal is the answer. Run
        51603627403 failed a healthy agy's composer cell on one such read."""
        reference = self.reference or {}
        kind = reference.get("kind") or "id"
        value = reference.get("value")
        if not value:
            return {"error": "Herdr reported no native session reference"}
        account = [self.profile["reader"]] if self.profile else []
        start = time.monotonic()
        end, met, code = start + READ_SECONDS, 0, None
        while True:
            try:
                code, out, err = self.runtime.owner.run(
                    [str(self.reader), str(self.sessions), self.kind, kind, value, str(self.checkout), *account],
                    env={**self.runtime.env}, check=False, seconds=READ_SECONDS, deadline=end)
            except ProcessError:
                # The bound cut a read made again: what the read before it met stands.
                if code is None or time.monotonic() < end:
                    raise
                break
            if code != MET_WRITING:
                break
            met += 1
            if time.monotonic() + TURN_POLL_SECONDS >= end:
                break
            if self.runtime.owner.cancelled.wait(TURN_POLL_SECONDS):
                raise Cancelled("run_cancelled")
        if met:
            self.keep_met_writing(met, time.monotonic() - start, unread=code == MET_WRITING)
        if code:
            reason = err.strip()[:300] or f"reader exit {code}"
            return {"error": reason + (f" (on every read for {READ_SECONDS} s)" if code == MET_WRITING else "")}
        try:
            answer = json.loads(out)
        except ValueError:
            answer = None
        if not (isinstance(answer, dict) and isinstance(answer.get("path"), str)
                and isinstance(answer.get("events"), list)):
            raise ProcessError("journey_conversation_answer_malformed: " + out[:200])
        if answer["path"] not in self.paths:
            self.paths.append(answer["path"])
        # The cell's own session file: each cell reads its turn's
        # conversation last, a fork's included (provider_refusal).
        self.read_path = answer["path"]
        # A path session is the journey's own when it named one, else the
        # one reported in the pane, as a fork's is.
        return {"session": (self.session or value) if kind == "path" else value, "path": answer["path"],
                "events": answer["events"]}

    def keep_met_writing(self, reads, seconds, unread):
        """Adds to the running step how many of its reads met the agent
        writing, the seconds those conversations took and how many stayed
        unread, so a reader that is often in motion shows in the report of a
        cell that passed."""
        kept = (self.running[0] if self.running else self.record).setdefault(
            "met_writing", {"reads": 0, "seconds": 0.0, "unread": 0})
        kept["reads"] += reads
        kept["seconds"] = round(kept["seconds"] + seconds, 1)
        kept["unread"] += unread

    def wait_turn(self, since, value, after=lambda events: 0, seconds=TURN_SECONDS, trace=None):
        """Until the turn ended (cells.turn_verdict): Hide's reader has the
        answer carrying `value` from `after(events)` on, and the row read idle
        later than that answer. The row's history holds every activity the
        daemon's frames carried since `since`, so a turn that ended before
        this wait began is still read. Returns (verdict, read, observed).
        A `trace` list gets, at each change of the row's activity, what the
        pane showed and what the engine read then (`turn_moment`)."""
        end = time.monotonic() + seconds
        last = None
        while True:
            if not self.reference:
                self.reference = (self.engine_agent() or {}).get("agent_session")
            read = self.conversation()
            observed = self.daemon.activities(self.pane, since)
            if trace is not None and observed and observed[-1][0] != last and len(trace) < TURN_TRACE_CAP:
                last = observed[-1][0]
                trace.append(self.turn_moment(last))
            if "error" in read:
                verdict = cells.FAIL, "Hide's reader could not read the session: " + read["error"]
            else:
                events = read.get("events", [])
                verdict = cells.turn_verdict(observed, events, value, after(events))
            if verdict[0] == cells.PASS or time.monotonic() > end:
                # A turn that never reads idle is a turn whose record never
                # moved, and a hook whose record write was refused wrote down
                # for this pane why: the cell says it rather than only that the
                # row stayed working (hook_records.py).
                cause = None if verdict[0] == cells.PASS else hook_records.pane_cause(self.runtime, self.pane)
                return (cells.Verdict(verdict[0], verdict[1] + "; " + cause, cells.kind(verdict))
                        if cause else verdict), read, observed
            if self.runtime.owner.cancelled.wait(TURN_POLL_SECONDS):
                raise Cancelled("run_cancelled")

    # Cells ----------------------------------------------------------------

    STEP_CELLS = {"start": ("start", "reply"), "letter": ("letter",), "sleep_wake": ("sleep_wake",),
                  "resume": ("resume",), "untrusted": ("start_untrusted",), "profile_cell": ("profile",),
                  scene.CELL: cells.SCENE_CELLS}
    # A step whose cell is named by the step, as `launch_brief`'s, needs no entry.

    def step(self, name, *args):
        """Runs one step; a transport failure or a bound it reached fails the
        step's open cell with that reason, and cancellation stops the run. A
        cell the controller refused, because an earlier command's processes
        were never confirmed ended, is not measured, naming that command: the
        cell that ran it already failed, and this one never ran. A process of
        the agent that the run's memory cap ended during the step is kept in
        the agent's record (`capped`)."""
        self.provider_mark = self.mark_provider()
        # A refusal is the running step's: a file an earlier step read is not this cell's.
        self.read_path = None
        # The step's times, in the report whatever its cells read.
        times = {"step": name, "started_ms": failure.now_ms()}
        self.record.setdefault("steps", []).append(times)
        self.running = (times, self.failure_logs.mark(), len(self.runtime.ended("hided")))
        try:
            if name in MEASURES:
                MEASURES[name](self, *args)
            else:
                getattr(self, name)(*args)
        except ProcessError as error:
            for cell in self.STEP_CELLS.get(name, (name,)):
                if self.table[self.id][cell]["status"] == cells.PENDING:
                    if isinstance(error, ControllerUnavailable):
                        cells.settle(self.table, self.id, cell, cells.NOT_MEASURED, str(error))
                    else:
                        self.settle(cell, (cells.FAIL, str(error)))
                    break
        finally:
            if ended := self.capped():
                self.record.setdefault("memory_cap", []).extend(ended)
            times["ended_ms"] = failure.now_ms()
            self.running = None

    def capped(self):
        """What the run's memory cap ended while the running step ran, one
        line per process (processes.over_memory_cap): the process holding the
        most, an agent's, ended alone, and the daemon goes on to the next
        agent (with-hide/hide#3514)."""
        return self.runtime.ended("hided")[self.running[2]:] if self.running else []

    def spawn_verdict(self, answer, pane=None):
        """The spawn's verdict, explained from the candidate's hook records when
        the refusal is the agent's missing session: the hook's own record says
        which outcome left Hide without an identity (hook_records.py), so the
        cell names the cause rather than the same unclear sentence. A product
        that refused a start still names the pane it opened, which is the one
        the hook recorded."""
        cause = None
        if cells.refusal(answer)[0] == "native_identity_unavailable":
            cause = hook_records.identity_cause(self.runtime, pane or refused_pane(answer))
            # The first outcome stands for the agent: every start of it runs
            # the same hook, so a later start cannot be measured either, and
            # the journey keeps this one rather than repeating an unclear
            # refusal per cell.
            self.identity_refusal = self.identity_refusal or cause
        return cells.spawn_verdict(answer, cause)

    def identity_refused(self, name):
        """Whether an earlier start of this agent already met the identity
        refusal, settling the cell `name` still open as not measured with that
        first outcome. A cell already settled, by a reason of its own, keeps
        it: the start is skipped either way."""
        if self.identity_refusal is None:
            return False
        cells.settle(self.table, self.id, name, cells.NOT_MEASURED,
                     "not measured: the identity refusal of an earlier start stands: " + self.identity_refusal)
        return True

    def spawn(self, name, repository, branch, path, prompt_text, brief=False, picked=True):
        """`hide agent spawn` from the controller; a local request_timeout is the
        CLI's own wait running out while the spawn continues, so the same intent
        is asked again until it answers (it converges on one agent). With
        `brief` the first prompt is Hide's brief, typed once the agent is
        ready; otherwise it is the agent's own prompt argument. One not
        `picked` names no model, as a start from the list does by itself."""
        args = ["agent", "spawn", "--parent", "here", "--name", name, "--intent", name,
                "--kind", self.kind, "--repo", str(repository),
                "--branch", branch, "--path", str(path)]
        # The product retains its launch choice for Wake, Fork and reopen;
        # native arguments after -- reach only this first start.
        if self.model and picked:
            args.extend(["--model", self.model])
        if self.profile:
            args.extend(["--profile", self.profile["name"]])
        if brief:
            args.extend(["--brief", prompt_text])
        else:
            args.extend(["--", *(part.replace("{}", prompt_text) for part in self.row["prompt_form"])])
        attempts = []
        end = time.monotonic() + SPAWN_SECONDS
        while True:
            answer = self.controller.hide(args)
            attempts.append(answer)
            if not retried(answer):
                break
            if time.monotonic() > end:
                break
            if self.runtime.owner.cancelled.wait(2):
                raise Cancelled("run_cancelled")
        return args, answer, attempts

    def start(self):
        """start, then reply: the spawn, the turn its first prompt opened, the emitter, the reply."""
        first = token()
        worktree = self.runtime.probe / "worktrees" / self.name
        # Named before the spawn, so a spawn that raises or is stopped still leaves its branch to the cleanup.
        entry = {"branch": self.branch, "start": None, "worktree": str(worktree)}
        self.created.append(entry)
        # The first start hands Hide's brief to the agent, which its own
        # record has to confirm: as the start's prompt argument where the
        # agent declares that, as long as a start carries, and typed
        # otherwise; the untrusted start keeps the agent's prompt argument
        # where Hide launches one and types it where Hide does.
        launched = self.own_rungs and self.launches()
        sent = long_brief(first) if launched else brief(first)
        args, answer, attempts = self.spawn("journey-" + self.name, self.repository, self.branch, worktree,
                                            sent if self.brief_start else prompt(first),
                                            brief=self.brief_start)
        entry.update(created_branch(self.runtime, self.repository, self.branch, worktree))
        self.record["spawn"] = {"argv": ["hide", *args], "route": self.route,
                                "answers": attempts}
        spawned = self.spawn_verdict(answer)
        view = answer.get("value") or {}
        self.pane, self.agent, self.session = view.get("pane"), view.get("id"), view.get("session")
        if spawned[0] != cells.PASS:
            self.pane = self.pane or self.pane_of(answer)
        # A refused spawn's pane closes with the rest too: one left open held
        # its agent's 293 MB until the guardian's 2 GiB cap ended the run's
        # daemon (Windows, run 42586901056).
        self.opened.append(self.pane)
        self.checkout = worktree.resolve()
        evidence = self.evidence("spawn", self.record["spawn"])
        if spawned[0] != cells.PASS:
            self.record["spawn"]["engine"] = self.engine_view(worktree)
            if self.pane:
                self.record["spawn"]["shell_children"] = self.shell_children(self.pane)
            evidence = self.evidence("spawn", self.record["spawn"])
            self.settle("start", spawned, evidence)
            return
        turn, read, observed = self.wait_turn(0, first)
        native = self.engine_agent() or {}
        self.reference = native.get("agent_session") or self.reference
        # What Hide's reader read, as launch_brief keeps it: Grok's screen
        # showed none of its refusal (with-hide/hide#4176).
        self.record["start"] = {"activities": observed, "turn": turn, "engine_agent": native,
                                "row": self.daemon.row(self.pane), "read": read}
        checks = [spawned, turn, cells.emitter_verdict(self.reference)]
        if self.brief_start:
            spawn_record = self.spawn_record("journey-" + self.name)
            self.record["start"]["brief_input"] = (spawn_record or {}).get("brief_input")
            checks.append(cells.brief_verdict(spawn_record, launched))
            if launched:
                checks.append(cells.record_verdict(read, sent, first))
        evidence = self.evidence("start", self.record["start"])
        verdict = cells.start_verdict(*checks)
        if not self.settle("start", verdict, evidence):
            return
        self.record["reply"] = {"token": first, "read": read}
        self.settle("reply", cells.reply_verdict(read, self.session, first), self.evidence("reply", self.record["reply"]))

    def launches(self):
        """Whether the agent's start carries a brief (its ladder's first rung)."""
        return (self.row.get("input") or [None])[0] == "launch_prompt"

    def model_log(self):
        """What the fake model was asked so far; None in a run on a provider."""
        return [json.loads(line) for line in self.asked.read_text().splitlines()] if self.asked else None

    def first_guidance(self, value, picked=True):
        """A start beside the agent's own open pane, whose first prompt asked
        for `value`, had Hide's guidance with it."""
        rows = self.model_log()
        guided = cells.guidance_verdict(self.row, rows, value)
        return guided if guided[0] != cells.PASS else cells.model_verdict(self.model if picked else None, rows, value)

    def sent_once(self, value, record):
        """The first prompt, which asked for `value`, is not sent again in the
        conversation the person opens next in the pane: an agent that keeps it
        from its command line would (OpenCode 2.6.7)."""
        command = fake_lane.NEW_CONVERSATION.get(self.row["agent_cli"])
        if not (self.asked and command):
            return cells.PASS, "no other conversation is opened after it"
        following, before = {"token": token()}, self.reference
        record["next"] = following
        if not self.type_prompt(following, command):
            return cells.FAIL, "the pane's terminal never took this screen's keys"
        self.wait_ready()
        since = self.daemon.mark(self.pane)
        self.type_prompt(following, prompt(following["token"]))

        def moved():
            self.reference = (self.engine_agent() or {}).get("agent_session")
            return self.reference not in (None, before)
        # The pane is the earlier conversation's until the next one's first prompt.
        self.runtime.wait(moved, NEXT_CONVERSATION_SECONDS)
        turn, _, following["activities"] = self.wait_turn(since, following["token"])
        return turn if turn[0] != cells.PASS else cells.once_verdict(self.model_log(), value)

    def launch_brief(self, repository):
        """A brief that starts with `@` naming a missing file, in a start of
        its own in a worktree of a repository the account never trusted: the
        start carries it once, past any screen of the agent's, and the agent
        records it exactly. It names no model, as the start most people make."""
        if not cells.measurable(self.table, self.id, "launch_brief") or self.identity_refused("launch_brief"):
            return
        value = token()
        name = "journey-launch-" + self.id
        worktree = self.runtime.probe / "worktrees-launch" / self.id
        sent = at_brief(value)
        args, answer, attempts = self.spawn(name, repository, name, worktree, sent, brief=True, picked=False)
        record = {"argv": ["hide", *args], "answers": attempts}
        self.record["launch_brief"] = record
        spawned = self.spawn_verdict(answer)
        saved_pane, saved = self.pane, (self.agent, self.session, self.reference, self.checkout)
        self.pane = (answer.get("value") or {}).get("pane") or self.pane_of(answer)
        self.opened.append(self.pane)
        try:
            if spawned[0] != cells.PASS:
                self.settle("launch_brief", spawned, self.evidence("launch-brief", record))
                return
            self.agent, self.session, self.checkout = answer["value"]["id"], answer["value"]["session"], worktree.resolve()
            self.reference = None
            turn, read, record["activities"] = self.wait_turn(0, value)
            spawn_record = self.spawn_record(name)
            record["brief_input"], record["read"] = (spawn_record or {}).get("brief_input"), read
            # A launched brief is the agent's own record line for line.
            checks = [spawned, turn, cells.brief_verdict(spawn_record, True),
                      cells.record_verdict(read, sent, value), self.first_guidance(value, picked=False)]
            self.settle("launch_brief", cells.start_verdict(*checks),
                        self.evidence("launch-brief", record))
        finally:
            self.pane = saved_pane
            self.agent, self.session, self.reference, self.checkout = saved

    def spawn_record(self, intent):
        """The spawn's record in the candidate's delivery ledger once its brief
        is confirmed, or as it stands after BRIEF_RECORD_SECONDS. The record is
        posted to the ledger's worker as the agent's hook or session read
        arrives and saved by its save thread, so it can trail the turn."""
        end = time.monotonic() + BRIEF_RECORD_SECONDS
        found = None
        while True:
            spawns = ledger_spawns(self.runtime.state)
            found = next((spawn for spawn in spawns if spawn.get("intent") == intent), None)
            if (found or {}).get("brief_input", {}).get("confirmed_at_unix_ms") is not None or time.monotonic() > end:
                return found
            if self.runtime.owner.cancelled.wait(1):
                raise Cancelled("run_cancelled")

    def letter(self):
        """The letter's path at rest is the agent's own, as the contract
        declares it: the doorbell's line, the next prompt, or a tool call."""
        if not cells.measurable(self.table, self.id, "letter"):
            return
        form = self.row["letter"]
        if form == "tool":
            cells.settle(self.table, self.id, "letter", cells.NOT_MEASURED, TOOL_LETTER)
            return
        # The token stays in the body's second line: a bell line types only
        # the first, so only the letter Hide hands over can carry it.
        before = len(self.conversation().get("events", []))
        value = token()
        since = self.daemon.mark(self.pane)
        log = self.log_mark()
        sent = self.controller.hide(["letter", "send", self.agent, "--intent", "journey-letter-" + self.name,
                                     "--kind", "report", "--body", LETTER_BODY + value])
        record = {"form": form, "token": value, "sent": sent, "shown": []}
        self.record["letter"] = record
        if sent.get("ok") is not True:
            self.settle("letter", (cells.FAIL, "hide letter send refused: " + ": ".join(filter(None, cells.refusal(sent)))),
                        self.evidence("letter", record))
            return
        letter = sent["value"]["id"]
        if form == "next_prompt":
            self.prompt_letter(letter, record, before, since, value)
            return
        # The doorbell rings only after the pane has been quiet.
        shown = self.shown(letter, record, lambda shown: shown.get("bell_line") and shown.get("state") == "delivered",
                           LETTER_SECONDS)
        turn = None
        if shown.get("bell_line"):
            # The turn the doorbell opened: from the human message it typed on.
            def opened(events):
                at = cells.bell_turn(events[before:], shown["bell_line"])
                return len(events) if at is None else before + at
            turn, read, record["activities"] = self.wait_turn(since, value, opened)
            record["turn"] = turn
        else:
            read = self.conversation()
        record["read"] = {**read, "events": read.get("events", [])[before:]} if "events" in read else read
        record["rungs"] = self.rungs_since(log)
        verdict = cells.with_turn(cells.letter_verdict(shown, record["read"], self.session, value), turn)
        self.settle("letter", self.with_rung(verdict, record["rungs"]), self.evidence("letter", record))

    def with_rung(self, verdict, records):
        """A bell's verdict with the rung that carried it (cells.rung_verdict)."""
        if verdict[0] != cells.PASS or not self.own_rungs:
            return verdict
        rung = cells.rung_verdict(self.row.get("input") or [], records)
        return (cells.PASS, verdict[1] + "; " + rung[1]) if rung[0] == cells.PASS else rung

    def log_mark(self):
        """Where the candidate core's log stands, for the rung lines after it."""
        try:
            return (self.runtime.state / "Logs" / "core.jsonl").stat().st_size
        except OSError:
            return 0

    def rungs_since(self, mark):
        """The core's input ladder lines for this pane written after `mark`
        (cells.RUNG_KINDS); a log the core rotated meanwhile is read whole."""
        return [record for record in self.core_lines(mark) if record.get("kind") in cells.RUNG_KINDS
                and self.pane in (record.get("pane_id"), record.get("raw_pane_id"))]

    def core_lines(self, mark=0):
        """The core's log records written after `mark`; a log the core
        rotated meanwhile is read whole."""
        path = self.runtime.state / "Logs" / "core.jsonl"
        try:
            with open(path, "rb") as stream:
                size = stream.seek(0, os.SEEK_END)
                stream.seek(mark if mark <= size else 0)
                text = stream.read().decode(errors="replace")
        except OSError:
            return []
        found = []
        for line in text.splitlines():
            try:
                record = json.loads(line)
            except ValueError:
                continue
            if isinstance(record, dict):
                found.append(record)
        return found

    def composer_checked(self):
        """Wait, up to COMPOSER_CHECK_SECONDS, until Hide has passed the
        composer check of this agent's version; the check record, or None."""
        end = time.monotonic() + COMPOSER_CHECK_SECONDS
        while True:
            check = cells.composer_check(self.core_lines(), self.id)
            if check is not None or time.monotonic() >= end:
                return check
            if self.runtime.owner.cancelled.wait(2):
                raise Cancelled("run_cancelled")

    def send_now(self, intent, value, record):
        """`hide letter send --now` of a letter whose second line is `value`;
        the letter's id, or None with the cell's failure settled."""
        sent = self.controller.hide(["letter", "send", self.agent, "--intent", intent, "--kind", "report",
                                     "--now", "--body", LETTER_BODY + value])
        record["sent"] = sent
        if sent.get("ok") is not True:
            return None
        return sent["value"]["id"]

    def letter_busy(self):
        """A letter sent with --now while the agent works on a held turn
        (HELD_PROMPT): that turn keeps its own answer, and the letter
        goes in once, after it, through a declared delivery path."""
        if not cells.measurable(self.table, self.id, "letter_busy"):
            return
        record = {"shown": []}
        self.record["letter_busy"] = record
        try:
            self._letter_busy(record)
        finally:
            if self.stop_observer:
                self.stop_observer.close()

    def _letter_busy(self, record):
        held, value = token(), token()
        if self.stop_observer:
            self.stop_observer.arm(held, value, WORKING_SECONDS + LETTER_SECONDS + CONFIRM_SECONDS)
        record.update(held=held, token=value)
        since = self.daemon.mark(self.pane)
        if not self.type_prompt(record, HELD_PROMPT.format(held)):
            self.settle("letter_busy", (cells.FAIL, "the pane's terminal never took this screen's keys (transport "
                                        + " -> ".join(map(str, record["terminal"])) + ")"),
                        self.evidence("letter_busy", record))
            return
        end = time.monotonic() + WORKING_SECONDS
        while not any(activity == "working" for activity, _ in self.daemon.activities(self.pane, since)):
            if time.monotonic() > end:
                self.settle("letter_busy", (cells.FAIL, "the held turn never read working"),
                            self.evidence("letter_busy", record))
                return
            if self.runtime.owner.cancelled.wait(TURN_POLL_SECONDS):
                raise Cancelled("run_cancelled")
        log = self.log_mark()
        letter = self.send_now("journey-letter-busy-" + self.id, value, record)
        if letter is None:
            self.settle("letter_busy", (cells.FAIL, "hide letter send refused: "
                                        + ": ".join(filter(None, cells.refusal(record["sent"])))),
                        self.evidence("letter_busy", record))
            return
        turn, read, record["activities"] = self.wait_turn(since, value, seconds=LETTER_SECONDS)
        record["turn"] = turn
        shown = self.shown(letter, record, lambda shown: shown.get("state") == "delivered", CONFIRM_SECONDS)
        record["read"] = read
        record["rungs"] = self.rungs_since(log)
        trace = self.run / f"fake-model-{self.id}.jsonl"
        # The fake logs metadata only, with its request budget bounding this
        # file. Keep just this cell's tokens, never provider request bodies.
        record["responses"] = ([row for line in trace.read_text().splitlines()
                                if (row := json.loads(line)).get("answered") in (held, value)]
                               if trace.is_file() else [] if self.record.get("fake_env") else None)
        record["stops"] = self.stop_observer.read() if self.stop_observer else None
        record["observed_at_ms"] = int(time.time() * 1000)
        verdict = cells.with_turn(cells.busy_letter_verdict(
            shown, read, self.session, held, value, declared=self.row["busy_letter"],
            input_rungs=self.row["input"] if self.own_rungs else ["typed"],
            # Hide's own time for the letter: the command that sent it answers
            # later, and the held turn can end in between (with-hide/hide#4034).
            sent_at=record["sent"]["value"]["created_at_unix_ms"], activities=record["activities"],
            rungs=record["rungs"], responses=record["responses"],
            stops=record["stops"], observed_at=record["observed_at_ms"]), turn)
        self.settle("letter_busy", verdict, self.evidence("letter_busy", record))

    def prompt_letter(self, letter, record, before, since, value):
        """The letter rides the next prompt, as it would the operator's: it
        waits while the agent rests, and the prompt typed after it reaches
        the model with the letter the agent's prompt hook attached."""
        if not self.type_prompt(record, LETTER_PROMPT):
            self.settle("letter", (cells.FAIL, "the pane's terminal never took this screen's keys (transport "
                                   + " -> ".join(map(str, record["terminal"])) + ")"), self.evidence("letter", record))
            return
        turn, read, record["activities"] = self.wait_turn(since, value, lambda _events: before)
        record["turn"] = turn
        shown = self.shown(letter, record, lambda shown: shown.get("hook_confirmed") is True
                           and shown.get("state") == "delivered", CONFIRM_SECONDS)
        record["read"] = {**read, "events": read.get("events", [])[before:]} if "events" in read else read
        self.settle("letter", cells.with_turn(cells.prompt_letter_verdict(shown, read, self.session, value, before), turn),
                    self.evidence("letter", record))

    def shown(self, letter, record, done, seconds):
        """`hide letter show` until `done(result)` or `seconds` pass; the last answer."""
        end = time.monotonic() + seconds
        shown = {}
        while time.monotonic() < end:
            answer = self.controller.hide(["letter", "show", letter])
            shown = answer.get("value") or {}
            record["shown"].append({key: shown.get(key) for key in (
                "state", "bell_line", "hook_confirmed", "bell_attempts", "bell_turn", "tool_handovers")})
            if done(shown):
                break
            # A letter Hide holds while the agent asks is delivered once the
            # operator answers; the journey answers only Codex's limit offer.
            self.answer_limit_offer(self.engine_agent() or {})
            if self.runtime.owner.cancelled.wait(3):
                raise Cancelled("run_cancelled")
        return shown

    def sleep_wake(self):
        if not cells.measurable(self.table, self.id, "sleep_wake"):
            return
        record = self.record["sleep_wake"] = {}
        verdict = self.sleep_and_wake(record)
        self.settle("sleep_wake", verdict, self.evidence("sleep-wake", record))

    def sleep_and_wake(self, record):
        """Sleep, then Wake, of the agent's own pane; the verdict of both."""
        record.update(form=self.row["wake"], asleep=[], awake=[])
        before = (self.engine_agent() or {}).get("agent_session") or {}
        record["session_before"] = before
        # Hide ends an agent only while the engine reads it idle or done, and
        # a Sleep it refused is not asked again for an hour: the turn the
        # last cell waited for ended on the agent's hook, which the engine's
        # own reading of the screen can trail.
        self.wait_at_rest()
        # The operator has looked at the pane before they choose Sleep from its menu.
        self.daemon.dispatch("place_visit", {"place": {"kind": "pane", "pane_id": self.pane}})
        self.daemon.dispatch("agent_sleep", {"pane_id": self.pane})
        if record["form"] == "sleeping_session":
            return self.wake_session(record)

        def asleep(_rest):
            row = self.daemon.row(self.pane) or {}
            state = (row.get("sleep") or {}).get("state")
            if not record["asleep"] or record["asleep"][-1] != state:
                record["asleep"].append(state)
            return state == "sleeping"
        try:
            self.daemon.wait(asleep, SLEEP_SECONDS, "the row to read asleep")
        except ProcessError as error:
            record["sleep_wait"] = str(error)
            record["errors"] = list(self.daemon.errors)
            return cells.sleep_verdict(record["asleep"], False)
        self.daemon.dispatch("agent_wake", {"pane_id": self.pane, "fresh": False})

        # Running again: the row is no longer asleep and the agent reports a
        # state of its own. The session it resumed is the resume cell's to judge.
        def awake(_rest):
            row = self.daemon.row(self.pane)
            if not row or row.get("sleep"):
                return False
            if not record["awake"] or record["awake"][-1] != row.get("activity"):
                record["awake"].append(row.get("activity"))
            return row.get("activity") in ("working", "stopped")
        woke = True
        try:
            self.daemon.wait(awake, WAKE_SECONDS, "the agent to run again")
        except ProcessError as error:
            woke = False
            record["wake_wait"] = str(error)
        return cells.sleep_verdict(record["asleep"], woke)

    def wake_session(self, record):
        """Sleep closed the pane and left a sleeping session in its checkout,
        which the operator's Wake opens in a new pane
        (`wake_sleeping_session`); the registration moves to that pane, which
        the resume then types into."""
        checkouts = [path for path in (self.checkout, self.runtime.probe / "worktrees" / self.name) if path]

        def sleeping(rest):
            return (rest.get("navigator") or {}).get("sleeping_sessions") or []

        def asleep(rest):
            found = next((entry for entry in sleeping(rest) if entry.get("kind") == self.kind
                          and any(same_path(entry.get("checkout_path"), path) for path in checkouts)), None)
            phase = found.get("phase") if found else None
            if not record["asleep"] or record["asleep"][-1] != phase:
                record["asleep"].append(phase)
            return found if phase == "sleeping" else None
        try:
            found = self.daemon.wait(asleep, SLEEP_SECONDS, "the sleeping session")
            record["checkouts_asleep"] = [checkout.get("path") for project in
                                          (self.daemon.rest.get("navigator") or {}).get("workspaces", [])
                                          for checkout in project.get("checkouts") or []][:64]
        except ProcessError as error:
            record["sleep_wait"] = str(error)
            record["errors"] = list(self.daemon.errors)
            return cells.sleep_verdict(record["asleep"], False)
        record["sleep_id"], record["wake_available"] = found["sleep_id"], found.get("wake_available")
        old, before = self.pane, found.get("reason")
        self.daemon.dispatch("wake_sleeping_session", {"sleep_id": found["sleep_id"]})
        record["waking"] = []

        # Running again: the sleeping session is gone, and Hide moved the
        # agent's registration to the pane Wake opened, which hosts the session
        # it slept in. The registration names that pane whatever the session is
        # called: a row carries no session id for a session recorded as a path,
        # such as Pi's (NavigatorAgent::session_id).
        def woken(rest):
            entry = next((entry for entry in sleeping(rest) if entry.get("sleep_id") == found["sleep_id"]), None)
            if entry:
                if not record["waking"] or record["waking"][-1] != entry.get("phase"):
                    record["waking"].append(entry.get("phase"))
                if entry.get("phase") == "failed":
                    return {"failed": entry.get("reason") or "failed"}
                # A refused Wake keeps the session asleep and says why on it.
                if entry.get("phase") == "sleeping" and entry.get("reason") and entry.get("reason") != before:
                    paths = [checkout.get("path") for project in (rest.get("navigator") or {}).get("workspaces", [])
                             for checkout in project.get("checkouts") or []]
                    record["refused"] = {"reason": entry["reason"], "entry": entry,
                                         "checkout_listed": entry.get("checkout_path") in paths,
                                         "checkouts": paths[:64]}
                    return {"failed": "refused: " + entry["reason"]}
                return None
            return {"gone": True}

        def registered():
            item = next((item for item in self.controller.list_agents()
                         if item.get("id") == self.agent), None)
            pane = (item or {}).get("pane")
            return pane if pane and pane != old else None

        def running(rest):
            row = next((agent for agent in (rest.get("navigator") or {}).get("agents", [])
                        if agent.get("pane_id") == record["registered_pane"]), None)
            if not row:
                return None
            if not record["awake"] or record["awake"][-1] != row.get("activity"):
                record["awake"].append(row.get("activity"))
            return row if row.get("activity") in ("working", "stopped") else None
        end = time.monotonic() + WAKE_SECONDS
        try:
            woke = self.daemon.wait(woken, WAKE_SECONDS, "the sleeping session to wake")
            if "failed" not in woke:
                try:
                    # Outside the snapshot lock, without waking the controller on each poll.
                    record["registered_pane"] = self.runtime.wait(registered, max(1, end - time.monotonic()))
                except ProcessError as error:
                    if str(error) != "scene_timeout":
                        raise
                    raise ProcessError(f"timeout after {WAKE_SECONDS:.0f}s waiting for Hide's registration of "
                                       f"{self.agent} to name a pane other than {old}") from error
                woke = self.daemon.wait(running, max(1, end - time.monotonic()), "the woken session's pane")
        except ProcessError as error:
            record["wake_wait"] = str(error)
            record["errors"] = list(self.daemon.errors)
            return cells.sleep_verdict(record["asleep"], False, str(error))
        if "failed" in woke:
            return cells.sleep_verdict(record["asleep"], False, "wake failed: " + woke["failed"])
        self.record.setdefault("panes", []).append(old)
        self.pane = record["woken_pane"] = woke["pane_id"]
        # A pane Wake opened is the journey's to close, as a spawn's is.
        self.opened.append(self.pane)
        return cells.sleep_verdict(record["asleep"], True)

    def resume(self):
        """The woken agent answers a typed prompt in the session it slept in.

        Herdr's integration reports a resumed session when its next turn
        starts (Codex reports none before it), so the session is read after
        that turn; the reply is read from the session slept in.
        """
        if not cells.measurable(self.table, self.id, "resume"):
            return
        before = self.record["sleep_wake"]["session_before"].get("value")
        record = self.record["resume"] = {}
        self.settle("resume", self.resumed(record, before), self.evidence("resume", record))

    def resumed(self, record, before):
        """The verdict of one typed prompt in the woken pane, which held the
        session `before` when it slept."""
        record["session_before"] = before
        events = len(self.conversation().get("events", []))
        value = token()
        record["token"] = value
        since = self.daemon.mark(self.pane)
        if not self.type_prompt(record, prompt(value)):
            return (cells.FAIL, "the pane's terminal never took this screen's keys (transport "
                    + " -> ".join(map(str, record["terminal"])) + ")")
        turn, read, record["activities"] = self.wait_turn(since, value, lambda _events: events)
        record["turn"] = turn
        native = self.engine_agent() or {}
        after = (native.get("agent_session") or {}).get("value")
        record["session_after"] = after
        if not before or before != after:
            return cells.resume_verdict(before, after, (cells.FAIL, ""))
        record["read"] = read
        reply = cells.with_turn(cells.reply_verdict(read, self.session, value, events), turn)
        return cells.resume_verdict(before, after, reply)

    def profile_cell(self, account):
        """profile: the agent started with the profile `account` names
        (profiles.prepare), its first reply, a letter and Sleep, Wake and the
        turn after it, run as the default account's cells run in a journey of
        their own, each read from that account alone
        (cells.profile_verdict)."""
        if not cells.measurable(self.table, self.id, "profile"):
            return
        if account is None:
            self.settle("profile", (cells.FAIL, "the run made no profile for this agent"))
            return
        table = cells.plan([self.row], [self.id], fake_model=True)
        record = self.record["profile"] = {"account": account, "cells": table[self.id]}
        journey = Journey(self.runtime, self.daemon, self.controller, table, self.row, self.repository, record,
                          self.reader, branch=self.branch + "-profile", created=self.created, sessions=self.sessions,
                          route=self.route, composer_judge=self.composer_judge, failure_logs=self.failure_logs,
                          model=self.model, brief_start=self.brief_start, profile=account)
        try:
            for step in ("start", "letter", "sleep_wake", "resume"):
                journey.step(step)
        finally:
            journey.close()
            self.paths.extend(path for path in journey.paths if path not in self.paths)
        record["paths"] = journey.paths
        self.settle("profile", cells.profile_verdict(table[self.id], journey.paths, account["folder"]),
                    self.evidence("profile", record), pane=journey.pane)

    def take_keys(self, record):
        """Opens the agent (`attach`), and the keys go once Herdr reads the
        agent ready. Whether its terminal took them is left in `record`."""
        if not self.attach(record):
            return False
        self.wait_ready()
        return True

    def attach(self, record):
        """Opens the agent as the operator does: opening it puts its tab on
        screen, which attaches its terminal; the screen gives the terminal
        its grid once it exists and waits for a size, as the shell's terminal
        view does, until it takes this screen's keys. Whether it took them
        is left in `record`."""
        self.daemon.dispatch("focus_pane", {"pane_id": self.pane, "origin": "operator", "focus_device": False})
        states = record["terminal"] = []

        def controlling(_rest):
            state = (self.daemon.terminal(self.pane) or {}).get("transport_state")
            if not states or states[-1] != state:
                states.append(state)
                if state == "waiting_size":
                    grid = {"pane_id": self.pane, "cols": VIEW_COLS, "rows": VIEW_ROWS}
                    self.daemon.dispatch("terminal_viewport", {**grid, "new_view": True})
                    self.daemon.dispatch("terminal_resize", grid)
            return state == "controlling"
        try:
            self.daemon.wait(controlling, ATTACH_SECONDS, "the pane's terminal to take this screen's keys")
        except ProcessError as error:
            record["attach_wait"] = str(error)
            return False
        return True

    def type_prompt(self, record, text):
        """Types `text` and Return as the operator does, once the terminal
        takes this screen's keys (`take_keys`)."""
        if not self.take_keys(record):
            return False
        self.daemon.dispatch("key", {"pane_id": self.pane, "bytes_base64": base64.b64encode(text.encode()).decode()})
        self.runtime.owner.cancelled.wait(1)
        self.daemon.dispatch("key", {"pane_id": self.pane, "bytes_base64": base64.b64encode(b"\r").decode()})
        return True

    def turn_in(self, pane, record):
        """Types a prompt into `pane`, another agent pane this journey
        opened, as the operator does, and waits for its answer there. Returns
        (verdict, read, token); the journey's own pane is unchanged after, so
        a cell settled after it names `pane` for its screen capture."""
        saved = self.pane, self.session, self.reference
        self.pane, self.session, self.reference = pane, None, None
        try:
            value = record["token"] = token()
            since = self.daemon.mark(pane)
            if not self.type_prompt(record, prompt(value)):
                return (cells.FAIL, "the pane's terminal never took this screen's keys (transport "
                        + " -> ".join(map(str, record["terminal"])) + ")"), {}, value
            trace = []
            turn, read, record["activities"] = self.wait_turn(since, value, trace=trace)
            if turn[0] != cells.PASS:
                record["turn_trace"] = trace
            return turn, read, value
        finally:
            self.pane, self.session, self.reference = saved

    def wait_at_rest(self):
        """The engine reads the agent idle or done, the state Sleep needs."""
        def at_rest():
            agent = self.answer_limit_offer(self.engine_agent() or {})
            return agent.get("agent_status") in ("idle", "done")
        try:
            self.runtime.wait(at_rest, 60)
        except ProcessError as error:
            raise ProcessError(f"agent_not_at_rest: engine reads {(self.engine_agent() or {}).get('agent_status')}"
                               ) from error

    def wait_ready(self):
        """The engine reads the woken agent ready for input."""
        def ready():
            agent = self.answer_limit_offer(self.engine_agent() or {})
            return (agent and agent.get("interactive_ready", True) and agent.get("agent_status") in ("idle", "done")
                    and not agent.get("launch_pending"))
        try:
            self.runtime.wait(ready, 60)
        except ProcessError as error:
            agent = self.engine_agent() or {}
            raise ProcessError(f"agent_not_ready_for_input: engine reads {agent.get('agent_status')}, "
                               f"interactive_ready {agent.get('interactive_ready')}, "
                               f"launch_pending {agent.get('launch_pending')}") from error

    def answer_limit_offer(self, agent):
        """Answers Codex's offer of a cheaper model, which it opens after a
        turn while the account nears its limit, once per process
        (provider_limit.codex_limit_offer), as the operator does: they open
        the pane (`attach`), since a key reaches no terminal this screen has
        not attached, and press one Esc, which keeps the model. It answers
        only while Hide reads the agent asking (with-hide/hide#3346), so a
        row that reads the offer at rest still fails the cell that types
        into it, and waits for the offer to close: a second Esc on Codex's
        empty composer opens its backtrack. Each answer is kept in the
        record with its step. Returns `agent`, the row it was given, so a
        wait reads it on."""
        if self.kind != "codex" or agent.get("agent_status") != "blocked":
            return agent
        if not provider_limit.codex_limit_offer(self.controller.read_pane(self.pane, lines=LIMIT_OFFER_LINES)):
            return agent
        answer = {"step": self.running[0]["step"] if self.running else None, "pane": self.pane}
        self.record.setdefault("limit_offer", []).append(answer)
        if not self.attach(answer):
            raise ProcessError("codex_limit_offer_unanswered: the pane's terminal never took this screen's keys "
                               "(transport " + " -> ".join(map(str, answer["terminal"])) + ")")
        self.daemon.dispatch("key", {"pane_id": self.pane, "bytes_base64": base64.b64encode(b"\x1b").decode()})
        try:
            self.runtime.wait(lambda: not provider_limit.codex_limit_offer(
                self.controller.read_pane(self.pane, lines=LIMIT_OFFER_LINES)), LIMIT_OFFER_SECONDS)
        except ProcessError as error:
            raise ProcessError("codex_limit_offer_open: Esc left Codex's offer of a cheaper model open") from error
        return agent

    def untrusted(self, repository):
        """A start in a repository the account never trusted, with no preparation."""
        if not cells.measurable(self.table, self.id, "start_untrusted") or self.identity_refused("start_untrusted"):
            return
        value = token()
        worktree = self.runtime.probe / "worktrees-untrusted" / self.id
        # The prompt reaches the agent as Hide's own first input does: the
        # agent's prompt argument where its ladder starts with it, typed
        # where Hide never launches one.
        typed = self.own_rungs and not self.launches()
        args, answer, attempts = self.spawn("journey-untrusted-" + self.id, repository, "journey-untrusted-" + self.id,
                                            worktree, prompt(value), brief=typed)
        record = {"argv": ["hide", *args], "answers": attempts}
        self.record["start_untrusted"] = record
        spawned = self.spawn_verdict(answer)
        saved_pane, saved = self.pane, (self.agent, self.session, self.reference, self.checkout)
        self.pane = (answer.get("value") or {}).get("pane") or self.pane_of(answer)
        self.opened.append(self.pane)
        try:
            if spawned[0] != cells.PASS:
                self.settle("start_untrusted", spawned, self.evidence("start-untrusted", record))
                return
            self.agent, self.session, self.checkout = answer["value"]["id"], answer["value"]["session"], worktree.resolve()
            self.reference = None
            turn, read, record["activities"] = self.wait_turn(0, value)
            native = self.engine_agent() or {}
            record["engine_agent"], record["turn"], record["read"] = native, turn, read
            checks = [spawned, turn, cells.emitter_verdict(native.get("agent_session")),
                      cells.reply_verdict(read, self.session, value), self.first_guidance(value)]
            if all(verdict[0] == cells.PASS for verdict in checks):
                checks.append(self.sent_once(value, record))
            self.settle("start_untrusted", cells.start_verdict(*checks),
                        self.evidence("start-untrusted", record))
        finally:
            self.pane = saved_pane
            self.agent, self.session, self.reference, self.checkout = saved

    def close(self, keep=None):
        """Ends the panes this journey opened that no later cell types into:
        each one but `keep` after a step, so a fork's ends with its cell, and
        every one once its cells are settled. The daemon's tree has room for
        the agent twice, a fork beside its source (cli.DAEMON_LIMITS), and a
        fork, the session it came from and an untrusted start of omp held
        2.17 GB at once on Linux (2026-10-18); a pane that does not close is
        named, and the run's teardown ends it."""
        if keep is None and self.stop_observer:
            self.stop_observer.close()
        closed = self.record.setdefault("closed", {})
        for pane in dict.fromkeys(pane for pane in self.opened if pane and pane != keep and pane not in closed):
            try:
                code, err = self.runtime.close_pane(pane)
            except ProcessError as error:
                code, err = 1, str(error)
            closed[pane] = "closed" if not code else err.strip()[:300] or f"exit {code}"

    def requests(self):
        """Model requests the run's sessions of this agent made."""
        return model_requests(self.kind, self.paths)

    def engine_view(self, worktree):
        """What the core holds for a refused spawn: its workspaces and whether
        the worktree exists, as diagnostic evidence."""
        rest = self.daemon.snapshot() or {}
        return {"workspaces": (rest.get("navigator") or {}).get("workspaces", []),
                "worktree_exists": worktree.exists()}

    def shell_children(self, pane):
        """The processes under a refused spawn's pane shell, by pid, parent
        and name only: Herdr refuses `agent.start` on Windows while the shell
        has any child, and its `pane.process_info` names none that is not an
        agent, so this is the one record of what held the pane."""
        try:
            shell = self.runtime.shell_pid(pane)
        except (ProcessError, KeyError, TypeError, ValueError) as error:
            return {"error": str(error)[:200]}
        parents = {}
        if os.name == "nt":
            argv = ["powershell.exe", "-NoProfile", "-Command",
                    "Get-CimInstance Win32_Process | ForEach-Object { '{0} {1} {2}' -f "
                    "$_.ProcessId, $_.ParentProcessId, $_.Name }"]
            code, out, err = self.runtime.owner.run(argv, env={**self.runtime.env}, check=False, seconds=15)
            if code:
                return {"shell_pid": shell, "error": (err.strip() or f"exit {code}")[:200]}
            for line in out.splitlines():
                fields = line.split(None, 2)
                if len(fields) == 3 and fields[0].isdigit() and fields[1].isdigit():
                    parents[int(fields[0])] = (int(fields[1]), os.path.basename(fields[2].strip()))
        else:
            # The process table the guardians read, not ps: ps is set-user-ID
            # on macOS, so no guardian can own it as its command.
            try:
                table = snapshot()
            except RuntimeError as error:
                return {"shell_pid": shell, "error": str(error)[:200]}
            parents = {pid: (process.parent, process.name) for pid, process in table.items()}
        below, queue = [], [shell]
        while queue and len(below) < 64:
            parent = queue.pop(0)
            for pid, (ppid, name) in sorted(parents.items()):
                if ppid == parent and pid != shell and all(pid != seen["pid"] for seen in below):
                    below.append({"pid": pid, "parent": ppid, "name": name})
                    queue.append(pid)
        return {"shell_pid": shell, "children": below}

    def pane_of(self, answer):
        """A refused spawn may still have opened its pane: the newest pane that
        is neither the controller's nor one this journey already knows, for the
        failure capture only."""
        try:
            present = self.runtime.pane_ids()
        except (ProcessError, KeyError, ValueError):
            return None
        known = {self.pane, self.controller.pane, *self.record.get("panes", [])}
        panes = sorted(pane for pane in present if pane not in known)
        return panes[-1] if panes else None
