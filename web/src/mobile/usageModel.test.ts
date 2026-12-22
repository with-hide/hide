import { expect, it, onTestFinished } from "vitest";
import { agentAdapter } from "../agentAdapters";
import type { LimitCell, UsagePreferences, WindowKind, WindowOutcome } from "../generated/hided-ws";
import type { PhoneAgentUsage, PhoneUsage } from "./protocol";
import { usageRings, usageSheet } from "./usageModel";

const NOW = 1_000_000;
const RESET = NOW / 1000 + 600;
type UsagePin = UsagePreferences["pinned"][number];
type Windows = Partial<Record<WindowKind, number | WindowOutcome>>;
const read = (windows: Windows, over: { freshness?: "fresh" | "stale" | "fallback"; at?: number } = {}): LimitCell => ({
  state: "reading", freshness: over.freshness ?? "fresh", observed_at_ms: over.at ?? NOW,
  value: { windows: Object.entries(windows).map(([kind, used]) => ({ kind: kind as WindowKind, scope: { kind: "all" }, outcome: typeof used === "number" ? { state: "open", used_percent: used, resets_at_s: RESET } : used })) },
});
const pin = (agent: string, window: WindowKind = "weekly"): UsagePin => ({ agent, window });
const usage = (pinned: UsagePin[], limits: Record<string, LimitCell>, hidden: string[] = []): PhoneUsage => ({ preferences: { pinned, hidden }, agents: Object.entries(limits).map(([agent, cell]) => ({ agent, limits: cell })) });
const drawn = (...usages: PhoneUsage[]) => usageRings(usages, NOW).map(({ agent, window, percent }) => [agent, window, percent]);

it("draws one ring per pinned agent in the desktop's order, the fuller of its two pinned windows", () => {
  expect(drawn(usage([pin("codex"), pin("claude"), pin("claude", "five_hour")], { claude: read({ five_hour: 71, weekly: 38 }), codex: read({ weekly: 12 }) }))).toEqual([["claude", "five_hour", 71], ["codex", "weekly", 12]]);
});

it("draws nothing for a window with no percent, an account with no reading, a hidden agent and an unpinned one below 90", () => {
  const unread: LimitCell[] = [
    { state: "loading" }, { state: "unavailable", cause: "signed_out", last_checked_at_ms: null },
    read({ weekly: { state: "not_started" } }), read({ weekly: { state: "unreadable", cause: "format_changed" } }), read({ weekly: { state: "open", used_percent: 99, resets_at_s: NOW / 1000 } }),
  ];
  for (const cell of unread) expect(drawn(usage([pin("claude")], { claude: cell }))).toEqual([]);
  expect(drawn(usage([pin("claude")], { claude: read({ weekly: 95 }) }, ["claude"]))).toEqual([]);
  expect(drawn(usage([], { claude: read({ weekly: 89.9 }) }))).toEqual([]);
});

it("gives an unpinned agent at 90 or more a free place, and past three the place of the least used ring", () => {
  const limits = { claude: read({ five_hour: 20, weekly: 60 }), codex: read({ weekly: 40 }), agy: read({ five_hour: 90 }) };
  expect(drawn(usage([pin("codex")], limits))).toEqual([["codex", "weekly", 40], ["agy", "five_hour", 90]]);
  // Three agents have limits today, so a fourth is one a later adapter contract gives them to.
  const weekly = agentAdapter("grok")!.usage.limits as { weekly: { support: string } };
  const declared = weekly.weekly;
  onTestFinished(() => { weekly.weekly = declared; });
  weekly.weekly = { support: "supported" };
  const three = [pin("claude"), pin("codex"), pin("agy", "five_hour")];
  expect(drawn(usage(three, { ...limits, grok: read({ weekly: 97 }) })).map(([agent]) => agent)).toEqual(["claude", "grok", "agy"]);
  expect(drawn(usage(three, { ...limits, grok: read({ weekly: 89 }) })).map(([agent]) => agent)).toEqual(["claude", "codex", "agy"]);
});

it("draws no ring, as the sheet lists no agent, for one without limits or one this phone does not know", () => {
  const sent = usage([], { grok: read({ weekly: 97 }), "a-later-agent": read({ weekly: 99 }) });
  expect(drawn(sent)).toEqual([]);
  expect(usageSheet(sent, NOW).agents).toEqual([]);
});

it("shows an agent two computers read once, at the fuller of the two", () => {
  expect(drawn(usage([pin("codex")], { codex: read({ weekly: 30 }) }), usage([pin("codex")], { codex: read({ weekly: 94 }) }))).toEqual([["codex", "weekly", 94]]);
  // The other computer does not pin it.
  expect(drawn(usage([pin("claude")], { claude: read({ weekly: 20 }) }), usage([], { claude: read({ five_hour: 95 }) }))).toEqual([["claude", "five_hour", 95]]);
});

it("lists each account once with when it was read, a stale one apart, and leaves out what has nothing to show", () => {
  const claude: PhoneAgentUsage = {
    agent: "claude", limits: read({ weekly: 52 }, { at: NOW - 120_000 }),
    profiles: [
      { label: "same", shared: true }, { label: "work", limits: read({ weekly: 81 }, { freshness: "stale", at: NOW - 900_000 }) },
      { label: "again", shared: true, limits: read({ weekly: 81 }) }, { label: "out", limits: { state: "unavailable", cause: "signed_out", last_checked_at_ms: null } },
    ],
  };
  const sheet = usageSheet({ preferences: { pinned: [], hidden: ["agy"] }, agents: [{ agent: "agy", limits: read({ five_hour: 1 }) }, { agent: "codex", limits: { state: "loading" } }, claude] }, NOW);
  expect(sheet.agents.map((agent) => [agent.agent, agent.accounts.map((account) => [account.name, account.staleSince])])).toEqual([["claude", [[null, null], ["work", NOW - 900_000]]]]);
  expect(sheet.readAt).toBe(NOW - 120_000);
  // One found in an older record after the read failed is no fresh reading either.
  const fallback = usageSheet(usage([], { claude: read({ weekly: 52 }), codex: read({ weekly: 5 }, { freshness: "fallback", at: NOW - 7_200_000 }) }), NOW);
  expect([fallback.agents.map((agent) => agent.accounts[0]!.staleSince), fallback.readAt]).toEqual([[null, NOW - 7_200_000], NOW]);
});
