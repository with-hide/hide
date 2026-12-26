# Hide's plugin for Hermes Agent, written by Hide's install kit (hide-agent-hooks).
# An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
"""Asks Hide's helper what each conversation gets, and carries its answers.

Hermes runs every conversation of an account in one background gateway, whichever terminal shows it, so this module
runs there once for all of them. The gateway's own environment names the pane that started it first and is never read
for a conversation: each question names its conversation (`HIDE_SESSION`), and Hide finds the pane that shows it. A
pane shows the one its own chat told Hide of (`say_what_it_shows`, the one thing the module does outside the gateway).
A conversation no pane of Hide's shows gets nothing but the project's guardrails.

Hermes refuses a tool whose callback raises or outlives 30 seconds, and then every tool of every pane for a minute, so
nothing here raises, and each question has a limit of its own, after which the turn goes on as if Hide were not there.
"""

import base64
import json
import logging
import os
import re
import subprocess
import sys
import threading
import time
from collections import OrderedDict

HELPER = __HIDE_HELPER__
ROUTE = __HIDE_ROUTE__
# What a pane's own shell gives a `hide` command, which a conversation's commands would find the first pane's of.
PANE_NAMES = ["HIDE_PANE_ID", "HIDE_SESSION", "HIDE_INSTALL", "HIDE_CAP_REF", "HIDE_STATE_DIR"]
VERSION = __HIDE_VERSION__

# The limits of the other agents' hooks: a prompt, a tool call, a tool's result, the guidance and a report.
PROMPT_BUDGET = 1.85
TOOL_BUDGET = 2.5
LETTERS_BUDGET = 1.5
START_BUDGET = 8.0
REPORT_BUDGET = 2.0
# How often a client looks whether it shows another conversation: well inside the waits below.
LOOK_EVERY = 0.25
# While Hide does not take what a pane shows, as when it is not running, the wait doubles up to this.
SAY_AGAIN = 15.0
# How far a program's start as the system tells it can lie from its real one: Linux keeps the boot in whole seconds.
START_SLACK = 1.0
ONE_QUESTION = {"-q", "--query", "-z", "--oneshot"}
# Hermes says a conversation opened just before the pane's chat comes to it; its next turn waits for this callback up to
# five seconds.
OPEN_WAITS = (0.0, 0.3, 0.7, 1.0, 1.5)
OUTPUT_LIMIT = 64 * 1024
# Far inside the helper's 256 KiB input, so a pasted log never costs a prompt its letters.
PROMPT_LIMIT = 32 * 1024
# Questions in flight across every conversation of the account.
RUNNING_LIMIT = 16
CONVERSATION_LIMIT = 256
CHILD_LIMIT = 64
HANDOVER_LIMIT = 16
HANDOVER_AGE = 600.0
CONFIRMED_LIMIT = 512

# The tools whose calls the guards judge, and the arguments that say what a call does. A write's content is not sent.
GUARDED = {"terminal": ("command",), "read_file": ("path",), "write_file": ("path",), "patch": ("path",)}
# How a Memory index a session started with is marked (`hide-session/src/label_transcript.rs`).
MEMORY_START = '<hide-memory-receipt event="SessionStart"'
# Any spelling of the reminder tag the model reads as one, opening or closing.
REMINDER_TAG = re.compile(r"<(\s*/?\s*system-reminder)", re.IGNORECASE)

log = logging.getLogger(__name__)


def present():
    """Whether Hide is still here: its helper, and this file, which a switch-off takes out under a running gateway."""
    return os.path.isfile(HELPER) and os.path.isfile(__file__)


def safe(text):
    """`text` with no reminder tag of its own, so it cannot close Hide's."""
    return REMINDER_TAG.sub("<\u200b\\1", text)


def reminder(text):
    return "<system-reminder>\n" + safe(text) + "\n</system-reminder>"


def words(message):
    """The text of a prompt, which is a string or the parts it was sent in."""
    if isinstance(message, list):
        message = "\n".join(
            part["text"] for part in message if isinstance(part, dict) and isinstance(part.get("text"), str)
        )
    if not isinstance(message, str):
        return ""
    # A lone surrogate would make the JSON the helper reads invalid.
    return message[:PROMPT_LIMIT].encode("utf-8", "replace").decode("utf-8")


def strings(value):
    return [each for each in value if isinstance(each, str)] if isinstance(value, list) else []


def said(messages):
    """Every text of the messages a request or a history carries; a history keeps what a hook added to a prompt apart
    from the person's words, in the message as it was sent (`api_content`)."""
    for message in messages if isinstance(messages, list) else []:
        if not isinstance(message, dict):
            continue
        content = message.get("content")
        for text in (content, message.get("api_content")):
            if isinstance(text, str):
                yield text
        for part in content if isinstance(content, list) else []:
            if isinstance(part, dict):
                for text in (part.get("text"), part.get("content")):
                    if isinstance(text, str):
                        yield text


class Handover:
    """Letters given to a conversation, until the model answered a request that carried their text."""

    def __init__(self, text, letters):
        self.text, self.letters = text, letters
        self.request = None
        self.at = time.monotonic()


class Conversation:
    def __init__(self, key):
        self.key = key
        self.lock = threading.Lock()
        self.pane = None
        self.missed = False
        self.guidance = None
        self.asking = False
        self.handovers = []
        self.confirmed = OrderedDict()
        self.children = OrderedDict()
        # The newest report of each kind still to be sent, and whether a thread sends them.
        self.reports = OrderedDict()
        self.reporting = False


class Plugin:
    def __init__(self, ctx):
        self.ctx = ctx
        self.lock = threading.Lock()
        self.conversations = OrderedDict()
        # A subagent's own conversation, by the one that asked for it.
        self.parents = OrderedDict()
        self.running = 0
        self.lost = 0
        # In a pane's own chat, which runs in the pane: a conversation it runs without a gateway is the pane's by that.
        self.chat = quiet(in_a_panes_chat)() is True

    # Asking Hide.

    def ask(self, operation, conversation, question, budget, shows=False):
        """The helper's answer, or None when it failed, ran out of time or said nothing usable. `shows` says from a
        pane's own chat that the pane shows the conversation."""
        with self.lock:
            if self.running >= RUNNING_LIMIT:
                self.lost += 1
                return None
            self.running += 1
            lost, self.lost = self.lost, 0
        try:
            answer = self.run(operation, conversation, {**question, "version": VERSION, "lost": lost}, budget, shows)
        except Exception:
            answer = None
        if answer is None:
            with self.lock:
                self.lost += 1 + lost
        return answer

    def run(self, operation, conversation, question, budget, shows):
        started, said_, late = [], [], threading.Event()

        def talk():
            try:
                process = self.helper(operation, conversation, question, shows)
                started.append(process)
                if late.is_set():
                    process.kill()
                named = {"session_id": conversation.key, "native_session": conversation.key}
                output, _ = process.communicate(json.dumps({**question, **named}).encode())
                if process.returncode == 0 and len(output) <= OUTPUT_LIMIT:
                    said_.append(output)
            except Exception:
                log.debug("Hide's helper did not answer", exc_info=True)
            finally:
                self.release()

        # On a thread of its own, which the turn leaves behind when it is late: on Windows starting a program, writing to
        # it and closing its output have no limit, and a program the helper left can hold that output.
        talking = threading.Thread(target=talk, daemon=True)
        try:
            talking.start()
        except Exception:
            self.release()
            raise
        talking.join(max(0.0, budget))
        if not said_:
            late.set()
            for process in started:
                process.kill()
            return None
        answer = json.loads(said_[0])
        if not isinstance(answer, dict):
            return None
        self.placed(conversation, operation, answer)
        return answer

    def release(self):
        with self.lock:
            self.running -= 1

    def helper(self, operation, conversation, question, shows):
        env = dict(os.environ)
        if not self.chat:
            # The gateway's variables are those of the pane that started it first; the helper gets none of Hide's.
            env = {name: value for name, value in env.items() if not name.upper().startswith("HIDE_")}
        if shows or not self.chat:
            env["HIDE_SESSION"] = conversation.key
        cwd = question.get("cwd")
        return subprocess.Popen(
            [HELPER, "hermes", operation, *ROUTE],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=env,
            cwd=cwd if isinstance(cwd, str) and os.path.isdir(cwd) else None,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )

    def placed(self, conversation, operation, answer):
        """Keeps the pane Hide found, for the commands the conversation runs, and says once when it found none."""
        if "pane" not in answer:
            return
        pane = answer["pane"] if isinstance(answer["pane"], str) and answer["pane"] else None
        with conversation.lock:
            conversation.pane = pane
            missed, conversation.missed = conversation.missed, pane is None
        if pane is None and not missed and operation != "session":
            log.info("Hide shows conversation %s in no pane of its own; it gets no letters", conversation.key)

    # Whose conversation a callback is about.

    def conversation(self, key):
        with self.lock:
            found = self.conversations.get(key)
            if found is None:
                found = self.conversations[key] = Conversation(key)
                while len(self.conversations) > CONVERSATION_LIMIT:
                    self.conversations.popitem(last=False)
            else:
                self.conversations.move_to_end(key)
            return found

    def root(self, key):
        """The conversation of a pane that `key` works for: itself, or the one its subagent was asked in."""
        with self.lock:
            for _ in range(len(self.parents)):
                if key not in self.parents:
                    break
                key = self.parents[key]
        return key

    def adopt(self, child, parent):
        if not child or not parent or child == parent:
            return
        with self.lock:
            self.parents[child] = parent
            while len(self.parents) > CONVERSATION_LIMIT:
                self.parents.popitem(last=False)

    def own(self, key, platform=None):
        """The conversation when `key` is a person's own, not a subagent's nor work Hermes forks beside a turn."""
        if not isinstance(key, str) or not key or platform == "subagent":
            return None
        with self.lock:
            if key in self.parents:
                return None
        for asks in ("in_delegated_child", "fork_origin"):
            asked = getattr(self.ctx, asks, None)
            if asked is not None and asked():
                return None
        return self.conversation(key)

    def cwd(self):
        folder = getattr(self.ctx, "session_cwd", None)
        folder = folder() if folder is not None else None
        return folder if isinstance(folder, str) and folder else None

    # What a conversation is given.

    def opened(self, session_id=None, platform=None, **_):
        """Hide hears of the conversation before its first turn, so letters and the inbox reach it from the start."""
        conversation = self.own(session_id, platform)
        if conversation is None:
            return
        with conversation.lock:
            conversation.children.clear()
        # Only a chat in a terminal says what its pane shows; no other conversation waits for it.
        for wait in OPEN_WAITS if platform == "cli" else OPEN_WAITS[:1]:
            time.sleep(wait)
            answer = self.ask("session", conversation, {}, REPORT_BUDGET)
            if answer is not None and answer.get("pane"):
                self.guide(conversation, START_BUDGET)
                return

    def guide(self, conversation, budget):
        """The guidance a session starts with, read once; a read that failed is made again when it is needed."""
        if conversation.guidance is None:
            answer = self.ask("start", conversation, {"cwd": self.cwd()}, budget)
            if answer is not None and isinstance(answer.get("context"), str) and answer["context"]:
                conversation.guidance = answer["context"]
        return conversation.guidance

    def prompt(
        self, session_id=None, platform=None, user_message=None, conversation_history=None, parent_session_id=None, **_
    ):
        conversation = self.own(session_id, platform)
        if conversation is None:
            if platform == "subagent":
                self.adopt(session_id, parent_session_id)
            return None
        deadline = time.monotonic() + PROMPT_BUDGET
        # The conversation has its guidance and its Memory index while its history holds them, whichever gateway gave
        # them: a compaction or a message taken back ends that, and a gateway that started anew does not.
        history = list(said(conversation_history))
        reading = None
        if conversation.guidance is None:
            reading = threading.Thread(target=quiet(self.guide), args=(conversation, PROMPT_BUDGET), daemon=True)
            reading.start()
            if history:
                reading.join(max(0.0, deadline - time.monotonic()))
        first = conversation.guidance is None or not any(safe(conversation.guidance) in text for text in history)
        memory_first = not any(MEMORY_START in text for text in history)
        question = {"prompt": words(user_message), "cwd": self.cwd(), "first": first, "memory_first": memory_first}
        answer = self.ask("prompt", conversation, question, deadline - time.monotonic())
        self.report(conversation, "turn", {"turn": "working"})
        if answer is None:
            return None
        if reading is not None:
            reading.join(max(0.0, deadline - time.monotonic()))
        guidance = conversation.guidance if first and answer.get("pane") else None
        sections = [text for text in (guidance, answer.get("context")) if isinstance(text, str) and text]
        if not sections:
            return None
        text = reminder("\n\n".join(sections))
        self.hand(conversation, Handover(text, strings(answer.get("letters"))))
        return {"context": text}

    def tool(self, tool_name=None, args=None, session_id=None, **_):
        """The guards' refusal of a call; every other outcome lets it run."""
        named = GUARDED.get(tool_name)
        if named is None or not isinstance(args, dict) or not isinstance(session_id, str) or not session_id:
            return None
        given = {name: args[name] for name in named if isinstance(args.get(name), str)}
        if not given:
            return None
        folder = args.get("workdir")
        question = {
            "tool": tool_name,
            "args": given,
            "command": given.get("command"),
            "cwd": folder if isinstance(folder, str) and folder else self.cwd(),
        }
        answer = self.ask("tool", self.conversation(self.root(session_id)), question, TOOL_BUDGET)
        reason = answer.get("deny") if answer is not None else None
        return {"action": "block", "message": reason} if isinstance(reason, str) and reason else None

    def result(self, session_id=None, result=None, **_):
        """The letters due while the conversation works, after the tool's own words."""
        conversation = self.own(session_id)
        if conversation is None or not isinstance(result, str):
            return None
        with conversation.lock:
            # Letters handed over and not yet answered to are not added twice, nor asked for by a parallel tool.
            self.forget(conversation)
            if conversation.asking or conversation.handovers:
                return None
            conversation.asking = True
        try:
            answer = self.ask("letters", conversation, {}, LETTERS_BUDGET)
            if answer is None or not isinstance(answer.get("context"), str) or not answer["context"]:
                return None
            letters = strings(answer.get("letters"))
            with conversation.lock:
                if any(letter in conversation.confirmed for letter in letters):
                    return None
            text = reminder(answer["context"])
            self.hand(conversation, Handover(text, letters))
            return result + "\n" + text
        finally:
            with conversation.lock:
                conversation.asking = False

    # What a conversation received.

    def hand(self, conversation, handover):
        if not handover.letters:
            return
        with conversation.lock:
            self.forget(conversation)
            conversation.handovers.append(handover)
            del conversation.handovers[:-HANDOVER_LIMIT]

    @staticmethod
    def forget(conversation):
        oldest = time.monotonic() - HANDOVER_AGE
        conversation.handovers = [each for each in conversation.handovers if each.at >= oldest]

    def sending(self, session_id=None, api_request_id=None, request_messages=None, **_):
        """Which handovers this request carries: another plugin may have replaced a tool's result, Hide's text too."""
        conversation = self.known(session_id)
        if conversation is None or not conversation.handovers:
            return
        texts = list(said(request_messages))
        with conversation.lock:
            for each in conversation.handovers:
                if any(each.text in text for text in texts):
                    each.request = api_request_id

    def answered(self, session_id=None, api_request_id=None, **_):
        """The model answered a request: what it carried is received, and only now are its letters confirmed."""
        conversation = self.known(session_id)
        if conversation is None or not conversation.handovers:
            return
        letters = []
        with conversation.lock:
            taken = [each for each in conversation.handovers if each.request is not None and each.request == api_request_id]
            conversation.handovers = [each for each in conversation.handovers if each not in taken]
            for each in taken:
                letters += [letter for letter in each.letters if letter not in conversation.confirmed]
        if letters:
            self.report(conversation, "confirm", {"letters": letters})

    def known(self, session_id):
        with self.lock:
            return self.conversations.get(session_id)

    # What a conversation does.

    def spawned(self, parent_session_id=None, child_session_id=None, child_role=None, child_goal=None, **_):
        if not isinstance(child_session_id, str) or not isinstance(parent_session_id, str):
            return
        self.adopt(child_session_id, parent_session_id)
        conversation = self.conversation(self.root(parent_session_id))
        with conversation.lock:
            for key in [key for key, child in conversation.children.items() if not child["busy"]]:
                if len(conversation.children) < CHILD_LIMIT:
                    break
                del conversation.children[key]
            # A child still running is never forgotten: it would leave the count while it works.
            if len(conversation.children) >= CHILD_LIMIT:
                return
            conversation.children[child_session_id] = {
                "busy": True,
                "task": words(child_goal),
                # Every subagent is a `leaf` unless it may start more itself.
                "kind": child_role if isinstance(child_role, str) and child_role != "leaf" else None,
                "started": int(time.time() * 1000),
            }
        self.count(conversation)

    def rested(self, child_session_id=None, **_):
        """A subagent ended: Hermes tells the parent of all of them at once, and each one's own turn end comes first."""
        conversation = self.known(self.root(child_session_id)) if isinstance(child_session_id, str) else None
        if conversation is None:
            return
        with conversation.lock:
            child = conversation.children.get(child_session_id)
            if child is None or not child["busy"]:
                return
            child["busy"] = False
        self.count(conversation)

    def ended(self, session_id=None, platform=None, interrupted=None, **_):
        if platform == "subagent":
            self.rested(child_session_id=session_id)
            return
        conversation = self.own(session_id, platform)
        if conversation is None:
            return
        with conversation.lock:
            # What no request carried stays Hide's to give again.
            conversation.handovers = []
        # An interrupted turn rests without being announced as finished.
        self.report(conversation, "turn", {"turn": "idle" if interrupted else "done"})
        self.count(conversation)

    def count(self, conversation):
        with conversation.lock:
            children = [(key, dict(child)) for key, child in conversation.children.items()]
        running = [
            {"id": key, "kind": child["kind"], "task": child["task"], "started_unix_ms": child["started"]}
            for key, child in children
            if child["busy"]
        ]
        if not children:
            return
        self.report(
            conversation,
            "subagents",
            {"working": len(running), "done": len(children) - len(running), "running": running},
        )

    def report(self, conversation, operation, question):
        """Tells Hide off the turn's own time: one report of a conversation runs at a time, and only the newest of a
        kind follows it; letters to confirm are all kept."""
        with conversation.lock:
            if operation == "confirm" and operation in conversation.reports:
                question = {"letters": conversation.reports[operation]["letters"] + question["letters"]}
            conversation.reports[operation] = question
            if conversation.reporting:
                return
            conversation.reporting = True
        threading.Thread(target=self.send, args=(conversation,), daemon=True).start()

    def send(self, conversation):
        while True:
            with conversation.lock:
                if not conversation.reports:
                    conversation.reporting = False
                    return
                operation, question = conversation.reports.popitem(last=False)
            answer = self.ask(operation, conversation, question, REPORT_BUDGET)
            if operation == "confirm" and answer is not None:
                with conversation.lock:
                    # Only a confirmation Hide answered counts: a letter it did not take comes again.
                    for letter in strings(answer.get("confirmed")):
                        conversation.confirmed[letter] = True
                    while len(conversation.confirmed) > CONFIRMED_LIMIT:
                        conversation.confirmed.popitem(last=False)

    def variables(self, session_id):
        """What the commands of a conversation run with, so a `hide` one of them runs is the pane's own; what the
        gateway's own environment has of the pane that started it is taken out, its credential first of all."""
        if self.chat:
            return {}
        conversation = self.known(self.root(session_id))
        pane = conversation.pane if conversation is not None else None
        state = ROUTE[ROUTE.index("--state-dir-b64") + 1] if "--state-dir-b64" in ROUTE else None
        return {
            **dict.fromkeys(PANE_NAMES),
            "HIDE_PANE_ID": pane,
            "HIDE_SESSION": conversation.key if pane else None,
            "HIDE_STATE_DIR": base64.urlsafe_b64decode(state + "=" * (-len(state) % 4)).decode() if state else None,
        }


def in_a_panes_chat():
    """Whether this process is a chat in front of one of Hide's panes: not the gateway, which can run in a pane too and
    names a conversation in its environment for each turn, not a run for one question, which shows none, and not one a
    conversation's own command started, which carries that conversation's name."""
    words = sys.argv[1:]
    # Raises where nothing is shown: Windows calls an input of nothing (`NUL`) a terminal too.
    os.get_terminal_size(1)
    return bool(
        os.environ.get("HIDE_PANE_ID")
        and not os.environ.get("HIDE_SESSION")
        and sys.stdin is not None
        and sys.stdin.isatty()
        and "gateway" not in words
        and not ONE_QUESTION.intersection(word.split("=")[0] for word in words)
    )


def opened_with(started):
    """The conversation the chat opened with, which only Hermes's own record of the terminal names; one written before
    this chat started is an earlier one's."""
    from hermes_cli.terminal_breadcrumbs import read_breadcrumb

    record = read_breadcrumb() or {}
    written = record.get("ts")
    return record.get("session_id") if isinstance(written, (int, float)) and written >= started - START_SLACK else None


def say_what_it_shows(plugin):
    """Runs in a pane's chat for as long as it does, and tells Hide from inside the pane which conversation the pane
    shows, each time the chat comes to one: the gateway runs them all and does not know the pane, and Hermes tells no
    plugin. The chat's own process names the one it went to by /new, /resume and /branch in `HERMES_SESSION_ID`, the
    variable Hermes gives the commands of a conversation. Hide's answer names the pane once it took the word."""
    import psutil

    started = psutil.Process().create_time()
    told, wait = None, LOOK_EVERY
    while True:
        shown = os.environ.get("HERMES_SESSION_ID") or (told is None and opened_with(started)) or told
        if shown == told or not present():
            wait = LOOK_EVERY
        else:
            answer = plugin.ask("session", plugin.conversation(shown), {}, REPORT_BUDGET, shows=True)
            if answer is not None and answer.get("pane"):
                told, wait = shown, LOOK_EVERY
            else:
                wait = min(wait * 2, SAY_AGAIN)
        time.sleep(wait)


def quiet(callback):
    """`callback`, asked only while Hide is here, so that nothing it raises reaches Hermes."""

    def called(*args, **kwargs):
        try:
            return callback(*args, **kwargs) if present() else None
        except Exception:
            log.debug("Hide's plugin gave up on an event", exc_info=True)
            return None

    called.__name__ = callback.__name__
    return called


def given_to(plugin, session):
    given = quiet(plugin.variables)(session)
    return dict.fromkeys(PANE_NAMES) if given is None else given


def register(ctx):
    if not present():
        return
    plugin = Plugin(ctx)
    for event, callback in {
        "on_session_open": plugin.opened,
        "pre_llm_call": plugin.prompt,
        "pre_tool_call": plugin.tool,
        "transform_tool_result": plugin.result,
        "pre_api_request": plugin.sending,
        "post_api_request": plugin.answered,
        "subagent_start": plugin.spawned,
        "subagent_stop": plugin.rested,
        "on_session_end": plugin.ended,
    }.items():
        try:
            ctx.register_hook(event, quiet(callback))
        except Exception:
            log.warning("Hermes takes no %s from Hide's plugin", event)
    try:
        # A lookup that fails leaves the gateway's own pane to no command.
        ctx.register_session_env(PANE_NAMES, lambda session: given_to(plugin, session))
    except Exception:
        log.warning("Hermes takes no variables for a conversation's commands from Hide's plugin")
    if plugin.chat:
        threading.Thread(target=quiet(say_what_it_shows), args=(plugin,), daemon=True).start()
