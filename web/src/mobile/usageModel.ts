// What the usage rings and their sheet show (docs/ui-behavior/phone-app.md): which agents get a ring, and each computer's accounts. The windows,
// their order and their tones are the desktop's (`usage.ts`), read from the
// `usage` frame each computer sends.
import { AGENT_ADAPTERS } from "../agentAdapters";
import type { LimitCell, WindowKind } from "../generated/hided-ws";
import { drawnWindows, hasLimits, usageChips, usageTone, WINDOW_ORDER, limitWindow, windowPercent } from "../usage";
import type { PhoneUsage } from "./protocol";

const MAX_RINGS = 3;

export type UsageRing = { agent: string; window: WindowKind; percent: number };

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
  for (const { preferences, agents } of usages) {
    for (const { agent, window, percent } of usageChips(agents, preferences, now)) {
      if (window && percent !== null) pinned.set(agent, fuller(pinned.get(agent), { agent, window, percent }));
    }
    for (const { agent, limits } of agents) {
      if (preferences.hidden.includes(agent) || preferences.pinned.some((pin) => pin.agent === agent)) continue;
      for (const window of WINDOW_ORDER) {
        const percent = windowPercent(limitWindow(limits, window), now);
        if (percent !== null && usageTone(percent) === "danger") spent.set(agent, fuller(spent.get(agent), { agent, window, percent }));
      }
    }
  }
  const order = AGENT_ADAPTERS.map((adapter) => adapter.agent_cli as string);
  return [...pinned.values(), ...[...spent.values()].filter((ring) => !pinned.has(ring.agent))]
    .sort((a, b) => b.percent - a.percent)
    .slice(0, MAX_RINGS)
    .sort((a, b) => order.indexOf(a.agent) - order.indexOf(b.agent));
}

/** One account of an agent: its profile's name, null for the agent's default account; `staleSince` is when its reading was made, once a newer one failed. */
export type UsageAccount = { name: string | null; limits: LimitCell; staleSince: number | null };
export type UsageAgent = { agent: string; label: string; accounts: UsageAccount[] };

/**
 * Every agent of one computer with a limit to show, each account once: a profile in the account of a row before it (`shared`)
 * is that row. An account with no reading, an agent with none and one hidden on the desktop are left out. `readAt` is when
 * the oldest reading that is not stale was made; null when every one is stale or there is none.
 */
export function usageSheet({ preferences, agents }: PhoneUsage, now: number): { agents: UsageAgent[]; readAt: number | null } {
  let readAt: number | null = null;
  const listed = AGENT_ADAPTERS.flatMap((adapter): UsageAgent[] => {
    const row = agents.find((one) => one.agent === adapter.agent_cli);
    if (!row || !hasLimits(adapter) || preferences.hidden.includes(row.agent)) return [];
    const own = (row.profiles ?? []).flatMap((profile) => (profile.shared || !profile.limits ? [] : [{ name: profile.label, limits: profile.limits }]));
    const accounts = [{ name: null, limits: row.limits }, ...own].flatMap(({ name, limits }): UsageAccount[] => {
      if (limits.state !== "reading" || drawnWindows(limits, now).length === 0) return [];
      const stale = limits.freshness === "stale";
      if (!stale) readAt = Math.min(readAt ?? limits.observed_at_ms, limits.observed_at_ms);
      return [{ name, limits, staleSince: stale ? limits.observed_at_ms : null }];
    });
    return accounts.length > 0 ? [{ agent: row.agent, label: adapter.label, accounts }] : [];
  });
  return { agents: listed, readAt };
}
