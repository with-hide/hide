"""The journey table's verdicts and exit codes, from synthetic answers; no agent runs."""

import datetime
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import threading
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_journey import cells
from agent_journey.daemon import Daemon
from agent_live_check.processes import ProcessError
from agent_journey.local import (codex_login_refusal, grok_login_refusal, omp_login_refusal, pi_login_refusal,
                                 trust_codex, trust_grok)

CHECKOUT = Path(__file__).resolve().parents[2]
HOUR = 3600


def contract():
    return json.loads((CHECKOUT / "contracts/agent-journey.json").read_text())


def spawned(**view):
    value = {"id": "journey-codex", "pane": "w1:p2", "registered": True, "runtime": "running",
             "connection": "connected", "session": "native-1", **view}
    return {"ok": True, "value": value}


def measured_table(*passed):
    """A one-agent table whose declared cells are open, with `passed` settled pass."""
    table = cells.plan(contract(), ["codex"])
    for name in passed:
        cells.settle(table, "codex", name, cells.PASS, "fixture")
    return table


class Plan(unittest.TestCase):
    def test_every_adapter_has_every_cell_and_undeclared_cells_are_na(self):
        rows = contract()
        table = cells.plan(rows, ["codex"])
        self.assertEqual(set(table), {row["id"] for row in rows})
        for row in rows:
            self.assertEqual(tuple(table[row["id"]]), cells.CELLS)
            for name in cells.CELLS:
                if row["id"] not in cells.EXCLUDED_AGENTS and not row["cells"][name]:
                    self.assertEqual(table[row["id"]][name]["status"], cells.NA)

    def test_retired_cursor_is_absent_from_the_active_journey(self):
        self.assertNotIn("cursor", cells.plan(contract(), ["codex"]))

    def test_every_agent_row_is_planned(self):
        # The own engine's first-input fix closed the Pi row.
        for fake in (False, True):
            with self.subTest(fake=fake):
                table = cells.plan(contract(), ["pi", "codex"], fake_model=fake)
                self.assertEqual(table["pi"]["start"]["status"], cells.PENDING)
                self.assertEqual(table["codex"]["start"]["status"], cells.PENDING)

    def test_a_legacy_cursor_row_is_excluded_in_every_cell_and_counts_nowhere(self):
        rows = contract()
        legacy = {**next(row for row in rows if row["id"] == "codex"), "id": "cursor"}
        table = cells.plan([*rows, legacy], ["codex", "cursor"])
        self.assertTrue(all(cell == {"status": cells.EXCLUDED, "reason": "operator decision 2026-10-17", "evidence": None}
                            for cell in table["cursor"].values()))
        passed = {name: cells.cell(cells.PASS, "fixture") for name in cells.CELLS}
        self.assertEqual(cells.exit_code({"codex": passed, "cursor": table["cursor"]}, ["codex", "cursor"],
                                         setup_failed=False), 0)

    def test_no_cell_of_a_registered_agent_is_excluded(self):
        selected = ["codex", "antigravity", "omp", "claude-code", "grok", "pi"]
        for fake in (True, False):
            with self.subTest(fake=fake):
                table = cells.plan(contract(), selected, fake_model=fake)
                actual = {(agent, name) for agent in selected for name, value in table[agent].items()
                          if value["status"] == cells.EXCLUDED}
                self.assertEqual(actual, set())

    def test_a_new_adapter_participates_without_a_second_agent_list(self):
        codex = next(row for row in contract() if row["id"] == "codex")
        added = {**codex, "id": "newly-registered-agent"}
        table = cells.plan([*contract(), added], ["codex", added["id"]])
        for name in cells.CELLS:
            self.assertEqual(table[added["id"]][name]["status"], cells.PENDING)
            self.assertEqual(table["codex"][name]["status"], cells.PENDING)
        self.assertEqual(table["claude-code"]["start"]["reason"], "not selected (--agents)")


class Propagation(unittest.TestCase):
    def test_a_failed_prerequisite_settles_its_dependents_as_not_measured_naming_it(self):
        table = measured_table()
        cells.settle(table, "codex", "start", cells.FAIL, "spawn refused")
        self.assertFalse(cells.measurable(table, "codex", "reply"))
        self.assertEqual(table["codex"]["reply"]["reason"], "prerequisite cell failed (start)")
        cells.close(table, interrupted=False)
        self.assertEqual(table["codex"]["resume"]["reason"], "prerequisite cell not measured (sleep_wake)")
        self.assertEqual(cells.exit_code(table, ["codex"], setup_failed=False), 1)

    def test_a_cell_two_steps_after_a_failed_start_reads_not_measured(self):
        # A failed start leaves its reply open; the fork, which needs the reply, settles both.
        table = measured_table()
        cells.settle(table, "codex", "start", cells.FAIL, "spawn refused")
        self.assertFalse(cells.measurable(table, "codex", "fork"))
        self.assertEqual(table["codex"]["reply"]["reason"], "prerequisite cell failed (start)")
        self.assertEqual(table["codex"]["fork"]["reason"], "prerequisite cell not measured (reply)")

    def test_a_settled_cell_is_never_overwritten(self):
        table = measured_table("start")
        self.assertFalse(cells.settle(table, "codex", "start", cells.FAIL, "late"))
        self.assertEqual(table["codex"]["start"]["status"], cells.PASS)

    def test_an_interrupted_run_says_so_and_never_passes_an_open_cell(self):
        table = measured_table("start")
        cells.close(table, interrupted=True)
        self.assertEqual(table["codex"]["reply"]["reason"], cells.INTERRUPTED)
        self.assertEqual(cells.exit_code(table, ["codex"], setup_failed=False), 3)


class ExitCodes(unittest.TestCase):
    def test_codes(self):
        table = measured_table(*cells.CELLS)
        self.assertEqual(cells.exit_code(table, ["codex"], setup_failed=True), 2)
        self.assertEqual(cells.exit_code(table, ["codex"], setup_failed=False), 0)
        # One cell not measured, the others passed.
        table["codex"]["usage"] = cells.cell(cells.NOT_MEASURED, "the agent writes its sessions elsewhere")
        self.assertEqual(cells.exit_code(table, ["codex"], setup_failed=False), 3)
        open_table = measured_table()
        with self.assertRaises(ValueError):
            cells.exit_code(open_table, ["codex"], setup_failed=False)
        cells.settle(open_table, "codex", "start", cells.NOT_MEASURED, "login near refresh")
        cells.close(open_table, interrupted=False)
        self.assertEqual(cells.exit_code(open_table, ["codex"], setup_failed=False), 3)


class Verdicts(unittest.TestCase):
    def test_a_profile_passes_only_when_its_cells_pass_and_its_sessions_lie_in_its_account(self):
        passed = {name: cells.cell(cells.PASS, "") for name in cells.CELLS}
        folder = "/run/home/.journey-profile/claude"
        session = folder + "/projects/x/s.jsonl"
        self.assertEqual(cells.profile_verdict(passed, [session], folder)[0], cells.PASS)
        self.assertEqual(cells.profile_verdict({**passed, "letter": cells.cell(cells.NA, "")}, [session], folder)[0],
                         cells.PASS)
        failed = {**passed, "resume": cells.cell(cells.FAIL, "native session changed")}
        self.assertEqual(cells.profile_verdict(failed, [session], folder),
                         (cells.FAIL, "the profile's resume: fail: native session changed"))
        status, reason = cells.profile_verdict(passed, ["/run/home/.claude/projects/x/s.jsonl"], folder)
        self.assertEqual(status, cells.FAIL)
        self.assertIn("outside its account", reason)
        self.assertEqual(cells.profile_verdict(passed, [folder + "-other/s.jsonl"], folder)[0], cells.FAIL)
        self.assertEqual(cells.profile_verdict(passed, [], folder)[0], cells.FAIL)

    def test_spawn_needs_registered_running_connected_and_a_native_session(self):
        self.assertEqual(cells.spawn_verdict(spawned())[0], cells.PASS)
        status, reason = cells.spawn_verdict(spawned(session=None, connection="pending"))
        self.assertEqual((status, reason), (cells.FAIL, "spawn answered without connected, native session"))
        refused = {"ok": False, "error": {"code": "native_identity_unavailable", "message": "retry the same intent"}}
        self.assertEqual(cells.spawn_verdict(refused),
                         (cells.FAIL, "spawn refused: native_identity_unavailable: retry the same intent"))

    def test_a_turn_ends_when_the_row_reads_idle_after_its_answer(self):
        events = [{"role": "assistant", "text": "JOURNEY-0", "at": 1_000},
                  {"role": "user", "text": "Reply with exactly JOURNEY-1", "at": 10_000},
                  {"role": "assistant", "text": "JOURNEY-1", "at": 12_300}]
        status, reason = cells.turn_verdict([("working", 10_500), ("stopped", 12_400)], events, "JOURNEY-1")
        self.assertEqual((status, reason), (cells.PASS, "row read working, then idle after the answer"))
        # A turn the screen never read as working passes on the idle after its answer, and says so with its length.
        status, reason = cells.turn_verdict([("unknown", 9_000), ("stopped", 13_000)], events, "JOURNEY-1")
        self.assertEqual(status, cells.PASS)
        self.assertIn("working not seen: a turn shorter than Herdr's detection, 2.3 s", reason)

    def test_an_idle_from_before_the_prompt_or_another_turns_answer_is_not_a_pass(self):
        events = [{"role": "assistant", "text": "JOURNEY-0", "at": 1_000},
                  {"role": "user", "text": "Reply with exactly JOURNEY-1", "at": 10_000},
                  {"role": "assistant", "text": "JOURNEY-1", "at": 12_300}]
        # Idle read only before the answer, the row still working, or an answer from an earlier turn.
        self.assertEqual(cells.turn_verdict([("stopped", 9_000), ("working", 12_350)], events, "JOURNEY-1"),
                         (cells.FAIL, "row never read idle after the answer"))
        self.assertEqual(cells.turn_verdict([("stopped", 2_000)], events[:2], "JOURNEY-1"),
                         (cells.FAIL, "Hide's reader found no answer to the prompt"))
        self.assertEqual(cells.turn_verdict([("stopped", 13_000)], events, "JOURNEY-0", after=1),
                         (cells.FAIL, "the agent answered without JOURNEY-0"))

    def test_an_answer_in_other_words_is_the_agents_not_a_read_hide_missed(self):
        # Grok 4.7's refusal of the token in the daily real-login start of 2026-12-19 (with-hide/hide#4176).
        events = [{"role": "user", "text": "Reply with exactly JOURNEY-1", "at": 10_000},
                  {"role": "assistant", "text": "I can't reply with that exact token.", "at": 12_300}]
        verdict = cells.turn_verdict([("working", 10_500), ("stopped", 12_400)], events, "JOURNEY-1")
        self.assertEqual(verdict, (cells.FAIL, "the agent answered without JOURNEY-1"))
        # Not a turn the agent never answered, which a provider's refusal can explain.
        self.assertIsNone(cells.kind(verdict))
        silent = cells.turn_verdict([("stopped", 12_400)], events[:1], "JOURNEY-1")
        self.assertEqual(cells.kind(silent), cells.NO_ANSWER)

    def test_native_identity_needs_the_registration_ledger_not_just_a_projected_row(self):
        session = {"observation": "hide.agent.list", "kind": "id", "value": "native-session"}
        self.assertEqual(cells.emitter_verdict(session)[0], cells.PASS)
        for invalid in (None, {**session, "observation": "snapshot"}, {**session, "value": ""},
                        {**session, "kind": "unknown"}, {"source": "herdr:claude"}):
            with self.subTest(session=invalid):
                self.assertEqual(cells.emitter_verdict(invalid)[0], cells.FAIL)

    def test_a_reply_passes_only_with_the_token_from_the_assistant_in_that_session(self):
        events = [{"role": "user", "text": "Reply with exactly JOURNEY-1"}, {"role": "assistant", "text": "JOURNEY-1"}]
        self.assertEqual(cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-1")[0], cells.PASS)
        # The token only in the human message, in another session, or before the turn is not a pass.
        self.assertEqual(cells.reply_verdict({"session": "s", "events": events[:1]}, "s", "JOURNEY-1"),
                         (cells.FAIL, "Hide's reader found no assistant message"))
        self.assertEqual(cells.reply_verdict({"session": "other", "events": events}, "s", "JOURNEY-1")[0], cells.FAIL)
        self.assertEqual(cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-1", after=2)[0], cells.FAIL)
        wrong = [{"role": "assistant", "text": "JOURNEY-2"}]
        self.assertEqual(cells.reply_verdict({"session": "s", "events": wrong}, "s", "JOURNEY-1"),
                         (cells.FAIL, "no assistant message carries JOURNEY-1"))
        self.assertEqual(cells.reply_verdict({"error": "no file"}, "s", "JOURNEY-1")[0], cells.FAIL)

    def test_a_letter_passes_only_when_delivered_and_answered_in_the_turn_the_bell_opened(self):
        bell = "🦉 controller: Reply with exactly the token on the next line"
        events = [{"role": "assistant", "text": "JOURNEY-1"}, {"role": "user", "text": bell},
                  {"role": "assistant", "text": "JOURNEY-1"}]
        read = {"session": "s", "events": events}
        delivered = {"state": "delivered", "bell_line": bell}
        self.assertEqual(cells.letter_verdict(delivered, read, "s", "JOURNEY-1")[0], cells.PASS)
        self.assertEqual(cells.letter_verdict({**delivered, "state": "pending"}, read, "s", "JOURNEY-1"),
                         (cells.FAIL, "letter state is pending, not delivered"))
        self.assertEqual(cells.letter_verdict({"state": "pending", "bell_line": None}, read, "s", "JOURNEY-1"),
                         (cells.FAIL, "the doorbell never rang (state pending)"))
        # A token answered before the bell's turn is not the letter's answer.
        early = {"session": "s", "events": events[:2]}
        self.assertEqual(cells.letter_verdict(delivered, early, "s", "JOURNEY-1")[0], cells.FAIL)

    def test_the_journey_and_prompt_hook_agree_on_the_shared_identity_examples(self):
        path = Path(__file__).resolve().parents[2] / "hide-agent-hooks/tests/fixtures/bell-prompt-identity.json"
        examples = json.loads(path.read_text(encoding="utf-8"))
        delivered = {"state": "delivered", "bell_line": examples["bell_line"]}
        for example in examples["cases"]:
            with self.subTest(example["name"]):
                read = {"session": "s", "events": [{"role": "user", "text": example["prompt"]},
                                                 {"role": "assistant", "text": "JOURNEY-1"}]}
                expected = cells.PASS if example["matches"] else cells.FAIL
                self.assertEqual(cells.letter_verdict(delivered, read, "s", "JOURNEY-1")[0], expected)

    def test_a_next_prompt_letter_passes_only_when_the_prompt_hook_confirmed_it_and_the_reply_carries_it(self):
        events = [{"role": "assistant", "text": "JOURNEY-0"},
                  {"role": "user", "text": "Reply with exactly the token on the second line of the letter attached to this prompt."},
                  {"role": "assistant", "text": "JOURNEY-1"}]
        read = {"session": "s", "events": events}
        confirmed = {"state": "delivered", "hook_confirmed": True}
        self.assertEqual(cells.prompt_letter_verdict(confirmed, read, "s", "JOURNEY-1", 1),
                         (cells.PASS, "delivered with the next prompt; assistant message carries JOURNEY-1"))
        # Handed over but never confirmed by the hook, or still pending, is not a delivery.
        for shown in ({"state": "delivered", "hook_confirmed": False}, {"state": "pending", "hook_confirmed": False}):
            status, reason = cells.prompt_letter_verdict(shown, read, "s", "JOURNEY-1", 1)
            self.assertEqual(status, cells.FAIL)
            self.assertIn("not delivered by the prompt hook", reason)
        # A token answered before the prompt the letter rode is not its answer.
        self.assertEqual(cells.prompt_letter_verdict(confirmed, read, "s", "JOURNEY-0", 1),
                         (cells.FAIL, "no assistant message carries JOURNEY-0"))

    def test_the_contract_names_each_agents_letter_and_wake_forms(self):
        rows = {row["id"]: row for row in contract()}
        self.assertEqual({key: (rows[key]["letter"], rows[key]["wake"]) for key in rows if key != "cursor"}, {
            "claude-code": ("bell", "pane"), "codex": ("bell", "pane"), "antigravity": ("bell", "pane"),
            "hermes": ("bell", "pane"), "opencode": ("bell", "pane"), "gjc": ("bell", "sleeping_session"),
            "grok": ("bell", "sleeping_session"), "pi": ("bell", "sleeping_session"),
            "omp": ("bell", "sleeping_session")})

    def test_sleep_and_wake_and_resume(self):
        self.assertEqual(cells.sleep_verdict([None, "sleeping"], True)[0], cells.PASS)
        self.assertEqual(cells.sleep_verdict([None, "waking"], True)[0], cells.FAIL)
        self.assertEqual(cells.sleep_verdict([None, "sleeping"], False), (cells.FAIL, "row never woke after Wake"))
        # A sleeping session's phases read the same, and a Wake the core says failed names why.
        self.assertEqual(cells.sleep_verdict(["saving_close", "closing", "sleeping"], True)[0], cells.PASS)
        self.assertEqual(cells.sleep_verdict(["sleeping"], False, "wake failed: reader unavailable"),
                         (cells.FAIL, "row never woke after Wake: wake failed: reader unavailable"))
        self.assertEqual(cells.resume_verdict("a", "b", (cells.PASS, "ok")),
                         (cells.FAIL, "native session changed across Wake (a -> b)"))
        self.assertEqual(cells.resume_verdict("a", "a", (cells.PASS, "ok")), (cells.PASS, "same session a; ok"))


class ClosedReader(unittest.TestCase):
    def daemon(self, closed):
        daemon = Daemon.__new__(Daemon)
        daemon.lock, daemon.closed, daemon.history = threading.Condition(), closed, {"p1": [("working", 1)]}
        daemon.rest = {"navigator": {"agents": [{"pane_id": "p1", "activity": "idle"}]}}
        return daemon

    def test_a_live_reader_adds_the_row_as_it_reads_now(self):
        self.assertEqual([activity for activity, _ in self.daemon(None).activities("p1")], ["working", "idle"])

    def test_a_reader_that_stopped_fails_instead_of_offering_its_last_row(self):
        # Its cached row would read idle forever and pass a turn that never ended.
        with self.assertRaisesRegex(ProcessError, "daemon_connection_lost:ConnectionError: daemon_closed_1006"):
            self.daemon("ConnectionError: daemon_closed_1006").activities("p1")


class UntrustedStart(unittest.TestCase):
    def test_an_answer_read_from_another_session_fails_the_start(self):
        spawned, turn, emitter = (cells.PASS, "spawned"), (cells.PASS, "turn ended"), (cells.PASS, "emitter")
        read = {"session": "other", "events": [{"role": "assistant", "text": "JOURNEY-1"}]}
        self.assertEqual(cells.start_verdict(spawned, turn, emitter, cells.reply_verdict(read, "spawned-session", "JOURNEY-1")),
                         (cells.FAIL, "Hide's reader read session other, not spawned-session"))


class LocalRoute(unittest.TestCase):
    def test_codex_login_copies_older_than_seven_days_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            auth = Path(temporary) / "auth.json"
            self.assertIn("not logged in", codex_login_refusal(auth))
            now = datetime.datetime(2026, 10, 17, tzinfo=datetime.timezone.utc)
            auth.write_text(json.dumps({"last_refresh": "2026-10-12T00:00:00Z"}))
            self.assertIsNone(codex_login_refusal(auth, now))
            auth.write_text(json.dumps({"last_refresh": "2026-10-09T00:00:00Z"}))
            self.assertEqual(codex_login_refusal(auth, now), "login near refresh (8.0 days old); run Codex once, then rerun")
            auth.write_text("{}")
            self.assertIn("unreadable", codex_login_refusal(auth, now))

    def test_an_oauth_login_copy_is_refused_unless_its_access_outlasts_the_run(self):
        now = datetime.datetime(2026, 10, 18, tzinfo=datetime.timezone.utc).timestamp()
        with tempfile.TemporaryDirectory() as temporary:
            auth = Path(temporary) / "auth.json"
            self.assertIn("not logged in", grok_login_refusal(auth, HOUR, now))
            self.assertIn("not logged in", pi_login_refusal(auth, HOUR, now))
            iso = lambda hours: datetime.datetime.fromtimestamp(now + hours * 3600, datetime.timezone.utc).isoformat()
            auth.write_text(json.dumps({"https://auth.x.ai::a": {"expires_at": iso(3), "refresh_token": "r"}}))
            self.assertIsNone(grok_login_refusal(auth, HOUR, now))
            auth.write_text(json.dumps({"https://auth.x.ai::a": {"expires_at": iso(0.5)}}))
            self.assertIn("login near refresh (0.5 h left, the run needs 1.0 h)", grok_login_refusal(auth, HOUR, now))
            # Pi's OpenAI access token lasts an hour: a short run may use it, a long one may not.
            auth.write_text(json.dumps({"openai": {"type": "oauth", "expires": (now + 0.8 * HOUR) * 1000}}))
            self.assertIsNone(pi_login_refusal(auth, 0.5 * HOUR, now))
            self.assertIn("near refresh", pi_login_refusal(auth, 0.7 * HOUR, now))
            auth.write_text(json.dumps({"openai": {"type": "oauth", "expires": (now - 3600) * 1000}}))
            refusal = pi_login_refusal(auth, HOUR, now)
            self.assertIn("login expired", refusal)
            self.assertIn("run pi once yourself", refusal)
            auth.write_text(json.dumps({"openai": {"type": "oauth", "expires": "soon"}}))
            self.assertIn("unreadable", pi_login_refusal(auth, HOUR, now))

    def test_an_omp_login_database_copy_is_judged_by_its_oauth_expiry(self):
        import sqlite3
        now = datetime.datetime(2026, 10, 18, tzinfo=datetime.timezone.utc).timestamp()
        with tempfile.TemporaryDirectory() as temporary:
            database = Path(temporary) / "agent.db"
            self.assertIn("not logged in", omp_login_refusal(database, HOUR, now))

            def logins(*rows):
                database.unlink(missing_ok=True)
                with sqlite3.connect(database) as connection:
                    connection.execute("CREATE TABLE auth_credentials (provider TEXT, credential_type TEXT, "
                                       "data TEXT, disabled_cause TEXT DEFAULT NULL)")
                    connection.executemany("INSERT INTO auth_credentials VALUES (?, ?, ?, ?)", rows)
                connection.close()

            logins()
            self.assertIn("not logged in", omp_login_refusal(database, HOUR, now))
            logins(("openai-codex", "oauth", json.dumps({"refresh": "r", "expires": (now + 3 * HOUR) * 1000}), None))
            self.assertIsNone(omp_login_refusal(database, HOUR, now))
            self.assertIn("login near refresh (3.0 h left, the run needs 4.0 h)", omp_login_refusal(database, 4 * HOUR, now))
            # A disabled login is not the one omp would use.
            logins(("openai-codex", "oauth", json.dumps({"expires": (now - HOUR) * 1000}), "revoked"),
                   ("openai", "api_key", json.dumps({"key": "k"}), None))
            self.assertIsNone(omp_login_refusal(database, HOUR, now))
            logins(("openai-codex", "oauth", json.dumps({"expires": (now - HOUR) * 1000}), None))
            self.assertIn("run omp once yourself", omp_login_refusal(database, HOUR, now))
            logins(("openai-codex", "oauth", json.dumps({"expires": "soon"}), None))
            self.assertIn("unreadable", omp_login_refusal(database, HOUR, now))
            database.write_bytes(b"not a database")
            self.assertIn("unreadable", omp_login_refusal(database, HOUR, now))

    def test_grok_trust_adds_one_entry_for_the_resolved_repository(self):
        import tomllib
        with tempfile.TemporaryDirectory() as temporary:
            trusted = Path(temporary) / "trusted_folders.toml"
            repository = Path(temporary) / "repo"
            repository.mkdir()
            trust_grok(trusted, repository)
            trust_grok(trusted, repository)
            folders = tomllib.loads(trusted.read_text())["folders"]
            self.assertEqual(list(folders), [str(repository.resolve())])
            self.assertIs(folders[str(repository.resolve())]["trusted"], True)

    def test_codex_trust_adds_one_entry_for_the_resolved_repository(self):
        with tempfile.TemporaryDirectory() as temporary:
            config = Path(temporary) / "config.toml"
            config.write_text('model = "x"\n')
            repository = Path(temporary) / "repo"
            repository.mkdir()
            trust_codex(config, repository)
            trust_codex(config, repository)
            text = config.read_text()
            self.assertTrue(text.startswith('model = "x"\n'))
            self.assertEqual(text.count("[projects."), 1)
            self.assertIn(json.dumps(str(repository.resolve())), text)



class BriefRecord(unittest.TestCase):
    def test_a_brief_passes_only_when_the_agent_recorded_its_one_typing(self):
        typed = {"attempts": 1, "typed_at_unix_ms": 10_000}
        self.assertEqual(cells.brief_verdict({"brief_input": {**typed, "confirmed_at_unix_ms": 12_500}}),
                         (cells.PASS, "brief recorded by the agent 2.5 s after its one typing"))
        self.assertEqual(cells.brief_verdict({"brief_input": typed})[0], cells.FAIL)
        self.assertEqual(cells.brief_verdict({"brief_input": {**typed, "attempts": 2, "confirmed_at_unix_ms": 50_000}})[0],
                         cells.FAIL)
        self.assertEqual(cells.brief_verdict(None)[0], cells.FAIL)

    def test_a_brief_rides_the_start_exactly_when_the_agent_declares_the_launch_prompt(self):
        launched = {"attempts": 1, "typed_at_unix_ms": 10_000, "confirmed_at_unix_ms": 14_000, "route": "launch"}
        self.assertEqual(cells.brief_verdict({"brief_input": launched}, launched=True),
                         (cells.PASS, "brief recorded by the agent 4.0 s after its start's prompt"))
        self.assertEqual(cells.brief_verdict({"brief_input": launched})[0], cells.FAIL)
        typed = {**launched, "route": "typed"}
        self.assertEqual(cells.brief_verdict({"brief_input": typed}, launched=True)[0], cells.FAIL)


class LaunchedBriefRecord(unittest.TestCase):
    BRIEF = "-first line\twith a tab\n@second line\n\nReply with exactly JOURNEY-0000A001\n"

    def read(self, *texts):
        return {"session": "s", "events": [{"role": "user", "kind": "human", "text": text} for text in texts]
                + [{"role": "assistant", "text": "JOURNEY-0000A001"}]}

    def test_a_launched_brief_passes_when_the_agent_recorded_it_once_with_its_line_breaks(self):
        # The start carries the line breaks and four spaces for a tab
        # (prompt_argument); an agent records them as given, LF or CRLF.
        started = self.BRIEF.replace("\t", "    ")
        for recorded in (started, self.BRIEF, started.replace("\n", "\r\n")):
            self.assertEqual(cells.record_verdict(self.read("context", recorded), self.BRIEF, "JOURNEY-0000A001")[0],
                             cells.PASS, recorded)

    def test_a_brief_whose_line_breaks_did_not_reach_the_agent_fails(self):
        for flattened in (self.BRIEF.replace("\n", "\u2028"), self.BRIEF.replace("\n", "\u2029")):
            verdict = cells.record_verdict(self.read(flattened), self.BRIEF, "JOURNEY-0000A001")
            self.assertEqual(verdict[0], cells.FAIL, flattened)
            self.assertIn("differs from it at character", verdict[1])

    def test_a_second_submit_a_cut_or_a_change_fails(self):
        twice = cells.record_verdict(self.read(self.BRIEF, self.BRIEF), self.BRIEF, "JOURNEY-0000A001")
        self.assertEqual(twice, (cells.FAIL, "the agent recorded the brief 2 times, not once"))
        self.assertEqual(cells.record_verdict(self.read(), self.BRIEF, "JOURNEY-0000A001")[0], cells.FAIL)
        for changed in (self.BRIEF[1:], self.BRIEF.replace("\n", " "), "Attached file\n" + self.BRIEF):
            verdict = cells.record_verdict(self.read(changed), self.BRIEF, "JOURNEY-0000A001")
            self.assertEqual(verdict[0], cells.FAIL, changed)
            self.assertIn("differs from it at character", verdict[1])
        self.assertEqual(cells.record_verdict({"error": "gone"}, self.BRIEF, "JOURNEY-0000A001")[0], cells.FAIL)

    def test_the_long_brief_fills_a_brief_and_the_at_brief_names_a_missing_file(self):
        from agent_journey.journey import BRIEF_CAP, MISSING_FILE, at_brief, long_brief
        text = long_brief("JOURNEY-0000A001")
        self.assertEqual(len(text.encode()), BRIEF_CAP)
        self.assertTrue(text.startswith("-") and "\t" in text and text.count("\n") > 100)
        # Numbered filler, not one line repeated, which Grok 4.7 refused as a prescribed token (#4176).
        notes = [line for line in text.splitlines() if line.startswith("- Note ")]
        self.assertGreater(len(set(notes)), 100)
        self.assertEqual(len(set(notes)), len(notes))
        self.assertTrue(text.rstrip().endswith("Reply with exactly JOURNEY-0000A001"))
        at = at_brief("JOURNEY-0000A001")
        self.assertTrue(at.startswith(f"@{MISSING_FILE} ") and "\t" in at and "\n" in at)
        self.assertTrue(at.rstrip().endswith("Reply with exactly JOURNEY-0000A001"))


class InputRung(unittest.TestCase):
    CODEX = ["launch_prompt", "typed"]
    CLAUDE = ["launch_prompt", "typed"]

    def test_a_letter_passes_through_the_first_rung_the_agent_declares(self):
        used = [{"kind": "input.rung", "rung": "typed"}]
        self.assertEqual(cells.rung_verdict(self.CODEX, used), (cells.PASS, "carried by typed"))
        self.assertEqual(cells.rung_verdict(["typed"], [{"kind": "input.rung", "rung": "typed"}])[0], cells.PASS)

    def test_a_declared_rung_that_fell_to_typing_fails_with_its_reason(self):
        fell = [{"kind": "input.rung_unavailable", "rung": "agent_api", "reason": "agent_not_found"},
                {"kind": "input.rung", "rung": "typed"}]
        verdict = cells.rung_verdict(["agent_api", "typed"], fell)
        self.assertEqual(verdict[0], cells.FAIL)
        self.assertIn("agent_not_found", verdict[1])
        self.assertEqual(cells.rung_verdict(self.CODEX, [])[0], cells.FAIL)

    def test_an_agent_whose_only_rung_after_its_start_is_typing_passes_typed(self):
        typed = [{"kind": "input.rung", "rung": "typed"}]
        self.assertEqual(cells.rung_verdict(self.CLAUDE, typed), (cells.PASS, "carried by typed"))


class ComposerCheck(unittest.TestCase):
    def test_only_a_passed_check_of_the_agent_settles_the_menu_cell(self):
        missed = {"kind": "composer.version_checked", "agent": "codex", "verdict": "not_empty"}
        other = {"kind": "composer.version_checked", "agent": "claude-code", "verdict": "empty"}
        passed = {"kind": "composer.version_checked", "agent": "codex", "verdict": "empty", "version": "0.163.0"}
        self.assertIsNone(cells.composer_check([missed, other], "codex"))
        self.assertEqual(cells.composer_check([missed, passed, other], "codex"), passed)


class UnansweredTurn(unittest.TestCase):
    """A turn the agent never answered, the one failure a provider's refusal
    explains, is told from one answered in other words by where the agent
    was asked, not by where the reader started."""

    def events(self, *texts):
        return [{"role": role, "text": text} for role, text in texts]

    def test_a_prompt_after_a_conversation_copied_or_continued_with_no_answer_is_unanswered(self):
        # A fork's session starts with the conversation it copied.
        events = self.events(("user", "Reply with exactly JOURNEY-1"), ("assistant", "JOURNEY-1"),
                             ("user", "Reply with exactly JOURNEY-2"))
        reply = cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-2")
        turn = cells.turn_verdict([], events, "JOURNEY-2")
        for verdict in (reply, turn):
            self.assertEqual((verdict[0], cells.kind(verdict)), (cells.FAIL, cells.NO_ANSWER))

    def test_an_answer_in_other_words_after_the_prompt_is_not_unanswered(self):
        events = self.events(("user", "Reply with exactly JOURNEY-2"), ("assistant", "something else"))
        for verdict in (cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-2"),
                        cells.turn_verdict([], events, "JOURNEY-2")):
            self.assertEqual((verdict[0], cells.kind(verdict)), (cells.FAIL, None))

    def test_a_letter_its_bell_line_names_counts_from_where_the_reader_started(self):
        events = self.events(("assistant", "JOURNEY-1"), ("user", "🦉 a letter · hide inbox"))
        self.assertEqual(cells.kind(cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-2", 1)),
                         cells.NO_ANSWER)
        self.assertIsNone(cells.kind(cells.reply_verdict({"session": "s", "events": events}, "s", "JOURNEY-2")))


class BusyAndMenuLetters(unittest.TestCase):
    def read(self, *texts):
        return {"session": "s", "events": [{"role": role, "text": text} for role, text in texts]}

    # docs/delivery.md: one path per letter; Stop continues the held turn.
    # These are evidence-boundary tests, not copies of the verdict's branches.
    def busy(self, *, route="turn_end", texts=None, shown=None, trace=None, session="s", **changes):
        held, letter = "JOURNEY-00000001", "JOURNEY-00000002"
        read = self.read(*(("assistant", held + "\n" + letter),) if texts is None else texts)
        read["events"][-1]["at"] = 20  # Merged sessions retain the first response time.
        args = dict(declared=["bell", "turn_end"], input_rungs=["typed"], rungs=[],
                    sent_at=10, observed_at=40, activities=[("working", 5), ("stopped", 20), ("stopped", 35)],
                    responses=[
                        {"generation": True, "schema": False, "answered": held, "at": 20},
                        {"generation": True, "schema": False, "answered": letter, "at": 30}])
        if route == "bell":
            args["rungs"] = [{"kind": "input.rung", "rung": "typed"}]
        if trace is not None:
            args["responses"] = trace
        args.update(changes)
        evidence = dict(state="delivered", hook_confirmed=True,
                        bell_attempts=int(route == "bell"), tool_handovers=int(route == "turn_end"))
        if shown:
            evidence.update(shown)
        return cells.busy_letter_verdict(evidence, read, session, held, letter, **args)

    def test_stop_continuation_accepts_merged_session_only_with_independent_ordered_responses(self):
        self.assertEqual(self.busy()[0], cells.PASS)
        for trace in ([], [{"generation": True, "schema": False, "answered": "JOURNEY-00000002", "at": 30}]):
            with self.subTest(trace=trace):
                self.assertEqual(self.busy(trace=trace)[0], cells.FAIL)
        self.assertEqual(self.busy(responses=None)[0], cells.FAIL)

    def test_live_stop_payloads_prove_order_without_a_fake_provider(self):
        stops = [dict(session="s", reason="end_turn", subagent=False, active=active,
                      answers=[answer], at=at) for active, answer, at in
                 ((False, "JOURNEY-00000001", 20), (True, "JOURNEY-00000002", 30))]
        self.assertEqual(self.busy(responses=None, stops=stops)[0], cells.PASS)
        cumulative = [stops[0], {**stops[1], "answers": ["JOURNEY-00000001", "JOURNEY-00000002"]}]
        self.assertEqual(self.busy(responses=None, stops=cumulative)[0], cells.PASS)
        for changed in ([], stops[:1], stops + stops[-1:], list(reversed(stops)),
                        [stops[0], {**stops[1], "session": "other"}],
                        [stops[0], {**stops[1], "active": False}],
                        [stops[0], {**stops[1], "reason": "shutdown"}],
                        [stops[0], {**stops[1], "answers": ["JOURNEY-00000002"] * 2}],
                        [stops[0], {**stops[1], "subagent": True}],
                        [{**stops[0], "at": 9}, stops[1]],
                        [stops[0], {**stops[1], "at": 41}],
                        [{**stops[0], "at": 31}, {**stops[1], "at": 32}]):
            with self.subTest(changed=changed):
                # A good provider trace cannot override broken Stop evidence.
                self.assertEqual(self.busy(stops=changed)[0], cells.FAIL)

    def test_a_letter_sent_after_the_held_turn_ended_measured_no_working_agent(self):
        # Claude Code in every real-login run of 2026-12-14 to 16: its turn
        # ended before the letter existed, and the bell of an agent at rest passed.
        texts = (("assistant", "JOURNEY-00000001"), ("user", "bell"), ("assistant", "JOURNEY-00000002"))
        for ended, status in ((9, cells.FAIL), (10, cells.PASS)):
            rows = [("stopped", 1), ("working", 5), ("stopped", ended), ("working", 25), ("stopped", 35)]
            with self.subTest(ended=ended):
                verdict = self.busy(route="bell", texts=texts, responses=None, activities=rows)
                self.assertEqual(verdict[0], status, verdict)

    def test_bell_still_needs_its_declared_rung_and_one_confirmed_delivery(self):
        texts = (("assistant", "JOURNEY-00000001"), ("user", "bell"), ("assistant", "JOURNEY-00000002"))
        self.assertEqual(self.busy(route="bell", texts=texts, responses=None)[0], cells.PASS)
        for defect in (dict(rungs=[]), dict(input_rungs=["codex_queue", "typed"]),
                       dict(shown={"bell_attempts": 2}), dict(shown={"hook_confirmed": False}),
                       dict(shown={"tool_handovers": 1})):
            with self.subTest(defect=defect):
                self.assertEqual(self.busy(route="bell", texts=texts, **defect)[0], cells.FAIL)

    def test_bell_hook_intake_is_owned_by_the_bell_turn_not_a_second_delivery(self):
        texts = (("assistant", "JOURNEY-00000001"), ("user", "the bell"),
                 ("assistant", "JOURNEY-00000002"))
        shown = dict(tool_handovers=1, bell_line="the bell", bell_turn={"session": hashlib.sha256(b"s").hexdigest(),
                                  "digest": hashlib.sha256(b"the bell").hexdigest()})
        args = dict(route="bell", texts=texts, declared=["bell_hook", "turn_end"], shown=shown)
        self.assertEqual(self.busy(**args)[0], cells.PASS)
        self.assertEqual(self.busy(**{**args, "texts": (("user", "the bell"), *texts)})[0], cells.PASS)
        self.assertEqual(self.busy(**{**args, "texts": (texts[0], texts[1], texts[1], texts[2])})[0], cells.FAIL)
        for defect in (dict(declared=["bell", "turn_end"]),
                       dict(shown={**shown, "bell_turn": None}),
                       dict(shown={**shown, "bell_turn": {**shown["bell_turn"], "session": "wrong"}}),
                       dict(shown={**shown, "bell_line": "another bell"}),
                       dict(shown={**shown, "tool_handovers": 2}), dict(rungs=[]),
                       dict(texts=(texts[1], texts[0], texts[2])),
                       dict(stops=[{"error": "observer_failed"}])):
            with self.subTest(defect=defect):
                self.assertEqual(self.busy(**{**args, **defect})[0], cells.FAIL)

    def test_a_letter_answered_by_nothing_past_the_held_answer_is_a_turn_never_answered(self):
        # Grok 1.0.52 on 2026-12-02: the held turn answered, the hook handed
        # the letter over, and the provider refused the turn that followed.
        held = (("user", "Reply with exactly JOURNEY-00000001 (journey-hold)"), ("assistant", "JOURNEY-00000001"))
        earlier = (("user", "brief"), ("assistant", "JOURNEY-0000000A"))
        for texts in (earlier + held, earlier + held[:1]):
            with self.subTest(texts=texts):
                verdict = self.busy(texts=texts)
                self.assertEqual(verdict[0], cells.FAIL)
                self.assertEqual(cells.kind(verdict), cells.NO_ANSWER)
        # Words past the held answer that do not carry the letter's token are an answer.
        verdict = self.busy(texts=earlier + held + (("assistant", "done"),))
        self.assertEqual((verdict[0], cells.kind(verdict)), (cells.FAIL, None))

    def test_another_session_or_human_echo_is_not_an_answer(self):
        self.assertEqual(self.busy(session="other")[0], cells.FAIL)
        self.assertEqual(self.busy(texts=(("user", "JOURNEY-00000001 JOURNEY-00000002"),))[0], cells.FAIL)

    def test_stop_requires_declared_path_and_rejects_duplicate_or_unconfirmed_delivery(self):
        for defect in (dict(declared=["bell"]), dict(shown={"state": "pending"}),
                       dict(shown={"hook_confirmed": False}), dict(shown={"tool_handovers": 0}),
                       dict(shown={"tool_handovers": 2}), dict(shown={"bell_attempts": 1}),
                       dict(rungs=[{"kind": "input.rung", "rung": "typed"}])):
            with self.subTest(defect=defect):
                self.assertEqual(self.busy(**defect)[0], cells.FAIL)

    def test_held_then_letter_must_occur_once_in_both_session_and_trace(self):
        h, t = "JOURNEY-00000001", "JOURNEY-00000002"
        for text in (t + h, h + t + t, h + h + t, t, h):
            with self.subTest(text=text):
                self.assertEqual(self.busy(texts=(("assistant", text),))[0], cells.FAIL)
        for trace in ([t, h], [h, t, t], [h, h, t]):
            rows = [{"generation": True, "schema": False, "answered": value, "at": 20 + i}
                    for i, value in enumerate(trace)]
            self.assertEqual(self.busy(trace=rows)[0], cells.FAIL)
        for times in ((9, 30), (30, 20), (20, 41)):
            rows = [{"generation": True, "schema": False, "answered": value, "at": at}
                    for value, at in zip((h, t), times)]
            self.assertEqual(self.busy(trace=rows)[0], cells.FAIL)

    def test_a_menu_letter_passes_only_answered_after_one_bell(self):
        read = self.read(("user", "/model"), ("user", "bell"), ("assistant", "JOURNEY-00000003"))
        shown = {"state": "delivered", "bell_attempts": 1}
        self.assertEqual(cells.menu_letter_verdict(shown, read, "s", "JOURNEY-00000003", 0)[0], cells.PASS)
        self.assertEqual(cells.menu_letter_verdict({**shown, "state": "pending"}, read, "s", "JOURNEY-00000003", 0)[0],
                         cells.FAIL)


class FirstGuidance(unittest.TestCase):
    """A start's first prompt, beside another open pane of the agent, carries Hide's guidance (hermes, 2026-12-28)."""

    ROW = {"cells": {"guidance_memory": True}}

    def asked(self, *carried):
        title = {"answered": "JOURNEY-1", "tools": False, "guidance": False}
        return [{"kind": "models"}, title, *({**title, "tools": True, "guidance": each} for each in carried)]

    def test_the_request_that_asked_first_has_it(self):
        self.assertEqual(cells.guidance_verdict(self.ROW, self.asked(True), "JOURNEY-1")[0], cells.PASS)
        # A later request of the turn that has it does not make up for the prompt.
        self.assertEqual(cells.guidance_verdict(self.ROW, self.asked(False, True), "JOURNEY-1")[0], cells.FAIL)
        self.assertEqual(cells.guidance_verdict(self.ROW, self.asked(True), "JOURNEY-2")[0], cells.FAIL)

    def test_nothing_is_looked_at_where_nobody_can_or_none_is_given(self):
        self.assertEqual(cells.guidance_verdict(self.ROW, None, "JOURNEY-1")[0], cells.PASS)
        without = {"cells": {"guidance_memory": False}}
        self.assertEqual(cells.guidance_verdict(without, self.asked(False), "JOURNEY-1")[0], cells.PASS)

    def test_a_first_prompt_that_reached_another_model_than_the_start_named_fails(self):
        def asked(*models):
            return [{"answered": "JOURNEY-1", "tools": True, "model": model} for model in models]
        named = "journey/journey-model-picked"
        self.assertEqual(cells.model_verdict(named, asked("journey-model-picked"), "JOURNEY-1")[0], cells.PASS)
        # The right model of a later request does not make up for the prompt.
        status, reason = cells.model_verdict(named, asked("journey-model", "journey-model-picked"), "JOURNEY-1")
        self.assertEqual(status, cells.FAIL)
        self.assertIn("went to journey-model and not to journey/journey-model-picked", reason)
        self.assertEqual(cells.model_verdict(named, asked("journey-model-picked"), "JOURNEY-2")[0], cells.FAIL)
        self.assertEqual(cells.once_verdict(asked("journey-model-picked"), "JOURNEY-1")[0], cells.PASS)
        self.assertEqual(cells.once_verdict(asked("journey-model-picked", "journey-model"), "JOURNEY-1")[0], cells.FAIL)
        for model, log in ((None, asked("journey-model")), (named, None)):
            self.assertEqual(cells.model_verdict(model, log, "JOURNEY-1")[0], cells.PASS)


if __name__ == "__main__":
    unittest.main()
