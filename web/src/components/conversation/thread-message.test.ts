import { describe, expect, it } from "vitest";
import { messageGroups, type MessageWriter } from "./thread-message";

const at = (hour: number, minute: number) => new Date(2026, 11, 3, hour, minute).getTime();
const grouped = (writers: (MessageWriter | null)[]) => messageGroups(writers, (one) => one).map((one) => one.grouped);

describe("messageGroups (Doop `가독성 (Slack처럼) 12-03`, ThreadMsg)", () => {
  it("groups one writer's messages under five minutes apart and starts a new head past them or for another writer", () => {
    expect(grouped([{ key: "me", at: at(13, 0) }, { key: "me", at: at(13, 4) }, { key: "me", at: at(13, 10) }, { key: "bot", at: at(13, 11) }])).toEqual([false, true, false, false]);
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

  it("never groups across midnight", () => {
    expect(grouped([{ key: "me", at: new Date(2026, 11, 3, 23, 59).getTime() }, { key: "me", at: new Date(2026, 11, 4, 0, 1).getTime() }])).toEqual([false, false]);
  });
});
