import { describe, expect, it } from "vitest";
import type { ServerFrame } from "./protocol";
import { foldQuestion } from "../deskBoxes";
import { applyFrame, resetForHost, usePhone } from "./store";

// A Hide ahead of this bundle under the same phone protocol may send what the
// bundle predates (docs/ARCHITECTURE.md, the phone app): the bundle passes
// over it and keeps drawing what it knows.
describe("a bundle against a newer Hide of its phone protocol", () => {
  it("passes over a frame type it predates and leaves its screens as they were", () => {
    applyFrame({ type: "meta", push_mode: "always", other_phones: 1 });
    const before = usePhone.getState();
    expect(() => applyFrame({ type: "later_screen", items: [{ id: "x" }] } as unknown as ServerFrame)).not.toThrow();
    expect(usePhone.getState()).toBe(before);
  });

  it("reads a frame it knows that carries a field it predates", () => {
    // Older computers may still send off; receiving is this phone's choice.
    applyFrame({ type: "meta", push_mode: "off", other_phones: 0 });
    applyFrame({ type: "meta", push_mode: "always", other_phones: 2, later_field: { on: true } } as unknown as ServerFrame);
    expect(usePhone.getState()).toMatchObject({ otherPhones: 2 });
  });
});

it("retires finished card folds on bots frames, keeps a read question outside the row budget, and clears on host switch", () => {
  const question = { id: "desk:4:9", thread: 4, bot: "hide", title: "Test", since_unix_ms: 1, ask: { kind: "bot" as const, line: "Ready?" } };
  usePhone.setState(foldQuestion(4, 9));
  usePhone.setState(foldQuestion(5, 9));
  applyFrame({ type: "bots", bots: [], rows: [], resting: [question], omitted: 1 });
  expect(usePhone.getState().foldedQuestions).toEqual({ 4: 9 });
  applyFrame({ type: "bots", bots: [], rows: [], asks: [{ ...question, id: "desk:4:10" }] });
  expect(usePhone.getState().foldedQuestions).toEqual({});
  usePhone.setState(foldQuestion(4, 10));
  resetForHost("one");
  expect(usePhone.getState().foldedQuestions).toEqual({});
});
