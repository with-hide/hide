import type { AgentGroup } from "./agentLayout";
import { catalogWorkspaces, type Checkout, type DeskBot, type DeskThreadRow, type DeskThreadsSection, type SnapshotRest } from "./snapshot";
import { useMemo } from "react";
import { useShellStore } from "./store";

/**
 * A bot's group: the reserved group its thread tabs stand in (`role` desk), named after the bot by the core. It is
 * not one of the operator's named groups, so it never makes the ungrouped collection wear a header (operator
 * 2026-12-04); a core before one group per bot sends its one such group with no `bot`.
 */
export function isBotGroup(group: Pick<AgentGroup, "role">): boolean {
  return group.role === "desk";
}

/** A thread tab: the thread whose sessions the core splits into it, and the bot whose group holds it. */
export type ThreadTab = { bot: string | null; thread: number };

/** The thread a checkout's tab stands for, from its bot group's thread tabs (`agent_groups.groups[].threads`); null for any other tab. */
export function threadTabOf(checkout: Pick<Checkout, "agent_groups">, tabId: string | null | undefined): ThreadTab | null {
  if (!tabId) return null;
  for (const group of checkout.agent_groups?.groups ?? []) {
    const entry = group.threads?.find((one) => one.tab_id === tabId);
    if (entry) return { bot: group.bot ?? null, thread: entry.thread };
  }
  return null;
}

/**
 * Where a thread's tab stands: the checkout whose bot group keeps it, the tab, and the checkout's device; null while
 * none of the thread's sessions has made one, or after its tab closed.
 */
export function threadTabPlace(rest: SnapshotRest | null, thread: number): { deviceId: string; checkout: Checkout; tabId: string } | null {
  for (const workspace of catalogWorkspaces(rest)) {
    for (const checkout of workspace.checkouts) {
      for (const group of checkout.agent_groups?.groups ?? []) {
        const entry = group.threads?.find((one) => one.thread === thread);
        if (entry) return { deviceId: workspace.device_id, checkout, tabId: entry.tab_id };
      }
    }
  }
  return null;
}

/** A thread's row in the `desk_threads` section, the newest fifty or the live ones older than them; null while neither holds it. */
export function threadRowOf(section: DeskThreadsSection | null | undefined, thread: number): DeskThreadRow | null {
  if (!section) return null;
  return section.rows.find((row) => row.number === thread) ?? section.live_rows.find((row) => row.number === thread) ?? null;
}

/** A thread tab's name wherever it is named: its thread's number, then the thread's first line once this window holds it. */
export function threadTabName(thread: number, row: Pick<DeskThreadRow, "title"> | null): string {
  return row?.title ? `#${thread} ${row.title}` : `#${thread}`;
}

/** Whether one of a bot group's threads stands in 내 차례 and its ask is not read: the group's dot, which a folded group keeps showing. */
export function botGroupTurn(group: Pick<AgentGroup, "threads">, section: DeskThreadsSection | null | undefined): boolean {
  return (group.threads ?? []).some((entry) => {
    const row = threadRowOf(section, entry.thread);
    return row?.mark === "turn" && !row.mark_read;
  });
}

/**
 * Each of a checkout's thread tabs by tab id, named as `threadTabName` names it: the name the tab bar measures, drags and
 * lists for it. One string is compared, so a thread's other changes (its mark, its replies) redraw nothing here.
 */
export function useThreadTabNames(checkout: Pick<Checkout, "agent_groups">): ReadonlyMap<string, string> {
  const key = useShellStore((s) => JSON.stringify((checkout.agent_groups?.groups ?? []).flatMap((group) => (group.threads ?? []).map((entry) => [entry.tab_id, threadTabName(entry.thread, threadRowOf(s.deskThreads, entry.thread))]))));
  return useMemo(() => new Map(JSON.parse(key) as [string, string][]), [key]);
}

/** The thread a tab stands for, with its row and its bot as this window holds them. */
export function useThreadTab(checkout: Pick<Checkout, "agent_groups">, tabId: string | null | undefined): { tab: ThreadTab; row: DeskThreadRow | null; bot: DeskBot | null } | null {
  const tab = threadTabOf(checkout, tabId);
  const row = useShellStore((s) => (tab ? threadRowOf(s.deskThreads, tab.thread) : null));
  const bot = useBotOf(tab?.bot ?? null);
  return tab ? { tab, row, bot } : null;
}

/** A bot as Desk's bot list holds it; null for none, before the list is read, or for a bot it no longer has. */
export function useBotOf(id: string | null): DeskBot | null {
  return useShellStore((s) => (id === null ? null : (s.desk?.bots?.find((bot) => bot.id === id) ?? null)));
}
