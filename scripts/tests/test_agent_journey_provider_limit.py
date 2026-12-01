"""A turn its provider refused settles not measured, only for a turn the
agent never answered: for Codex, read from its own log database, where
codex-cli 0.164.0 recorded a 429 on 2026-10-26, for the agent's own
conversation since the step began (with-hide/hide-private#38); for every
agent, read from the screen the cell's pane shows, where Grok 1.0.52 showed
"You hit your free usage limit." over its composer on 2026-12-02
(with-hide/hide#3134)."""

from pathlib import Path
import sqlite3
import sys
import tempfile
import threading
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from agent_journey import cells, provider_limit  # noqa: E402
from agent_journey.failure import FailureLogs  # noqa: E402
from agent_journey.journey import Journey  # noqa: E402
from agent_live_check.processes import ProcessError  # noqa: E402

# The columns Codex 0.165.0 creates its `logs` table with.
SCHEMA = """CREATE TABLE logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, ts_nanos INTEGER NOT NULL,
    level TEXT NOT NULL, target TEXT NOT NULL, feedback_log_body TEXT, module_path TEXT,
    file TEXT, line INTEGER, thread_id TEXT, process_uuid TEXT,
    estimated_bytes INTEGER NOT NULL DEFAULT 0)"""
THREAD = "01a18610-a7a1-7812-981e-e852faafe089"
OTHER = "01a18611-c6d1-72f0-9a1c-d5c1d8265321"
REFUSED = ("session_loop{thread_id=01a1}:run_sampling_request{model=gpt}: stream disconnected - retrying "
           "sampling request (1/5 in 500.99994175s)... last status: 429 Too Many Requests")
TIMED_OUT = ("session_loop{thread_id=01a1}:run_sampling_request{model=gpt}: stream disconnected - retrying "
             "sampling request (2/5 in 181ms)... sampling_error=IO error: Operation timed out (os error 60)")
# The same second on both sides of a step's start.
SECOND = 1_793_000_000


def log(codex_home, rows, name="logs_2.sqlite"):
    """Appends (thread, target, body) rows, all stamped in one second."""
    codex_home.mkdir(parents=True, exist_ok=True)
    with sqlite3.connect(codex_home / name) as db:
        db.execute(SCHEMA.replace("CREATE TABLE", "CREATE TABLE IF NOT EXISTS"))
        db.executemany("INSERT INTO logs (ts, ts_nanos, level, target, feedback_log_body, thread_id)"
                       " VALUES (?, 0, 'WARN', ?, ?, ?)",
                       [(SECOND, target, body, thread) for thread, target, body in rows])


def retry(body, thread=THREAD):
    return thread, provider_limit.RETRY_TARGET, body


class CodexRefusal(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name) / ".codex"

    def refusal(self, mark):
        return provider_limit.codex_refusal(self.home, mark, THREAD)

    def test_a_429_the_conversation_logged_after_the_mark_is_the_provider_limit_with_its_wait(self):
        mark = provider_limit.cursor(self.home)
        self.assertEqual(mark, (None, 0), "no database before Codex first runs")
        log(self.home, [retry(REFUSED)])
        reason = self.refusal(mark)
        self.assertIn("429 Too Many Requests", reason)
        self.assertIn("retry 1 of 5 in 501 s", reason)

    def test_a_429_logged_before_the_mark_in_the_same_second_is_the_earlier_steps(self):
        log(self.home, [retry(REFUSED)])
        mark = provider_limit.cursor(self.home)
        self.assertIsNone(self.refusal(mark))
        log(self.home, [retry(REFUSED)])
        self.assertIsNotNone(self.refusal(mark), "a row after the mark in the same second is this step's")

    def test_another_conversation_or_another_target_is_no_refusal(self):
        mark = provider_limit.cursor(self.home)
        log(self.home, [retry(REFUSED, OTHER), (THREAD, "codex_core::client", "last status: 429 Too Many Requests")])
        self.assertIsNone(self.refusal(mark))

    def test_a_newer_retry_with_another_cause_is_no_provider_limit(self):
        mark = provider_limit.cursor(self.home)
        log(self.home, [retry(REFUSED), retry(TIMED_OUT)])
        self.assertIsNone(self.refusal(mark))

    def test_the_newest_schemas_database_is_read_from_its_start(self):
        log(self.home, [], name="logs_1.sqlite")
        mark = provider_limit.cursor(self.home)
        log(self.home, [retry(REFUSED)], name="logs_10.sqlite")
        self.assertEqual(provider_limit.codex_logs(self.home).name, "logs_10.sqlite")
        self.assertIsNotNone(self.refusal(mark))

    def test_a_database_that_cannot_be_read_says_so(self):
        self.home.mkdir(parents=True)
        (self.home / "logs_2.sqlite").write_bytes(b"not a database")
        with self.assertRaises(provider_limit.Unreadable):
            provider_limit.cursor(self.home)
        with self.assertRaises(provider_limit.Unreadable):
            self.refusal((None, 0))


class ScreenLimit(unittest.TestCase):
    def test_each_agents_own_words_for_its_limit_read_as_a_usage_limit(self):
        for screen in ("  ┃  You hit your free usage limit.\n  Tab:next answer  │  Shift+x:dismiss",
                       "Your team's rate limit is — Requests per Minute (actual/limit): 21/21.",
                       "  ⎿  You've hit your limit · resets 4am",
                       "■ You've hit your usage limit. Upgrade to Pro or try again in 2 days.",
                       "Claude AI usage limit reached|1764000000",
                       "✕ [API Error: RESOURCE_EXHAUSTED]",
                       "Error: 429 Too Many Requests",
                       # A styled screen as `pane read --source visible --format ansi` gives it.
                       "\x1b[1m\x1b[31mYou hit your\x1b[0m free usage \x1b]8;;https://x.ai\x07limit\x1b]8;;\x07."):
            self.assertIsNotNone(provider_limit.screen_limit(screen), screen)

    def test_a_screen_without_a_limit_is_no_refusal(self):
        for screen in ("❯ Reply with exactly JOURNEY-6EE46246\n[Click here to Upgrade] 34K / 256K",
                       "Working (12s · esc to interrupt)", ""):
            self.assertIsNone(provider_limit.screen_limit(screen), screen)

    def test_the_daily_run_reads_an_agents_words_outside_hide_with_the_same_words(self):
        from agent_journey import daily
        self.assertEqual(daily.agent_state("You hit your free usage limit."), "usage limit")
        self.assertIs(dict(daily.AGENT_STATES)["usage limit"], provider_limit.USAGE_LIMIT)


class RefusedCell(unittest.TestCase):
    """What the journey settles a Codex cell as when its conversation logged
    a 429 since the step began."""

    def settled(self, verdict, kind="codex", screen="screen\n", pane=None):
        """What `verdict` settles as for an agent of `kind` whose cell's pane
        (`pane`, else the agent's own) shows `screen`, an exception to raise
        or a text, while Codex's log holds a 429 since the step began."""
        with tempfile.TemporaryDirectory() as folder:
            read = []

            def read_pane(pane, *, visible=False, lines=120):
                read.append((pane, visible))
                if visible and isinstance(screen, Exception):
                    raise screen
                return screen if visible else "scrollback\n"
            controller = SimpleNamespace(read_pane=read_pane)
            runtime = SimpleNamespace(run=Path(folder), home=Path(folder), state=Path(folder) / "state",
                                      owner=SimpleNamespace(cancelled=threading.Event()))
            table = {kind: {name: {"status": cells.PENDING} for name in ("resume", "title")}}
            record = {}
            journey = Journey(runtime, None, controller, table, {"id": kind, "agent_cli": kind, "model_flag": []},
                              Path("/repo"), record, None, branch="b", created=[], sessions=Path(folder),
                              route={}, composer_judge=None, failure_logs=FailureLogs(None))
            journey.pane, journey.session = "w1:p1", THREAD
            journey.provider_mark = journey.mark_provider()
            log(Path(folder) / ".codex", [retry(REFUSED)])
            journey.settle("resume", verdict, pane=pane)
            record["read"] = read
            record["kept"] = sorted(path.name for path in Path(folder).glob("*-pane.txt"))
            return table[kind], record

    def test_a_turn_the_agent_never_answered_is_not_measured_with_the_rest_of_the_agent(self):
        unanswered = cells.reply_verdict({"session": THREAD, "events": [{"role": "user", "text": "go"}]},
                                         THREAD, "JOURNEY-1")
        self.assertEqual(cells.kind(unanswered), cells.NO_ANSWER)
        table, record = self.settled(cells.with_turn(unanswered, (cells.FAIL, "row never read idle")))
        self.assertEqual(table["resume"]["status"], cells.NOT_MEASURED)
        self.assertIn("429 Too Many Requests", table["resume"]["reason"])
        self.assertEqual(table["title"]["status"], cells.NOT_MEASURED)
        self.assertEqual(record["provider_limit"]["failure"], "Hide's reader found no assistant message")

    def test_a_start_whose_emitter_failed_beside_an_unanswered_turn_stays_the_emitters_failure(self):
        unanswered = cells.turn_verdict([], [{"role": "user", "text": "go"}], "JOURNEY-1")
        emitter = cells.emitter_verdict(None)
        verdict = cells.start_verdict((cells.PASS, "spawned"), unanswered, emitter)
        self.assertEqual(cells.kind(unanswered), cells.NO_ANSWER)
        table, record = self.settled(verdict)
        self.assertEqual((table["resume"]["status"], table["resume"]["reason"]), emitter)
        self.assertEqual(table["title"]["status"], cells.PENDING)
        self.assertNotIn("provider_limit", record)
        alone = cells.start_verdict((cells.PASS, "spawned"), unanswered, (cells.PASS, "emitter"))
        self.assertEqual(self.settled(alone)[0]["resume"]["status"], cells.NOT_MEASURED)

    def test_an_answered_turn_another_session_or_a_plain_failure_stays_a_failure(self):
        answered = {"session": THREAD, "events": [{"role": "assistant", "text": "something else"}]}
        for verdict in (
            cells.reply_verdict(answered, THREAD, "JOURNEY-1"),
            cells.reply_verdict({"session": OTHER, "events": []}, THREAD, "JOURNEY-1"),
            cells.turn_verdict([], answered["events"], "JOURNEY-1"),
            (cells.FAIL, "the pane's terminal never took this screen's keys"),
        ):
            table, record = self.settled(verdict)
            self.assertEqual(table["resume"]["status"], cells.FAIL, verdict)
            self.assertEqual(table["title"]["status"], cells.PENDING, verdict)
            self.assertNotIn("provider_limit", record)


    def test_any_agents_unanswered_turn_under_a_limit_its_screen_shows_is_not_measured_with_the_rest(self):
        unanswered = cells.reply_verdict({"session": THREAD, "events": [{"role": "user", "text": "go"}]},
                                         THREAD, "JOURNEY-1")
        table, record = self.settled(unanswered, kind="grok", screen="┃  You hit your free usage limit.", pane="w2:p1")
        self.assertEqual(table["resume"]["status"], cells.NOT_MEASURED)
        self.assertIn("usage limit", table["resume"]["reason"])
        self.assertEqual(table["title"]["status"], cells.NOT_MEASURED)
        self.assertEqual(record["provider_limit"]["cell"], "resume")
        # The screen read is the cell's pane, a fork's, not the agent's own,
        # and it is kept as the cell's evidence.
        self.assertIn(("w2:p1", True), record["read"])
        self.assertEqual(record["kept"], ["grok-resume-pane.txt"])
        self.assertIn("grok-resume-pane.txt", table["resume"]["evidence"])

    def test_a_screen_without_a_limit_or_unreadable_leaves_the_failure_standing(self):
        unanswered = cells.reply_verdict({"session": THREAD, "events": [{"role": "user", "text": "go"}]},
                                         THREAD, "JOURNEY-1")
        table, record = self.settled(unanswered, kind="grok", screen="❯ Reply with exactly JOURNEY-1")
        self.assertEqual((table["resume"]["status"], table["title"]["status"]), (cells.FAIL, cells.PENDING))
        table, record = self.settled(unanswered, kind="grok", screen=ProcessError("journey_visible_screen_truncated"))
        self.assertEqual((table["resume"]["status"], table["title"]["status"]), (cells.FAIL, cells.PENDING))
        self.assertEqual(record["provider_limit_unread"], ["w1:p1: journey_visible_screen_truncated"])

    def test_a_limit_on_the_screen_never_explains_a_failure_of_hides_own(self):
        answered = {"session": THREAD, "events": [{"role": "user", "text": "Reply with exactly JOURNEY-1"},
                                                  {"role": "assistant", "text": "something else"}]}
        for verdict in (cells.reply_verdict(answered, THREAD, "JOURNEY-1"),
                        cells.start_verdict((cells.PASS, "spawned"),
                                            cells.turn_verdict([], [{"role": "user", "text": "go"}], "JOURNEY-1"),
                                            cells.emitter_verdict(None)),
                        (cells.FAIL, "row never read asleep after Sleep ()")):
            table, record = self.settled(verdict, kind="grok", screen="You hit your free usage limit.")
            self.assertEqual(table["resume"]["status"], cells.FAIL, verdict)
            self.assertEqual(table["title"]["status"], cells.PENDING, verdict)
            self.assertNotIn("provider_limit", record)


if __name__ == "__main__":
    unittest.main()
