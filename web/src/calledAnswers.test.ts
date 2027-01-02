import { describe, expect, it } from "vitest";
import { askBefore, calledThread, roomThreads } from "./calledAnswers";
import { noticeSettled } from "./components/desk/desk-chat";
import { handTurns } from "./components/desk/handed-turns";
import type { DeskItem, DeskThreadRow } from "./snapshot";

const TALK = 900;
const me = (id: number, text = "말"): DeskItem => ({ kind: "user", id, text, at_ms: id, mentions: [] });
const says = (id: number, called?: { bot: string; thread: number }): DeskItem => ({ kind: "reply", id, agent: "claude", text: "답", at_ms: id, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...(called ? { bot: called.bot, automation_threads: [called.thread] } : {}) });
const row = (number: number, item: number, in_room?: DeskThreadRow["in_room"], text = "@마케팅 초안 써 줘"): DeskThreadRow => ({ number, text, origin: { conversation: TALK, item, opened_by: "operator", asked_in: "conversation" }, ...(in_room ? { in_room } : {}) }) as DeskThreadRow;
const started = (...rows: DeskThreadRow[]) => new Map(rows.map((one) => [one.origin!.item, [one]]));
const numbers = (map: ReadonlyMap<number, readonly DeskThreadRow[]>) => [...map].map(([item, rows]) => [item, rows.map((one) => one.number)]);

describe("where a called bot's thread stands in the room", () => {
  const items = [me(1), me(3), says(4, { bot: "b1", thread: 7 })];

  it("stands after the message that called it until its first answer, then under its newest one, and a thread from before stays under the message", () => {
    const waits = roomThreads(started(row(7, 3, {})), items, false);
    expect([numbers(waits.waiting), numbers(waits.under), waits.answered.size]).toEqual([[[3, [7]]], [], 0]);
    const answered = roomThreads(started(row(7, 3, { answers: [{ item: 4, reply: 2 }, { item: 9, reply: 6 }] })), [...items, says(9, { bot: "b1", thread: 7 })], false);
    expect([numbers(answered.waiting), [...answered.answered.keys()]], "one line, under the newest").toEqual([[], [9]]);
    const before = roomThreads(started(row(7, 3)), items, false);
    expect([numbers(before.under), numbers(before.waiting)]).toEqual([[[3, [7]]], []]);
  });

  it("keeps its message until the page that holds the answer is read, and draws none where the page ends before it", () => {
    const rows = started(row(7, 3, { answers: [{ item: 9, reply: 2 }] }));
    expect(numbers(roomThreads(rows, [me(1), me(3)], false).waiting)).toEqual([[3, [7]]]);
    expect(numbers(roomThreads(rows, [me(1), me(3)], true).waiting)).toEqual([]);
  });

  it("is read from the item itself, never from the room's own reply that tells a result", () => {
    expect([calledThread(items[2]), calledThread(says(5)), calledThread({ ...says(5), automation_threads: [7] } as DeskItem), calledThread(me(1))]).toEqual([7, null, null, null]);
  });
});

describe("the words an answer heads itself with", () => {
  const answer = says(4, { bot: "b1", thread: 7 });
  const quote = (items: DeskItem[], head: number | null = null, text?: string) => askBefore(items, 4, row(7, 3, {}, text), head, ["Hide", "마케팅", "개발"]);

  it("are none right after the message it answers, in the page or as its first post", () => {
    expect(quote([me(3), answer])).toBeNull();
    expect(quote([answer], 3)).toBeNull();
    const letter = { kind: "letter", id: 5, thread: 8, agent_id: "", pane_id: "", name: "#8", letter_kind: "report", line: "", letter_id: "l", at_ms: 1 } as unknown as DeskItem;
    expect(quote([me(3), letter, answer]), "a letter the room does not draw stands between nothing").toBeNull();
  });

  it("are the operator's, without the name that called the bot, once anything stands between", () => {
    expect(quote([me(3), me(5), answer])).toBe("초안 써 줘");
    expect(quote([answer], null), "the message is on an earlier page").toBe("초안 써 줘");
    expect(quote([me(3), says(5), answer], null, "이거\n봐 줘")).toBe("이거 봐 줘");
    expect(quote([me(3), says(5), answer], null, "@마케팅 @개발 1.6 준비 어때?"), "several it called").toBe("1.6 준비 어때?");
  });
});

describe("the room's own turn while a called bot answers", () => {
  it("ends as its own reply, never as the answer that came meanwhile", () => {
    const running = handTurns(null, [me(1)], true);
    const meanwhile = handTurns(running, [me(1), says(4, { bot: "b1", thread: 7 })], false);
    expect([...meanwhile.handed]).toEqual([]);
    expect([...handTurns(running, [me(1), says(5), says(6, { bot: "b1", thread: 7 })], false).handed.keys()]).toEqual([5]);
  });

  it("leaves what the room's turn failed on standing", () => {
    const failed = { kind: "notice", id: 2, notice: "turn_failed", agent: "claude" } as DeskItem;
    expect(noticeSettled([me(1), failed, says(4, { bot: "b1", thread: 7 })], 1, false)).toBe(false);
    expect(noticeSettled([me(1), failed, says(4)], 1, false)).toBe(true);
  });
});
