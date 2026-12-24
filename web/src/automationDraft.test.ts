import { describe, expect, it } from "vitest";
import { addCall, datePlus, draftAddCall, draftFormOf, draftOf, draftRegistration, editCall, refusalField, refusalKey, shownOwnFolder } from "./automationDraft";
import type { Automation } from "./snapshot";

// PRD automations B4, B5, B7, B26: what the form opens on and what a press
// sends the core, which reads every value; an edit sends only what changed.

function automation(fields: Partial<Automation> = {}): Automation {
  return {
    id: "a1", name: "아침 이슈 정리", task: "새 이슈 정리", schedule: { kind: "weekly", days: ["mon", "wed"], time: "10:00" }, reads_as: { kind: "weekly", days: ["mon", "wed"], time: "10:00" },
    next_run_at_unix_ms: null, agent: { kind: "codex", model: "gpt-5", effort: "high" }, folder: { path: "/home/u/hide/automations/a1", default: true, worktree: false }, running: false, done: false, unseen: 0, records: [], ...fields,
  };
}

describe("the automation form's values", () => {
  it("opens a new automation on the agent last chosen, in its own folder", () => {
    const draft = draftOf(null, { kind: "codex", model: "gpt-5", effort: "high" });
    expect(draft.agent).toEqual({ kind: "codex", profile: "default", model: "gpt-5", effort: "high" });
    expect(addCall({ ...draft, name: " 점검 ", task: "의존성 점검" }, false, true)).toEqual({
      call: "add", name: "점검", task: "의존성 점검", schedule: { kind: "daily", time: "09:00" }, agent: { kind: "codex", model: "gpt-5", effort: "high" }, worktree: false, run_now: true,
    });
  });

  it("sends every N minutes with no time, and opens it again on its minutes", () => {
    const draft = { ...draftOf(null, undefined), name: "n", task: "t" };
    expect(addCall({ ...draft, schedule: { ...draft.schedule, kind: "every_minutes", minutes: 15 } }, false, false)).toMatchObject({ schedule: { kind: "every_minutes", minutes: 15 } });
    const every10 = automation({ schedule: { kind: "every_minutes", minutes: 10 } });
    expect(draftOf(every10, undefined).schedule).toMatchObject({ kind: "every_minutes", minutes: 10 });
    expect(editCall(every10, draftOf(every10, undefined), false)).toBeNull();
  });

  it("asks for a new worktree only in a Git project's folder", () => {
    const draft = { ...draftOf(null, undefined), name: "n", task: "t", folder: "/p", worktree: true };
    expect(addCall(draft, true, false)).toMatchObject({ folder: "/p", worktree: true });
    expect(addCall(draft, false, false)).toMatchObject({ folder: "/p", worktree: false });
  });

  it("names the example the form started from, and none for an empty form", () => {
    const draft = { ...draftOf(null, undefined), name: "n", task: "t" };
    expect(addCall(draft, false, false, "briefing")).toMatchObject({ example: "briefing" });
    expect(addCall(draft, false, false)).not.toHaveProperty("example");
  });

  it("sends an edit with only what changed, and none when nothing did", () => {
    const before = automation();
    const draft = draftOf(before, undefined);
    expect(editCall(before, draft, false)).toBeNull();
    expect(editCall(before, { ...draft, schedule: { ...draft.schedule, days: ["mon"] } }, false)).toEqual({ call: "edit", id: "a1", schedule: { kind: "weekly", days: ["mon"], time: "10:00" } });
    const inProject = automation({ folder: { path: "/p", default: false, worktree: false } });
    expect(editCall(inProject, { ...draftOf(inProject, undefined), folder: null }, false)).toEqual({ call: "edit", id: "a1", folder: null });
  });

  // Round-3 decision 26: the how lives in a bot automation's check method, which its edit window changes beside 할 일.
  it("opens a bot automation on its check method and sends the method only when it moved, none to clear it", () => {
    const bot = automation({ bot: { id: "b1" }, method: { line: "게시판을 봐요", steps: ["미답변 탭을 열어요", "제목을 모아요"], miss: "로그인 화면이면 못 봄" } });
    const opened = draftOf(bot, undefined);
    expect(opened.method).toEqual({ line: "게시판을 봐요", steps: "미답변 탭을 열어요\n제목을 모아요", miss: "로그인 화면이면 못 봄" });
    expect(editCall(bot, opened, false)).toBeNull();
    expect(editCall(bot, { ...opened, method: { ...opened.method, steps: "미답변 탭을 열어요\n\n 새 글도 봐요 " } }, false)).toEqual({ call: "edit", id: "a1", method: { line: "게시판을 봐요", steps: ["미답변 탭을 열어요", "새 글도 봐요"], miss: "로그인 화면이면 못 봄" } });
    expect(editCall(bot, { ...opened, method: { line: " ", steps: "", miss: "" } }, false)).toEqual({ call: "edit", id: "a1", method: null });
    expect(refusalField("automation_method_invalid")).toBe("method");
    // Steps or a 못 봄 rule with no line go to the core, which refuses them under the field, rather than being dropped.
    expect(editCall(bot, { ...opened, method: { line: "", steps: "미답변 탭을 열어요", miss: "" } }, false)).toEqual({ call: "edit", id: "a1", method: { line: "", steps: ["미답변 탭을 열어요"] } });
  });

  it("renames an automation whose worktree folder the form no longer lists without touching its worktree", () => {
    const unlisted = automation({ folder: { path: "/gone", default: false, worktree: true } });
    expect(editCall(unlisted, { ...draftOf(unlisted, undefined), name: "주간 점검" }, false)).toEqual({ call: "edit", id: "a1", name: "주간 점검" });
  });

  it("puts each refusal under the field it names and words an unknown one as not now", () => {
    expect(refusalField("schedule_too_often")).toBe("schedule");
    expect(refusalField("automation_name_taken")).toBe("name");
    expect(refusalField("automation_worktree_needs_git")).toBe("folder");
    expect(refusalField("automations_unavailable")).toBe("form");
    expect(refusalKey("schedule_too_often")).toBe("automationScreen.refusal.schedule_too_often");
    expect(refusalKey("socket_closed")).toBe("automationScreen.refusal.other");
  });

  it("shows the own folder the core names under the home as ~ on every system, and any other path whole", () => {
    expect(shownOwnFolder("/Users/u/hide/automations", "/Users/u/hide/automations/아침-이슈-정리-…")).toBe("~/hide/automations/아침-이슈-정리-…");
    expect(shownOwnFolder("C:/Users/u/hide/automations", "C:/Users/u/hide/automations/…")).toBe("~/hide/automations/…");
    expect(shownOwnFolder("/Users/u/hide/automations", "/elsewhere/x-…")).toBe("/elsewhere/x-…");
    expect(shownOwnFolder(undefined, "/Users/u/hide/automations/x-…")).toBe("/Users/u/hide/automations/x-…");
  });
});

// mission-104 S-2, S-3: the form sends a once time as its date and time only,
// the quick picks count calendar days, and an edit with a new date is the
// one change a done once automation needs to run again.
// Round-3 decision 26 (review round 1, 4b): a draft's window registers it with what the window says, its check method
// cleared there meaning none, not the card's own.
describe("a draft registered from its window", () => {
  const card = { name: "새 글 정리", task: "새 글을 찾아 알려 줘요", bot: { id: "b1" }, method: { line: "게시판을 봐요", miss: "로그인 화면이면 못 봄" } };
  const values = { card, schedule: { kind: "daily" as const, time: "09:00" }, notify: "found" as const, until: null };
  const origin = { thread: 5, item: 41, draft: 0 };
  it("keeps the card's method as the window shows it, and sends none once it is cleared", () => {
    const opened = draftFormOf(values, undefined);
    expect(draftAddCall(draftRegistration(values, opened, false), origin).method).toEqual({ line: "게시판을 봐요", miss: "로그인 화면이면 못 봄" });
    const cleared = { ...opened, method: { line: "", steps: "", miss: "" } };
    expect(draftAddCall(draftRegistration(values, cleared, false), origin).method).toBeNull();
  });
});

describe("a once automation in the form", () => {
  it("sends its date and time, and opens a done one on them with an edit only when the date moved", () => {
    const draft = { ...draftOf(null, undefined), name: "n", task: "t" };
    expect(addCall({ ...draft, schedule: { ...draft.schedule, kind: "once", date: "2026-12-02", time: "09:00" } }, false, false)).toMatchObject({ schedule: { kind: "once", date: "2026-12-02", time: "09:00" } });
    const done = automation({ schedule: { kind: "once", date: "2026-11-20", time: "09:00" }, done: true });
    const opened = draftOf(done, undefined);
    expect(opened.schedule).toMatchObject({ kind: "once", date: "2026-11-20", time: "09:00" });
    expect(editCall(done, opened, false)).toBeNull();
    expect(editCall(done, { ...opened, schedule: { ...opened.schedule, date: "2026-12-01" } }, false)).toEqual({ call: "edit", id: "a1", schedule: { kind: "once", date: "2026-12-01", time: "09:00" } });
  });

  it("counts the quick picks by the calendar, across a month's and a year's end", () => {
    expect(datePlus("2026-11-28", 7)).toBe("2026-12-05");
    expect(datePlus("2026-12-31", 1)).toBe("2027-01-01");
    expect(datePlus("2028-02-28", 1)).toBe("2028-02-29");
  });

  it("puts the core's refusals of a once time under the schedule", () => {
    for (const code of ["schedule_once_past", "schedule_once_too_far", "schedule_date_invalid"]) {
      expect(refusalField(code)).toBe("schedule");
      expect(refusalKey(code)).toBe(`automationScreen.refusal.${code}`);
    }
  });
});
