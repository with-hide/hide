import { describe, expect, it } from "vitest";
import { autoGroup, autoMark, bottomAsks, endText, lastText, type AutoFacts, type Words } from "./autoCard";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { Automation } from "./snapshot";

// round-3 (mission-169 정한 것 9, 11, 21-22, 33-37): which group and dot an automation takes, its 끝 and 마지막 확인 lines, and
// the questions Hide places at the bottom of its bot's conversation, from the core's values alone.

const NOW = Date.UTC(2026, 11, 19, 0, 0);
const t = initializeInterfaceI18n("ko").getFixedT(null, "translation");
const words: Words = { t, language: "ko", zone: "UTC", now: NOW };
const facts = (extra: Partial<AutoFacts> = {}): AutoFacts => ({
  id: "a1", name: "인프런 질문 확인", schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" },
  next_run_at_unix_ms: NOW + 9 * 3_600_000, running: false, done: false, ...extra,
}) as AutoFacts;
const thread = (ask?: Automation["thread"] extends infer T ? (T extends { ask?: infer A } ? A : never) : never) => ({ number: 170, bot: "creator", state: "done" as const, ...(ask ? { ask } : {}) });

describe("groups and dots", () => {
  it("puts a thread that asks and a stop that rings in 할 말 있음 with the turn's dot", () => {
    expect([autoGroup(facts({ thread: thread({ question: "로그인", at_ms: NOW, item: 3 }) })), autoMark(facts({ thread: thread({ question: "로그인", at_ms: NOW }) }))]).toEqual(["say", "ask"]);
    expect(autoMark(facts({ paused: { reason: "unchecked", at_unix_ms: NOW } }))).toBe("ask");
  });

  it("keeps a stop the operator made, or the thread they deleted, quiet and dimmed in its own group (decision 22)", () => {
    const deleted = facts({ thread: thread(), paused: { reason: "thread_deleted", at_unix_ms: NOW } });
    expect([autoGroup(deleted), autoMark(deleted)]).toEqual(["watch", "off"]);
    expect(autoGroup(facts({ paused: { reason: "operator", at_unix_ms: NOW } })), "one that never ran stays planned").toBe("planned");
  });

  it("says a found last run green unless it only collects, which stays watched (S8)", () => {
    const found = { thread: thread(), outcomes: { last: { at_unix_ms: NOW, outcome: "found" as const } } };
    expect([autoGroup(facts(found)), autoMark(facts(found))]).toEqual(["say", "read"]);
    expect(autoGroup(facts({ ...found, notify: "collect" }))).toBe("watch");
  });

  it("plans a once time and one not run yet, and ends one whose day passed or whose once run is over", () => {
    expect(autoGroup(facts({ schedule: { kind: "once", date: "2026-12-24", time: "09:00" } }))).toBe("planned");
    expect(autoGroup(facts())).toBe("planned");
    expect(autoGroup(facts({ thread: thread(), outcomes: { last: { at_unix_ms: NOW, outcome: "nothing" }, quiet: 2 } }))).toBe("watch");
    expect(autoGroup(facts({ ended_at_unix_ms: NOW }))).toBe("ended");
    expect(autoGroup(facts({ schedule: { kind: "once", date: "2026-12-18", time: "09:00" }, next_run_at_unix_ms: null, done: true }))).toBe("ended");
  });
});

describe("the card's lines", () => {
  it("words 끝 as on until off, a day, the bot's condition, or one run", () => {
    expect(endText(facts(), t)).toBe("계속 · 끌 때까지");
    expect(endText(facts({ until: { date: "2026-12-31" } }), t)).toBe("12-31까지");
    expect(endText(facts({ until: { done: "#4139가 머지되면" } }), t)).toBe("#4139가 머지되면 · 스스로 꺼져요");
    expect(endText(facts({ schedule: { kind: "once", date: "2026-12-20", time: "09:00" }, notify: "call" }), t)).toBe("한 번 부르면 끝");
  });

  it("says the call standing now, the time a call comes again, the last report, or that it has not run", () => {
    expect(lastText(facts({ thread: thread({ question: "서류", at_ms: NOW, call: true }) }), words)).toBe("지금 부르는 중");
    expect(lastText(facts({ again_at_unix_ms: NOW + 30 * 60_000 }), words)).toBe("오늘 00:30에 다시 불러요");
    expect(lastText(facts({ outcomes: { last: { at_unix_ms: NOW, outcome: "found", note: "게시판 열림 · 미답변 3개" } } }), words)).toBe("게시판 열림 · 미답변 3개 · 오늘 00:00");
    expect(lastText(facts({ records: [{ kind: "run" }] }), words), "one made before reports (S20)").toBe("업데이트 뒤 아직 안 돌았어요");
    expect(lastText(facts(), words)).toBe("아직 안 돌았어요 · 첫 회차 오늘 09:00");
  });
});

describe("the bottom of a bot's conversation", () => {
  it("places its own bot's thread questions, calls and ringing stops, the oldest first, and nothing for a quiet stop", () => {
    const asks = bottomAsks([
      facts({ id: "call", thread: { ...thread({ item: 4, question: "세무사 서류 보낼 시간이에요.", choices: ["했어", "30분 뒤에 다시"], at_ms: NOW + 2, call: true }), number: 172 } }),
      facts({ id: "ask", thread: thread({ item: 9, question: "인프런 로그인이 풀렸어요.", choices: ["다시 로그인했어"], at_ms: NOW + 1 }) }),
      facts({ id: "stop", paused: { reason: "unchecked", at_unix_ms: NOW }, outcomes: { last: { at_unix_ms: NOW, outcome: "unchecked", note: "게시판 주소가 열리지 않았어요" } } }),
      facts({ id: "deleted", paused: { reason: "thread_deleted", at_unix_ms: NOW } }),
      facts({ id: "other", thread: { ...thread({ question: "다른 봇", at_ms: NOW }), bot: "hobot" } }),
    ], "creator", t);
    expect(asks.map((ask) => [ask.kind, ask.automation.id])).toEqual([["stop", "stop"], ["ask", "ask"], ["call", "call"]]);
    expect(asks[0]!.question).toBe("세 번 이어서 못 봐서 멈췄어요. 마지막 이유: 게시판 주소가 열리지 않았어요");
  });
});
