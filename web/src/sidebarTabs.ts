import type { BoardRow } from "./projectBoard";
import type { AgentRow, Checkout, Tab } from "./snapshot";
import type { AgentGroupSnapshot } from "./generated/snapshot";
import { isBotGroup, threadTabOf } from "./threadTabs";

/**
 * One tab's segment of a checkout's agent list. `glyph` is set for every real tab, which draws its guide whatever it holds or is named;
 * `line` is set when it also draws its tab line, which only a tab holding no agent has: a tab with agents is told by its agents and the guide that gathers them.
 */
export type SidebarTabGroup = { tab: Tab | null; rows: BoardRow[]; count: number; glyph: boolean; line: boolean };

/** One collection of a checkout's agent tree: the core's own group, its drawn tab segments and its draft ids. */
export type SidebarCollection = { group: AgentGroupSnapshot; segments: SidebarTabGroup[]; drafts: string[] };

/** A tab on the strip the operator named through Rename is kept when its last agent leaves, so it stays a segment of its checkout with no rows; a spawn's name does not keep it. */
function namedOnStrip(tab: Tab): boolean {
  return tab.id !== null && tab.sidebar !== undefined && tab.sidebar.named_by_operator && !tab.delegated;
}

/** Whether the tab's session is pinned, and so drawn under the project's row instead (`sidebarRows`): its tab, left with no row, draws no line of its own. */
function pinnedAway(tab: Tab, agents: readonly AgentRow[]): boolean {
  return tab.panes.some((pane) => agents.some((agent) => agent.pane_id === pane.id && agent.pinned_at_unix_ms != null));
}

/** Keep complete lineage subtrees with their root, ordered by the actual tabs; a named tab with no agent keeps its segment, empty. */
export function sidebarTabGroups(checkout: Checkout, device: string, rows: readonly BoardRow[], agents: readonly AgentRow[]): SidebarTabGroup[] {
  const agentPanes = new Set(agents.filter((agent) => agent.device_id === undefined || agent.device_id === device).map((agent) => agent.pane_id));
  const paneTabs = new Map(checkout.tabs.flatMap((tab) => tab.panes.map((pane) => [pane.id, tab] as const)));
  const byTab = new Map<Tab | null, BoardRow[]>();
  let owner: Tab | null = null;
  for (const row of rows) {
    if (row.depth === 0) owner = paneTabs.get(row.agent.pane_id) ?? null;
    const group = byTab.get(owner) ?? [];
    group.push(row);
    byTab.set(owner, group);
  }
  return [...checkout.tabs, null].flatMap((tab) => {
    // An automation run's tab, with its agent, is reached from the automation screen and Needs You, never the project's tree.
    if (tab?.automation) return [];
    const members = byTab.get(tab) ?? [];
    if (!members.length && !(tab !== null && namedOnStrip(tab) && !pinnedAway(tab, agents))) return [];
    const count = tab ? new Set(tab.panes.filter((pane) => agentPanes.has(pane.id)).map((pane) => pane.id)).size : 0;
    const glyph = tab !== null && tab.id !== null && tab.sidebar !== undefined;
    // A tab with agents is told by its agents and the guide that gathers them; only a tab with none says its name, since nothing else shows it.
    const line = glyph && count === 0;
    return [{ tab, rows: members, count, glyph, line }];
  });
}

/**
 * The number an unnamed terminal tab whose shell waits takes in its checkout's sidebar: the second such tab, in the
 * checkout's tab order, is 2 and so on, the first keeping no number, and with only one there is none to tell apart.
 * Null for any other tab: one the operator named, one running a program (its line says the program), a thread's or an
 * automation's, or one holding an agent of this device, whose agents stand for it.
 */
export function waitingTerminalNumber(checkout: Pick<Checkout, "tabs" | "agent_groups">, device: string, agents: readonly AgentRow[], tabId: string): number | null {
  const agentPanes = new Set(agents.filter((agent) => agent.device_id === undefined || agent.device_id === device).map((agent) => agent.pane_id));
  const waiting = checkout.tabs.filter((tab) => tab.id !== null && tab.sidebar !== undefined && !tab.sidebar.manual_name && !tab.sidebar.program && !tab.delegated && !tab.automation
    && threadTabOf(checkout, tab.id) === null && !tab.panes.some((pane) => agentPanes.has(pane.id)));
  const index = waiting.findIndex((tab) => tab.id === tabId);
  return waiting.length < 2 || index <= 0 ? null : index + 1;
}

/**
 * The checkout's one tab when nothing tells it apart: no other tab or draft, no group of the operator's own, and no name
 * the operator gave it. Holding no agent, it draws no line, since the checkout's own row opens it and a `Terminal` line would only repeat that row.
 */
function loneBareTab(checkout: Checkout): string | null {
  const collections = checkout.agent_groups;
  if (!collections || collections.drafts.length > 0) return null;
  if (collections.groups.some((group) => group.id !== null && !isBotGroup(group))) return null;
  const tabs = checkout.tabs.filter((tab) => !tab.automation);
  return tabs.length === 1 && !namedOnStrip(tabs[0]!) ? tabs[0]!.id : null;
}

/** Keep each lineage subtree in its root tab's collection, including hidden delegated tabs. */
export function sidebarNamedGroups(checkout: Checkout, segments: readonly SidebarTabGroup[], agents: readonly AgentRow[] = []): SidebarCollection[] {
  const collections = checkout.agent_groups;
  if (!collections) return [];
  const bare = loneBareTab(checkout);
  return collections.groups.map((group) => {
    const owned = new Set(group.tabs);
    const selected = group.tabs.flatMap((id) => {
      if (collections.drafts.includes(id)) return [];
      const existing = segments.find((segment) => segment.tab?.id === id);
      if (existing) return [existing];
      const tab = checkout.tabs.find((tab) => tab.id === id && !tab.delegated && !tab.automation);
      return tab && !(group.id === null && tab.id === bare) && !pinnedAway(tab, agents) ? [{ tab, rows: [], count: 0, glyph: true, line: true }] : [];
    });
    if (group.id === null) selected.push(...segments.filter((segment) => segment.tab === null || (!collections.groups.some((candidate) => candidate.tabs.includes(segment.tab!.id!)) && !owned.has(segment.tab!.id!))));
    return { group, segments: selected, drafts: group.tabs.filter((id) => collections.drafts.includes(id)) };
  });
}

/**
 * One tab segment as the tree draws it: a thread tab carries its thread's number and its own fold (`foldKey`, open
 * unless the page folded it), and its sessions hang under its head while it is open; any other tab has neither.
 */
export type DrawnSegment = { segment: SidebarTabGroup; thread: number | null; foldKey: string | null; open: boolean };

/**
 * A collection after its folds, the one order the tree draws and ⌥n numbers (`numbering.ts`): its segments in the
 * core's order, and in a bot's group the thread tabs whose sessions all sleep taken out of their places into one
 * `잠든 스레드 n` line at the group's end (`asleep`, mission-132 final.html ⑧). That is the rule a project whose agents
 * all sleep folds by (docs/ui-behavior/sidebar.md, D-03, D-19): it starts folded each time, and once opened stays open
 * until one of them wakes, because its key names the threads asleep and a wake changes them.
 */
export type DrawnCollection = { segments: DrawnSegment[]; asleep: { key: string; open: boolean; segments: DrawnSegment[] } | null };

/** The page's fold of one thread tab's sessions under its head. */
export function threadFoldKey(device: string, checkout: string, tab: string): string {
  return JSON.stringify([device, checkout, "thread", tab]);
}

/** The `잠든 스레드 n` line's fold, named by the threads in it, so it folds again once one wakes or another falls asleep. */
export function asleepThreadsKey(device: string, checkout: string, group: string | null, threads: readonly number[]): string {
  return JSON.stringify([device, checkout, group, "asleep", ...[...threads].sort((a, b) => a - b)]);
}

/** A tab whose every session sleeps: it holds a session and Hide holds each of them asleep (`sleep`), the fact a project's `agent_presence.asleep` reads. */
export function segmentAsleep(segment: SidebarTabGroup): boolean {
  return segment.rows.length > 0 && segment.rows.every((row) => !!row.agent.sleep);
}

/** `closed` is the page's fold set (`useGroupFolds`): a thread tab's key there is folded, the `잠든 스레드` line's key opened. */
export function drawnCollection(checkout: Pick<Checkout, "id" | "agent_groups">, device: string, collection: SidebarCollection, closed: ReadonlySet<string>): DrawnCollection {
  const drawn = collection.segments.map((segment): DrawnSegment => {
    const id = segment.tab?.id ?? null;
    const thread = id === null ? null : (threadTabOf(checkout, id)?.thread ?? null);
    const foldKey = thread === null ? null : threadFoldKey(device, checkout.id, id!);
    return { segment, thread, foldKey, open: foldKey === null || !closed.has(foldKey) };
  });
  const sleeping = isBotGroup(collection.group) ? drawn.filter((entry) => entry.thread !== null && segmentAsleep(entry.segment)) : [];
  if (sleeping.length === 0) return { segments: drawn, asleep: null };
  const key = asleepThreadsKey(device, checkout.id, collection.group.id, sleeping.map((entry) => entry.thread!));
  return { segments: drawn.filter((entry) => !sleeping.includes(entry)), asleep: { key, open: closed.has(key), segments: sleeping } };
}

/** The segments whose sessions the tree draws now, in its order: the open ones in place, then those of an opened `잠든 스레드` line. */
export function drawnSegments(collection: DrawnCollection): SidebarTabGroup[] {
  const shown = [...collection.segments, ...(collection.asleep?.open ? collection.asleep.segments : [])];
  return shown.filter((entry) => entry.open).map((entry) => entry.segment);
}

/** Up/Down/Home/End traverse only the visible main row controls. */
export function moveSidebarKey(event: import("react").KeyboardEvent<HTMLElement>): void {
  if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
  const target = event.target;
  if (!(target instanceof HTMLElement) || !target.matches("[data-agent-open], [data-sidebar-tab], [data-sidebar-group-select]")) return;
  const rows = [...event.currentTarget.querySelectorAll<HTMLButtonElement>("[data-agent-open]:not(:disabled), [data-sidebar-tab]:not(:disabled), [data-sidebar-group-select]:not(:disabled)")];
  const index = rows.indexOf(target as HTMLButtonElement);
  if (index < 0) return;
  const next = event.key === "Home" ? 0 : event.key === "End" ? rows.length - 1 : Math.max(0, Math.min(rows.length - 1, index + (event.key === "ArrowDown" ? 1 : -1)));
  event.preventDefault();
  rows[next]?.focus();
}
