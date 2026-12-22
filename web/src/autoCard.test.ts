import { describe, expect, it } from "vitest";
import { autoGroup, autoGroups, autoKind, automationOfThread, autoMark, bottomAsks, drawnItem, endText, lastText, newestCards, replyCards, rowLine, rowNext, rowWhen, runShow, threadAuto, upcomingAutomations, whenLine, type AutoFacts, type Words } from "./autoCard";
import type { DeskItem } from "./snapshot";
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

  it("puts a stop the operator made, or the thread they deleted, quiet and dimmed in 꺼짐, whether it ran or not (decision 22)", () => {
    const deleted = facts({ thread: thread(), paused: { reason: "thread_deleted", at_unix_ms: NOW } });
    expect([autoGroup(deleted), autoMark(deleted)]).toEqual(["off", "off"]);
    const neverRan = facts({ paused: { reason: "operator", at_unix_ms: NOW } });
    expect(autoGroup(neverRan), "one off that never ran is off, not planned (operator 2026-12-20)").toBe("off");
    expect(rowLine(neverRan, words).text).toBe("아직 안 돌았어요");
  });

  it("says a found last run green unless it only collects, which stays watched (S8)", () => {
    const found = { thread: thread(), outcomes: { last: { at_unix_ms: NOW, outcome: "found" as const } } };
    expect([autoGroup(facts(found)), autoMark(facts(found))]).toEqual(["say", "read"]);
    expect(autoGroup(facts({ ...found, notify: "collect" }))).toBe("on");
  });

  it("words one that collects as kept in its thread, not told (S8)", () => {
    const collect = { thread: thread(), notify: "collect" as const };
    expect(rowLine(facts({ ...collect, outcomes: { last: { at_unix_ms: NOW, outcome: "found", note: "실패 2번" } } }), words).text).toBe("모아 둠 · 실패 2번 · 오늘 00:00");
    expect(rowLine(facts({ ...collect, outcomes: { last: { at_unix_ms: NOW, outcome: "nothing" }, quiet: 1, found_at_unix_ms: NOW } }), words).text).toBe("조용히 1번 · 마지막으로 모아 둔 때 오늘 00:00");
    expect(rowLine(facts({ thread: thread(), outcomes: { last: { at_unix_ms: NOW, outcome: "nothing" }, quiet: 1, found_at_unix_ms: NOW } }), words).text).toBe("조용히 1번 · 마지막으로 찾은 때 오늘 00:00");
  });

  it("keeps a once time, one not run yet and one that ran on, and ends one whose day passed or whose once run is over", () => {
    expect(autoGroup(facts({ schedule: { kind: "once", date: "2026-12-24", time: "09:00" } }))).toBe("on");
    expect(autoGroup(facts())).toBe("on");
    expect(autoGroup(facts({ thread: thread(), outcomes: { last: { at_unix_ms: NOW, outcome: "nothing" }, quiet: 2 } }))).toBe("on");
    expect(autoGroup(facts({ ended_at_unix_ms: NOW }))).toBe("ended");
    expect(autoGroup(facts({ schedule: { kind: "once", date: "2026-12-18", time: "09:00" }, next_run_at_unix_ms: null, done: true }))).toBe("ended");
    // A once call that calls now, or is called again later, has not ended (S7).
    const calling = facts({ schedule: { kind: "once", date: "2026-12-18", time: "09:00" }, next_run_at_unix_ms: null, notify: "call", thread: thread({ item: 3, question: "서류", at_ms: NOW, call: true }) });
    expect([autoGroup(calling), autoMark(calling)]).toEqual(["say", "ask"]);
    expect(autoGroup(facts({ schedule: { kind: "once", date: "2026-12-18", time: "09:00" }, next_run_at_unix_ms: null, again_at_unix_ms: NOW + 1 }))).not.toBe("ended");
  });
});

// Operator 2026-12-20, option A (Doop page C0recfoH_I): 켜짐 stands the soonest first, 개요 lists the next three that run on
// their own, and a row's right end says when it runs next, within the hour as minutes from now.
describe("when it runs next", () => {
  const at = (id: string, next: number | null, extra: Partial<AutoFacts> = {}) => facts({ id, next_run_at_unix_ms: next, ...extra });

  it("orders 켜짐 by the next time, a wait with none last, and lists the next three that run on their own", () => {
    const wait = { kind: "wait", target: { pr: 4139 } } as AutoFacts["schedule"];
    const list = [at("later", NOW + 5 * 3_600_000), at("wait", null, { schedule: wait, reads_as: wait }), at("soon", NOW + 60_000), at("off", NOW + 1, { paused: { reason: "operator", at_unix_ms: NOW } }), at("again", NOW + 9 * 3_600_000, { again_at_unix_ms: NOW + 120_000 })];
    expect(autoGroups(list).on.map((one) => one.id)).toEqual(["soon", "again", "later", "wait"]);
    expect(upcomingAutomations([...list, at("last", NOW + 6 * 3_600_000)], 3).map((one) => one.id)).toEqual(["soon", "again", "later"]);
  });

  it("says minutes from now within the hour, the day and time past it, and nothing while off", () => {
    expect(rowNext(at("a", NOW + 23 * 60_000), words)).toBe("23분 뒤 · 00:23");
    expect(rowNext(at("a", NOW + 9 * 3_600_000), words)).toBe("오늘 09:00");
    expect(rowNext(at("a", NOW + 33 * 3_600_000), words)).toBe("내일 09:00");
    expect(rowNext(at("a", NOW + 60_000, { paused: { reason: "operator", at_unix_ms: NOW } }), words)).toBeNull();
    expect(rowNext(at("a", NOW + 60_000, { running: true }), words)).toBe("도는 중");
  });
});

describe("the card's lines", () => {
  it("words 언제까지 as 끌 때까지, a day, the bot's condition as an if, or one run (decision 25)", () => {
    expect(endText(facts(), t, "ko")).toBe("끌 때까지");
    expect(endText(facts({ until: { date: "2026-12-31" } }), t, "ko")).toBe("12-31까지");
    expect(endText(facts({ until: { done: "#4139가 머지되면" } }), t, "ko")).toBe("#4139가 머지되면");
    expect(endText(facts({ until: { done: "모든 질문이 답변완료 상태" } }), t, "ko")).toBe("모든 질문이 답변완료 상태면");
    expect(endText(facts({ until: { done: "#4139 머지됨" } }), t, "ko")).toBe("#4139 머지됨이면");
    expect(endText(facts({ until: { done: "#4139 merged" } }), t, "ko")).toBe("#4139 merged면");
    expect(endText(facts({ schedule: { kind: "once", date: "2026-12-20", time: "09:00" }, notify: "call" }), t, "ko")).toBe("한 번 울리면 끝");
  });

  it("says the call standing now, the time a call comes again, the last report, or that it has not run", () => {
    expect(lastText(facts({ thread: thread({ question: "서류", at_ms: NOW, call: true }) }), words)).toBe("지금 울리는 중");
    expect(lastText(facts({ again_at_unix_ms: NOW + 30 * 60_000 }), words)).toBe("오늘 00:30에 다시 울려요");
    expect(lastText(facts({ outcomes: { last: { at_unix_ms: NOW, outcome: "found", note: "게시판 열림 · 미답변 3개" } } }), words)).toBe("게시판 열림 · 미답변 3개 · 오늘 00:00");
    expect(lastText(facts({ records: [{ kind: "run" }] }), words), "one made before reports (S20)").toBe("업데이트 뒤 아직 안 돌았어요");
    expect(lastText(facts(), words)).toBe("아직 안 돌았어요 · 첫 회차 오늘 09:00");
    // Its first run since one thread per automation goes now: not one from before the update (seen on the candidate).
    expect(lastText(facts({ running: true, thread: thread(), records: [{ kind: "run" }] }), words)).toBe("도는 중");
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

  it("asks a thread's one question once when several automations wake it, under the one whose run started last", () => {
    const asking = thread({ question: "이슈로 남길까요?", at_ms: NOW });
    const ran = (id: string, started_at_unix_ms: number) => facts({ id, thread: asking, records: [{ kind: "skipped" }, { kind: "run", started_at_unix_ms }] });
    const asks = bottomAsks([facts({ id: "never", thread: asking }), ran("earlier", NOW - 2), ran("later", NOW - 1), facts({ id: "waits", thread: asking })], "creator", t);
    expect(asks.map((ask) => ask.automation.id)).toEqual(["later"]);
  });
});

describe("an automation's one thread", () => {
  const DAY = 86_400_000;
  const run = (id: number, at: number, number: number, outcome?: "found" | "nothing" | "unchecked" | "done", note?: string): DeskItem =>
    ({ kind: "user", id, text: "질문 확인", at_ms: at, mentions: [], attachments: [], author: { kind: "automation", id: "a1", name: "인프런", day: "", run: { number, ...(outcome ? { outcome } : {}), ...(note ? { note } : {}) } } }) as DeskItem;
  const reply = (id: number, at: number): DeskItem => ({ kind: "reply", id, agent: "claude", text: "답", at_ms: at, state: "done", thought_ms: null, mentions: [], missions: [] }) as DeskItem;
  const sameDay = (a: number, b: number) => Math.floor(a / DAY) === Math.floor(b / DAY);

  it("shows each run as its day, folds quiet runs next to each other into one line, and says a miss, an end and an unreported run (S5, S13)", () => {
    const items = [
      run(1, 0, 1, "found"), reply(2, 60_000),
      run(3, DAY, 2, "nothing", "없음"), reply(4, DAY + 60_000),
      run(5, 2 * DAY, 3, "nothing", "답 안 한 질문 없음"), reply(6, 2 * DAY + 60_000),
      run(7, 3 * DAY, 4, "unchecked", "로그인 화면"), reply(8, 3 * DAY + 60_000),
      run(9, 4 * DAY, 5), reply(10, 4 * DAY + 60_000),
      run(11, 5 * DAY, 6, "done", "머지됨"), reply(12, 5 * DAY + 60_000),
    ];
    const show = runShow(items, sameDay);
    expect([...show.hidden].sort((a, b) => a - b)).toEqual([4, 5, 6]);
    expect(show.heads.get(1)).toEqual({ kind: "day", at: 0, first: true });
    expect(show.heads.get(3)).toEqual({ kind: "quiet", runs: [{ at: DAY, note: "없음" }, { at: 2 * DAY, note: "답 안 한 질문 없음" }] });
    expect([...show.foots]).toEqual([[8, { kind: "miss", note: "로그인 화면" }], [10, { kind: "unreported", note: null }], [12, { kind: "done", note: "머지됨" }]]);
  });

  // Review round 1 (3): a run pressed elsewhere opens where the thread draws it, though its own message is hidden.
  it("finds the drawn item for a hidden run message: its reply, else the fold line before it", () => {
    const items = [{ id: 1 }, { id: 2 }, { id: 3 }, { id: 4 }] as DeskItem[];
    expect(drawnItem(items, new Set([3]), 3)).toBe(4);
    expect(drawnItem(items, new Set([3, 4]), 3)).toBe(2);
    expect(drawnItem(items, new Set(), 3)).toBe(3);
  });

  it("leaves a thread with no run marks as it is", () => {
    expect(runShow([reply(1, 0)], sameDay).hidden.size).toBe(0);
  });

  it("reads a thread as repeating for a repeating automation, and as one time with the soonest next time for follow-ups (S15, S17)", () => {
    const at = (thread: number, extra: Partial<AutoFacts>) => facts({ thread: { number: thread, bot: "creator", state: "done" }, ...extra });
    const once = (date: string) => ({ kind: "once", date, time: "19:00" }) as AutoFacts["schedule"];
    expect(threadAuto(170, [at(170, {})])).toEqual({ kind: "repeat", next: NOW + 9 * 3_600_000 });
    expect(threadAuto(131, [at(131, { schedule: once("2026-12-19"), next_run_at_unix_ms: NOW + 5 }), at(131, { schedule: once("2026-12-20"), next_run_at_unix_ms: NOW + 1 })])).toEqual({ kind: "clock", next: NOW + 1 });
    expect(threadAuto(9, [at(170, {})])).toBeNull();
    // A call put off rings next at its new time, in the thread's mark and on its row alike (S7).
    const later = at(132, { schedule: once("2026-12-19"), notify: "call", next_run_at_unix_ms: null, thread: { number: 132, bot: "creator", state: "done" }, again_at_unix_ms: NOW + 30 * 60_000 });
    expect(threadAuto(132, [later])).toEqual({ kind: "clock", next: NOW + 30 * 60_000 });
    expect(rowWhen(later, words)).toBe("오늘 00:30");
    expect(whenLine(later, words)).toBe("오늘 00:30에 다시 울려요");
  });

  // #4177 (waits): a wait reads as its condition, with no next time; once it is one time and ends with its run, each time it repeats; the
  // card's 마지막 확인 names when it last woke the thread, unless a report came after.
  it("words a wait's 언제, its mark, its end and when it last woke", () => {
    const wait = (repeat: boolean, extra: Partial<AutoFacts> = {}) => {
      const schedule = { kind: "wait", target: { pr: 4139 }, ...(repeat ? { repeat } : {}) } as AutoFacts["schedule"];
      return facts({ schedule, reads_as: schedule, next_run_at_unix_ms: null, ...extra });
    };
    expect(whenLine(wait(false), words)).toBe("#4139 머지되면 · 한 번");
    expect(whenLine(wait(true, { running: true }), words)).toBe("#4139 머지되면 · 매번 · 도는 중");
    expect([autoKind(wait(false)), autoKind(wait(true))]).toEqual(["clock", "repeat"]);
    expect(endText(wait(false), t, "ko")).toBe("한 번 하면 끝");
    expect(endText(wait(true), t, "ko")).toBe("끌 때까지");
    expect(lastText(wait(true, { woke: { at_unix_ms: NOW - 3_600_000, outcome: "met" } }), words)).toBe("어제 23:00에 깨웠어요");
  });
});

// round-3 decisions 18, 23 (screen c3): an automation from a Mac before stage 3 has none of the new fields, and a reply none
// of the drafts; the room then draws what it drew before: a row, no card under the reply, nothing at the foot.
describe("an older Mac's automations", () => {
  const older = { id: "old", name: "새 댓글 확인", schedule: { kind: "daily", time: "14:00" }, next_run_at_unix_ms: NOW + 3_600_000, running: false, records: [{ kind: "run" }] } as AutoFacts;

  it("reads as a watched row since the update, with no card, no question and no thread mark", () => {
    expect([autoGroup(older), autoMark(older)]).toEqual(["on", "rest"]);
    expect(lastText(older, words)).toBe("업데이트 뒤 아직 안 돌았어요");
    expect(endText(older, t, "ko")).toBe("끌 때까지");
    expect(replyCards({ id: 2 }, [older], 1, new Map())).toEqual([]);
    expect(bottomAsks([older], "creator", t)).toEqual([]);
    expect(threadAuto(128, [older])).toBeNull();
  });

  it("finds the automation whose one thread a thread is, none for another", () => {
    const own = { ...older, id: "own", thread: { number: 170, bot: "creator", state: "done" as const } };
    expect(automationOfThread(170, [older, own])?.id).toBe("own");
    expect(automationOfThread(171, [older, own])).toBeNull();
  });

  it("pairs a draft with the automation registered from it, and an outright one with its reply", () => {
    const card = { name: "인프런 질문 확인", task: "질문 찾기", bot: { id: "creator" } };
    const made = { ...older, id: "made", origin: { thread: 1, item: 2, draft: 0 } };
    const outright = { ...older, id: "outright", origin: { thread: 1, item: 2 } };
    expect(replyCards({ id: 2, automation_drafts: [card, card] }, [made, outright], 1, new Map()).map((one) => [one.draft, one.automation?.id ?? null])).toEqual([[0, "made"], [1, null], [null, "outright"]]);
  });

  // 정한 것 3 (S3): a change the operator asked for in words gives a new card under the bot's answer, whose turn changed the
  // automation; the older card of the same automation folds to `바뀜 · 새 카드 아래`. A reply that only names it changes nothing.
  it("stands a changed automation's card under the reply whose turn changed it, the older card of it folded", () => {
    const made = { ...older, id: "made", origin: { thread: 1, item: 2 } };
    const other = { ...older, id: "other" };
    const reply = (id: number, extra: object = {}) => ({ kind: "reply", id, agent: "claude", text: "", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], ...extra }) as DeskItem;
    const items = [reply(2), { kind: "user", id: 3, text: "미답변 말고 안 본 것도", at_ms: 0 } as DeskItem, reply(4, { changed_automations: ["made", "gone"] }), reply(5, { automations: [{ id: "made", name: "인프런 질문 확인" }] })];
    const newest = newestCards(items, [made, other], 1);
    expect([...newest]).toEqual([["made", 4]]);
    expect(replyCards(items[0] as never, [made, other], 1, newest).map((one) => [one.automation?.id, one.changed])).toEqual([["made", true]]);
    expect(replyCards(items[2] as never, [made, other], 1, newest).map((one) => [one.automation?.id, one.changed])).toEqual([["made", false]]);
    expect(replyCards(items[3] as never, [made, other], 1, newest), "a mention alone is its chip").toEqual([]);
    // The reply that made it and changed it in the same turn holds its card once.
    const both = reply(2, { changed_automations: ["made"] });
    expect(replyCards(both as never, [made], 1, new Map()).map((one) => one.automation?.id)).toEqual(["made"]);
  });
});
