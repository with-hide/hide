import { describe, expect, it } from "vitest";
import { automationRuns, botWeekRead, workedWeek } from "./botWeek";
import type { BotWeek } from "./generated/hided-ws";
import type { Automation } from "./snapshot";

// mission-134 decision 14 (docs/ui-behavior/projects.md B23): a bot's week reads as a project's cost does.
const week = (bot: string, sessions: number): BotWeek => ({
  bot, micro_usd: sessions * 1_000, tokens: 10, days: [], models: [], models_more: 0, projects: [], projects_more: 0, costly: [], threads: 1, replies: 0, sessions, worked_ms: 0,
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
  const now = Date.UTC(2026, 11, 5);
  const day = 24 * 60 * 60 * 1000;
  const run = (number: number, ago: number, state = "succeeded") => ({ kind: "run", number, trigger: "scheduled", started_at_unix_ms: now - ago * day, state, attempt: 1, opened: false, resumable: false, conversation_missing: false, seen: true });
  // Records come newest first, as the core sends them.
  const automation = (records: unknown[]) => ({ id: "a", records }) as unknown as Automation;

  it("counts the runs started in the seven days and the failed among them, leaving older runs and other records out", () => {
    const runs = automationRuns([automation([run(3, 0.5), run(2, 3, "failed"), run(1, 8, "failed")]), automation([{ kind: "missed", first_unix_ms: now, last_unix_ms: now, count: 2, reason: "core_off" }, run(1, 6.9)])], now);
    expect(runs).toEqual({ runs: 3, failed: 1, cut: false });
  });

  // Review round 1, O1: the core keeps an automation's newest records only, so an hourly automation's week holds more
  // runs than the window has; the count says it is a lower bound rather than a smaller exact number.
  it("says the count is a lower bound once runs older than the kept ones were let go inside the seven days", () => {
    const hourly = automation(Array.from({ length: 50 }, (_, index) => run(168 - index, index / 24)));
    expect(automationRuns([hourly], now)).toEqual({ runs: 50, failed: 0, cut: true });
    // The kept records reach past the seven days: whatever was let go is older, and the count is exact.
    const weekly = automation([run(60, 1), run(59, 8)]);
    expect(automationRuns([weekly], now)).toEqual({ runs: 1, failed: 0, cut: false });
  });
});
