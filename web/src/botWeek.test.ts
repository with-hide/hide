import { describe, expect, it } from "vitest";
import { automationRuns, botWeekRead, workedWeek } from "./botWeek";
import type { BotWeek } from "./generated/hided-ws";
import type { Automation } from "./snapshot";

// mission-134 decision 14 (docs/ui-behavior/projects.md B23): a bot's week reads as a project's cost does.
const week = (bot: string, sessions: number): BotWeek => ({
  bot, micro_usd: sessions * 1_000, tokens: 10, days: [], models: [], projects: [], costly: [], threads: 1, replies: 0, sessions, worked_ms: 0,
  missions: 0, missions_ended: 0, unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false,
});

describe("a bot's week as the window reads it", () => {
  it("is pending before the core's first reading, failed while none succeeded, and keeps the last week after a failure", () => {
    expect(botWeekRead(undefined, "b1")).toEqual({ state: "pending" });
    expect(botWeekRead({ projects_failed: false }, "b1")).toEqual({ state: "pending" });
    expect(botWeekRead({ projects_failed: true }, "b1")).toEqual({ state: "failed" });
    const kept = week("b1", 2);
    expect(botWeekRead({ bots: [kept], projects_failed: true }, "b1")).toEqual({ state: "ready", week: kept, failed: true });
    expect(botWeekRead({ bots: [kept] }, "b2")).toEqual({ state: "ready", week: null, failed: false });
  });

  it("counts as worked only a week where one of the bot's sessions made a call", () => {
    expect(workedWeek({ state: "ready", week: week("b1", 0), failed: false })).toBeNull();
    expect(workedWeek({ state: "ready", week: null, failed: false })).toBeNull();
    expect(workedWeek({ state: "pending" })).toBeNull();
    expect(workedWeek({ state: "ready", week: week("b1", 3), failed: false })?.sessions).toBe(3);
  });
});

describe("a bot's automation runs of the week", () => {
  it("counts the runs started in the seven days and the failed among them, leaving older runs and other records out", () => {
    const now = Date.UTC(2026, 11, 5);
    const day = 24 * 60 * 60 * 1000;
    const run = (ago: number, state: string) => ({ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: now - ago * day, state, attempt: 1, opened: false, resumable: false, conversation_missing: false, seen: true });
    const automation = (records: unknown[]) => ({ id: "a", records }) as unknown as Automation;
    const runs = automationRuns([automation([run(0.5, "succeeded"), run(3, "failed"), run(8, "failed")]), automation([run(6.9, "succeeded"), { kind: "missed", first_unix_ms: now, last_unix_ms: now, count: 2, reason: "core_off" }])], now);
    expect(runs).toEqual({ runs: 3, failed: 1 });
  });
});
