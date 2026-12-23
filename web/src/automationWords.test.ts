import { describe, expect, it } from "vitest";
import { createInterfaceI18n } from "./i18n/instance";
import { lastResult, lineTime, lookText, nextRunText, onceText, untilText, recentSpendText, recordText, runText, scheduleText, scheduleWithDate, spendText, threadRunText, whenText } from "./automationWords";
import type { Automation, AutomationRecord, AutomationRun, DeskThreadState } from "./snapshot";

// PRD automations B3, B6, B20, B22: what the table, the detail and the phone
// say for a schedule, a next time and a record, read in the zone the core
// reads its schedules in, not the page's.

const ko = (await createInterfaceI18n("ko")).t;
const en = (await createInterfaceI18n("en")).t;
const SEOUL = "Asia/Seoul";
/** Thursday 2026-11-19 23:30 in Seoul, 14:30 UTC. */
const NOW = Date.UTC(2026, 10, 19, 14, 30);

const run = (fields: Partial<Extract<AutomationRecord, { kind: "run" }>>): AutomationRecord => ({
  kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: NOW - 12 * 60_000, state: "succeeded", attempt: 1, opened: false, resumable: true, conversation_missing: false, seen: false, ...fields,
});

function automation(fields: Partial<Automation>): Automation {
  return {
    id: "a1", name: "아침 이슈 정리", task: "새 이슈 정리", schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" },
    next_run_at_unix_ms: null, agent: { kind: "claude" }, folder: { path: "/home/u/hide/automations/a", default: true, worktree: false }, running: false, done: false, unseen: 0, records: [], ...fields,
  };
}

describe("an automation's words", () => {
  // mission-169: a bot automation's wait reads as its condition and whether it wakes again.
  it("reads a wait as its condition, once or each time", () => {
    expect(scheduleText({ kind: "wait", target: { pr: 4139 } }, "ko", ko)).toBe("#4139 머지되면 · 한 번");
    expect(scheduleText({ kind: "wait", target: { ci: 4139 }, repeat: true }, "en", en)).toMatch(/#4139.* · each time$/);
    expect(scheduleText({ kind: "wait", target: { node: { mission: "mission-170", node: "core" } } }, "ko", ko)).toContain("mission-170");
  });

  it("reads each schedule choice, the days in the week's order and the minutes and hours by count", () => {
    expect(scheduleText({ kind: "weekdays", time: "09:00" }, "ko", ko)).toBe("평일 09:00");
    expect(scheduleText({ kind: "weekly", days: ["wed", "mon"], time: "10:00" }, "ko", ko)).toBe("매주 월·수 10:00");
    expect(scheduleText({ kind: "every_minutes", minutes: 15 }, "ko", ko)).toBe("15분마다");
    expect(scheduleText({ kind: "every_minutes", minutes: 5 }, "en", en)).toBe("Every 5 minutes");
    expect(scheduleText({ kind: "every_hours", hours: 1, time: "00:30" }, "en", en)).toBe("Every hour at :30");
    expect(scheduleText({ kind: "every_hours", hours: 3, time: "09:00" }, "en", en)).toBe("Every 3 hours · from 09:00");
    expect(scheduleText({ kind: "cron", expr: "0 9 1 * *" }, "ko", ko)).toBe("cron 0 9 1 * *");
  });

  it("names the day in the schedules' zone, where 00:30 the next morning is already tomorrow", () => {
    // 15:30 UTC is 00:30 on Friday in Seoul, the same UTC day as now.
    expect(whenText(Date.UTC(2026, 10, 19, 15, 30), NOW, SEOUL, "ko", ko)).toBe("내일 00:30");
    expect(whenText(Date.UTC(2026, 10, 19, 14, 0), NOW, SEOUL, "ko", ko)).toBe("오늘 23:00");
    expect(whenText(Date.UTC(2026, 10, 21, 0, 0), NOW, SEOUL, "ko", ko)).toBe("토 11-21 09:00");
  });

  it("says a run going and a pause before any next time", () => {
    const next = Date.UTC(2026, 10, 20, 0, 0);
    expect(nextRunText(automation({ next_run_at_unix_ms: next }), NOW, SEOUL, "ko", ko)).toBe("내일 09:00");
    expect(nextRunText(automation({ next_run_at_unix_ms: next, running: true }), NOW, SEOUL, "ko", ko)).toBe("도는 중");
    expect(nextRunText(automation({ paused: { reason: "operator", at_unix_ms: NOW } }), NOW, SEOUL, "ko", ko)).toBe("멈춤");
  });

  it("words a run by how it ended: its length, its tries, or the reason a person fixes", () => {
    expect(recordText(run({ ended_at_unix_ms: NOW }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "ok", text: "12분" });
    expect(recordText(run({ state: "failed", attempt: 3, reason: "agent_exited", ended_at_unix_ms: NOW }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "failed", text: "실패 · 3번 시도" });
    expect(recordText(run({ state: "failed", reason: "automation_login_expired", ended_at_unix_ms: NOW }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "failed", text: "로그인 만료" });
    expect(recordText(run({ state: "running", attempt: 2 }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "running", text: "2번째 시도" });
    expect(recordText(run({ state: "stopped", reason: "stopped_by_person", ended_at_unix_ms: NOW }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "stopped", text: "멈춤 · 사람이 끝냄" });
    expect(recordText(run({ state: "stopped", reason: "automation_machine_changed", ended_at_unix_ms: NOW }), NOW, SEOUL, "ko", ko)).toEqual({ tone: "stopped", text: "멈춤 · 기계 바뀜" });
    expect(recordText({ kind: "skipped", at_unix_ms: NOW, last_unix_ms: NOW, count: 1, reason: { kind: "previous_running" } }, NOW, SEOUL, "ko", ko)).toEqual({ tone: "skipped", text: "건너뜀 · 이전 회차 진행 중" });
  });

  it("words what a run spent in tokens alone, whatever its price", () => {
    expect(spendText({ tokens: 12_340, micro_usd: 420_000, unpriced: false }, "ko", ko)).toBe("토큰 12.3K");
    expect(spendText({ tokens: 900, micro_usd: 90_000, unpriced: true }, "en", en)).toBe("900 tokens");
    expect(recentSpendText({ tokens: 1_500_000, micro_usd: 2_100_000, unpriced: false, runs: 5 }, "ko", ko)).toBe("최근 5회 · 토큰 1.5M");
  });

  it("folds the times skipped one after another into one line that says how many and when", () => {
    // 05:00-09:55 UTC is 14:00-18:55 on the same day in Seoul; 14:30 UTC is 23:30 the day before 01:10.
    const today: AutomationRecord = { kind: "skipped", at_unix_ms: Date.UTC(2026, 10, 19, 5, 0), last_unix_ms: Date.UTC(2026, 10, 19, 9, 55), count: 12, reason: { kind: "previous_running" } };
    expect(recordText(today, NOW, SEOUL, "ko", ko)).toEqual({ tone: "skipped", text: "건너뜀 · 이전 회차 진행 중 · 12번 · 오늘 14:00–18:55" });
    const overnight: AutomationRecord = { ...today, at_unix_ms: Date.UTC(2026, 10, 18, 14, 30), last_unix_ms: Date.UTC(2026, 10, 18, 16, 10), count: 2, reason: { kind: "usage_limit", agent: "claude" } };
    expect(recordText(overnight, NOW, SEOUL, "en", en).text).toBe("Skipped · Claude Code usage limit · 2 times · Yesterday 23:30 ~ Today 01:10");
  });

  it("folds the times missed while Hide was off into one line", () => {
    const missed: AutomationRecord = { kind: "missed", first_unix_ms: Date.UTC(2026, 10, 18, 1, 0), last_unix_ms: Date.UTC(2026, 10, 18, 23, 0), count: 24, reason: "core_off" };
    expect(recordText(missed, NOW, SEOUL, "ko", ko).text).toBe("어제 10:00 ~ 오늘 08:00 · 놓침 24회 · Hide가 꺼져 있었음");
  });

  it("says one time missed at its own time, never as a range from that time to itself", () => {
    // Friday 2026-11-20 09:00 in Seoul, the one time the computer slept through (Doop 16).
    const once: AutomationRecord = { kind: "missed", first_unix_ms: Date.UTC(2026, 10, 20, 0, 0), last_unix_ms: Date.UTC(2026, 10, 20, 0, 0), count: 1, reason: "asleep" };
    const later = Date.UTC(2026, 10, 22, 3, 0);
    expect(recordText(once, later, SEOUL, "ko", ko)).toEqual({ tone: "skipped", text: "놓침 · 컴퓨터가 잠들어 있었음" });
    expect(recordText(once, later, SEOUL, "en", en).text).not.toContain("~");
    expect(whenText(lineTime(once)!, later, SEOUL, "ko", ko)).toBe("금 11-20 09:00");
    // Several times keep their span in the words and no time of their own.
    expect(lineTime({ ...once, count: 2, last_unix_ms: Date.UTC(2026, 10, 20, 1, 0) })).toBeNull();
  });

  it("takes the newest finished run or skipped time as the last result, never the run going", () => {
    const going = run({ number: 3, state: "running" });
    const done = run({ number: 2, ended_at_unix_ms: NOW });
    expect(lastResult(automation({ records: [going, done] }))).toBe(done);
    expect(lastResult(automation({ records: [going] }))).toBeNull();
  });
});

// mission-104 S-1, S-3, S-4: a once automation reads as its date with the
// weekday, how far off it is, and, once its run ended, what that run left.
describe("a once automation's words", () => {
  const once = (date: string, time: string) => ({ kind: "once" as const, date, time });
  /** `date time` in Seoul as an instant. */
  const seoul = (date: string, time: string) => Date.parse(`${date}T${time}:00+09:00`);

  it("reads its date with the weekday of that date, in each language's order", () => {
    expect(onceText(once("2026-12-02", "09:00"), "ko", ko)).toBe("12-02(수) 09:00");
    expect(onceText(once("2026-12-02", "09:00"), "en", en)).toBe("Wed 12-02 09:00");
    expect(scheduleWithDate(once("2026-12-02", "09:00"), "ko", ko)).toBe("12-02(수) 09:00 · 한 번");
    expect(scheduleText(once("2026-12-02", "09:00"), "ko", ko)).toBe("한 번");
  });

  it("counts calendar days a day or more ahead, and the clock closer than that", () => {
    // Now is Thursday 23:30 in Seoul: a week ahead at 09:00 is 7 days off, though 6 days 9.5 hours by the clock.
    expect(untilText(once("2026-11-26", "09:00"), seoul("2026-11-26", "09:00"), NOW, SEOUL, "ko", ko)).toBe("7일 뒤");
    // The next morning's 00:30 is tomorrow by the calendar and an hour by the clock.
    expect(untilText(once("2026-11-20", "00:30"), seoul("2026-11-20", "00:30"), NOW, SEOUL, "ko", ko)).toBe("1시간 뒤");
    expect(untilText(once("2026-11-20", "23:30"), seoul("2026-11-20", "23:30"), NOW, SEOUL, "ko", ko)).toBe("1일 뒤");
    expect(untilText(once("2026-11-19", "23:30"), NOW + 30_000, NOW, SEOUL, "ko", ko)).toBe("곧");
    // A repeating schedule counts by the clock however far off: 1 day 18 hours floors to 1 day.
    expect(untilText({ kind: "daily", time: "17:30" }, NOW + 42 * 3_600_000, NOW, SEOUL, "ko", ko)).toBe("1일 뒤");
  });

  it("reads a done once automation as done, and its run as it ended", () => {
    expect(nextRunText({ ...automation({ schedule: once("2026-11-19", "09:00"), done: true }) }, NOW, SEOUL, "ko", ko)).toBe("끝남");
    const ended = { state: "succeeded" as const, attempt: 1, started_at_unix_ms: NOW, ended_at_unix_ms: NOW + 4 * 60_000 };
    expect(lookText(ended, "ko", ko)).toEqual({ tone: "ok", text: "끝남 · 4분" });
    expect(lookText({ ...ended, state: "failed", reason: "automation_login_expired" }, "ko", ko)).toEqual({ tone: "failed", text: "실패 · 로그인 만료" });
  });
});

// The operator's 자동화 ⇄ 스레드 mockup (9b): a bot run's line opens its thread at the run's own message.
describe("a bot run's thread", () => {
  it("names the run's message in its thread, and none for a run from before one thread per automation", () => {
    expect(threadRunText({ number: 170, bot: "creator", state: "done", item: 41 }, ko)).toMatchObject({ thread: 170, bot: "creator", item: 41 });
    expect(threadRunText({ number: 128, bot: "creator", state: "done" }, ko)).not.toHaveProperty("item");
  });

  it("reads each run as it ended itself, whatever the thread they share does now", () => {
    const read = (state: AutomationRun["state"], now: DeskThreadState | null, item?: number) => {
      const { tone, text } = runText({ state, attempt: 1, started_at_unix_ms: NOW, ended_at_unix_ms: NOW, thread: { number: 170, bot: "creator", state: now, ...(item === undefined ? {} : { item }) } }, "ko", ko);
      return [tone, text];
    };
    expect(read("failed", "done", 41)).toEqual(["failed", "#170 · 실패"]);
    expect(read("stopped", "done", 41)).toEqual(["stopped", "멈춤 · 사람이 끝냄"]);
    expect(read("succeeded", "stopped", 41)).toEqual(["ok", "#170 · 끝남"]);
    expect(read("succeeded", "asking", 41)).toEqual(["ok", "#170 · 끝남"]);
    // A call put off leaves its thread at rest while its run still goes.
    expect(read("running", "done", 41)).toEqual(["running", "#170 · 진행 중"]);
    expect(read("running", "asking", 41)).toEqual(["asking", "#170 · 확인 기다림"]);
    expect(read("failed", null, 41)).toEqual(["skipped", "#170 · 남아 있지 않음"]);
    // A run from before one thread per automation had its thread to itself, and ended once its message was posted.
    expect(read("succeeded", "working")).toEqual(["running", "#170 · 진행 중"]);
  });
});
