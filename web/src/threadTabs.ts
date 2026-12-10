import type { AgentGroup } from "./agentLayout";
import { catalogWorkspaces, checkoutOfPane, type Checkout, type DeskBot, type DeskJob, type DeskJobsSection, type DeskThreadRow, type DeskThreadsSection, type SnapshotRest } from "./snapshot";
import { useMemo } from "react";
import { useShellStore } from "./store";
import { threadListed, type Notices } from "./notices";

/**
 * A bot's group: the reserved group its thread tabs stand in (`role` desk), named after the bot by the core. It is
 * not one of the operator's named groups, so it never makes the ungrouped collection wear a header (operator
 * 2026-12-04); a core before one group per bot sends its one such group with no `bot`.
 */
export function isBotGroup(group: Pick<AgentGroup, "role">): boolean {
  return group.role === "desk";
}

/**
 * A thread tab: the thread whose sessions the core splits into it, the bot whose group holds it, and the thread's title
 * as the core names the tab, however old the thread; null from a core that sent none.
 */
export type ThreadTab = { bot: string | null; thread: number; title: string | null };

/** The thread a checkout's tab stands for, from its bot group's thread tabs (`agent_groups.groups[].threads`); null for any other tab. */
export function threadTabOf(checkout: Pick<Checkout, "agent_groups">, tabId: string | null | undefined): ThreadTab | null {
  if (!tabId) return null;
  for (const group of checkout.agent_groups?.groups ?? []) {
    const entry = group.threads?.find((one) => one.tab_id === tabId);
    if (entry) return { bot: group.bot ?? null, thread: entry.thread, title: entry.title ?? null };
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

/**
 * The Hide Bot thread that started the session in `pane`, on this machine or a device: its card's
 * (`DeskJob.thread`), else the thread tab its pane stands in; null for any other session. A pane head's `#n` goes
 * back to it (final.html ⑤).
 */
export function paneThread(rest: SnapshotRest | null, jobs: Pick<DeskJobsSection, "jobs" | "workers" | "named"> | null | undefined, pane: string): number | null {
  const mine = (card: DeskJob) => card.pane_id === pane && card.thread != null;
  const card = jobs?.jobs.find(mine) ?? jobs?.workers.find(mine) ?? jobs?.named.find(mine);
  if (card?.thread != null) return card.thread;
  const place = checkoutOfPane(rest, pane);
  const tab = place?.checkout.tabs.find((one) => one.panes.some((row) => row.id === pane));
  return place && tab ? (threadTabOf(place.checkout, tab.id)?.thread ?? null) : null;
}

/** A thread's row in the `desk_threads` section, the newest fifty or the live ones older than them; null while neither holds it. */
export function threadRowOf(section: DeskThreadsSection | null | undefined, thread: number): DeskThreadRow | null {
  if (!section) return null;
  return section.rows.find((row) => row.number === thread) ?? section.live_rows.find((row) => row.number === thread) ?? null;
}

/** A thread tab's name wherever it is named: its thread's number, then the thread's title once there is one. */
export function threadTabName(thread: number, title: string | null): string {
  return title ? `#${thread} ${title}` : `#${thread}`;
}

/**
 * A thread's first post as its title's hover shows it (PRD bot-thread-analysis D-06, B2): the words its row holds, the
 * first 400 bytes, with `…` when the post goes on past them; null for a post of files alone and while no row is held.
 */
export function threadPost(row: Pick<DeskThreadRow, "text" | "text_cut"> | null | undefined): string | null {
  const text = row?.text.trim();
  if (!text) return null;
  return row!.text_cut ? `${text}…` : text;
}

/**
 * A thread tab's title: the one the core sends with the tab, which a thread pushed out of the rows keeps, else the
 * thread's row as this window holds it (a core before the tab carried it).
 */
export function threadTabTitle(tab: Pick<ThreadTab, "title">, row: Pick<DeskThreadRow, "title"> | null): string | null {
  return tab.title ?? row?.title ?? null;
}

/**
 * The mark a thread tab's head wears, the core's for its thread (`desk_threads.rows[].mark`), and none while the thread
 * rests on the quiet ring: a head says a state the thread has, never that it has none (final.html ⑤, operator 2026-12-06).
 */
export function threadTabMark(row: Pick<DeskThreadRow, "mark"> | null): DeskThreadRow["mark"] | null {
  return row && row.mark !== "quiet" ? row.mark : null;
}

/** Whether one of a bot group's threads stands in 내 차례, as the notice list says: the group's dot, which a folded group keeps showing; never while Hide Bot is off. */
export function botGroupTurn(group: Pick<AgentGroup, "threads">, notices: Notices): boolean {
  return (group.threads ?? []).some((entry) => threadListed(notices, entry.thread));
}

/**
 * Each of a checkout's thread tabs by tab id, named as `threadTabName` names it: the name the tab bar measures, drags and
 * lists for it. One string is compared, so a thread's other changes (its mark, its replies) redraw nothing here.
 */
export function useThreadTabNames(checkout: Pick<Checkout, "agent_groups">): ReadonlyMap<string, string> {
  const key = useShellStore((s) => JSON.stringify((checkout.agent_groups?.groups ?? []).flatMap((group) => (group.threads ?? []).map((entry) => [entry.tab_id, threadTabName(entry.thread, entry.title ?? threadRowOf(s.deskThreads, entry.thread)?.title ?? null)]))));
  return useMemo(() => new Map(JSON.parse(key) as [string, string][]), [key]);
}

/** The thread a tab stands for, with its title (`threadTabTitle`), and its row and its bot as this window holds them. */
export function useThreadTab(checkout: Pick<Checkout, "agent_groups">, tabId: string | null | undefined): { tab: ThreadTab; title: string | null; row: DeskThreadRow | null; bot: DeskBot | null } | null {
  const tab = threadTabOf(checkout, tabId);
  const row = useShellStore((s) => (tab ? threadRowOf(s.deskThreads, tab.thread) : null));
  const bot = useBotOf(tab?.bot ?? null);
  return tab ? { tab, title: threadTabTitle(tab, row), row, bot } : null;
}

/** A bot as Desk's bot list holds it; null for none, before the list is read, or for a bot it no longer has. */
export function useBotOf(id: string | null): DeskBot | null {
  return useShellStore((s) => (id === null ? null : (s.desk?.bots?.find((bot) => bot.id === id) ?? null)));
}
