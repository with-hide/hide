import { describe, expect, it } from "vitest";
import { QUOTE_LINE_MAX, quoteOf, quotedText, sessionAnswer, splitQuote, splitSessionAnswer, threadQuote } from "./deskQuote";
import type { DeskItem } from "./snapshot";

describe("a quoted reply (PRD Hide Bot 2 D-29, B14)", () => {
  it("quotes a post's first line with words, its chips by name and no Markdown marks", () => {
    const chip = { kind: "session" as const, id: "w1:p2", name: "fixer" };
    expect(quoteOf(7, "배포 점검", 1, "\n**6개 중 1개**가 빠졌어요. @session(w1:p2 fixer) 확인\n둘째 줄", [chip])).toEqual({ item: 7, who: "배포 점검", at_ms: 1, line: "6개 중 1개가 빠졌어요. @fixer 확인" });
    const long = quoteOf(1, "나", 0, "가".repeat(QUOTE_LINE_MAX + 5)).line;
    expect([...long]).toHaveLength(QUOTE_LINE_MAX);
    expect(long.endsWith("…")).toBe(true);
  });

  it("sends the quote as Markdown ahead of the words and reads it back from them, a head's brackets left out", () => {
    const quote = quoteOf(42, "배포 점검", 0, "6개 중 1개가 빠졌어요.");
    const text = quotedText(quote, "배포 [점검] · 13:24", "이걸로 문장까지 써 줘");
    expect(text).toBe("> [배포 점검 · 13:24](#item-42)\n> 6개 중 1개가 빠졌어요.\n\n이걸로 문장까지 써 줘");
    expect(splitQuote(text)).toEqual({ quote: { head: "배포 점검 · 13:24", thread: null, item: 42, line: "6개 중 1개가 빠졌어요." }, words: "이걸로 문장까지 써 줘" });
    expect(splitQuote("> just a quote\n\nwords")).toEqual({ quote: null, words: "> just a quote\n\nwords" });
  });
});

describe("a new post quoting a thread (인용해 말하기, mission-135)", () => {
  const reply = (id: number, text: string): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: id, state: "done", thought_ms: null, mentions: [{ pane_id: "w1:p2", name: "fixer", agent_kind: null, mark: null }], missions: [], steps: {} });
  const head = { item: 1, text: "이슈 3580, 3589 처리 안 됐어?", mentions: [], attachments: [], at_unix_ms: 5, author: { kind: "operator" as const } };

  it("quotes the thread's last reply with words, else its first post, naming the thread", () => {
    const items: DeskItem[] = [reply(2, "앞선 답"), reply(3, "둘 다 아직 열려 있어요. @session(w1:p2 fixer) 확인"), { kind: "user", id: 4, text: "그래?", at_ms: 4, mentions: [] }, reply(5, "  \n")];
    expect(threadQuote(9, { head, items }, "Hide")).toEqual({ item: 3, who: "Hide", at_ms: 3, line: "둘 다 아직 열려 있어요. @fixer 확인", thread: 9 });
    expect(threadQuote(9, { head, items: [] }, "Hide")).toEqual({ item: 1, who: null, at_ms: 5, line: "이슈 3580, 3589 처리 안 됐어?", thread: 9 });
  });

  it("links the quoted thread's item and reads the thread back from the sent post", () => {
    const text = quotedText({ item: 3, who: "Hide", at_ms: 0, line: "둘 다 열려 있어요.", thread: 9 }, "Hide · 20:41", "고쳐 줘");
    expect(text).toBe("> [Hide · 20:41](#thread-9-item-3)\n> 둘 다 열려 있어요.\n\n고쳐 줘");
    expect(splitQuote(text)).toEqual({ quote: { head: "Hide · 20:41", thread: 9, item: 3, line: "둘 다 열려 있어요." }, words: "고쳐 줘" });
  });
});

describe("an answer to a session's question", () => {
  it("is typed as the question on one line, then the words, and read back as the two", () => {
    const typed = sessionAnswer("다시 돌릴까요?\n(12분 걸려요)", "질문에 답함", "응, 돌려 줘\n끝나면 알려 줘");
    expect(typed).toBe("> [질문에 답함] 다시 돌릴까요? (12분 걸려요)\n\n응, 돌려 줘\n끝나면 알려 줘");
    expect(splitSessionAnswer(typed)).toEqual({ answers: { head: "질문에 답함", line: "다시 돌릴까요? (12분 걸려요)" }, words: "응, 돌려 줘\n끝나면 알려 줘" });
    expect(splitSessionAnswer("> 그냥 인용\n\n말")).toEqual({ answers: null, words: "> 그냥 인용\n\n말" });
  });
});
