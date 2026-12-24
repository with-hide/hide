import { describe, expect, it } from "vitest";
import { conversationRows, conversationTurns, runCounts, type ConversationRow } from "../components/conversation/rows";
import { letterPeerName } from "../components/letter-mark";
import { phoneBots, phoneLines } from "./messages";
import { conversationMessages } from "../components/conversation/writers";
import { MAX_MESSAGES, MESSAGE_CHARS, mergeConversation, rejoined, renumbered, type Conversation, type PhoneAgent, type PhoneBot, type PhoneThreadRow, type PhoneThreadUpdate } from "./protocol";

// What a Mac sends a phone that reads the thread (hided/src/mobile/conversation.rs): a call's kind, state and time, its title
// empty, and a fixed-length token in place of each piece of its input, each place and each changed line.
const token = (seed: string) => seed.padEnd(24, "0").slice(0, 24);
let next = 1;
const at = (update: PhoneThreadUpdate["update"]): PhoneThreadUpdate => ({ id: next++, update });
const say = (kind: "user_message_chunk" | "agent_message_chunk", text: string, id: string) => at({ sessionUpdate: kind, messageId: id, content: { type: "text", text } });
const run = (id: string, status: "completed" | "failed") => at({ sessionUpdate: "tool_call", toolCallId: id, title: "", kind: "execute", status, rawInput: { command: token(`c${id}`) } });
const read = (id: string, place: string) => at({ sessionUpdate: "tool_call", toolCallId: id, title: "", kind: "read", status: "completed", locations: [{ path: token(place) }] });
const edit = (id: string, place: string, lines: string[] | null) =>
  at({ sessionUpdate: "tool_call", toolCallId: id, title: "", kind: "edit", status: "completed", locations: [{ path: token(place) }], ...(lines ? { content: [{ type: "diff" as const, path: token(place), newText: lines.map(token).join("\n") }] } : { _meta: { hide: { truncated: true } } }) });

const conversation = (updates: PhoneThreadUpdate[], rest: Partial<Conversation> = {}): Conversation => ({ messages: [], updates, parts: {}, sessions: {}, before: null, ...rest });
const rowsOf = (value: Conversation, agents: PhoneAgent[] = [], open: ReadonlySet<string> = new Set()) =>
  conversationRows(conversationTurns(phoneLines(value, agents).lines), { working: false, open, handed: false, foot: false, fold: false });

function shape(rows: readonly ConversationRow[]): string[] {
  return rows.map((row) => {
    switch (row.kind) {
      case "user":
        return `user:${row.line.text}`;
      case "text":
      case "progress":
        return `${row.kind}:${row.line.text}`;
      case "run":
        return `run:${JSON.stringify(runCounts(row.run.lines))}`;
      case "letter":
        return `letter:${row.letter.direction}:${row.letter.kind ?? "-"}:${row.letter.first}${row.open ? ":open" : ""}`;
      case "notices":
        return `notices:${row.notices.map((notice) => `${notice.kind ?? "-"}:${notice.first}`).join("|")}${row.open ? ":open" : ""}`;
      case "end":
        return `end:${row.end.session.name}:${row.end.stopped ? row.end.reason ?? "stopped" : "done"}`;
      case "question":
        return `question:${row.line.questions.map((question) => `${question.text}=${question.answer ?? "?"}`).join("|")}`;
      default:
        return row.kind;
    }
  });
}

describe("the phone's conversation, drawn with the desktop's rows from what the Mac sends", () => {
  it("folds the calls between two pieces of words into one gray line counted from tokens alone", () => {
    const rows = rowsOf(conversation([
      say("user_message_chunk", "메모리 재 줘", "u1"),
      say("agent_message_chunk", "재 볼게요.", "a1"),
      run("c1", "completed"),
      run("c2", "failed"),
      read("r1", "plan"),
      read("r2", "plan"),
      edit("e1", "plan", ["a", "b"]),
      say("agent_message_chunk", "248 MB예요.", "a2"),
    ]));
    // A file read twice counts once, as the desktop counts it, because the same path is the same token.
    expect(shape(rows)).toEqual([
      "user:메모리 재 줘",
      "progress:재 볼게요.",
      `run:${JSON.stringify({ commands: 2, failed: 1, read: 1, searched: 0, fetched: 0, edited: 1, added: 2, removed: 0, other: 0, thoughts: 0 })}`,
      "text:248 MB예요.",
    ]);
  });

  it("says a call past the Mac's tokens changed its file, with no lines to count", () => {
    const rows = rowsOf(conversation([say("agent_message_chunk", "고쳤어요.", "a1"), edit("e1", "big", null), say("agent_message_chunk", "끝.", "a2")]));
    const counts = rows.find((row) => row.kind === "run");
    expect(counts?.kind === "run" && runCounts(counts.run.lines)).toMatchObject({ edited: 1, added: 0, removed: 0 });
  });

  it("draws a letter the session received as a letter, never the operator's words, and names its sender among the phone's agents", () => {
    const peer: PhoneAgent = { device_id: "local", pane_id: "w1:p2", root_pane_id: "w1:p2", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "codex", title: "m110-mini-journey", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };
    const value = conversation(
      [
        at({ sessionUpdate: "user_message_chunk", messageId: "b", content: { type: "text", text: "🦉 m110-mini-journey 답장: 확인을 넣었어요 · hide inbox" }, _meta: { hide: { origin: "letter", from: "m110-mini-journey", kind: "reply", summary: "확인을 넣었어요" } } }),
        say("agent_message_chunk", "확인했어요.", "a1"),
      ],
      { sessions: { "m110-mini-journey": { pane_id: "w1:p2", machine: "local" } } },
    );
    const rows = rowsOf(value, [peer]);
    expect(shape(rows)).toEqual(["letter:received:reply:확인을 넣었어요", "text:확인했어요."]);
    expect(phoneLines(value, [peer]).keys.get("m110-mini-journey")).toEqual({ device_id: "local", pane_id: "w1:p2" });
    expect(shape(rowsOf(value, [peer], new Set([rows[0]!.key])))[0]).toBe("letter:received:reply:확인을 넣었어요:open");
  });

  it("draws Hide's ring for a delegated session's end as that end, and as Hide's notice from a Mac that sends no end", () => {
    const ring = (notice: { name: string; stopped: boolean; reason: string | null } | undefined) => at({ sessionUpdate: "user_message_chunk", messageId: "e", content: { type: "text", text: "🦉 Hide 진행: ✓ agent-two" }, _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "✓ agent-two", ...(notice ? { notice } : {}) } } });
    expect(shape(rowsOf(conversation([ring({ name: "agent-two", stopped: false, reason: null }), say("agent_message_chunk", "반영했어요.", "a1")])))).toEqual(["end:agent-two:done", "text:반영했어요."]);
    // A Mac from before the end's mark sends the ring's letter marks alone: Hide's own notice, its log line.
    expect(shape(rowsOf(conversation([ring(undefined), say("agent_message_chunk", "반영했어요.", "a1")])))).toEqual(["notices:progress:✓ agent-two", "text:반영했어요."]);
  });

  it("draws the agent's own question with the answer it got", () => {
    const rows = rowsOf(conversation([
      say("agent_message_chunk", "하나만 정할게요.", "a1"),
      at({ sessionUpdate: "tool_call", toolCallId: "q1", title: "", kind: "other", status: "pending", rawInput: { questions: [token("q")] }, _meta: { hide: { question: [{ text: "어느 폴더에 둘까요?", choices: ["새 폴더", "기존 폴더"] }] } } }),
      at({ sessionUpdate: "tool_call_update", toolCallId: "q1", status: "completed", _meta: { hide: { answers: ["새 폴더"] } } }),
    ]));
    expect(shape(rows)).toEqual(["progress:하나만 정할게요.", "question:어느 폴더에 둘까요?=새 폴더"]);
  });

  it("joins one message's pieces from two frames and keeps 20,000 characters of it, cut and marked", () => {
    const first = mergeConversation(null, { mode: "reset", updates: [say("agent_message_chunk", "가".repeat(15_000), "a1")], parts: {}, sessions: {}, before: null });
    const both = mergeConversation(first, { mode: "append", updates: [say("agent_message_chunk", "나".repeat(15_000), "a1")] });
    const rows = rowsOf(both);
    expect(rows).toHaveLength(1);
    const text = rows[0]!.kind === "text" ? rows[0]!.line.text : "";
    expect(Array.from(text)).toHaveLength(MESSAGE_CHARS + 1);
    expect(text.startsWith("가".repeat(15_000) + "나")).toBe(true);
    expect(text.endsWith("나…")).toBe(true);
  });

  it("names a reply the session sent by the addressee its answer named, and places that session among the phone's agents", () => {
    const codex: PhoneAgent = { device_id: "local", pane_id: "w1:p3", root_pane_id: "w1:p3", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "codex", title: "m115-rows", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };
    // As the Mac sends a `hide letter reply` call: no input, its part naming the addressee the answer printed.
    const value = conversation(
      [say("agent_message_chunk", "답장할게요.", "a1"), at({ sessionUpdate: "tool_call", toolCallId: "r1", title: "", kind: "execute", status: "completed" })],
      { parts: { r1: { kind: "letter", to: "m115-rows", body: "확인했어요", letter_kind: "reply", reply_to: "letter-7" } }, sessions: { "m115-rows": { pane_id: "w1:p3", machine: "local" } } },
    );
    const rows = rowsOf(value, [codex]);
    const band = rows.find((row) => row.kind === "letter");
    expect(band?.kind === "letter" && band.letter).toMatchObject({ direction: "sent", kind: "reply", first: "확인했어요", peer: { name: "m115-rows", pane_id: "w1:p3" } });
    expect(phoneLines(value, [codex]).keys.get("m115-rows")).toEqual({ device_id: "local", pane_id: "w1:p3" });
  });

  it("names a reply whose addressee the Mac read a frame after its call, once that frame is taken in", () => {
    const codex: PhoneAgent = { device_id: "local", pane_id: "w1:p3", root_pane_id: "w1:p3", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "codex", title: "m115-rows", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };
    // The call reaches the phone before its answer: its reply names no one yet.
    const reply = { kind: "letter", body: "확인했어요", letter_kind: "reply", reply_to: "letter-7" } as const;
    const first = mergeConversation(null, {
      mode: "reset",
      updates: [say("agent_message_chunk", "답장할게요.", "a1"), at({ sessionUpdate: "tool_call", toolCallId: "r1", title: "", kind: "execute", status: "pending" })],
      parts: { r1: { ...reply, to: null } },
      sessions: {},
      before: null,
    });
    const peer = (value: Conversation) => {
      const band = rowsOf(value, [codex]).find((row) => row.kind === "letter");
      return band?.kind === "letter" ? (band.letter.peer?.name ?? null) : undefined;
    };
    expect(peer(first)).toBeNull();
    // The answer's frame carries the reply again, as the core addressed it, under the call's id (hided/src/mobile/conversation.rs).
    const both = mergeConversation(first, {
      mode: "append",
      updates: [at({ sessionUpdate: "tool_call_update", toolCallId: "r1", status: "completed" })],
      parts: { r1: { ...reply, to: "m115-rows" } },
      sessions: { "m115-rows": { pane_id: "w1:p3", machine: "local" } },
    });
    expect(peer(both)).toBe("m115-rows");
  });

  it("reads a letter to a Hide Bot thread as someone's, never by the thread's registration id", () => {
    const value = conversation(
      [say("agent_message_chunk", "보고할게요.", "a1"), at({ sessionUpdate: "tool_call", toolCallId: "s1", title: "", kind: "execute", status: "completed" })],
      { parts: { s1: { kind: "letter", to: "agent-9", body: "끝났어요", letter_kind: "request", reply_to: null } }, sessions: { "agent-9": { pane_id: "hide:thread:1", machine: "local" } } },
    );
    const band = rowsOf(value).find((row) => row.kind === "letter");
    expect(band?.kind === "letter" && letterPeerName(band.letter.peer)).toBeNull();
  });

  it("matches an answer a later page named to its question by the Mac's key, never to one that reads alike", () => {
    // As the Mac sends them: two questions whose words read alike once cut, each with its own key.
    const alike = `${"어느 쪽".repeat(125)}…`;
    const value = conversation([
      at({ sessionUpdate: "tool_call", toolCallId: "q1", title: "", kind: "other", status: "pending", _meta: { hide: { question: [{ text: alike, choices: ["A"], id: token("k1") }, { text: alike, choices: ["B"], id: token("k2") }] } } }),
      at({ sessionUpdate: "tool_call_update", toolCallId: "q1", status: "completed", _meta: { hide: { answered: [{ id: token("k2"), answer: "B" }] } } }),
    ]);
    expect(shape(rowsOf(value))).toEqual([`question:${alike}=?|${alike}=B`]);
  });

  it("draws a Mac before the thread as words alone: the operator's bubble, the agent's words, no gray line", () => {
    const rows = rowsOf(conversation([], { messages: [{ id: 1, who: "you", text: "재 줘", truncated: false, at_ms: 0 }, { id: 2, who: "agent", text: "248 MB예요.", truncated: false, at_ms: 0 }] }));
    expect(shape(rows)).toEqual(["user:재 줘", "text:248 MB예요."]);
  });

  // mission-135 hide-notice, verify F1: a letter from a bot's thread is that bot's message on the phone as on the desktop,
  // from the bots and thread rows the phone already holds; Hide's own notices are no one's message either way.
  it("writes a letter from a bot's thread the phone lists as that bot's message, and one from a thread it does not list as no one's", () => {
    const letter = (id: string, thread: number) => at({ sessionUpdate: "user_message_chunk", messageId: id, content: { type: "text", text: "테스트도 봐 줘" }, _meta: { hide: { origin: "letter", from: `hide:thread:${thread}`, kind: "request", at_ms: 1_000 } } });
    const notice = (id: string) => at({ sessionUpdate: "user_message_chunk", messageId: id, content: { type: "text", text: "🦉 Hide 진행: PR 4120 is in main" }, _meta: { hide: { origin: "letter", from: "Hide", kind: "progress", summary: "PR 4120 is in main", at_ms: 2_000 } } });
    const rows = rowsOf(conversation([notice("n1"), letter("l1", 12), say("agent_message_chunk", "볼게요.", "a1"), letter("l2", 40), notice("n2")]));
    const bot = { id: "b2", name: "배포 점검", default: false, look: null } as PhoneBot;
    const held = { bots: [bot], rows: [{ number: 12, bot: "b2" } as PhoneThreadRow] };
    const writers = (bots: ReturnType<typeof phoneBots>) => conversationMessages(rows, bots).map((place) => place.writer?.sender.kind === "bot" ? `bot:${place.writer.sender.bot.name}` : place.writer?.sender.kind ?? "none");
    expect(writers(phoneBots(held))).toEqual(["none", "bot:배포 점검", "agent", "none", "none"]);
    // With no bots held (Hide Bot off, an older computer), the letter is no one's, never Hide's.
    expect(writers(phoneBots(null))).toEqual(["none", "none", "agent", "none", "none"]);
  });
});

// The computer numbers a conversation from the page it opens, so one opened again carries the same words under other numbers
// (`FIRST_ID`, hided/src/mobile/conversation.rs). The place a person reads at is kept by those numbers.
describe("a conversation read anew", () => {
  const words = (from: number, to: number, first: number): PhoneThreadUpdate[] =>
    Array.from({ length: to - from }, (_, at) => ({ id: first + at, update: { sessionUpdate: "agent_message_chunk" as const, messageId: `w${from + at}`, content: { type: "text" as const, text: `word ${from + at}` }, _meta: { hide: { at_ms: from + at } } } }));
  const said = (value: Conversation) => value.updates.map(({ id, update }) => `${id}:${(update as { messageId?: string }).messageId}`);

  it("keeps the numbers and the older pages it held, and adds what was said meanwhile", () => {
    // Messages 10 to 39 held, read back past the page of 20 to 39 it opened with; three more were said since.
    const held = conversation(words(10, 40, 990), { before: 990 });
    const joined = rejoined(held, { mode: "reset", updates: words(23, 43, 1000), before: 1000 })!;
    expect(said(joined.conversation)).toEqual(said(conversation(words(10, 43, 990))));
    expect(joined.shift).toBe(3);
    // Every later frame of this reading comes in the computer's numbers, and a page before one goes out in them.
    const next = mergeConversation(joined.conversation, renumbered({ mode: "append", updates: words(43, 44, 1020) }, joined.shift));
    expect(said(next)).toEqual(said(conversation(words(10, 44, 990))));
    expect(joined.conversation.before! - joined.shift).toBe(1000);
    const older = mergeConversation(next, renumbered({ mode: "older", updates: words(3, 23, 980), before: 980 }, joined.shift));
    expect(said(older)).toEqual(said(conversation(words(3, 44, 983))));
  });

  it("replaces the end the computer now reads otherwise", () => {
    const held = conversation([...words(0, 5, 1000), { id: 1005, update: { sessionUpdate: "agent_message_chunk", messageId: "w5", content: { type: "text", text: "wor" } } }]);
    const joined = rejoined(held, { mode: "reset", updates: words(3, 7, 1000), before: 1000 })!;
    expect(said(joined.conversation)).toEqual(said(conversation(words(0, 7, 1000))));
    // It was read back to its start, so nothing is before it, whatever the newest page says of itself.
    expect(joined.conversation.before).toBeNull();
  });

  it("starts over where nothing is shared, where a find brought it, and from a computer that sends words alone", () => {
    const held = conversation(words(0, 5, 1000));
    expect(rejoined(held, { mode: "reset", updates: words(50, 60, 1000), before: 1000 })).toBeNull();
    expect(rejoined({ ...held, apart: true }, { mode: "reset", updates: words(0, 5, 1000) })).toBeNull();
    expect(rejoined(held, { mode: "reset", updates: words(0, 5, 1000), found: { index: 1, id: 1002 } })).toBeNull();
    expect(rejoined(held, { mode: "reset", messages: [{ id: 1, who: "agent", text: "x", truncated: false, at_ms: 1 }] })).toBeNull();
    // A line said twice is no place: what follows it differs.
    const ok = (id: number) => ({ id, update: { sessionUpdate: "agent_message_chunk" as const, content: { type: "text" as const, text: "ok" } } });
    expect(rejoined(conversation([ok(1000), ...words(0, 2, 1001)]), { mode: "reset", updates: [ok(1000), ...words(50, 52, 1001)] })).toBeNull();
  });

  it("holds no more than a phone keeps", () => {
    const joined = rejoined(conversation(words(0, MAX_MESSAGES, 1000), { before: 1000 }), { mode: "reset", updates: words(MAX_MESSAGES - 10, MAX_MESSAGES + 10, 5000), before: 5000 })!;
    expect(joined.conversation.updates).toHaveLength(MAX_MESSAGES);
    expect(said(joined.conversation).at(-1)).toBe(`${1000 + MAX_MESSAGES + 9}:w${MAX_MESSAGES + 9}`);
  });
});
