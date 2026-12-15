// A bot's 최근 7일 (mission-134): the core's week of the sessions the bot's
// threads started (`usage.nodes[0].bots`, `hide_core::runtime::bot_week`),
// read by the same rule as a project's cost (docs/ui-behavior/projects.md,
// B23), and the counts 개요 reads beside it from what the window already holds.

import type { BotWeek, NodeUsage } from "./generated/hided-ws";
import type { Automation } from "./snapshot";

/** The days a week covers, as the core's. */
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

/**
 * What the window has of bot `bot`'s week: `pending` before the core's first reading, `failed` when no reading has
 * succeeded, else the week (none for a bot with no kept thread) and whether the latest reading failed, the last one
 * standing.
 */
export type BotWeekRead = { state: "pending" } | { state: "failed" } | { state: "ready"; week: BotWeek | null; failed: boolean };

export function botWeekRead(node: Pick<NodeUsage, "bots" | "projects_failed"> | undefined, bot: string): BotWeekRead {
  if (node?.bots === undefined) return node?.projects_failed ? { state: "failed" } : { state: "pending" };
  return { state: "ready", week: node.bots.find((week) => week.bot === bot) ?? null, failed: node.projects_failed === true };
}

/** A week the bot worked in: a session of its made a call in the seven days. Else 개요 shows the dimmed example. */
export function workedWeek(read: BotWeekRead): BotWeek | null {
  return read.state === "ready" && read.week !== null && read.week.sessions > 0 ? read.week : null;
}

/**
 * The runs of the bot's automations that started in the seven days to `now`, and how many of them failed. The core keeps
 * an automation's newest records only, so `cut` says the count is a lower bound: a run older than the kept ones was let
 * go (runs are numbered from 1 with no gap, so the oldest kept run's number says so) while the oldest kept record is
 * still inside the seven days.
 */
export function automationRuns(automations: readonly Automation[], now: number): { runs: number; failed: number; cut: boolean } {
  let runs = 0;
  let failed = 0;
  let cut = false;
  for (const automation of automations) {
    let oldestRun: number | null = null;
    for (const record of automation.records) {
      if (record.kind !== "run") continue;
      oldestRun = Math.min(oldestRun ?? record.number, record.number);
      if (record.started_at_unix_ms + WEEK_MS < now) continue;
      runs += 1;
      if (record.state === "failed") failed += 1;
    }
    const oldest = automation.records.at(-1);
    if (oldestRun !== null && oldestRun > 1 && oldest !== undefined && recordAt(oldest) + WEEK_MS >= now) cut = true;
  }
  return { runs, failed, cut };
}

/** When a record began: a run's start, the first of a skipped or missed line's times. */
function recordAt(record: Automation["records"][number]): number {
  switch (record.kind) {
    case "run":
      return record.started_at_unix_ms;
    case "skipped":
      return record.at_unix_ms;
    case "missed":
      return record.first_unix_ms;
  }
}

/**
 * The line a bot that has not worked shows, dimmed (decision 12): fixed figures that are decoration, never a reading,
 * so they never change with the bot and are not pressed.
 */
export const EXAMPLE_WEEK = { micro_usd: 12_300_000, tokens: 1_100_000, threads: 5, heights: [0.25, 0.4, 0.15, 0.7, 0.3, 0.1, 0.45] } as const;
