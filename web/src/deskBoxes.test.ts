import { describe, expect, it } from "vitest";
import { botBox, boxOf, boxStart, changeBox, conversationBot, EMPTY_BOX, foldQuestion, givenBack, isStartBox, MAX_FOLDED_QUESTIONS, questionFoldsFull, standingFolds, startBox, threadBox, type DeskBox, type QuestionFolds } from "./deskBoxes";
import type { DeskThreadsSection } from "./snapshot";

const draft = (text: string) => ({ text, mentions: [] });

// Contract B22: each bot's conversation, each thread and each new thread not sent yet keeps its own words, quote and files.
describe("a box's key", () => {
  const section = { bots: [{ bot: "b1", conversation: { number: 99 } }, { bot: "b2", conversation: null }] } as unknown as DeskThreadsSection;

  it("is the bot's for its lasting conversation, whatever names it, and the thread's for any other", () => {
    expect(conversationBot(section, 99)).toBe("b1");
    expect(boxOf(section, 99)).toBe(botBox("b1"));
    expect(boxOf(section, 12)).toBe(threadBox(12));
    expect(boxOf(null, 99)).toBe(threadBox(99));
  });

  it("reads back the message a new thread starts from, and no other box is one", () => {
    const start = { conversation: 4_503_599_627_370_498, item: 10 };
    expect(boxStart(startBox(start))).toEqual(start);
    expect(isStartBox(startBox(start))).toBe(true);
    for (const key of [botBox("start:1:2"), threadBox(3)]) expect([isStartBox(key), boxStart(key)]).toEqual([false, null]);
  });
});

describe("what a box keeps", () => {
  const pending = { sent: { call: { intent: "first-send", text: "", mentions: [] }, draft: draft(""), files: ["file-1"], quote: null }, waiting: false };
  it("changes one box alone, and lets an emptied one go with its caret", () => {
    const other: DeskBox = { ...EMPTY_BOX, draft: draft("다른 칸") };
    const written = changeBox({ [threadBox(3)]: other }, botBox("b1"), { draft: draft("영상 길이는"), caret: 3, pending });
    expect(written[botBox("b1")]).toEqual({ ...EMPTY_BOX, draft: draft("영상 길이는"), caret: 3, pending });
    expect(written[threadBox(3)]).toBe(other);
    expect(changeBox(written, botBox("b1"), { draft: draft(""), pending: null })).toEqual({ [threadBox(3)]: other });
    const same = { [threadBox(3)]: other };
    expect(changeBox(same, botBox("b1"), { caret: 0 }), "a caret alone keeps no box").toBe(same);
  });

  // Review round 2, S2: a new thread of files alone keeps the key its first send went under, so a send again makes one thread.
  it("keeps a new thread's key with no words, its files being in their tray", () => {
    const key = startBox({ conversation: 9, item: 2 });
    expect(changeBox({}, key, { pending })[key]?.pending).toBe(pending);
  });

  it("stays while it holds a quote or a file and no words", () => {
    const file = { name: "a.png", bytes: 1, path: "/desk/a.png" };
    const held = changeBox({}, threadBox(1), { kept: [file] });
    expect(changeBox(held, threadBox(1), { draft: draft("") })).toEqual(held);
    expect(changeBox(held, threadBox(1), { kept: [] })).toEqual({});
  });

  it("puts words given back on the side they were written on", () => {
    expect(givenBack(draft("그리고"), draft("고쳐 줘"), "before").text).toBe("고쳐 줘\n그리고");
    expect(givenBack(draft("그리고"), draft("고쳐 줘"), "after").text).toBe("그리고\n고쳐 줘");
    expect(givenBack(draft("  "), draft("고쳐 줘"), "before").text).toBe("고쳐 줘");
  });
});

it("never displaces a waiting card at the fold limit and accepts another as soon as a question ends", () => {
  let state: QuestionFolds = { foldedQuestions: {} };
  for (let thread = 1; thread <= MAX_FOLDED_QUESTIONS; thread++) state = foldQuestion(thread, 7)(state);
  const next = MAX_FOLDED_QUESTIONS + 1;
  expect(questionFoldsFull(state.foldedQuestions, next)).toBe(true);
  expect(foldQuestion(next, 8)(state)).toBe(state);
  expect(questionFoldsFull(state.foldedQuestions, 1)).toBe(false);
  const waiting = { thread: 1, id: "desk:1:7", since_unix_ms: 2, ask: { kind: "bot" as const } };
  const held = { thread: 2, id: "desk:2:19", since_unix_ms: 3, ask: { kind: "mission" as const } };
  const foldedQuestions = standingFolds(state.foldedQuestions, { asks: [waiting, held] });
  const added = foldQuestion(next, 8)({ foldedQuestions });
  expect(added.foldedQuestions).toEqual({ 1: 7, 2: 7, [next]: 8 });
  expect(foldQuestion(2, null)(added).foldedQuestions).toEqual({ 1: 7, [next]: 8 });
});

it("keeps the read card behind a blocked queue until a new bot question replaces it", () => {
  const row = { number: 4, blocked: "signed_out" as const, at_unix_ms: 10 };
  const ask = { thread: 4, id: "desk:4:16", since_unix_ms: 10, ask: { kind: "bot" as const } };
  const folds = { 4: 8 };
  expect(standingFolds(folds, { asks: [ask], rows: [row] })).toBe(folds);
  expect(standingFolds(folds, { asks: [ask], bots: [{ conversation: { number: 4, row } }] })).toBe(folds);
  expect(standingFolds(folds, { asks: [{ ...ask, since_unix_ms: 50 }], rows: [row] })).toEqual({});
});
