// The limits of what the window remembers of answers not sent (docs/ui-behavior/pane-asks.md).
import { expect, it } from "vitest";
import { ANSWERS_KEPT_IN_SESSION, answersOf, NO_PANE_ANSWERS, SESSION_ANSWERS_KEPT, writeAnswer } from "./paneAnswers";

const Q = { id: "q", question: "?" };
const range = (length: number) => Array.from({ length }, (_, at) => at);

it("lets the session written in longest ago go past the most it keeps, and no other", () => {
  let book = range(SESSION_ANSWERS_KEPT).reduce((next, at) => writeAnswer(next, { pane: "p", session: `s${at}` }, Q, "words"), NO_PANE_ANSWERS);
  book = writeAnswer(book, { pane: "p", session: "s0" }, Q, "written again");
  book = writeAnswer(book, { pane: "p", session: "one more" }, Q, "words");
  expect(book).toHaveLength(SESSION_ANSWERS_KEPT);
  expect([answersOf(book, "s1"), answersOf(book, "s0")?.drafts[0]?.words, answersOf(book, "s2")?.drafts[0]?.words]).toEqual([null, "written again", "words"]);
});

it("lets the question written longest ago go past the most one session keeps", () => {
  const owner = { pane: "p", session: "s" };
  const book = range(ANSWERS_KEPT_IN_SESSION + 1).reduce((next, at) => writeAnswer(next, owner, { id: `Q${at}`, question: "?" }, "words"), NO_PANE_ANSWERS);
  const kept = answersOf(book, "s")!.drafts.map((draft) => draft.id);
  expect([kept.length, kept[0], kept.at(-1)]).toEqual([ANSWERS_KEPT_IN_SESSION, "Q1", `Q${ANSWERS_KEPT_IN_SESSION}`]);
});
