import type { TFunction } from "i18next";
import { describe, expect, it } from "vitest";
import { clientI18n } from "./i18n/translator";
import type { DeskItem, DeskLiveTurn, DeskThreadAsk, DeskThreadRow } from "./snapshot";
import { bringsResult, lineAt, lineRetries, lineWords, pastThread, shownLines, startedByItem, threadTitles, toldThreads, withStarted } from "./talkLines";

const TALK = 99;
const row = (number: number, extra: Partial<DeskThreadRow> = {}): DeskThreadRow => ({
  number, bot: "b1", opener: { kind: "operator" }, origin: { conversation: TALK, item: 2, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: number * 1000, last_at_unix_ms: number * 1000, last_reply_at_unix_ms: number * 1000,
  agent: "codex", title: `thread ${number}`, text: "", text_cut: false, files: 0, attachments: [], preview: { kind: "text", text: "세 가지로 좁혔어요" }, summary: null, replies: 1, sessions: 0, state: "done", wait: null,
  unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: number * 1000, ...extra,
});

describe("the threads started from a message", () => {
  it("stand in the order they were opened under their message, another conversation's and an unstarted one left out", () => {
    const held = withStarted(new Map(), [row(3), row(1), row(2, { origin: { conversation: TALK, item: 5, opened_by: "operator", asked_in: "conversation" } }), row(4, { origin: undefined }), row(5, { origin: { conversation: 7, item: 2, opened_by: "bot", asked_in: "conversation" } })], TALK);
    const started = startedByItem(held.values());
    expect([...started].map(([item, rows]) => [item, rows.map((one) => one.number)])).toEqual([[2, [1, 3]], [5, [2]]]);
  });

  // Decision 11 (mission-181): the threads whose results a main-bot reply tells head that reply, so their rows are held by
  // name while their lines stand only under the messages they started from.
  it("stand only under the message they started from, a told thread's row held for its name", () => {
    const reply = (id: number, threads: number[]) => ({ kind: "reply", id, agent: "claude", text: "", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, automation_threads: threads }) as DeskItem;
    const told = toldThreads([reply(7, [1]), { kind: "user", id: 8, text: "", at_ms: 0 } as DeskItem, reply(9, [1, 6])]);
    const held = withStarted(new Map(), [row(1), row(6, { origin: undefined, title: "told" }), row(5, { origin: undefined })], TALK, told);
    expect([...held.keys()], "a told thread from no message comes, an untold one does not").toEqual([1, 6]);
    expect(threadTitles(held.values()).get(6)).toBe("told");
    expect([...startedByItem(held.values(), TALK)].map(([item, rows]) => [item, rows.map((one) => one.number)])).toEqual([[2, [1]]]);
    const elsewhere = row(8, { origin: { conversation: 7, item: 2, opened_by: "bot", asked_in: "conversation" } });
    expect([...startedByItem([elsewhere], TALK)]).toEqual([]);
  });

  // Decision of 2026-12-28: the message that tells a result is headed by its thread, so what brought it is drawn once.
  it("bring a result by a letter the main conversation draws no line for, and a call by one it does", () => {
    const letter = (letter_kind: string, thread?: number) => ({ kind: "letter", letter_kind, ...(thread === undefined ? {} : { thread }) });
    expect([letter("report", 7), letter("request", 7), letter("report"), { kind: "handed", letter_kind: "report", thread: 7 }].map(bringsResult)).toEqual([true, false, false, false]);
  });

  it("keep the newer copy of a row, and the same map when nothing newer came", () => {
    const held = withStarted(new Map(), [row(1, { rev: 5, title: "new" })], TALK);
    expect(withStarted(held, [row(1, { rev: 4, title: "old" })], TALK)).toBe(held);
    expect(withStarted(held, [row(1, { rev: 6, title: "newest" })], TALK).get(1)?.title).toBe("newest");
  });

  // From four lines on, what is left to do stands and the rest folds (drawing 00, 많을 때).
  it("fold only finished ones, from four on, never the one open at the right", () => {
    const three = [row(1), row(2), row(3)];
    expect(shownLines(three, null, false)).toEqual({ shown: three, folded: 0 });
    const busy = [row(1), row(2, { unread: true, mark: "done" }), row(3, { state: "stopped" }), row(4, { state: "thinking", mark: "going" }), row(5, { child_work: { missions: ["m"] } }), row(6, { blocked: "signed_out", state: "stopped" }), row(7)];
    expect(busy.map(pastThread)).toEqual([true, false, false, false, false, false, true]);
    expect(shownLines(busy, 7, false)).toMatchObject({ folded: 1 });
    expect(shownLines(busy, 7, false).shown.map((one) => one.number)).toEqual([2, 3, 4, 5, 6, 7]);
    expect(shownLines(busy, null, true)).toEqual({ shown: busy, folded: 0 });
  });
});

describe("what a line says", async () => {
  await clientI18n.changeLanguage("ko");
  const t = clientI18n.t as TFunction<"translation">;
  const ask: DeskThreadAsk = { id: "desk:1:2", thread: 1, title: "t", since_unix_ms: 42_000, ask: { kind: "question", line: "어느 쪽으로 시작할까요?" }, bot: "hide", menu: { replies: 0, unread: false, running: 0 } };
  const live: DeskLiveTurn = { text: "", started_at_ms: 1, step: "other", lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 };
  const say = (one: DeskThreadRow, at: { ask?: DeskThreadAsk; resting?: DeskThreadAsk; live?: DeskLiveTurn } = {}) => lineWords(one, { ask: at.ask ?? null, resting: at.resting ?? null, live: at.live ?? null, agent: "Codex", jobs: {} }, t);

  it.each([
    ["its agent signed out, before the question it left", say(row(1, { blocked: "signed_out", state: "stopped" }), { ask }), { tone: "ask", text: "Codex 로그인이 풀려 멈췄어요" }],
    ["its question, not its agent being off", say(row(1, { blocked: "agent_off", state: "asking", mark: "turn" }), { ask }), { tone: "ask", text: "어느 쪽으로 시작할까요?" }],
    ["its reply as ever, at rest with its agent off", say(row(1, { blocked: "agent_off" })), { tone: "quiet", text: "세 가지로 좁혔어요" }],
    ["a question", say(row(1, { state: "asking", mark: "turn" }), { ask }), { tone: "ask", text: "어느 쪽으로 시작할까요?" }],
    ["a question read", say(row(1, { state: "asking", mark: "turn", mark_read: true }), { resting: ask }), { tone: "quiet", text: "어느 쪽으로 시작할까요?" }],
    ["an answer not finished", say(row(1, { state: "stopped" })), { tone: "stop", text: "답을 끝내지 못했어요" }],
    ["a reply to read", say(row(1, { unread: true, mark: "done", summary: "두 번째를 추천해요" })), { tone: "read", text: "두 번째를 추천해요" }],
    ["a thread at rest with no summary", say(row(1)), { tone: "quiet", text: "세 가지로 좁혔어요" }],
  ])("is %s", (_, words, expected) => {
    expect(words).toMatchObject({ ...expected, turn: null });
  });

  it("is the turn its agent runs, or its place in the line, timed from the turn start or the latest movement", () => {
    const running = say(row(1, { state: "thinking", mark: "going", working_line: "댓글을 나누는 중" }), { live });
    expect(running.turn).toMatchObject({ line: "댓글을 나누는 중", since: 1 });
    expect(lineAt(row(1), running, null)).toBe(1);
    const waits = say(row(1, { state: "waiting", mark: "waiting", wait: 2 }));
    expect(lineAt(row(1, { moved_at_unix_ms: 7000 }), waits, null)).toBe(7000);
    expect(waits.turn).toMatchObject({ phase: "waiting", place: 2 });
    expect(lineAt(row(1), say(row(1)), ask), "an ask's time is when it began").toBe(42_000);
    expect(lineAt(row(1, { moved_at_unix_ms: 9_000 }), say(row(1)), null)).toBe(9_000);
  });

  it("offers 다시 시도 only for a failure a retry can fix", () => {
    expect(lineRetries(row(1, { state: "stopped" }), 0)).toBe(true);
    // Its mission was stopped by the operator, or its process ended after every answer: nothing to send again.
    expect(lineRetries(row(1, { state: "stopped", stop_settled: true }), 0)).toBe(false);
    expect(lineRetries(row(1, { state: "stopped", blocked: "signed_out" }), 0)).toBe(false);
    expect(lineRetries(row(1), 0)).toBe(false);
  });
});
