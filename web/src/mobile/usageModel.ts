// What the usage rings and their sheet show (docs/ui-behavior/phone-app.md): which agents get a ring, and each computer's accounts. The windows,
// their order and their tones are the desktop's (`usage.ts`), read from the
// `usage` frame each computer sends.
import { AGENT_ADAPTERS } from "../agentAdapters";
import type { LimitCell, WindowKind } from "../generated/hided-ws";
import { drawnWindows, hasLimits, usageChips, usageTone, WINDOW_ORDER, limitWindow, windowPercent } from "../usage";
import type { PhoneAgentUsage, PhoneUsage } from "./protocol";

const MAX_RINGS = 3;

/**
 * `now` with each limit it has not read yet (`loading`, a Hide that has just started) as it last stood: such a frame says nothing of that
 * limit, so its ring stays until a reading, or why there is none, comes.
 */
export function overReadings(now: PhoneUsage, last: PhoneUsage | null | undefined): PhoneUsage {
  if (!last) return now;
  const held = (cell: LimitCell, before: LimitCell | undefined) => (cell.state === "loading" && before ? before : cell);
  return {
    preferences: now.preferences,
    agents: now.agents.map((row) => {
      const before = last.agents.find((one) => one.agent === row.agent);
      const profiles = row.profiles?.map((profile) => (profile.limits ? { ...profile, limits: held(profile.limits, before?.profiles?.find((one) => one.label === profile.label)?.limits) } : profile));
      return { ...row, limits: held(row.limits, before?.limits), ...(profiles ? { profiles } : {}) };
    }),
  };
}

/** Whether every limit of `usage` was read, or said why not: only then is it worth keeping in place of the copy before it. */
export const readWhole = (usage: Pick<PhoneUsage, "agents">): boolean =>
  usage.agents.every((row) => row.limits.state !== "loading" && (row.profiles ?? []).every((profile) => profile.limits?.state !== "loading"));

export type UsageRing = { agent: string; window: WindowKind; percent: number };

/** The agents of one computer the rings and the sheet both draw from, in the desktop's order: those with limits (`hasLimits`) it does not hide. */
function shownAgents({ preferences, agents }: PhoneUsage): (PhoneAgentUsage & { label: string })[] {
  return AGENT_ADAPTERS.flatMap((adapter) => {
    const row = agents.find((one) => one.agent === adapter.agent_cli);
    return row && hasLimits(adapter) && !preferences.hidden.includes(row.agent) ? [{ ...row, label: adapter.label }] : [];
  });
}

/** The fuller of two rings; the first when they are as full. */
const fuller = (a: UsageRing | undefined, b: UsageRing): UsageRing => (a && a.percent >= b.percent ? a : b);

/**
 * The rings of what these computers read, at most three, in the desktop's agent order: one per agent pinned on the desktop,
 * its fullest pinned window on any of them, and one for an agent that is nearly spent (`usageTone`'s danger) with no pin,
 * its fullest window. Past three the least used goes, so a nearly spent agent takes that one's place while it lasts; at the
 * same percent a pinned agent stays. A window with no percent now draws no ring.
 */
export function usageRings(usages: readonly PhoneUsage[], now: number): UsageRing[] {
  const pinned = new Map<string, UsageRing>();
  const spent = new Map<string, UsageRing>();
  for (const usage of usages) {
    const { preferences } = usage;
    for (const { agent, window, percent } of usageChips(usage.agents, preferences, now)) {
      if (window && percent !== null) pinned.set(agent, fuller(pinned.get(agent), { agent, window, percent }));
    }
    for (const { agent, limits } of shownAgents(usage)) {
      if (preferences.pinned.some((pin) => pin.agent === agent)) continue;
      for (const window of WINDOW_ORDER) {
        const percent = windowPercent(limitWindow(limits, window), now);
        if (percent !== null && usageTone(percent) === "danger") spent.set(agent, fuller(spent.get(agent), { agent, window, percent }));
      }
    }
  }
  const order = AGENT_ADAPTERS.map((adapter) => adapter.agent_cli as string);
  // An agent pinned on one computer and nearly spent, unpinned, on another is its one ring at the fuller of the two.
  const rings = [...pinned.values()].map((ring) => fuller(ring, spent.get(ring.agent) ?? ring));
  return [...rings, ...[...spent.values()].filter((ring) => !pinned.has(ring.agent))]
    .sort((a, b) => b.percent - a.percent)
    .slice(0, MAX_RINGS)
    .sort((a, b) => order.indexOf(a.agent) - order.indexOf(b.agent));
}

/** One account of an agent: its profile's name, null for the agent's built-in account, which goes by `who`, whose sign-in it is; `staleSince` is when its reading was made, once a newer one failed. */
export type UsageAccount = { name: string | null; who: string | null; limits: LimitCell; staleSince: number | null };
export type UsageAgent = { agent: string; label: string; accounts: UsageAccount[] };

/**
 * Every agent of one computer with a limit to show, each account once: a profile in the account of a row before it (`shared`)
 * is that row. An account with no reading, an agent with none and one hidden on the desktop are left out. `readAt` is when
 * the oldest fresh reading was made; null when there is none. A reading kept or found elsewhere after a newer read failed (`stale`,
 * `fallback`) says its own time instead.
 */
export function usageSheet(usage: PhoneUsage, now: number): { agents: UsageAgent[]; readAt: number | null } {
  let readAt: number | null = null;
  const listed = shownAgents(usage).flatMap(({ agent, label, limits, who, profiles }): UsageAgent[] => {
    const own = (profiles ?? []).flatMap((profile) => (profile.shared || !profile.limits ? [] : [{ name: profile.label, who: null, limits: profile.limits }]));
    const accounts = [{ name: null, who: who ?? null, limits }, ...own].flatMap(({ name, who, limits }): UsageAccount[] => {
      if (limits.state !== "reading" || drawnWindows(limits, now).length === 0) return [];
      const fresh = limits.freshness === "fresh";
      if (fresh) readAt = Math.min(readAt ?? limits.observed_at_ms, limits.observed_at_ms);
      return [{ name, who, limits, staleSince: fresh ? null : limits.observed_at_ms }];
    });
    return accounts.length > 0 ? [{ agent, label, accounts }] : [];
  });
  return { agents: listed, readAt };
}
