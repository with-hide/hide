# hide-hermes-plugin@4 sha256=3007133994a9d76abff6fdab6e22b70c3c54215d17d6f218c065d2961e1c690f
# Hide's plugin for Hermes Agent, written by Hide's install kit (hide-agent-hooks).
# An edit is kept and shown as edited in Settings; Reinstall puts Hide's back.
"""Asks Hide's helper what each conversation gets, and carries its answers.

Hermes runs every conversation of an account in one background gateway, whichever terminal shows it, so this module
runs there once for all of them. The gateway's own environment names the pane that started it first and is never read
for a conversation: each question names its conversation (`HIDE_SESSION`), and Hide finds the pane that shows it. A
pane shows the one its own chat told Hide of (`say_what_it_shows`, the one thing the module does outside the gateway).
A conversation no pane of Hide's shows gets nothing but the project's guardrails, and what its model calls spent is told
as any other's (`spent`).

Hermes refuses a tool whose callback raises or outlives 30 seconds, and then every tool of every pane for a minute, so
nothing here raises, and each question has a limit of its own, after which the turn goes on as if Hide were not there.
"""

import atexit
import base64
import json
import logging
import os
import re
import subprocess
import sys
import threading
import time
from collections import OrderedDict, deque

HELPER = "/kit path/it's/hide-agent-hooks"
ROUTE = []
# What a pane's own shell gives a `hide` command, which a conversation's commands would find the first pane's of.
PANE_NAMES = ["HIDE_PANE_ID", "HIDE_SESSION", "HIDE_INSTALL", "HIDE_CAP_REF", "HIDE_STATE_DIR"]
VERSION = 4

# The limits of the other agents' hooks: a prompt, a tool call, a tool's result, the guidance and a report.
PROMPT_BUDGET = 1.85
TOOL_BUDGET = 2.5
LETTERS_BUDGET = 1.5
START_BUDGET = 8.0
REPORT_BUDGET = 2.0
# How long a report no helper answered waits before it is told again, each time; past the last it is given up.
REPORT_WAITS = (0.5, 2.0, 5.0, 10.0)
# How often a client looks whether it shows another conversation: well inside the waits below.
LOOK_EVERY = 0.25
# While Hide does not take what a pane shows, as when it is not running, the wait doubles up to this.
SAY_AGAIN = 15.0
# How far a program's start as the system tells it can lie from its real one: Linux keeps the boot in whole seconds.
START_SLACK = 1.0
# The options of a run that answers one question and ends. A first prompt alone (`--query`) opens an ordinary chat in a
# terminal, which stays open after it.
ONE_QUESTION = {"-z", "--oneshot", "-Q", "--quiet", "--format"}
# When the guidance is read ahead for a conversation that opened: the pane's chat comes to it just after Hermes says so.
OPEN_WAITS = (0.5, 1.5)
# How long a prompt waits, in all, for the chat of a pane that just opened to tell Hide what the pane shows, which it
# does tenths of a second after it sent the first prompt it was opened with. Only Hide's word that there is such a pane
# makes one wait, so a chat outside its panes waits for nothing.
OPENING_WAIT = 6.0
# What starts the account's gateway again, which reads its plugins only as it starts, and how long a chat gives the
# plugin a gateway older than this file may have to ask for its conversation: past `OPEN_WAITS`.
START_AGAIN = "hermes gateway restart"
GATEWAY_WAIT = 6.0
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
# The helper keeps the first line's worth of a subagent's task.
TASK_LIMIT = 400

# Answered model calls that wait to be counted, the oldest going first, and how many one run of the helper takes: at
# these sizes well inside its 256 KiB input.
CALLS_LIMIT = 1024
CALLS_AT_ONCE = 16
# How long a process that ends waits for the count of its last call.
LAST_CALLS = 1.0
FOLDER_LIMIT = 4096
# What Hermes says a model call spent: the counters, and whether the provider said the whole prompt.
COUNTERS = (
    "input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens", "cache_write_by_ttl", "reasoning_tokens",
    "prompt_reported",
)

# The tools whose calls the guards judge, by what they do, and the arguments that say it: the guards' own list
# (`hide_agent_hooks::guardrails::payload`). A write's content is not sent, and a patch's text only by its file lines.
GUARDED = {"shell":{"tools":["Bash","PowerShell","powershell","run_terminal_command","Shell","bash","run_command","terminal"],"keys":["command","CommandLine"],"bound":"shell"},"code":{"tools":["execute_code","browser_exec","eval"],"keys":["code","language"]},"input":{"tools":["process_manage"],"keys":["data"],"bound":"shell","actions":["write","submit"]},"write":{"tools":["Edit","Write","MultiEdit","NotebookEdit","apply_patch","search_replace","write","edit","StrReplace","Delete","EditNotebook","write_to_file","replace_file_content","multi_replace_file_content","write_file","patch"],"keys":["file_path","path","notebook_path","target_file","TargetFile","AbsolutePath"],"bound":"write","lists":["paths"],"patch":["command","patch","input"]},"rewrite":{"tools":["ast_edit"],"keys":[],"bound":"write","lists":["paths"]},"server":{"tools":["lsp"],"keys":["action","file","new_name","apply"],"bound":"write","actions":["rename","rename_file","code_actions","request"]},"output":{"tools":["text_to_speech"],"keys":["output_path"],"bound":"write"},"read":{"tools":["Read","read_file","read","view_file"],"keys":["file_path","path","notebook_path","target_file","TargetFile","AbsolutePath"]},"media":{"tools":["vision_analyze","video_analyze"],"keys":["image_url","video_url"],"skip":["data:","http://","https://"]}}
# The project guardrails' policy, which Hide's core writes for this machine, and the keys any of which is a protection
# (`hide_agent_hooks::guardrails`).
PROTECTIONS = {"path":[".hide","agent-hooks","guardrails.json"],"protections":["worktree_folder","base_branch","git_commands","files"]}
POLICY = os.path.join(os.path.expanduser("~"), *PROTECTIONS["path"])
# Whether a shell command can hand a result to the system opener: a word of an opener and a target Hide's View shows,
# the helper's own test from its own lists (`opener_guard::may_hold_opening`), whose reading of the call decides.
OPENERS = {"words":["open","start","saps","invoke-item","explorer","browser","wslview"],"schemes":["http:","https:","file:"],"extensions":["html","htm","xhtml","png","jpg","jpeg","gif","webp","bmp","avif","svg","ico","pdf","md","markdown","mdx","txt","log","csv","json","yaml","yml","mp4","webm","mov"]}
OPENER_WORD = re.compile(
    "|".join(map(re.escape, OPENERS["words"])) + r"|(?<![a-z0-9])ii(?![a-z0-9])", re.IGNORECASE | re.ASCII
)
VIEWABLE = re.compile(
    "|".join(map(re.escape, OPENERS["schemes"])) + r"|\.(?:" + "|".join(OPENERS["extensions"]) + r")(?![a-z0-9])",
    re.IGNORECASE | re.ASCII,
)
# How a Memory index a session started with is marked (`hide-session/src/label_transcript.rs`).
MEMORY_START = '<hide-memory-receipt event="SessionStart"'
# Any spelling of the reminder tag the model reads as one, opening or closing.
REMINDER_TAG = re.compile(r"<(\s*/?\s*system-reminder)", re.IGNORECASE)

log = logging.getLogger(__name__)


def installed_state():
    """The state folder of the Hide that wrote this file, where its route names one."""
    if "--state-dir-b64" not in ROUTE:
        return ""
    state = ROUTE[ROUTE.index("--state-dir-b64") + 1]
    return base64.urlsafe_b64decode(state + "=" * (-len(state) % 4)).decode()


# The Hide global instruction, which no agent writes, and the state folders it can stand in, as the helper's guard knows
# them (`hide_agent_hooks::global_guard`).
GLOBAL_INSTRUCTION = "global-instruction.md"
STATE_DIRS = [folder for folder in [
    installed_state(),
    os.environ.get("HIDE_STATE_DIR") and os.path.join(os.environ["HIDE_STATE_DIR"]),
    os.environ.get("XDG_STATE_HOME") and os.path.join(os.environ["XDG_STATE_HOME"], "hide"),
    os.path.join(os.path.expanduser("~"), ".hide", "state"),
] if folder]


def names_global(text):
    """Whether `text` can name the Hide global instruction, or the file a link at it points to."""
    text = text.lower()
    if GLOBAL_INSTRUCTION in text:
        return True
    for folder in STATE_DIRS:
        try:
            name = os.path.basename(os.readlink(os.path.join(folder, GLOBAL_INSTRUCTION))).lower()
        except (OSError, ValueError):
            continue
        if name and name in text:
            return True
    return False


class Kept:
    """What `read` makes of a small file Hide keeps, read again only when the file changed; None when it does not read."""

    def __init__(self, path, read):
        self.path, self.read = path, read
        self.seen, self.value = None, None

    def now(self, missing=None):
        try:
            stat = os.stat(self.path)
        except FileNotFoundError:
            return missing
        except OSError:
            return None
        seen = (stat.st_mtime_ns, stat.st_size, stat.st_ino)
        if self.seen != seen:
            try:
                with open(self.path, encoding="utf-8") as file:
                    value = self.read(json.load(file))
            except (OSError, ValueError, LookupError, TypeError, AttributeError):
                value = None
            self.seen, self.value = seen, value
        return self.value


def guards(kept):
    """Whether some project has a protection on, by the core's file."""
    if kept["version"] != 1:
        return None
    return any(project["rules"].get(rule) for project in kept["projects"] for rule in PROTECTIONS["protections"])


def bounds(kept):
    """The kinds of call the pane's plan or mission could refuse, by the record Hide writes at each prompt and at every
    `hide task` command."""
    return kept["bounds"] if isinstance(kept["bounds"], dict) else None


def file_lines(patch):
    """The lines of a patch that name its files, and none of its content."""
    return "\n".join(line for line in patch.split("\n") if line.startswith("***"))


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


def counted_folder(folder):
    """A folder a call can be counted in, or None: one past the limit or not of whole characters names no project."""
    try:
        return folder if folder and len(folder.encode()) <= FOLDER_LIMIT else None
    except UnicodeError:
        return None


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


def opening(answer):
    """Whether Hide says that a pane which just opened may still turn out to show the conversation."""
    return answer is not None and not answer.get("pane") and answer.get("opening") is True


class Conversation:
    def __init__(self, key):
        self.key = key
        self.lock = threading.Lock()
        self.pane = None
        # Hide answered that no pane shows it: nothing but its prompts and the guards every session has asks again, and
        # one of a terminal, whose chat may not have told Hide yet, at a tool's result now and then.
        self.outside = False
        self.terminal = False
        self.asked_again = None
        # Its prompt was answered while no pane showed it: Hide is still to be told of the turn, and the turn to be given
        # the guidance.
        self.late = self.owed = False
        self.guidance = None
        self.reading = None
        # Hide gave its Memory's start and the Project has no card yet, so no receipt of it stands in the history.
        self.memory_empty = False
        # Where Hide keeps the plan of the pane's, read before a write or a command; none while no answer said.
        self.plan = None
        self.asking = False
        self.handovers = []
        self.confirmed = OrderedDict()
        self.children = OrderedDict()
        # The newest report of each kind still to be sent, and whether a thread sends them.
        self.reports = OrderedDict()
        self.reporting = False

    def busy(self):
        """Whether forgetting it would lose something: a subagent at work, letters on their way, a report to send."""
        return self.reporting or bool(self.handovers) or any(child["busy"] for child in self.children.values())


class Plugin:
    def __init__(self, ctx):
        self.ctx = ctx
        self.lock = threading.Lock()
        self.conversations = OrderedDict()
        # A subagent's own conversation, by the one that asked for it.
        self.parents = OrderedDict()
        self.running = 0
        self.lost = 0
        # Model calls to count, and whether a thread tells them.
        self.calls = deque()
        self.counting = False
        self.policy = Kept(POLICY, guards)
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
        if "pane" not in answer or answer.get("opening") is True:
            return
        pane = answer["pane"] if isinstance(answer["pane"], str) and answer["pane"] else None
        # The guidance read ahead can be answered after the prompt that found the pane.
        if pane is None and operation == "start":
            return
        with conversation.lock:
            conversation.pane = pane
            known, conversation.outside = conversation.outside, pane is None
        if pane is None and not known:
            log.info("Hide shows conversation %s in no pane of its own; it gets no letters", conversation.key)

    # Whose conversation a callback is about.

    def conversation(self, key):
        with self.lock:
            found = self.conversations.get(key)
            if found is None:
                found = self.conversations[key] = Conversation(key)
                if len(self.conversations) > CONVERSATION_LIMIT:
                    others = [each for each in self.conversations if each != key]
                    idle = (each for each in others if not self.conversations[each].busy())
                    del self.conversations[next(idle, others[0])]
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
        """The guidance is read ahead of the first turn. Hermes holds that turn for this callback, so nothing here
        waits: a run for one question and a chat outside Hide's panes open here too."""
        conversation = self.own(session_id, platform)
        if conversation is None:
            return
        with conversation.lock:
            conversation.children.clear()
        # Only a chat in a terminal stands in a pane.
        conversation.terminal = platform == "cli"
        if conversation.terminal:
            threading.Thread(target=quiet(self.introduce), args=(conversation, self.cwd()), daemon=True).start()

    def introduce(self, conversation, folder):
        for wait in OPEN_WAITS:
            time.sleep(wait)
            if conversation.guidance is not None or self.guide(conversation, folder) is not None:
                return

    def guide(self, conversation, folder):
        """The guidance a session starts with, read once; a read that failed is made again when it is needed."""
        answer = self.ask("start", conversation, {"cwd": folder}, START_BUDGET)
        if answer is not None and isinstance(answer.get("context"), str) and answer["context"]:
            conversation.guidance = answer["context"]
        return conversation.guidance

    def reading(self, conversation, folder):
        """The one read of the guidance under way, on a thread of its own; it outlives the prompt that began it."""
        with conversation.lock:
            if conversation.reading is None or not conversation.reading.is_alive():
                conversation.reading = threading.Thread(
                    target=quiet(self.guide), args=(conversation, folder), daemon=True
                )
                conversation.reading.start()
            return conversation.reading

    def prompt(
        self, session_id=None, platform=None, user_message=None, conversation_history=None, parent_session_id=None, **_
    ):
        conversation = self.own(session_id, platform)
        if conversation is None:
            if platform == "subagent":
                self.adopt(session_id, parent_session_id)
            return None
        deadline = time.monotonic() + PROMPT_BUDGET
        conversation.terminal, conversation.asked_again = platform == "cli", None
        folder = self.cwd()
        # The conversation has its guidance and its Memory index while its history holds them, whichever gateway gave
        # them: a compaction or a message taken back ends that, and a gateway that started anew does not.
        history = list(said(conversation_history))

        def held():
            return conversation.guidance is not None and any(safe(conversation.guidance) in text for text in history)

        reading = self.reading(conversation, folder) if conversation.guidance is None else None
        memory_first = not conversation.memory_empty and not any(MEMORY_START in text for text in history)
        question = {"prompt": words(user_message), "cwd": folder, "first": not held(), "memory_first": memory_first}
        # Asked while the guidance is read, so a slow read costs the prompt no letter.
        answer = self.ask("prompt", conversation, question, deadline - time.monotonic())
        if conversation.terminal and opening(answer):
            until = time.monotonic() + OPENING_WAIT
            while opening(answer) and time.monotonic() < until:
                time.sleep(LOOK_EVERY)
                answer = self.ask("prompt", conversation, question, PROMPT_BUDGET)
            # The guidance read before the pane was known is none, and a read under way is that one.
            if reading is not None:
                reading.join(PROMPT_BUDGET)
            deadline = time.monotonic() + PROMPT_BUDGET
            reading = self.reading(conversation, folder) if conversation.guidance is None else None
        if opening(answer):
            answer = {"pane": None}
            self.placed(conversation, "prompt", answer)
        conversation.late = conversation.owed = conversation.terminal and answer is not None and not answer.get("pane")
        # An answer of no pane says nothing of a plan, and the pane can be found later in the turn.
        self.place(conversation, answer)
        if answer is None:
            self.report(conversation, "turn", {"turn": "working"})
            return None
        context = answer.get("context") if isinstance(answer.get("context"), str) else ""
        if memory_first and answer.get("memory_start") is True and MEMORY_START not in context:
            conversation.memory_empty = True
        self.report(conversation, "turn", {"turn": "working"})
        guidance = None
        if answer.get("pane"):
            if reading is not None:
                reading.join(max(0.0, deadline - time.monotonic()))
            guidance = None if held() else conversation.guidance
        sections = [text for text in (guidance, context) if text]
        if not sections:
            return None
        text = reminder("\n\n".join(sections))
        self.hand(conversation, Handover(text, strings(answer.get("letters"))))
        return {"context": text}

    def tool(self, tool_name=None, args=None, session_id=None, **_):
        """The guards' refusal of a call; every other outcome lets it run."""
        does = next((does for does, named in GUARDED.items() if tool_name in named["tools"]), None)
        if does is None or not isinstance(args, dict) or not isinstance(session_id, str) or not session_id:
            return None
        named = GUARDED[does]
        if "actions" in named and args.get("action") not in named["actions"]:
            return None
        given = {key: args[key] for key in named["keys"] if isinstance(args.get(key), str) and args[key]}
        if "skip" in named:
            given = {key: value for key, value in given.items() if not value.strip().startswith(tuple(named["skip"]))}
        given.update({key: file_lines(args[key]) for key in named.get("patch", ()) if isinstance(args.get(key), str)})
        given.update({key: [item for item in args[key] if isinstance(item, str)] for key in named.get("lists", ()) if isinstance(args.get(key), list)})
        # A write in a shape this file does not know is asked about too; every other call that names nothing has
        # nothing to judge.
        if not given and does != "write":
            return None
        conversation = self.conversation(self.root(session_id))
        if not self.guarded(conversation, does, given):
            return None
        folder = args.get("workdir")
        question = {
            "tool": tool_name,
            "args": {**given, "action": args["action"]} if "actions" in named else given,
            "cwd": folder if isinstance(folder, str) and folder else self.cwd(),
        }
        answer = self.ask("tool", conversation, question, TOOL_BUDGET)
        self.arrived(conversation)
        # A conversation no prompt's answer placed is placed by its first call's.
        if answer is not None and "plan_record" in answer:
            self.place(conversation, answer)
        reason = answer.get("deny") if answer is not None else None
        return {"action": "block", "message": reason} if isinstance(reason, str) and reason else None

    def place(self, conversation, answer):
        """Keeps where an answer says the plan of the conversation's pane is; one that names none leaves it unknown."""
        record = answer.get("plan_record") if answer is not None and answer.get("pane") else None
        if not isinstance(record, str):
            conversation.plan = None
        elif conversation.plan is None or conversation.plan.path != record:
            conversation.plan = Kept(record, bounds)

    def guarded(self, conversation, does, given):
        """Whether a guard could refuse the call, so nearly every call starts no program: the global instruction and the
        project guardrails in any conversation, the plan and the system opener in the pane's own."""
        named = "\n".join(value if isinstance(value, str) else "\n".join(value) for value in given.values())
        if names_global(named):
            return True
        # One of a terminal can have come to its pane since its prompt: a call to open a result asks, and one in a while.
        inside = not conversation.outside or self.asks_again(conversation)
        on = self.policy.now()
        # A policy that cannot be read is asked about in a pane, where the helper records why.
        if on or (on is None and inside):
            return True
        if not inside and not conversation.terminal:
            return False
        if does in ("shell", "input") and OPENER_WORD.search(named) and VIEWABLE.search(named):
            return True
        if not inside or conversation.outside:
            return inside
        bound = GUARDED[does].get("bound")
        if bound is None:
            return False
        # No record is no plan; one that no answer placed yet or that does not read is asked about.
        kept = conversation.plan.now(missing={bound: False}) if conversation.plan is not None else None
        return kept is None or kept.get(bound) is not False

    def result(self, session_id=None, result=None, **_):
        """The letters due while the conversation works, after the tool's own words."""
        conversation = self.own(session_id)
        if conversation is None or not isinstance(result, str):
            return None
        if conversation.outside and not self.asks_again(conversation):
            return None
        with conversation.lock:
            # Letters handed over and not yet answered to are not added twice, nor asked for by a parallel tool.
            self.forget(conversation)
            if conversation.asking or conversation.handovers:
                return None
            conversation.asking = True
        try:
            answer = self.ask("letters", conversation, {}, LETTERS_BUDGET)
            self.arrived(conversation)
            context, letters = "", []
            if answer is not None and isinstance(answer.get("context"), str):
                context, letters = answer["context"], strings(answer.get("letters"))
            with conversation.lock:
                if any(letter in conversation.confirmed for letter in letters):
                    context, letters = "", []
            guidance = None
            if conversation.owed and conversation.pane is not None:
                conversation.owed = False
                guidance = conversation.guidance or self.guide(conversation, self.cwd())
            sections = [text for text in (guidance, context) if text]
            if not sections:
                return None
            text = reminder("\n\n".join(sections))
            self.hand(conversation, Handover(text, letters))
            return result + "\n" + text
        finally:
            with conversation.lock:
                conversation.asking = False

    def arrived(self, conversation):
        """The pane's chat told Hide after the prompt had been answered: the turn is the pane's from here."""
        with conversation.lock:
            if not conversation.late or conversation.pane is None:
                return
            conversation.late = False
        self.report(conversation, "turn", {"turn": "working"})
        self.count(conversation)

    @staticmethod
    def asks_again(conversation):
        """Whether a terminal's conversation no pane showed at its prompt asks once more: at the turn's first call or
        result, and then at one in `SAY_AGAIN` seconds at most."""
        now = time.monotonic()
        with conversation.lock:
            before = conversation.asked_again
            if not conversation.terminal or (before is not None and now - before < SAY_AGAIN):
                return False
            conversation.asked_again = now
            return True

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

    def answered(self, session_id=None, api_request_id=None, **call):
        """The model answered a request: what it spent is counted, and what it carried is received."""
        try:
            self.spent(session_id=session_id, api_request_id=api_request_id, **call)
        finally:
            self.received(session_id, api_request_id)

    def received(self, session_id, api_request_id):
        """Only now are the letters a request carried confirmed."""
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

    # What a model call spent.

    def spent(
        self, session_id=None, api_request_id=None, started_at=None, ended_at=None, model=None, provider=None,
        usage=None, error=None, streaming=False, **_
    ):
        """Any answered model call of the account, a subagent's and one beside a turn too: nothing of Hermes's own
        records a call's day, so one not told here is lost. An attempt that failed spent nothing Hermes knows of, and a
        stream it hands on unread is told by the call that reads it."""
        if error is not None or streaming:
            return
        call = {
            "request": api_request_id or "",
            "started_at": started_at,
            "ended_at": ended_at,
            "session": session_id or "",
            "cwd": counted_folder(self.cwd()),
            "model": model,
            "provider": provider or None,
            "usage": {name: usage.get(name) for name in COUNTERS} if usage else None,
        }
        # As the helper reads it: one call it could not read would hold up every other of its run.
        call = json.loads(json.dumps(call, ensure_ascii=False, allow_nan=False).encode("utf-8", "replace"))
        with self.lock:
            self.calls.append(call)
            if len(self.calls) > CALLS_LIMIT:
                self.calls.popleft()
                self.lost += 1
            if self.counting:
                return
            self.counting = True
        try:
            threading.Thread(target=self.tell_calls, daemon=True).start()
        except Exception:
            # The next call begins the thread this one could not.
            with self.lock:
                self.counting = False
            raise

    def tell_calls(self):
        """Tells the helper of the calls, off every turn's time, each until it says it wrote it: told twice, a call is
        still counted once."""
        nobodys, wait = Conversation(""), LOOK_EVERY
        while True:
            with self.lock:
                told = list(self.calls)[:CALLS_AT_ONCE]
                if not told or not present():
                    self.counting = False
                    return
            answer = self.ask("usage", nobodys, {"calls": told}, REPORT_BUDGET)
            if answer is None or answer.get("counted") is not True:
                time.sleep(wait)
                wait = min(wait * 2, SAY_AGAIN)
                continue
            wait = LOOK_EVERY
            with self.lock:
                # The limit may have dropped some of them meanwhile.
                while self.calls and self.calls[0] in told:
                    self.calls.popleft()

    def settle(self):
        """The process ends: its threads end with it, so the last calls get a moment."""
        until = time.monotonic() + LAST_CALLS
        while self.counting and time.monotonic() < until:
            time.sleep(0.02)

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
                "task": words(child_goal)[:TASK_LIMIT],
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
            if conversation.outside:
                conversation.reports.clear()
                return
            if operation == "confirm" and operation in conversation.reports:
                question = {"letters": conversation.reports[operation]["letters"] + question["letters"]}
            conversation.reports[operation] = question
            if conversation.reporting:
                return
            conversation.reporting = True
        try:
            threading.Thread(target=self.send, args=(conversation,), daemon=True).start()
        except Exception:
            # The next report begins the thread this one could not.
            with conversation.lock:
                conversation.reporting = False
            raise

    def send(self, conversation):
        """A report no helper answered is told again: a turn's end is told once, and a pane that missed it reads at
        work until the next turn."""
        failed = 0
        while True:
            with conversation.lock:
                if not conversation.reports:
                    conversation.reporting = False
                    return
                operation, question = conversation.reports.popitem(last=False)
            answer = self.ask(operation, conversation, question, REPORT_BUDGET)
            if answer is None and failed < len(REPORT_WAITS) and present():
                with conversation.lock:
                    # What was reported meanwhile is newer.
                    newer = conversation.reports.get(operation)
                    if operation == "confirm" and newer is not None:
                        question = {"letters": question["letters"] + newer["letters"]}
                    if operation == "confirm" or newer is None:
                        conversation.reports[operation] = question
                    conversation.reports.move_to_end(operation, last=False)
                time.sleep(REPORT_WAITS[failed])
                failed += 1
                continue
            failed = 0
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
        return {
            **dict.fromkeys(PANE_NAMES),
            "HIDE_PANE_ID": pane,
            "HIDE_SESSION": conversation.key if pane else None,
            "HIDE_STATE_DIR": installed_state() or None,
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


def opened_with():
    """The conversation the chat opened with, which only Hermes's own record of the terminal names; one written before
    this chat started is an earlier one's."""
    import psutil
    from hermes_cli.terminal_breadcrumbs import read_breadcrumb

    started = psutil.Process().create_time()
    record = read_breadcrumb() or {}
    written = record.get("ts")
    return record.get("session_id") if isinstance(written, (int, float)) and written >= started - START_SLACK else None


def gateway_before_this():
    """When the account's gateway started, if that was before this file was written, else None. Until it starts again it
    runs the plugin an update replaced, or none: Hide knows which, since the plugin asks for each conversation it opens."""
    import psutil

    account = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    with open(os.path.join(account, "gateway.lock"), encoding="utf-8") as file:
        gateway = psutil.Process(json.load(file)["pid"])
    began = gateway.create_time()
    return began if began < os.path.getmtime(__file__) else None


def say_what_it_shows(plugin):
    """Runs in a pane's chat for as long as it does, and tells Hide from inside the pane which conversation the pane
    shows, each time the chat comes to one: the gateway runs them all and does not know the pane, and Hermes tells no
    plugin. The chat's own process names the one it went to by /new, /resume and /branch in `HERMES_SESSION_ID`, the
    variable Hermes gives the commands of a conversation. Hide's answer names the pane once it took the word."""
    told, wait, blind, due = None, LOOK_EVERY, False, None
    while True:
        if due is not None and time.monotonic() >= due:
            due = None
            if (began := quiet(gateway_before_this)()) is not None:
                again = {"start_again": START_AGAIN, "process_started": began}
                plugin.ask("session", Conversation(""), again, REPORT_BUDGET)
        shown = os.environ.get("HERMES_SESSION_ID")
        if not shown and told is None and not blind:
            try:
                shown = opened_with()
            except Exception as error:
                # Hermes promises a plugin neither of the two; without them the pane gets nothing until its chat moves.
                blind = True
                why = f"{type(error).__name__}: {error}"
                log.warning("Hide cannot tell which conversation this pane shows: %s", why)
                plugin.ask("session", Conversation(""), {"unnamed": why}, REPORT_BUDGET)
        shown = shown or told
        if shown == told or not present():
            wait = LOOK_EVERY
        else:
            answer = plugin.ask("session", plugin.conversation(shown), {}, REPORT_BUDGET, shows=True)
            if answer is not None and answer.get("pane"):
                if told is None:
                    due = time.monotonic() + GATEWAY_WAIT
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
        "post_auxiliary_call": plugin.spent,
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
    atexit.register(quiet(plugin.settle))
    if plugin.chat:
        threading.Thread(target=quiet(say_what_it_shows), args=(plugin,), daemon=True).start()
