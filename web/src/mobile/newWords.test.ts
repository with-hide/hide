import { describe, expect, it } from "vitest";
import { phoneLines } from "./messages";
import { firstNewItem, firstNewLine, sinceSeen } from "./newWords";
import { mergeConversation, type Conversation, type PhoneItem, type PhoneThreadUpdate } from "./protocol";

/** Words of a session by who said them, numbered from `first`: `a` the agent's, `o` the operator's, `l` a letter's. */
const said = (words: string[], first: number): PhoneThreadUpdate[] => words.map((word, at) => ({
  id: first + at,
  update: { sessionUpdate: word.startsWith("a") ? "agent_message_chunk" : "user_message_chunk", messageId: word, content: { type: "text", text: word }, ...(word.startsWith("l") ? { _meta: { hide: { origin: "letter", from: "worker" } } } : {}) } as PhoneThreadUpdate["update"],
}));
const page = (words: string[], first: number, before: number | null = null): Conversation => mergeConversation(null, { mode: "reset", updates: said(words, first), before });
/** The words the line stands over once `conversation` is what the computer holds, after `seen` was last in sight. */
const over = (seen: string[], conversation: Conversation): string | null => {
  const { lines } = phoneLines(conversation, []);
  const id = firstNewLine(lines, conversation.updates, sinceSeen(said(seen, 1), conversation).fresh);
  const line = lines.find((one) => one.id === id);
  return line?.kind === "agent" || line?.kind === "user" ? line.text : null;
};

describe("a session's new words", () => {
  it("start at the agent's or a letter's first ones past what was seen, however the computer numbers them now", () => {
    expect(over(["o1", "a1"], page(["o1", "a1", "a2", "a3"], 1000))).toBe("a2");
    expect(over(["o1", "a1"], page(["o1", "a1", "o2", "a2"], 1000))).toBe("a2");
    expect(over(["o1", "a1"], page(["o1", "a1", "l1", "a2"], 1000))).toBe("l1");
  });
  it("are none for the operator's own alone, nor when nothing was said", () => {
    expect(over(["o1", "a1"], page(["o1", "a1", "o2"], 1000))).toBeNull();
    expect(over(["o1", "a1"], page(["o1", "a1"], 1000))).toBeNull();
  });
  it("wait for the page that reaches back to what was seen, and are none of a session that never held it", () => {
    const seen = said(["o1", "a1"], 1);
    const newest = page(["a5", "a6"], 1000, 1000);
    expect(sinceSeen(seen, newest)).toEqual({});
    const joined = mergeConversation(newest, { mode: "older", updates: said(["o1", "a1", "a2"], 997), before: null });
    expect(over(["o1", "a1"], joined)).toBe("a2");
    expect(sinceSeen(seen, page(["o9", "a9"], 1000))).toEqual({ seen: undefined });
  });
});

describe("a thread's new words", () => {
  const at = { at_ms: 1, mentions: [], files: [] };
  const mine = (id: number, over: object = {}): PhoneItem => ({ kind: "user", id, text: "해 줘", ...at, ...over });
  const reply = (id: number): PhoneItem => ({ kind: "reply", id, agent: "claude", text: "했어요", at_ms: 1, state: "done", sessions: [], missions: [] });
  it("start at the first item someone else said", () => {
    expect(firstNewItem([reply(1), mine(2), reply(3)], { after: 1, upTo: 3 }, false)).toBe(3);
    expect(firstNewItem([reply(1), mine(2, { connection: "Hermes" })], { after: 1, upTo: 2 }, false)).toBe(2);
    expect(firstNewItem([reply(1), mine(2, { author: { kind: "automation", id: "a", name: "아침" } })], { after: 1, upTo: 2 }, false)).toBe(2);
  });
  it("are none for the operator's own, for what comes while it is read, nor before the page that was seen is held", () => {
    expect(firstNewItem([reply(1), mine(2)], { after: 1, upTo: 2 }, false)).toBeNull();
    expect(firstNewItem([reply(1), mine(2), reply(3)], { after: 1, upTo: 2 }, false)).toBeNull();
    expect(firstNewItem([reply(8), reply(9)], { after: 1, upTo: 9 }, true)).toBeNull();
    expect(firstNewItem([reply(8), reply(9)], undefined, false)).toBeNull();
  });
});
