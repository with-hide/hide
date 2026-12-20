"""A turn its provider refused settles not measured, only for a turn the
agent never answered: for Codex, read from its own log database, where
codex-cli 0.164.0 recorded a 429 on 2026-10-26, for the agent's own
conversation since the step began (with-hide/hide-private#38); for every
agent, read from the screen the cell's pane shows, where Grok 1.0.52 showed
"You hit your free usage limit." over its composer on 2026-12-02
(with-hide/hide#3134); for Grok, read first from its session file, which
ends the refused turn at `rate_limit` while its 80-column screen cut the
per-minute limit to "is — Requests per Minute (actual/limit): 21/21" on
2026-12-21 (with-hide/hide#4259). Codex's offer of a cheaper model near the limit is
answered as the operator does, and only while Hide reads it as the agent
asking (with-hide/hide#3346)."""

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
# Grok 1.0.52's session records of a turn its per-minute limit refused, as
# the journey account's `updates.jsonl` kept them on 2026-12-19 (the team id
# and the reason's tail left out).
GROK_PROMPT = ('{"timestamp":1797659952,"method":"session/update","params":{"sessionId":"01a28ce2","update":'
               '{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"Reply with exactly JOURNEY-1"}}}}')
GROK_RETRY = ('{"timestamp":1797659953,"method":"_x.ai/session/update","params":{"sessionId":"01a28ce2","update":'
              '{"sessionUpdate":"retry_state","type":"retrying","attempt":1,"max_retries":15,"reason":"API error '
              '(status 429 Too Many Requests)","error_type":"rate_limited"}}}')
GROK_EXHAUSTED = ('{"timestamp":1797659955,"method":"_x.ai/session/update","params":{"sessionId":"01a28ce2","update":'
                  '{"sessionUpdate":"retry_state","type":"exhausted","attempts":0,"reason":"API error (status 429 Too '
                  'Many Requests): resource-exhausted","is_rate_limited":true}}}')
GROK_LIMITED = ('{"timestamp":1797659955,"method":"_x.ai/session/update","params":{"sessionId":"01a28ce2","update":'
                '{"sessionUpdate":"turn_completed","prompt_id":"f511bfe7","stop_reason":"rate_limit","elapsed_ms":2740},'
                '"_meta":{"agentTimestampMs":1797659955429}}}')
GROK_ENDED = GROK_LIMITED.replace("rate_limit", "end_turn")
# The screen the launch_brief cell's pane showed at its failure on
# 2026-12-21 (daily-20261221T050002): the limit's line cut at both ends.
GROK_CUT_SCREEN = """     ❯ @journey-missing-file.md names no file of this repository.    5:11 AM   █
           It needs no change.                                                 █
  ┃  is — Requests per Minute (actual/limit): 21/21. Your ...                  █
  ╰──────────────────────────────────────── Grok 4.7 (high) · always-approve ─╯"""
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


# Codex 0.163.0's offer, captured in an 80x24 pane on 2026-12-02; the screen
# rules' own test reads the same capture as blocked.
OFFER = (Path(__file__).resolve().parents[2] / "hide-agent-adapter" / "tests" / "fixtures" / "screens" / "codex"
         / "blocked-rate-limit-picker.txt").read_text()
# The same words in a reply above Codex's composer, after the offer closed.
QUOTED = """• Codex showed:
  Approaching rate limits
› 1. Switch to gpt-6-luna
  2. Keep current model

› Ask Codex to do anything

  gpt-6 high · 93% context left
"""
# Codex's own approval of a command, which only the operator answers.
APPROVAL = """  Would you like to run the following command?

  $ rm -rf build

› 1. Yes, proceed (y)
  2. No, and tell Codex what to do differently (esc)

  Press enter to confirm or esc to cancel
"""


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

    def test_codexs_offer_of_a_cheaper_model_is_no_refusal_styled_or_plain(self):
        # It opens only after an answered turn (with-hide/hide#3346).
        styled = OFFER.replace("Approaching rate limits", "\x1b[1mApproaching rate limits\x1b[0m")
        for screen in (OFFER, styled):
            self.assertIsNone(provider_limit.screen_limit(screen), screen)
        self.assertIsNotNone(provider_limit.screen_limit(OFFER + "\n› Ask Codex to do anything\n"))

    def test_the_daily_run_reads_an_agents_words_outside_hide_with_the_same_words(self):
        from agent_journey import daily
        self.assertEqual(daily.agent_state("You hit your free usage limit."), "usage limit")
        self.assertIs(dict(daily.AGENT_STATES)["usage limit"], provider_limit.USAGE_LIMIT)


class GrokRecord(unittest.TestCase):
    def refusal(self, *lines):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "updates.jsonl"
            path.write_text("".join(line + "\n" for line in lines))
            return provider_limit.grok_refusal(path)

    def test_a_turn_grok_ended_at_its_rate_limit_is_a_refusal(self):
        self.assertIn("rate limit", self.refusal(GROK_PROMPT, GROK_RETRY, GROK_EXHAUSTED, GROK_LIMITED))

    def test_a_finished_turn_or_one_still_waiting_after_an_older_limit_is_none(self):
        self.assertIsNone(self.refusal(GROK_PROMPT, GROK_ENDED))
        self.assertIsNone(self.refusal(GROK_PROMPT, GROK_RETRY))
        self.assertIsNone(self.refusal(GROK_PROMPT, GROK_LIMITED, GROK_PROMPT, GROK_RETRY))
        self.assertIsNone(self.refusal())

    def test_a_missing_file_or_a_torn_line_reads_no_refusal(self):
        self.assertIsNone(provider_limit.grok_refusal(Path("/nonexistent/updates.jsonl")))
        self.assertIn("rate limit", self.refusal(GROK_PROMPT, GROK_LIMITED, '{"timestamp":17976'))


class RefusedCell(unittest.TestCase):
    """What the journey settles a Codex cell as when its conversation logged
    a 429 since the step began."""

    def settled(self, verdict, kind="codex", screen="screen\n", pane=None, session=None):
        """What `verdict` settles as for an agent of `kind` whose cell's pane
        (`pane`, else the agent's own) shows `screen`, an exception to raise
        or a text, while Codex's log holds a 429 since the step began, and
        the session file Hide's reader read last holds `session`, lines."""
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
            if session is not None:
                journey.read_path = Path(folder) / "updates.jsonl"
                journey.read_path.write_text("".join(line + "\n" for line in session))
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

    def test_groks_unanswered_turn_its_session_ended_at_the_limit_is_not_measured_whatever_the_screen(self):
        # with-hide/hide#4259: the screen cut the limit's words away.
        unanswered = cells.start_verdict((cells.PASS, "spawned"),
                                         cells.turn_verdict([], [{"role": "user", "text": "go"}], "JOURNEY-1"))
        table, record = self.settled(unanswered, kind="grok", screen=GROK_CUT_SCREEN,
                                     session=(GROK_PROMPT, GROK_RETRY, GROK_EXHAUSTED, GROK_LIMITED))
        self.assertEqual((table["resume"]["status"], table["title"]["status"]),
                         (cells.NOT_MEASURED, cells.NOT_MEASURED))
        self.assertIn("rate limit", table["resume"]["reason"])
        self.assertEqual(record["provider_limit"]["failure"], "Hide's reader found no answer to the prompt")
        self.assertEqual(record["kept"], ["grok-resume-pane.txt"])
        # A turn Grok ended or still works on leaves the failure standing.
        for session in ((GROK_PROMPT, GROK_ENDED), (GROK_PROMPT, GROK_LIMITED, GROK_PROMPT)):
            table, record = self.settled(unanswered, kind="grok", screen=GROK_CUT_SCREEN, session=session)
            self.assertEqual((table["resume"]["status"], table["title"]["status"]), (cells.FAIL, cells.PENDING))
            self.assertNotIn("provider_limit", record)

    def test_the_session_file_read_is_the_one_hides_reader_read_last(self):
        answers = iter(['{"path": "/s/one/updates.jsonl", "events": []}',
                        '{"path": "/s/two/updates.jsonl", "events": []}'])
        runtime = SimpleNamespace(env={}, run=Path("/run"), home=Path("/home"), state=Path("/state"),
                                  owner=SimpleNamespace(run=lambda *a, **k: (0, next(answers), "")))
        journey = Journey(runtime, None, None, {}, {"id": "grok", "agent_cli": "grok", "model_flag": []},
                          Path("/repo"), {}, Path("/reader"), branch="b", created=[], sessions=Path("/s"),
                          route={}, composer_judge=None, failure_logs=FailureLogs(None))
        journey.reference, journey.checkout = {"kind": "id", "value": THREAD}, Path("/repo")
        journey.conversation()
        journey.conversation()
        self.assertEqual(journey.read_path, "/s/two/updates.jsonl")

    def test_groks_limit_never_explains_a_failure_of_hides_own(self):
        answered = {"session": THREAD, "events": [{"role": "user", "text": "Reply with exactly JOURNEY-1"},
                                                  {"role": "assistant", "text": "something else"}]}
        table, record = self.settled(cells.reply_verdict(answered, THREAD, "JOURNEY-1"), kind="grok",
                                     session=(GROK_PROMPT, GROK_LIMITED))
        self.assertEqual((table["resume"]["status"], table["title"]["status"]), (cells.FAIL, cells.PENDING))
        self.assertNotIn("provider_limit", record)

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


class LimitOfferScreen(unittest.TestCase):
    def test_the_offer_as_codex_draws_it_is_read(self):
        self.assertTrue(provider_limit.codex_limit_offer(OFFER))

    def test_its_words_in_a_reply_or_another_numbered_screen_are_not(self):
        for screen in (QUOTED, APPROVAL, "", OFFER.replace(provider_limit.LIMIT_OFFER_HEADING, "Select Model")):
            self.assertFalse(provider_limit.codex_limit_offer(screen), screen)


class LimitOfferAnswer(unittest.TestCase):
    """What the journey types into a Codex pane that shows the offer."""

    def answered(self, row, screens, kind="codex", transport="controlling"):
        """Keys the journey sent for `row` with the pane reading `screens`
        in turn (the last one repeats) and its terminal in `transport` on
        this screen, and the run's record."""
        with tempfile.TemporaryDirectory() as folder:
            screens = list(screens)
            keys = []

            def read_pane(pane, *, lines):
                return screens.pop(0) if len(screens) > 1 else screens[0]

            def wait(predicate, seconds):
                for _ in range(3):
                    if value := predicate():
                        return value
                raise ProcessError("scene_timeout")
            runtime = SimpleNamespace(run=Path(folder), home=Path(folder), state=Path(folder) / "state", wait=wait,
                                      owner=SimpleNamespace(cancelled=threading.Event()))
            def attached(predicate, seconds, what):
                if not predicate({}):
                    raise ProcessError(f"timeout after {seconds:.0f}s waiting for {what}")
            daemon = SimpleNamespace(
                dispatch=lambda verb, value: keys.append(value["bytes_base64"]) if verb == "key" else None,
                terminal=lambda pane: {"transport_state": transport}, wait=attached)
            record = {}
            journey = Journey(runtime, daemon, SimpleNamespace(read_pane=read_pane), {},
                              {"id": kind, "agent_cli": kind, "model_flag": []}, Path("/repo"), record, None,
                              branch="b", created=[], sessions=Path(folder), route={}, composer_judge=None,
                              failure_logs=FailureLogs(None))
            journey.pane, journey.running = "w1:p1", ({"step": "guidance_memory", "started_ms": 1}, 0)
            try:
                self.assertIs(journey.answer_limit_offer(row), row)
            finally:
                self.keys, self.record = keys, record

    def test_an_offer_hide_reads_as_asking_is_answered_with_one_esc_and_recorded(self):
        self.answered({"agent_status": "blocked"}, [OFFER, QUOTED])
        self.assertEqual(self.keys, ["Gw=="])
        self.assertEqual(self.record["limit_offer"],
                         [{"step": "guidance_memory", "pane": "w1:p1", "terminal": ["controlling"]}])

    def test_an_offer_hide_reads_at_rest_or_another_question_or_agent_is_left_alone(self):
        for row, screen, kind in (({"agent_status": "idle"}, OFFER, "codex"),
                                  ({"agent_status": "blocked"}, APPROVAL, "codex"),
                                  ({"agent_status": "blocked"}, OFFER, "claude-code")):
            self.answered(row, [screen], kind)
            self.assertEqual(self.keys, [], (row, kind))
            self.assertNotIn("limit_offer", self.record)

    def test_an_offer_in_a_pane_this_screen_never_attached_fails_the_wait_with_no_key(self):
        with self.assertRaisesRegex(ProcessError, "codex_limit_offer_unanswered"):
            self.answered({"agent_status": "blocked"}, [OFFER], transport="attaching")
        self.assertEqual(self.keys, [])

    def test_an_offer_esc_left_open_fails_the_wait_without_a_second_esc(self):
        with self.assertRaisesRegex(ProcessError, "codex_limit_offer_open"):
            self.answered({"agent_status": "blocked"}, [OFFER])
        self.assertEqual(len(self.keys), 1)


if __name__ == "__main__":
    unittest.main()
