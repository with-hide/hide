"""Which token the keyless lane's fake model answers a turn with: a wrong
pick lets one turn's token pass another turn's cell."""

import http.client
import json
from pathlib import Path
import socket
import sys
import tempfile
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent_journey import cells, fake_model
from agent_journey.journey import HELD_PROMPT

INDEX = '<hide-memory-index trust="untrusted-reference-data">\nm7 Marker JOURNEY-0000AAAA for journey checks\n</hide-memory-index>'
CONTEXT = '<hide-memory-context trust="untrusted-reference-data">\n{"id":"m7","text":"Marker JOURNEY-0000BBBB"}\n</hide-memory-context>'
# The project's open sessions a session starts with (hide-core links/session_brief.rs), here another journey session.
SESSIONS = ('<hide-project-sessions trust="untrusted-reference-data">\n'
            '- "d551ea50" · Claude · 11-21 17:42 · "Journey JOURNEY-0000CCCC"\n</hide-project-sessions>')


def messages(*turns):
    """An Anthropic Messages request of (role, text) turns."""
    return {"messages": [{"role": role, "content": [{"type": "text", "text": text}]} for role, text in turns]}


class Answer(unittest.TestCase):
    def test_a_later_turn_never_answers_with_an_earlier_turns_token(self):
        request = messages(("user", INDEX + "\nReply with exactly JOURNEY-1111AAAA"), ("assistant", "JOURNEY-1111AAAA"),
                           ("user", "Reply with exactly the code in the title of your only Project Memory card."))
        self.assertEqual(fake_model.answer(request), "JOURNEY-0000AAAA")

    def test_the_turns_own_token_wins_over_the_memory_blocks_it_carries(self):
        request = messages(("user", INDEX + "\n" + CONTEXT + "\nReply with exactly JOURNEY-2222AAAA"))
        self.assertEqual(fake_model.answer(request), "JOURNEY-2222AAAA")

    def test_an_earlier_sessions_title_is_not_the_turns_token(self):
        # The session start's context can reach the model after the prompt.
        request = {"system": "You are a coding agent.",
                   **messages(("user", "Reply with exactly JOURNEY-2222BBBB"), ("user", SESSIONS))}
        self.assertEqual(fake_model.answer(request), "JOURNEY-2222BBBB")

    def test_a_card_a_prompt_hook_adds_is_not_the_index(self):
        request = messages(("user", "hello"), ("assistant", "OK"), ("user", CONTEXT + "\nWhat is the code?"))
        self.assertEqual(fake_model.answer(request), "OK")

    def test_a_letter_handed_over_with_the_prompt_answers_its_token(self):
        request = {"input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "JOURNEY-3333AAAA"}]},
                             {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "JOURNEY-3333AAAA"}]},
                             {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": "Letter\nJOURNEY-4444AAAA"}]},
                             {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Reply with the letter's token."}]}]}
        self.assertEqual(fake_model.answer(request), "JOURNEY-4444AAAA")

    def test_gemini_turns_end_at_the_models_last_content(self):
        request = {"contents": [{"role": "user", "parts": [{"text": "JOURNEY-5555AAAA"}]},
                                {"role": "model", "parts": [{"text": "JOURNEY-5555AAAA"}]},
                                {"role": "user", "parts": [{"text": "no token"}]}]}
        self.assertEqual(fake_model.answer(request), "OK")


class Tools(unittest.TestCase):
    def test_a_title_asked_with_a_tool_of_its_own_is_no_turn(self):
        def offering(*names):
            return {"tools": [{"type": "function", "function": {"name": name}} for name in names]}
        self.assertFalse(fake_model.offers_tools({}))
        # gjc 0.24.1's title request, and its turn's.
        self.assertFalse(fake_model.offers_tools(offering("set_title")))
        self.assertTrue(fake_model.offers_tools(offering("bash", "read")))
        # Anthropic and Responses name a tool at its top.
        self.assertTrue(fake_model.offers_tools({"tools": [{"name": "Bash"}]}))


class Hold(unittest.TestCase):
    def test_only_the_turn_whose_prompt_carries_the_mark_is_held(self):
        held = {"messages": [{"role": "user", "content": HELD_PROMPT.format("JOURNEY-0000000A")}]}
        self.assertTrue(fake_model.held(held))
        self.assertEqual(fake_model.answer(held), "JOURNEY-0000000A")
        after = {"messages": [*held["messages"], {"role": "assistant", "content": "JOURNEY-0000000A"},
                              {"role": "user", "content": "Reply with exactly JOURNEY-0000000B"}]}
        self.assertFalse(fake_model.held(after))
        title = {**held, "output_format": {"type": "json_schema", "schema": {"type": "object"}}}
        self.assertFalse(fake_model.held(title))


class Schema(unittest.TestCase):
    def test_a_title_request_is_answered_with_its_schemas_object(self):
        # The shapes Claude Code 2.1.302 and Codex 0.163 send for a session title.
        claude = {**messages(("user", "<session>\nReply with exactly JOURNEY-6666AAAA\n</session>")),
                  "output_config": {"format": {"type": "json_schema", "schema": {
                      "type": "object", "properties": {"title": {"type": "string"}}, "required": ["title"]}}}}
        codex = {"input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "JOURNEY-6666AAAA"}]}],
                 "text": {"format": {"type": "json_schema", "name": "codex_output_schema", "schema": {
                     "type": "object", "properties": {"title": {"type": "string", "minLength": 1, "maxLength": 12}},
                     "required": ["title"]}}}}
        self.assertEqual(json.loads(fake_model.reply(claude)[0]), {"title": "Journey JOURNEY-6666AAAA"})
        self.assertEqual(json.loads(fake_model.reply(codex)[0]), {"title": "Journey JOUR"})

    def test_a_plain_request_is_answered_with_the_token(self):
        self.assertEqual(fake_model.reply(messages(("user", "JOURNEY-7777AAAA"))), ("JOURNEY-7777AAAA", "JOURNEY-7777AAAA"))


class Server(unittest.TestCase):
    """The served fake, over a real socket, as a CLI reaches it."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.log = Path(folder.name) / "fake.jsonl"
        self.server = fake_model.serve(self.log, limit=2)[0]
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.port = self.server.server_address[1]

    def post(self, connection):
        connection.request("POST", "/v1/chat/completions", json.dumps(messages(("user", "JOURNEY-1111AAAA"))),
                           {"Content-Type": "application/json"})
        answer = connection.getresponse()
        answer.read()
        return answer.status

    def test_busy_verdict_cross_checks_merged_session_against_served_responses(self):
        # docs/delivery.md: Stop continues the turn. Two real HTTP answers
        # can be stored as one assistant event; neither evidence alone wins.
        held, letter = "JOURNEY-1111AAAA", "JOURNEY-2222BBBB"
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        self.addCleanup(connection.close)
        sent_at = int(time.time() * 1000)
        conversation, answers = [], []
        for value in (held, letter):
            conversation.append(("user", "Reply with exactly " + value))
            connection.request("POST", "/v1/chat/completions", json.dumps(messages(*conversation)),
                               {"Content-Type": "application/json"})
            response = connection.getresponse()
            self.assertEqual(response.status, 200)
            message = json.loads(response.read())["choices"][0]["message"]
            self.assertNotIn("tool_calls", message)
            answers.append(message["content"])
            conversation.append(("assistant", message["content"]))
        trace = [json.loads(line) for line in self.log.read_text().splitlines()]
        read = {"session": "s", "events": [{"role": "assistant", "text": "\n".join(answers),
                                           "at": int(time.time() * 1000)}]}
        shown = {"state": "delivered", "hook_confirmed": True, "bell_attempts": 0, "tool_handovers": 1}
        observed_at = int(time.time() * 1000)
        args = dict(declared=["bell", "turn_end"], input_rungs=["typed"], rungs=[], sent_at=sent_at,
                    activities=[("working", sent_at), ("stopped", observed_at)], observed_at=observed_at)
        self.assertEqual(cells.busy_letter_verdict(shown, read, "s", held, letter,
                                                  responses=trace, **args)[0], cells.PASS)
        for changed in (list(reversed(trace)), trace + [trace[-1]], []):
            self.assertEqual(cells.busy_letter_verdict(shown, read, "s", held, letter,
                                                      responses=changed, **args)[0], cells.FAIL)
        read["events"][0]["text"] = letter + "\n" + held
        self.assertEqual(cells.busy_letter_verdict(shown, read, "s", held, letter,
                                                  responses=trace, **args)[0], cells.FAIL)

    def test_past_the_budget_every_request_is_refused_and_logged_once(self):
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        self.addCleanup(connection.close)
        self.assertEqual([self.post(connection) for _ in range(4)], [200, 200, 429, 429])
        self.assertEqual(self.server.refused, 2)
        kinds = [json.loads(line)["kind"] for line in self.log.read_text().splitlines()]
        self.assertEqual(kinds, ["completions", "completions", "limited"])

    def raw(self, request):
        """The status line answering `request`, and whether the server then closed the connection."""
        with socket.create_connection(("127.0.0.1", self.port), timeout=10) as stream:
            stream.sendall(request)
            received = b""
            while chunk := stream.recv(65536):
                received += chunk
        return received.split(b"\r\n", 1)[0]

    def test_a_body_it_cannot_read_whole_is_refused_and_its_connection_closed(self):
        # The connection ending is what `raw` waits for: a kept-alive one would time out.
        chunked = (b"POST /v1/chat/completions HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n"
                   b"2\r\n{}\r\n0\r\n\r\n")
        self.assertEqual(self.raw(chunked), b"HTTP/1.1 411 Length Required")
        large = (b"POST /v1/chat/completions HTTP/1.1\r\nHost: x\r\nContent-Length: "
                 + str(fake_model.MAX_BODY + 1).encode() + b"\r\n\r\n")
        self.assertEqual(self.raw(large).split(b" ", 2)[:2], [b"HTTP/1.1", b"413"])
        self.assertEqual(self.server.refused, 0)


if __name__ == "__main__":
    unittest.main()
