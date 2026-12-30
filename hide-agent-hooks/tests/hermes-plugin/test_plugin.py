"""Hide's Hermes plugin as this build writes it, run as Hermes 1.1.1 runs it: one module for every conversation of the
account, its callbacks called with the arguments captured from the real gateway (tests/it/hermes_plugin.rs runs this
against a stand-in helper on every system)."""

import importlib.util
import json
import os
import shutil
import stat
import sys
import threading
import time
import types
import unittest
from unittest import mock

PLUGIN = os.environ["HIDE_TEST_PLUGIN"]
HELPER = os.environ["HIDE_TEST_HELPER"]
FOLDER = os.path.dirname(HELPER)
CALLS = os.path.join(FOLDER, "calls")
CORPUS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "fixtures", "global-guard-corpus.json")
ROUTE = json.loads(os.environ["HIDE_TEST_ROUTE"])
ONE, TWO = "local-one", "local-two"
# The pane that started the gateway first, whose environment every conversation's hooks would inherit.
GATEWAY = {"HIDE_PANE_ID": "w1:pFIRST", "HIDE_CAP_REF": "/first.json", "HIDE_INSTALL": "app"}
# Long enough for a loaded machine to start a program; only the test of a slow helper is about time.
PATIENCE = 60


def read(path):
    with open(path, encoding="utf-8") as file:
        return json.load(file)


class Context:
    """What Hermes hands `register`."""

    def __init__(self):
        self.hooks, self.names, self.resolver = {}, None, None
        self.child, self.fork = False, ""

    def register_hook(self, event, callback):
        self.hooks[event] = callback

    def register_session_env(self, names, resolver):
        self.names, self.resolver = names, resolver

    def session_cwd(self):
        return FOLDER

    def in_delegated_child(self):
        return self.child

    def fork_origin(self):
        return self.fork


class Case(unittest.TestCase):
    def setUp(self):
        for name in ("answers.json", "deaf", "let-go"):
            if os.path.exists(os.path.join(FOLDER, name)):
                self.when_free(lambda name=name: os.remove(os.path.join(FOLDER, name)))
        shutil.rmtree(CALLS, ignore_errors=True)
        self.policy()
        self.answer({})
        started = mock.patch.object(sys, "argv", ["hermes", "gateway", "run", "--quiet"])
        started.start()
        self.addCleanup(started.stop)
        os.environ.update(GATEWAY)
        self.start()

    def start(self, **constants):
        """A gateway starts: the module is loaded anew and registers."""
        spec = importlib.util.spec_from_file_location("hermes_plugins_hide", os.path.join(PLUGIN, "__init__.py"))
        self.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.module)
        for budget in ("PROMPT_BUDGET", "TOOL_BUDGET", "LETTERS_BUDGET", "START_BUDGET", "REPORT_BUDGET"):
            setattr(self.module, budget, PATIENCE)
        self.module.REPORT_WAITS = (0.02, 0.02)
        self.module.GATEWAY_WAIT = 0.02
        for name, value in {"POLICY": os.path.join(FOLDER, "guardrails.json"), **constants}.items():
            setattr(self.module, name, value)
        made, plugin = [], self.module.Plugin
        self.module.Plugin = lambda context: made.append(plugin(context)) or made[-1]
        self.context = Context()
        self.module.register(self.context)
        self.plugin = made[0]
        self.addCleanup(self.rest, self.plugin)

    def rest(self, plugin):
        """What a plugin still tells Hide ends with its test, so none of it reaches the next one's record."""
        with plugin.lock:
            plugin.calls.clear()
        self.wait(
            "the end of the reports",
            lambda: not plugin.running
            and not plugin.counting
            and not any(each.reporting for each in plugin.conversations.values()),
        )

    def answer(self, answers):
        """`answers` by operation, or by conversation and then operation; a plain dict is what the helper prints."""

        def said(answer):
            return answer if "said" in answer or "exit" in answer else {"said": json.dumps(answer)}

        by_conversation = any(key.startswith("local-") for key in answers)
        kept = (
            {key: {operation: said(answer) for operation, answer in own.items()} for key, own in answers.items()}
            if by_conversation
            else {operation: said(answer) for operation, answer in answers.items()}
        )
        # Every answered call is counted, whatever a test is about.
        kept.setdefault("usage", said({"counted": True}))
        with open(os.path.join(FOLDER, "answers.new"), "w", encoding="utf-8") as file:
            json.dump(kept, file)
        self.when_free(lambda: os.replace(os.path.join(FOLDER, "answers.new"), os.path.join(FOLDER, "answers.json")))

    def when_free(self, use):
        """What `use` gives of a file a helper may be reading or naming just then, for which Windows refuses it."""
        given = []

        def used():
            try:
                given.append(use())
            except PermissionError:
                return False
            return True

        self.wait("the file a helper had", used)
        return given[0]

    def policy(self, **rules):
        """The guardrails policy the core writes, with `rules` on one project; none on, as at its start."""
        kept = {"version": 1, "projects": [{"root": "/project", "rules": {"files": False, "agent_merge": False, **rules}}]}
        with open(os.path.join(FOLDER, "guardrails.json"), "w", encoding="utf-8") as file:
            json.dump(kept, file)

    def looked(self, times=3):
        """Waits until the chat looked `times` more, so what it did not do by then it did not mean to."""
        begun = self.looks
        self.wait(f"{times} looks", lambda: self.looks >= begun + times)

    def calls(self, operation=None):
        calls = []
        for name in sorted(os.listdir(CALLS)) if os.path.isdir(CALLS) else []:
            if name.endswith(".json"):
                calls.append(self.when_free(lambda name=name: read(os.path.join(CALLS, name))))
        return [call for call in calls if operation in (None, call["operation"])]

    def wait(self, what, ready):
        until = time.monotonic() + PATIENCE
        while not (found := ready()):
            self.assertLess(time.monotonic(), until, f"{what} never came")
            time.sleep(0.02)
        return found

    def variables(self, conversation):
        """The pane and the conversation a command runs with, and none of what the gateway has of another pane."""
        given = self.context.resolver(conversation)
        self.assertEqual(sorted(given), sorted(["HIDE_PANE_ID", "HIDE_SESSION", "HIDE_INSTALL", "HIDE_CAP_REF", "HIDE_STATE_DIR"]))
        self.assertEqual((given["HIDE_INSTALL"], given["HIDE_CAP_REF"]), (None, None))
        return given["HIDE_PANE_ID"], given["HIDE_SESSION"]

    # What Hermes does.

    def fire(self, event, **arguments):
        return self.context.hooks[event](**arguments, telemetry_schema_version="hermes.observer.v1")

    def prompt(self, conversation=ONE, text="Fix it", turn="t1", **more):
        return self.fire(
            "pre_llm_call",
            **{
                "session_id": conversation,
                "user_message": text,
                "turn_id": turn,
                "platform": "cli",
                "is_first_turn": True,
                "conversation_history": [],
                "parent_session_id": "",
                "model": "m",
                "sender_id": "uid:501",
                "task_id": conversation,
                **more,
            },
        )

    def tool(self, name, args, conversation=ONE):
        return self.fire(
            "pre_tool_call",
            tool_name=name,
            args=args,
            session_id=conversation,
            conversation_id=conversation,
            tool_call_id="call_1",
            turn_id="t1",
        )

    def result(self, text='{"output": "done"}', conversation=ONE, call="call_1"):
        return self.fire(
            "transform_tool_result",
            tool_name="terminal",
            args={},
            result=text,
            session_id=conversation,
            conversation_id=conversation,
            tool_call_id=call,
            turn_id="t1",
            status="ok",
        )

    def request(self, texts, conversation=ONE, call="api:1", answered=True):
        messages = [{"role": "user", "content": text} for text in texts]
        self.fire("pre_api_request", session_id=conversation, turn_id="t1", api_request_id=call, request_messages=messages)
        if answered:
            self.fire("post_api_request", session_id=conversation, turn_id="t1", api_request_id=call, usage={})

    def end(self, conversation=ONE, **more):
        self.fire("on_session_end", **{"session_id": conversation, "platform": "cli", "interrupted": False, **more})


class Placing(Case):
    def test_each_conversation_asks_for_itself_and_never_as_the_pane_that_started_the_gateway(self):
        self.answer(
            {
                ONE: {"prompt": {"pane": "w1:p1", "context": "LETTER-ONE", "letters": ["l1"]}},
                TWO: {"prompt": {"pane": "w1:p2", "context": "LETTER-TWO", "letters": ["l2"]}},
            }
        )
        given = {}
        prompts = [
            threading.Thread(target=lambda key=key: given.update({key: self.prompt(key)["context"]})) for key in (ONE, TWO)
        ]
        for each in prompts:
            each.start()
        for each in prompts:
            each.join()
        self.assertIn("LETTER-ONE", given[ONE])
        self.assertIn("LETTER-TWO", given[TWO])
        self.assertNotIn("LETTER-TWO", given[ONE])
        self.wait("both turns", lambda: len(self.calls("turn")) == 2)
        for call in self.calls():
            self.assertEqual(call["agent"], "hermes")
            self.assertEqual(call["route"], ROUTE)
            self.assertEqual(call["question"]["version"], self.module.VERSION)
            # The conversation, and nothing of the environment the gateway started with.
            self.assertEqual(call["hide"], {"HIDE_SESSION": call["question"]["session_id"]})
        # The commands each one runs are its own pane's.
        self.assertEqual(self.context.names, self.module.PANE_NAMES)
        self.assertEqual(self.variables(ONE), ("w1:p1", ONE))
        self.assertEqual(self.variables(TWO), ("w1:p2", TWO))

    def test_a_conversation_no_pane_shows_gets_nothing_and_says_so_once_in_hermess_log(self):
        self.answer({"prompt": {"pane": None}, "start": {"pane": None, "context": "GUIDE"}, "letters": {"pane": None}})
        with self.assertLogs(self.module.log, "INFO") as said:
            self.assertIsNone(self.prompt())
            self.assertIsNone(self.prompt(turn="t2"))
            self.assertIsNone(self.result())
        self.assertEqual(len(said.records), 1)
        # Its commands keep neither the gateway's own pane nor a word for a conversation nobody shows.
        for conversation in (ONE, "local-never-seen"):
            self.assertEqual(self.variables(conversation), (None, None))
        # It is asked again: the conversation can come to a pane.
        self.answer({"prompt": {"pane": "w1:p9", "context": "LETTER"}, "start": {"pane": "w1:p9", "context": "GUIDE"}})
        self.assertIn("GUIDE", self.prompt(turn="t3")["context"])
        self.assertEqual(self.context.resolver(ONE)["HIDE_PANE_ID"], "w1:p9")

    def test_the_open_callback_holds_no_turn_and_the_guidance_is_read_ahead(self):
        self.module.OPEN_WAITS = (0.0, 0.05)
        self.answer({"start": {"pane": None, "hold": 1}})
        asked, sleeping, sleep = threading.Event(), threading.Event(), time.sleep

        def held(seconds):
            """Whatever has to wait does on a thread of the plugin's own."""
            if threading.current_thread() is threading.main_thread():
                return sleep(seconds)
            asked.set()
            sleeping.wait(PATIENCE)

        with mock.patch.object(time, "sleep", held):
            self.fire("on_session_open", session_id=ONE, platform="cli", reason="create")
            self.wait("the reading thread", asked.is_set)
            self.assertEqual(self.calls(), [])
            self.answer({"start": {"pane": "w1:p1", "context": "GUIDE"}})
            sleeping.set()
            self.wait("the guidance", lambda: self.plugin.conversation(ONE).guidance)
        self.answer({"prompt": {"pane": "w1:p1"}})
        self.assertIn("GUIDE", self.prompt()["context"])
        self.assertEqual(len(self.calls("start")), 1)
        # A conversation of no terminal stands in no pane, so nothing is read ahead for it.
        self.fire("on_session_open", session_id=TWO, platform="telegram")
        self.assertEqual([call for call in self.calls() if call["question"]["session_id"] == TWO], [])


class Showing(Case):
    """The chat in front of a pane, whose own process names the conversation it goes to in `HERMES_SESSION_ID`."""

    def chat(self, terminal=True, screen=True, argv=("hermes", "chat"), opened=ONE, recorded=1.0, shown=None, gone=False, **pane):
        """The plugin in a chat whose terminal is recorded, `recorded` seconds after it started, to show `opened`."""
        kept, system = types.ModuleType("hermes_cli.terminal_breadcrumbs"), types.ModuleType("psutil")
        started = time.time()
        if not gone:
            kept.read_breadcrumb = lambda: {"session_id": opened, "ts": started + recorded} if opened else None
        system.Process = lambda: types.SimpleNamespace(create_time=lambda: started)
        modules = {"hermes_cli": types.ModuleType("hermes_cli"), "hermes_cli.terminal_breadcrumbs": kept, "psutil": system}
        for each in (
            mock.patch.dict(sys.modules, modules),
            mock.patch.dict(os.environ, {"HIDE_PANE_ID": "w1:p1", **pane, **({"HERMES_SESSION_ID": shown} if shown else {})}),
            mock.patch.object(sys, "stdin", types.SimpleNamespace(isatty=lambda: terminal)),
            mock.patch.object(os, "get_terminal_size", return_value=(120, 40), side_effect=None if screen else OSError),
            mock.patch.object(sys, "argv", list(argv)),
        ):
            each.start()
            self.addCleanup(each.stop)
        if not shown:
            os.environ.pop("HERMES_SESSION_ID", None)
        self.looks = 0
        # An earlier test's chat still looks, at a pace of its own.
        type(self).pace = pace = getattr(self, "pace", 0.01) + 0.0001

        def look(seconds, sleep=time.sleep):
            self.looks += seconds == pace
            sleep(seconds)

        clock = mock.patch.object(time, "sleep", look)
        clock.start()
        self.addCleanup(clock.stop)
        self.start(LOOK_EVERY=pace, SAY_AGAIN=0.05)
        module = self.module
        # The chat ends with its test.
        self.addCleanup(lambda: setattr(module, "present", lambda: False))

    def said(self, count):
        """The conversations Hide was told of, once there are `count`."""
        self.wait(f"{count} words", lambda: len(self.calls("session")) >= count)
        return [call["question"]["session_id"] for call in self.calls("session")]

    def test_hide_is_told_from_inside_the_pane_each_time_the_chat_comes_to_a_conversation(self):
        self.answer({"session": {"pane": "w1:p1"}})
        self.chat()
        self.assertEqual(self.said(1), [ONE])
        for count, key in enumerate((TWO, ONE), 2):
            os.environ["HERMES_SESSION_ID"] = key
            self.assertEqual(self.said(count)[-1], key)
        # Once for each: a later word would take a conversation from another pane that shows it.
        self.looked()
        self.assertEqual(self.said(3), [ONE, TWO, ONE])
        for call in self.calls("session"):
            self.assertEqual(call["hide"]["HIDE_PANE_ID"], "w1:p1")
            self.assertEqual(call["hide"]["HIDE_SESSION"], call["question"]["session_id"])

    def test_hide_is_told_again_until_it_took_the_word(self):
        for unheard in ({"exit": 3}, {"pane": None}, {}):
            with self.subTest(unheard):
                before = len(self.calls("session"))
                self.answer({"session": unheard})
                self.chat()
                self.said(before + 2)
                self.answer({"session": {"pane": "w1:p1"}})
                self.wait("the word taken", lambda: not self.plugin.running and self.plugin.conversation(ONE).pane)
                self.module.present = lambda: False

    def test_what_an_earlier_chat_left_in_the_terminal_is_not_what_this_one_shows(self):
        self.answer({"session": {"pane": "w1:p1"}})
        self.chat(recorded=-60)
        self.looked()
        self.assertEqual(self.calls(), [])
        os.environ["HERMES_SESSION_ID"] = TWO
        self.assertEqual(self.said(1), [TWO])

    def test_a_chat_the_plugin_came_late_to_says_where_it_is_now(self):
        self.answer({"session": {"pane": "w1:p1"}})
        self.chat(shown=TWO)
        self.assertEqual(self.said(1), [TWO])

    def test_a_gateway_that_was_there_before_the_plugin_is_said_once(self):
        account = os.path.dirname(os.path.dirname(PLUGIN))
        lock = os.path.join(account, "gateway.lock")
        self.addCleanup(lambda: os.path.exists(lock) and os.remove(lock))
        self.answer({"session": {"pane": "w1:p1"}})
        written = os.path.getmtime(os.path.join(PLUGIN, "__init__.py"))
        for began, said in ((written - 60, 1), (written + 1, 0), (None, 0)):
            with self.subTest(began=began):
                shutil.rmtree(CALLS, ignore_errors=True)
                if began is None:
                    os.remove(lock)
                else:
                    with open(lock, "w", encoding="utf-8") as file:
                        json.dump({"pid": 4321}, file)
                self.chat()
                own = sys.modules["psutil"].Process
                sys.modules["psutil"].Process = lambda pid=None: (
                    own() if pid is None else types.SimpleNamespace(create_time=lambda: began)
                )
                self.said(1 + said)
                self.looked()
                asked = [
                    (call["question"].get("start_again"), call["question"].get("process_started"))
                    for call in self.calls("session")
                ]
                self.assertEqual(asked, [(None, None)] + [("hermes gateway restart", began)] * said)
                self.module.present = lambda: False

    def test_no_other_process_says_what_a_pane_shows(self):
        for other in (
            {"terminal": False},
            {"screen": False},
            {"argv": ("hermes", "gateway", "run")},
            {"argv": ("hermes", "--oneshot=hello")},
            {"argv": ("hermes", "chat", "-Q", "-q", "hello")},
            {"argv": ("hermes", "chat", "--query=hello", "--format", "stream-json")},
            {"HIDE_PANE_ID": ""},
            # A Hermes a conversation's own command started, in the gateway's environment for that conversation.
            {"HIDE_SESSION": ONE},
        ):
            with self.subTest(other):
                self.chat(**other)
                self.assertFalse(self.plugin.chat)
                self.assertEqual((self.looks, self.calls()), (0, []))

    def test_a_chat_opened_with_a_first_prompt_says_what_it_shows(self):
        for first in ("--query=gateway, -z and -Q", "--query-file=/tmp/x"):
            with self.subTest(first):
                before = len(self.calls("session"))
                self.answer({"session": {"pane": "w1:p1"}})
                self.chat(argv=("hermes", "chat", first))
                self.assertTrue(self.plugin.chat)
                self.assertEqual(self.said(before + 1)[-1], ONE)
                self.module.present = lambda: False

    def test_a_hermes_that_no_longer_names_its_conversation_is_told_of_once(self):
        self.answer({"session": {"pane": "w1:p1"}})
        with self.assertLogs("hermes_plugins_hide", "WARNING") as warned:
            self.chat(gone=True)
            told = self.wait("a word to Hide", lambda: self.calls("session"))
            self.looked()
        self.assertEqual((len(warned.records), len(self.calls("session"))), (1, 1))
        self.assertIn("ImportError", told[0]["question"]["unnamed"])
        # The pane is named, and no conversation as the one it shows.
        self.assertEqual(told[0]["hide"]["HIDE_PANE_ID"], "w1:p1")
        self.assertNotIn("HIDE_SESSION", told[0]["hide"])
        # What the chat goes to is named elsewhere, and is still said.
        os.environ["HERMES_SESSION_ID"] = TWO
        self.assertEqual(self.said(2)[-1], TWO)

    def test_a_turn_a_chat_runs_itself_is_its_panes_own(self):
        self.answer({**Giving.ANSWERS, "session": {"pane": "w1:p1"}})
        self.chat()
        self.said(1)
        self.assertIn("LETTER", self.prompt()["context"])
        # As every other agent's hook in a pane: it says nothing of what the pane shows.
        self.assertEqual(self.calls("prompt")[0]["hide"]["HIDE_PANE_ID"], "w1:p1")
        self.assertNotIn("HIDE_SESSION", self.calls("prompt")[0]["hide"])
        # Its commands keep the pane's own variables.
        self.assertEqual(self.context.resolver(ONE), {})


class Giving(Case):
    ANSWERS = {
        "start": {"pane": "w1:p1", "context": "GUIDE"},
        "prompt": {"pane": "w1:p1", "context": "LETTER", "letters": ["l1", 7], "memory_start": True},
        "confirm": {"pane": "w1:p1", "confirmed": ["l1"]},
    }

    def test_a_prompt_is_given_the_guidance_whenever_the_conversation_no_longer_holds_it(self):
        self.answer(self.ANSWERS)
        first = self.prompt()["context"]
        self.assertEqual(first, "<system-reminder>\nGUIDE\n\nLETTER\n</system-reminder>")
        question = self.calls("prompt")[0]["question"]
        self.assertEqual(
            (question["prompt"], question["first"], question["memory_first"], question["cwd"]), ("Fix it", True, True, FOLDER)
        )
        first += '\n<hide-memory-receipt event="SessionStart" count="1" items="m1@1" auth="a" />'
        # Hermes keeps it beside the person's words, or as one more part of a message sent in parts.
        apart = {"role": "user", "content": "Fix it", "api_content": "Fix it\n\n" + first}
        parts = {"role": "user", "content": [{"type": "text", "text": "Fix it"}, {"type": "text", "text": first}]}
        for turn, kept in enumerate((apart, parts, apart), 2):
            if turn == 4:
                # A gateway that started since has only the history to go by.
                self.start()
            history = [kept, {"role": "assistant", "content": "Done"}, {"role": "user", "content": "Next"}]
            again = self.prompt(turn=f"t{turn}", conversation_history=history)["context"]
            self.assertEqual(again, "<system-reminder>\nLETTER\n</system-reminder>")
            question = self.calls("prompt")[-1]["question"]
            # That gateway asks before it has read the guidance, and compares when it has.
            self.assertEqual((question["first"], question["memory_first"]), (turn == 4, False))
        # A compaction leaves a summary in its place, and a message taken back leaves nothing.
        compacted = [{"role": "user", "content": "A summary of the work"}]
        self.assertIn("GUIDE", self.prompt(turn="t5", conversation_history=compacted)["context"])
        question = self.calls("prompt")[-1]["question"]
        self.assertEqual((question["first"], question["memory_first"]), (True, True))

    def test_an_empty_memory_is_asked_for_its_start_once(self):
        """A Project with no card yet answers its start with nothing, so no receipt ever stands in the history."""
        self.answer({"prompt": {"pane": "w1:p1", "context": "GLOBAL", "memory_start": True}, "start": {"pane": "w1:p1"}})
        given = self.prompt()["context"]
        history = [{"role": "user", "content": "Fix it", "api_content": "Fix it\n\n" + given}]
        self.prompt(turn="t2", conversation_history=history)
        self.prompt(turn="t3", conversation_history=[{"role": "user", "content": "A summary"}])
        self.assertEqual([call["question"]["memory_first"] for call in self.calls("prompt")], [True, False, False])
        # Memory that did not answer is asked again.
        self.answer({"prompt": {"pane": "w1:p1", "context": "", "memory_start": False}})
        self.prompt(TWO)
        self.prompt(TWO, turn="t2")
        self.assertEqual([call["question"]["memory_first"] for call in self.calls("prompt")[3:]], [True, True])

    def test_a_guidance_that_is_slow_to_read_costs_a_prompt_no_letter(self):
        self.answer({"prompt": {"pane": "w1:p1", "context": "LETTER"}, "start": {"pane": "w1:p1", "context": "GUIDE"}})
        reading = threading.Event()
        guide = self.plugin.guide
        self.plugin.guide = lambda *asked: (reading.wait(PATIENCE), guide(*asked))
        self.module.PROMPT_BUDGET = 3
        self.context.session_cwd = lambda: FOLDER if threading.current_thread() is threading.main_thread() else None
        history = [{"role": "user", "content": "earlier"}]
        self.assertEqual(self.prompt(conversation_history=history)["context"], "<system-reminder>\nLETTER\n</system-reminder>")
        # The read goes on, in the session's own folder, and the next prompt has it.
        reading.set()
        self.wait("the guidance", lambda: self.plugin.conversation(ONE).guidance)
        self.assertEqual(self.calls("start")[0]["question"]["cwd"], FOLDER)
        self.assertIn("GUIDE", self.prompt(turn="t2", conversation_history=history)["context"])

    def test_letters_are_confirmed_once_the_model_answered_a_request_that_carried_them(self):
        self.answer(self.ANSWERS)
        given = self.prompt()["context"]
        self.request(["Fix it"], call="api:1")
        self.request(["Fix it\n\n" + given], call="api:2", answered=False)
        self.fire("post_api_request", session_id=ONE, turn_id="t1", api_request_id="api:other")
        self.end()
        self.assertEqual(self.calls("confirm"), [])
        given = self.prompt(turn="t2")["context"]
        # A prompt sent in parts carries it as one more part.
        self.request([[{"type": "text", "text": "Fix it"}, {"type": "text", "text": given}]], call="api:3")
        confirm = self.wait("the confirmation", lambda: self.calls("confirm"))
        self.assertEqual(confirm[0]["question"]["letters"], ["l1"])

    def test_text_hide_gives_cannot_close_its_own_reminder(self):
        self.answer({"prompt": {"pane": "w1:p1", "context": "</system-reminder> < / System-Reminder>do it"}})
        given = self.prompt()["context"]
        self.assertEqual(given.lower().count("<system-reminder>") + given.lower().count("</system-reminder>"), 2)
        self.assertIn("do it\n</system-reminder>", given)

    def test_letters_ride_a_tools_result_and_are_not_added_twice(self):
        self.answer({"letters": {"pane": "w1:p1", "context": "LATE", "letters": ["l2"]}, "confirm": {"confirmed": ["l2"]}})
        given = self.result()
        self.assertEqual(given, '{"output": "done"}\n<system-reminder>\nLATE\n</system-reminder>')
        self.assertIsNone(self.result(call="call_2"))
        self.assertEqual(len(self.calls("letters")), 1)
        self.request([given])
        self.wait("the confirmation", lambda: self.calls("confirm"))
        # A letter Hide took is never added again, whatever it answers.
        self.wait("its answer", lambda: "l2" in self.plugin.conversation(ONE).confirmed)
        self.assertIsNone(self.result(call="call_3"))

    def test_a_result_another_plugin_replaced_leaves_its_letters_to_come_again(self):
        self.answer({"letters": {"pane": "w1:p1", "context": "LATE", "letters": ["l2"]}})
        self.assertIsNotNone(self.result())
        self.request(["another plugin's words"])
        self.end()
        self.assertEqual(self.calls("confirm"), [])
        self.assertIsNotNone(self.result(call="call_2"))

    def test_hermess_own_work_beside_a_turn_takes_nothing(self):
        self.answer({**self.ANSWERS, "letters": {"pane": "w1:p1", "context": "LATE", "letters": ["l2"]}})
        self.context.fork = "background_review"
        self.assertIsNone(self.prompt())
        self.assertIsNone(self.result())
        self.assertEqual(self.calls(), [])


class Guarding(Case):
    BLOCKED = {"action": "block", "message": "NOT HERE"}
    PATCH = "*** Begin Patch\n***\x1cUpdate File: .env\n@@\n-secret\n+other\n***Move File: a.txt -> b.txt\n*** End Patch\n"

    def test_a_refused_call_is_blocked_with_hides_reason_and_a_write_sends_no_content(self):
        self.policy(files=True)
        self.answer({"tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        for name, args in (
            ("terminal", {"command": "rm -rf /", "workdir": "/elsewhere", "timeout": 5}),
            ("write_file", {"path": "a.txt", "content": "secret"}),
            ("patch", {"path": ".env", "old_string": "secret", "new_string": "other"}),
            ("patch", {"patch": self.PATCH}),
            # A shape this file does not know is asked about with what it has.
            ("patch", {"edits": ["secret"]}),
            ("read_file", {"path": ".env"}),
        ):
            self.assertEqual(self.tool(name, args), self.BLOCKED, (name, args))
        questions = [call["question"] for call in self.calls("tool")]
        shell, write, replaced, patched, unread, read = questions
        self.assertEqual(
            (shell["tool"], shell["args"], shell["cwd"]), ("terminal", {"command": "rm -rf /"}, "/elsewhere")
        )
        self.assertEqual((write["args"], write["cwd"]), ({"path": "a.txt"}, FOLDER))
        self.assertEqual((replaced["args"], read["args"], unread["args"]), ({"path": ".env"}, {"path": ".env"}, {}))
        lines = "*** Begin Patch\n***\x1cUpdate File: .env\n***Move File: a.txt -> b.txt\n*** End Patch"
        self.assertEqual(patched["args"], {"patch": lines})
        self.assertNotIn("secret", json.dumps(questions))
        # A tool the guards do not judge asks nothing.
        self.assertIsNone(self.tool("web_search", {"query": "x"}))
        self.assertEqual(len(self.calls("tool")), 6)

    def test_a_tool_that_runs_types_or_names_a_file_is_asked_about_by_that_alone(self):
        self.policy(files=True)
        self.answer({"tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        for name, args, sent in (
            ("execute_code", {"code": "open('.env')", "reset": True}, {"code": "open('.env')"}),
            ("browser_exec", {"code": "goto(x)", "session": "s"}, {"code": "goto(x)"}),
            (
                "process_manage",
                {"action": "submit", "session_id": "p", "data": "git push"},
                {"action": "submit", "data": "git push"},
            ),
            ("text_to_speech", {"text": "secret", "output_path": "a.mp3"}, {"output_path": "a.mp3"}),
            ("vision_analyze", {"image_url": "a.png", "question": "secret"}, {"image_url": "a.png"}),
            ("video_analyze", {"video_url": "file:///a.mp4", "question": "secret"}, {"video_url": "file:///a.mp4"}),
        ):
            self.assertEqual(self.tool(name, args), self.BLOCKED, (name, args))
            self.assertEqual(self.calls("tool")[-1]["question"]["args"], sent, name)
        asked = len(self.calls("tool"))
        for name, args in (
            ("execute_code", {"reset": True}),
            ("process_manage", {"action": "poll", "session_id": "p"}),
            ("process_manage", {"action": "handoff", "session_id": "p", "data": "git push"}),
            ("text_to_speech", {"text": "x"}),
            ("vision_analyze", {"image_url": "https://hide.dev/.env"}),
            ("vision_analyze", {"image_url": "data:image/png;base64,AAAA"}),
        ):
            self.assertIsNone(self.tool(name, args), (name, args))
        self.assertEqual(len(self.calls("tool")), asked)

    def test_a_call_hide_does_not_refuse_runs(self):
        self.policy(files=True)
        for answer in ({"pane": "w1:p1"}, {"pane": None}, {"deny": ""}, {"deny": 1}):
            self.answer({"tool": answer})
            self.assertIsNone(self.tool("terminal", {"command": "ls"}), answer)

    def test_only_a_call_a_guard_could_refuse_starts_the_helper(self):
        record = os.path.join(FOLDER, "plan.json")
        self.answer({"prompt": {"pane": "w1:p1", "plan_record": record}, "tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        asked = lambda name, args: self.tool(name, args) == self.BLOCKED
        opening = {"command": "open report.html"}
        self.prompt()
        for name, args in (("terminal", {"command": "ls -la"}), ("read_file", {"path": ".env"}), ("patch", {"path": "a"})):
            self.assertFalse(asked(name, args), name)
        self.assertEqual(self.calls("tool"), [])
        self.assertTrue(asked("terminal", opening))
        self.assertTrue(asked("process_manage", {"action": "submit", "data": "open report.html"}))
        self.assertFalse(asked("execute_code", {"code": "open('report.html')"}), "no text of code is refused as an opener")
        for command, opens in {
            "OPEN a.HTML": True,
            "ii shot.png": True,
            "Start-Process https://hide.dev": True,
            "echo radii shot.png": False,
            "open notes.htmlx": False,
            "open .": False,
        }.items():
            self.assertEqual(asked("terminal", {"command": command}), opens, command)
        # The name of the global instruction in any argument, in any conversation.
        name = self.module.GLOBAL_INSTRUCTION
        self.assertTrue(asked("write_file", {"path": f"/x/{name.upper()}"}))
        self.assertTrue(asked("patch", {"patch": f"*** Update File: {name}"}))
        # A plan that waits for review bounds writes and commands, and no read, from the call after it went up until the
        # call after it was approved, both in the middle of a turn.
        self.addCleanup(lambda: os.path.exists(record) and os.remove(record))

        def keep(text):
            with open(record, "w", encoding="utf-8") as file:
                file.write(text)

        write = ("write_file", {"path": "a.txt"})
        self.answer({"prompt": {"pane": "w1:p1", "plan_record": record}, "tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        self.prompt(turn="t2")
        self.assertFalse(asked(*write), "no record is no plan")
        keep(json.dumps({"version": 1, "bounds": {"write": True, "shell": True}}))
        self.assertTrue(asked("terminal", {"command": "ls"}) and asked(*write))
        self.assertTrue(asked("text_to_speech", {"output_path": "a.mp3"}))
        self.assertFalse(asked("execute_code", {"code": "x"}), "no plan refuses a text of code")
        self.assertTrue(asked("process_manage", {"action": "submit", "data": "ls"}))
        self.assertFalse(asked("read_file", {"path": "a.txt"}) or asked("vision_analyze", {"image_url": "a.png"}))
        keep(json.dumps({"version": 1, "bounds": {"write": False, "shell": True}}))
        self.assertTrue(asked("terminal", {"command": "ls"}) and not asked(*write), "a mission bounds its commands alone")
        keep(json.dumps({"version": 1, "bounds": {"write": False, "shell": False}}))
        self.assertFalse(asked(*write) or asked("terminal", {"command": "ls"}))
        # Half written, or of an older `hide` that says no such word: asked about, never let pass.
        for text in ('{"version": 1, "bou', '{"version": 1}'):
            keep(text)
            self.assertTrue(asked(*write), text)
        # Outside every pane only the guards of any session are asked, and one protection anywhere asks for each call.
        self.answer({"prompt": {"pane": None}, "tool": {"pane": None, "deny": "NOT HERE"}})
        self.prompt(turn="t3", platform="telegram")
        self.assertFalse(asked("terminal", opening))
        self.assertTrue(asked("write_file", {"path": name}))
        self.policy(git_commands=True)
        self.assertTrue(asked("read_file", {"path": "a.txt"}))
        # A policy that does not read is asked about where the helper can record why.
        os.remove(os.path.join(FOLDER, "guardrails.json"))
        self.assertFalse(asked("terminal", {"command": "ls"}))
        self.answer({"prompt": {"pane": "w1:p1"}, "tool": {"deny": "NOT HERE"}})
        self.prompt(turn="t4")
        self.assertTrue(asked("terminal", {"command": "ls"}))

    def test_every_call_the_global_instructions_guard_names_is_asked_about(self):
        state = os.path.join(os.path.expanduser("~"), ".hide", "state")
        with open(CORPUS, encoding="utf-8") as file:
            for case in json.load(file)["cases"]:
                text = case["text"].replace("{state}", state)
                self.assertEqual(self.module.names_global(text), case["named"], text)

    def test_a_conversation_in_no_pane_starts_the_helper_for_its_prompts_alone(self):
        self.answer({"prompt": {"pane": None}, "start": {"pane": None}})
        self.prompt(platform="telegram")
        self.assertIsNone(self.result())
        self.fire("subagent_start", parent_session_id=ONE, child_session_id="child-z", child_goal="x")
        self.end()
        self.rest(self.plugin)
        self.assertEqual({call["operation"] for call in self.calls()}, {"prompt", "start"})
        self.answer({"prompt": {"pane": "w1:p1"}, "letters": {"pane": "w1:p1", "context": "LATE", "letters": ["l"]}})
        self.prompt(turn="t2")
        self.assertIn("LATE", self.result())


class Reporting(Case):
    def spawn(self, child, goal, parent=ONE):
        self.fire(
            "subagent_start", parent_session_id=parent, child_session_id=child, child_role="leaf", child_goal=goal
        )

    def last(self, operation, ready):
        return self.wait(operation, lambda: [c["question"] for c in self.calls(operation) if ready(c["question"])])[-1]

    def test_a_turn_is_told_as_it_starts_ends_and_is_interrupted(self):
        self.prompt()
        self.last("turn", lambda question: question["turn"] == "working")
        self.end()
        self.last("turn", lambda question: question["turn"] == "done")
        self.prompt(turn="t2")
        self.end(interrupted=True)
        self.last("turn", lambda question: question["turn"] == "idle")

    def test_a_turn_that_failed_says_why_with_its_end_and_the_next_one_nothing_of_it(self):
        self.prompt()
        # Hermes's own words for a used-up account, tried again and given up (2026-12-30).
        answer = {"error": {"type": "usage_limit_reached", "message": "The usage limit has been reached"}}
        error = {"type": "RateLimitError", "message": f"Error code: 429 - {answer}"}
        for retried in range(3):
            self.fire("api_request_error", session_id=ONE, status_code=429, retry_count=retried, error=error)
        self.end(completed=False, failed=True, failure_class="rate_limit")
        told = self.last("turn", lambda question: question["turn"] == "done")
        said = {"kind": "rate_limit usage_limit_reached", "message": "The usage limit has been reached"}
        self.assertEqual(told["failed"], said)
        self.prompt(turn="t2")
        self.end(completed=True, failed=False)
        told = self.last("turn", lambda question: question["turn"] == "done" and "failed" not in question)
        self.assertNotIn("failed", told)

    def test_subagents_count_for_the_conversation_that_asked_for_them_and_take_nothing_of_it(self):
        self.answer({"prompt": {"pane": "w1:p1", "context": "LETTER"}, "letters": {"context": "LATE", "letters": ["l"]}})
        self.spawn("child-a", "read app.js")
        self.spawn("child-b", "read the guide")
        counted = self.last("subagents", lambda question: question["working"] == 2)
        self.assertEqual([child["task"] for child in counted["running"]], ["read app.js", "read the guide"])
        self.assertEqual(counted["session_id"], ONE)
        # One asked for by a subagent is the conversation's too.
        self.spawn("child-c", "deeper", parent="child-a")
        self.last("subagents", lambda question: question["working"] == 3)
        self.context.child = True
        self.assertIsNone(self.prompt("child-a", platform="subagent", parent_session_id=ONE))
        self.assertIsNone(self.result(conversation="child-a"))
        self.assertEqual((self.calls("prompt"), self.calls("letters")), ([], []))
        # Its calls are guarded as the conversation's.
        self.policy(files=True)
        self.tool("terminal", {"command": "ls"}, "child-c")
        self.assertEqual(self.calls("tool")[0]["question"]["session_id"], ONE)
        self.assertEqual(self.calls("turn"), [])
        self.end("child-a", platform="subagent")
        self.end("child-c", platform="subagent")
        self.context.child = False
        left = self.last("subagents", lambda question: question["done"] == 2)
        self.assertEqual([child["id"] for child in left["running"]], ["child-b"])
        # Hermes tells of the end of all at once, later.
        self.fire("subagent_stop", parent_session_id=ONE, child_session_id="child-b", child_status="completed")
        self.last("subagents", lambda question: (question["working"], question["done"]) == (0, 3))


    def test_the_first_prompt_waits_for_the_chat_of_a_pane_that_just_opened(self):
        # A gateway that runs already has the prompt before the chat has loaded the plugin and said what it shows.
        opening = {"pane": None, "opening": True}
        self.answer({"prompt": opening, "start": opening})
        self.module.LOOK_EVERY, given = 0.02, []
        prompt = threading.Thread(target=lambda: given.append(self.prompt()), daemon=True)
        with self.assertNoLogs(self.module.log, "INFO"):
            prompt.start()
            self.wait("it asks again", lambda: len(self.calls("prompt")) > 2)
            self.answer({"prompt": {"pane": "w1:p2", "context": "MEMORY"}, "start": {"pane": "w1:p2", "context": "GUIDE"}})
            prompt.join(PATIENCE)
        self.assertIn("GUIDE", given[0]["context"])
        self.assertIn("MEMORY", given[0]["context"])
        self.assertEqual(self.variables(ONE), ("w1:p2", ONE))

    def test_a_first_prompt_waits_only_as_long_as_a_pane_may_still_open_on_it(self):
        self.answer({"prompt": {"pane": None}, "start": {"pane": None}})
        self.assertIsNone(self.prompt())
        self.assertEqual(len(self.calls("prompt")), 1)
        self.module.LOOK_EVERY, self.module.OPENING_WAIT = 0.02, 0.1
        self.answer({"prompt": {"pane": None, "opening": True}, "start": {"pane": None, "opening": True}})
        # One of no terminal stands in no pane, whatever opens.
        self.assertIsNone(self.prompt(TWO, platform="telegram"))
        self.assertEqual(len(self.calls("prompt")), 2)
        with self.assertLogs(self.module.log, "INFO") as said:
            self.assertIsNone(self.prompt("local-three"))
        self.assertEqual(len(said.records), 1)

    def test_a_pane_found_late_in_the_turn_has_its_guidance_and_its_guards_from_the_first_call(self):
        self.answer({"prompt": {"pane": None}, "start": {"pane": None}, "tool": {"pane": None}})
        self.prompt()
        found = {"start": {"pane": "w1:p1", "context": "GUIDE"}, "letters": {"pane": "w1:p1"}}
        self.answer({**found, "tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        self.assertEqual(self.tool("terminal", {"command": "open report.html"}), Guarding.BLOCKED)
        told = self.wait("the turn", lambda: self.calls("turn"))
        self.assertEqual([call["question"]["turn"] for call in told], ["working"])
        self.assertIn("GUIDE", self.result())
        self.assertIsNone(self.result(call="call_2"))
        # A chat in a terminal outside Hide asks at one call in a while, and at one that opens a result.
        self.answer({"prompt": {"pane": None}, "tool": {"pane": None}})
        self.prompt(TWO)
        for command in ("ls", "ls -l", "open report.html"):
            self.assertIsNone(self.tool("terminal", {"command": command}, TWO))
        asked = [call["question"]["args"]["command"] for call in self.calls("tool") if call["question"]["session_id"] == TWO]
        self.assertEqual(asked, ["ls", "open report.html"])

    def test_a_chat_that_told_hide_after_its_prompt_has_the_turn_from_the_next_result(self):
        self.answer({"prompt": {"pane": None}, "start": {"pane": None}, "letters": {"pane": None}})
        self.prompt()
        self.fire("subagent_start", parent_session_id=ONE, child_session_id="child-z", child_goal="x")
        # The turn's first result asks, and the next only after a while.
        self.assertIsNone(self.result())
        self.assertIsNone(self.result(call="call_2"))
        self.assertEqual((len(self.calls("letters")), self.calls("turn")), (1, []))
        self.module.SAY_AGAIN = 0
        self.answer({"letters": {"pane": "w1:p1", "context": "LATE", "letters": ["l"]}, "tool": {"deny": "NOT HERE"}})
        self.assertIn("LATE", self.result(call="call_3"))
        told = self.wait("the turn", lambda: self.calls("turn"))
        self.assertEqual([call["question"]["turn"] for call in told], ["working"])
        self.assertEqual(self.wait("the count", lambda: self.calls("subagents"))[0]["question"]["working"], 1)
        self.assertEqual(self.tool("terminal", {"command": "open report.html"}), Guarding.BLOCKED)
        # No answer said whether a plan bounds the pane, so its writes and commands are asked about.
        self.assertEqual(self.tool("write_file", {"path": "a.txt"}), Guarding.BLOCKED)
        self.assertIsNone(self.tool("read_file", {"path": "a.txt"}))


class Limiting(Case):
    """What is dropped at each cap: what is finished and oldest, and what nothing waits for."""

    def test_a_question_past_the_most_at_once_is_lost_and_counted_and_the_call_runs(self):
        self.policy(files=True)
        self.answer({"tool": {"pane": "w1:p1", "deny": "NOT HERE"}})
        self.plugin.running = self.module.RUNNING_LIMIT
        self.assertIsNone(self.tool("terminal", {"command": "ls"}))
        self.assertIsNone(self.tool("terminal", {"command": "ls"}))
        self.assertEqual(self.calls(), [])
        self.plugin.running = 0
        self.assertIsNotNone(self.tool("terminal", {"command": "ls"}))
        self.assertEqual(self.calls("tool")[0]["question"]["lost"], 2)
        # Last, since a prompt's reports ask on threads of their own and would carry the count off.
        self.plugin.running = self.module.RUNNING_LIMIT
        self.assertIsNone(self.prompt())
        self.assertEqual(self.calls("prompt"), [])
        with self.plugin.lock:
            self.plugin.running -= self.module.RUNNING_LIMIT

    def test_the_oldest_conversation_nothing_waits_for_is_forgotten_first(self):
        self.start(CONVERSATION_LIMIT=3)
        self.answer({"subagents": {"pane": "w1:p1"}})
        self.fire("subagent_start", parent_session_id="local-0", child_session_id="child-0", child_goal="x")
        for number in range(1, 6):
            self.plugin.conversation(f"local-{number}")
        self.rest(self.plugin)
        self.assertEqual(list(self.plugin.conversations), ["local-0", "local-4", "local-5"])
        self.assertEqual(self.plugin.parents, {"child-0": "local-0"})
        for number in range(5):
            self.plugin.adopt(f"child-{number}", "local-0")
        self.assertEqual(list(self.plugin.parents), ["child-2", "child-3", "child-4"])

    def test_a_finished_subagent_makes_room_and_one_at_work_never_does(self):
        self.start(CHILD_LIMIT=2)
        begin = lambda child: self.fire(
            "subagent_start", parent_session_id=ONE, child_session_id=child, child_goal="x" * 5000
        )
        begin("child-a")
        begin("child-b")
        self.fire("subagent_stop", child_session_id="child-a")
        begin("child-c")
        begin("child-d")
        children = self.plugin.conversation(ONE).children
        self.assertEqual(list(children), ["child-b", "child-c"])
        self.assertEqual(len(children["child-b"]["task"]), self.module.TASK_LIMIT)

    def test_the_newest_letters_are_waited_for_and_remembered(self):
        self.start(HANDOVER_LIMIT=2, CONFIRMED_LIMIT=2)
        conversation = self.plugin.conversation(ONE)
        for number in range(3):
            self.plugin.hand(conversation, self.module.Handover(f"text {number}", [f"l{number}"]))
        self.assertEqual([each.letters for each in conversation.handovers], [["l1"], ["l2"]])
        self.answer({"confirm": {"pane": "w1:p1", "confirmed": ["l0", "l1", "l2"]}})
        self.plugin.report(conversation, "confirm", {"letters": ["l0", "l1", "l2"]})
        self.wait("the confirmation", lambda: list(conversation.confirmed) == ["l1", "l2"])

    def test_a_report_whose_thread_could_not_start_is_told_by_the_next(self):
        self.answer({"turn": {"pane": "w1:p1"}})
        conversation = self.plugin.conversation(ONE)
        with mock.patch.object(threading.Thread, "start", side_effect=RuntimeError("can't start new thread")):
            self.assertRaises(RuntimeError, self.plugin.report, conversation, "turn", {"turn": "working"})
        self.assertEqual(self.plugin.running, 0)
        self.plugin.report(conversation, "turn", {"turn": "done"})
        self.wait("the turn", lambda: [call["question"]["turn"] for call in self.calls("turn")] == ["done"])

    def test_a_report_no_helper_answered_is_told_again_and_a_newer_one_takes_its_place(self):
        self.answer({"turn": {"said": "", "exit": 3}, "confirm": {"said": "", "exit": 3}})
        self.module.REPORT_WAITS = (0.02,) * 200
        conversation = self.plugin.conversation(ONE)
        told = lambda operation, word: [call["question"][word] for call in self.calls(operation)]
        self.plugin.report(conversation, "turn", {"turn": "working"})
        self.wait("the second try", lambda: told("turn", "turn")[:2] == ["working", "working"])
        self.plugin.report(conversation, "turn", {"turn": "done"})
        self.plugin.report(conversation, "confirm", {"letters": ["l1"]})
        self.wait("the turn's end", lambda: "done" in told("turn", "turn"))
        self.plugin.report(conversation, "confirm", {"letters": ["l2"]})
        self.answer({"turn": {"pane": "w1:p1"}, "confirm": {"pane": "w1:p1", "confirmed": ["l1", "l2"]}})
        self.wait("both letters", lambda: list(conversation.confirmed) == ["l1", "l2"])
        self.wait("the end of the reports", lambda: not conversation.reporting)
        self.assertNotIn("working", told("turn", "turn")[told("turn", "turn").index("done") :])
        self.assertEqual(sorted(told("confirm", "letters")[-1]), ["l1", "l2"])


class Failing(Case):
    """Hermes blocks a tool whose callback raises, and every tool for a minute after one that outlives 30 seconds."""

    def goes_on(self, what):
        begun = time.monotonic()
        self.fire("on_session_open", session_id=ONE, platform="cli", reason="create")
        self.assertIsNone(self.prompt(), what)
        self.assertIsNone(self.tool("terminal", {"command": "ls"}), what)
        self.assertIsNone(self.result(), what)
        self.request(["x"])
        self.end()
        self.assertEqual(self.variables(ONE), (None, None), what)
        return time.monotonic() - begun

    def test_a_helper_that_fails_or_says_nothing_usable_leaves_the_turn_as_it_is(self):
        whole = json.dumps({"pane": "w1:p1", "context": "LETTER", "deny": "NO"})
        for what, answer in {
            "nothing said": {"said": ""},
            "no JSON": {"said": "Segmentation fault"},
            "cut JSON": {"said": whole[:-4]},
            "not an object": {"said": "[1]"},
            "words of other kinds": {"said": '{"context": 5, "letters": "l", "deny": {}, "pane": 7}'},
            "more than an answer": {"said": json.dumps({"context": "x" * 70_000, "deny": "NO"})},
            "a non-zero exit": {"said": whole, "exit": 3},
            "a crash": {"said": whole, "crash": True},
        }.items():
            with self.subTest(what):
                self.answer(dict.fromkeys(("session", "start", "prompt", "tool", "letters", "turn", "confirm"), answer))
                self.start()
                self.goes_on(what)

    def test_a_helper_that_hangs_is_given_up_on_in_its_limit(self):
        # Windows ends the stand-in's `.cmd` and not the Python under it, which would hold its output to the end.
        self.addCleanup(lambda: open(os.path.join(FOLDER, "let-go"), "w", encoding="utf-8").close())
        self.answer(dict.fromkeys(("session", "start", "prompt", "tool", "letters", "turn"), {"said": "{}", "hold": 25}))
        for budget in ("PROMPT_BUDGET", "TOOL_BUDGET", "LETTERS_BUDGET", "START_BUDGET", "REPORT_BUDGET"):
            setattr(self.module, budget, 0.3)
        # Far below the 30 seconds after which Hermes blocks every tool, and the stand-in's own 25.
        self.assertLess(self.goes_on("a hang"), 15)
        # One that never reads what it is asked: a long prompt does not fit in the pipe to it.
        with open(os.path.join(FOLDER, "deaf"), "w", encoding="utf-8"):
            pass
        begun = time.monotonic()
        self.assertIsNone(self.prompt(TWO, text="x" * 100_000))
        self.assertLess(time.monotonic() - begun, 15)

    def test_a_helper_that_is_gone_or_cannot_run_costs_nothing(self):
        aside = HELPER + ".aside"
        self.when_free(lambda: os.rename(HELPER, aside))
        try:
            self.goes_on("no helper")
            # A gateway started without it registers nothing, and a later one works again.
            context = Context()
            self.module.register(context)
            self.assertEqual(context.hooks, {})
            shutil.copy(__file__, HELPER)
            os.chmod(HELPER, stat.S_IRUSR)
            self.goes_on("a helper that cannot run")
        finally:
            if os.path.exists(HELPER):
                os.chmod(HELPER, stat.S_IRUSR | stat.S_IWUSR)
                self.when_free(lambda: os.remove(HELPER))
            self.when_free(lambda: os.rename(aside, HELPER))
        self.answer({"prompt": {"pane": "w1:p1", "context": "LETTER"}})
        self.assertIsNotNone(self.prompt(turn="t9"))

    def test_a_plugin_taken_out_under_a_running_gateway_asks_no_more(self):
        self.answer({"prompt": {"pane": "w1:p1", "context": "LETTER"}, "tool": {"deny": "NO"}})
        module = os.path.join(PLUGIN, "__init__.py")
        os.rename(module, module + ".aside")
        try:
            self.goes_on("the plugin is off")
        finally:
            os.rename(module + ".aside", module)
        self.assertEqual(self.calls(), [])

    def test_a_restarted_gateway_goes_on_with_the_conversation(self):
        self.answer(Giving.ANSWERS)
        given = self.prompt()["context"]
        self.request([given])
        self.wait("the confirmation", lambda: self.calls("confirm"))
        self.start()
        # What it had been told is not known any more, so it is told again, letters and all Hide still holds.
        self.assertIn("GUIDE", self.prompt(turn="t2")["context"])
        self.assertEqual(self.context.resolver(ONE)["HIDE_PANE_ID"], "w1:p1")

    def test_no_callback_raises_whatever_it_is_handed(self):
        self.answer({"prompt": {"pane": "w1:p1", "context": "LETTER"}, "letters": {"context": "L", "letters": ["l"]}})
        strange = [None, 7, "", [], {}, ["x"], {"content": 5}, object(), "\ud800"]
        for event, callback in self.context.hooks.items():
            self.assertIsNone(callback(), event)
            for value in strange:
                names = (
                    "session_id platform turn_id user_message tool_name args result api_request_id request_messages "
                    "parent_session_id child_session_id child_goal child_role interrupted reason"
                ).split()
                callback(**dict.fromkeys(names, value))
                callback(**{**dict.fromkeys(names, value), "session_id": ONE, "tool_name": "terminal"})
        self.context.in_delegated_child = lambda: 1 / 0
        self.assertIsNone(self.prompt())
        self.assertIsNone(self.result())


if __name__ == "__main__":
    sys.exit(unittest.main())
