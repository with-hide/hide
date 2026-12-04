import { describe, expect, it } from "vitest";
import { messageGroups, type MessageWriter } from "./thread-message";

const at = (hour: number, minute: number) => new Date(2026, 11, 3, hour, minute).getTime();
const grouped = (writers: (MessageWriter | null)[]) => messageGroups(writers, (one) => one).map((one) => one.grouped);

describe("messageGroups (Doop `가독성 (Slack처럼) 12-03`, ThreadMsg)", () => {
  it("groups one writer's messages under five minutes apart and starts a new head past them or for another writer", () => {
    expect(grouped([{ key: "me", at: at(13, 0) }, { key: "me", at: at(13, 4) }, { key: "me", at: at(13, 10) }, { key: "bot", at: at(13, 11) }])).toEqual([false, true, false, false]);
  });

  it("ends a message at its last row, the one the next row does not join, so only that row keeps the message's room below (operator 2026-12-04)", () => {
    const rows = messageGroups([{ key: "me", at: at(13, 0) }, { key: "me", at: at(13, 1) }, { key: "bot", at: at(13, 2) }, null, { key: "bot", at: at(13, 3) }], (one) => one);
    expect(rows.map((one) => [one.grouped, one.ends])).toEqual([[false, false], [true, true], [false, true], [false, true], [false, true]]);
  });

  it("heads every row of a message with its first row, and shows a joined row's own time only for a post of its own in a minute the row above does not show (operator 2026-12-04)", () => {
    // A session's letter at 20:36 and the answer under it at 20:36, the answer's call, then my two posts a minute apart.
    const rows = messageGroups([
      { key: "bot", at: at(20, 36) }, { key: "bot", at: at(20, 36), message: "t1" }, { key: "bot", at: at(20, 39), message: "t1" },
      { key: "me", at: at(20, 40) }, { key: "me", at: at(20, 41) },
    ], (one) => one);
    expect(rows.map((one) => [one.head, one.timed])).toEqual([[0, false], [0, false], [0, false], [3, false], [3, true]]);
  });

  it("groups a card the answer raised before the answer's own time, as the minutes between them are what count", () => {
    // An answer's calls carry the answer's time; the question card it raised mid-turn carries the moment it asked.
    expect(grouped([{ key: "bot", at: at(13, 9) }, { key: "bot", at: at(13, 8) }])).toEqual([false, true]);
  });

  it("lets a row with no time join the writer's message it follows, and ends a group at a line no one wrote", () => {
    const rows = messageGroups([{ key: "bot", at: at(13, 0) }, { key: "bot", at: null }, null, { key: "bot", at: at(13, 1) }], (one) => one);
    expect(rows.map((one) => one.grouped)).toEqual([false, true, false, false]);
    // The row with no time shows its group's time in the face column.
    expect(rows[1]!.at).toBe(at(13, 0));
  });

  it("heads a message that opens with a gray line, which has no time, with the time its words carry", () => {
    const rows = messageGroups([{ key: "me", at: at(13, 0) }, { key: "agent", at: null }, { key: "agent", at: at(13, 2) }, null, { key: "agent", at: null }], (one) => one);
    expect(rows.map((one) => [one.grouped, one.at])).toEqual([[false, at(13, 0)], [false, at(13, 2)], [true, at(13, 2)], [false, null], [false, null]]);
  });

  it("keeps one answer's rows one message however long it took, and parts two answers past five minutes", () => {
    // Review round 1 (C2): the answer's words carry 13:10, a session's letter inside it came at 13:01.
    expect(grouped([{ key: "bot", at: at(13, 10), message: "r4" }, { key: "bot", at: at(13, 1), message: "r4" }, { key: "bot", at: at(13, 10), message: "r4" }])).toEqual([false, true, true]);
    expect(grouped([{ key: "bot", at: at(13, 0), message: "r4" }, { key: "bot", at: at(13, 9), message: "r6" }])).toEqual([false, false]);
  });

  it("compares two answers by their own times, a card at an answer's start or end whatever time it came at", () => {
    // Review round 2 (C2): an answer done at 13:10 ends in a card from 13:01 with nothing after it; the next answer at
    // 13:12 joins it, one at 13:16 does not.
    const card = (minute: number, message: string, done: number) => ({ key: "bot", at: at(13, minute), message, messageAt: at(13, done) });
    const words = (message: string, done: number) => ({ key: "bot", at: at(13, done), message, messageAt: at(13, done) });
    expect(grouped([words("r4", 10), card(1, "r4", 10), words("r6", 12)])).toEqual([false, true, true]);
    expect(grouped([words("r4", 10), card(1, "r4", 10), words("r6", 16)])).toEqual([false, true, false]);
    // An answer that opens with a card from 13:01 and is done at 13:12 joins the one done at 13:10.
    expect(grouped([words("r4", 10), card(1, "r6", 12), words("r6", 12)])).toEqual([false, true, true]);
    // An answer of a card alone is compared by its answer's time too.
    expect(grouped([words("r4", 10), card(1, "r6", 16)])).toEqual([false, false]);
  });

  it("never groups across midnight", () => {
    expect(grouped([{ key: "me", at: new Date(2026, 11, 3, 23, 59).getTime() }, { key: "me", at: new Date(2026, 11, 4, 0, 1).getTime() }])).toEqual([false, false]);
  });
});
