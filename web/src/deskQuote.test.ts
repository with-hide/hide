import { describe, expect, it } from "vitest";
import { QUOTE_LINE_MAX, quoteOf, quotedText, splitQuote } from "./deskQuote";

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
    expect(splitQuote(text)).toEqual({ quote: { head: "배포 점검 · 13:24", item: 42, line: "6개 중 1개가 빠졌어요." }, words: "이걸로 문장까지 써 줘" });
    expect(splitQuote("> just a quote\n\nwords")).toEqual({ quote: null, words: "> just a quote\n\nwords" });
  });
});
