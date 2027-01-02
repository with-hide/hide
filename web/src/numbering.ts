import { deviceScope } from "./agentScope";
// What ⌘n, ⌥n and ⌥⌘n select, and the number each tab, agent row and device
// tile carries while a hold reveals it (PRD electron-digit-shortcuts-hints
// D-02). The number is the screen order at that moment, first to ninth: the
// Agent area's tabs left to right, ⌘9 its last whatever their count, the rail's
// devices top to bottom, the sidebar list's drawn rows top to bottom, the
// 프로젝트 tree's roots or, while the `프로젝트 | 태스크` switch shows the 태스크
// list, its rows (PRD sidebar-task-lens). A tenth item has no number,
// and a number with nothing at it selects nothing.

import { asksOperator } from "./agentRow";
import { frontDeviceId, tileDevices } from "./devices";
import { deviceListedAgents, elsewhereNeedsYou } from "./navigation";
import { agentsByPane, allAgents as everyPaneAgent } from "./paneAgents";
import { projectRows, activeCheckouts, inactiveCheckouts, folderCheckout, projectExpanded } from "./projects";
import { sidebarRows } from "./projectBoard";
import { drawnCollection, drawnSegments, sidebarNamedGroups, sidebarTabGroups } from "./sidebarTabs";
import { groupFoldKey, useGroupFolds } from "./groupTabs";
import { contextWorkspaces, contextAgents } from "./remote";
import { areasOf, findArea } from "./areaLayout";
import type { AgentLayout } from "./agentLayout";
import { DIGITS, type Digit } from "./shortcuts";
import { listedCatalog, sidebarLensOf, type AgentRow, type AutomationsSection, type Checkout, type DeskThreadsSection, type SnapshotRest, type Workspace } from "./snapshot";
import { ownAskRowId, standOwnAsks, type OwnAsk } from "./ownAsks";
import { frontTasks } from "./frontTasks";
import { frontOwnAsks } from "./useSidebarAsks";
import { drawnRows, elsewhereTasks, taskList, taskRowId, taskSections } from "./taskList";

/** What the drawn lists depend on beyond the snapshot: the page's open folds (`ui.ts`) and its folded raised sections. */
export type SidebarFolds = { raisedOpen: readonly string[]; raisedFolded?: readonly string[]; taskFoldsOpen: readonly string[] };

/** The stores the two lists draw from: the snapshot, the agents, and the lists its own lines come from (`frontOwnAsks`). */
export type NumberedState = { rest: SnapshotRest | null; agents: AgentRow[]; automations?: AutomationsSection | null; deskThreads?: DeskThreadsSection | null };

const ownLineState = ({ rest, automations, deskThreads }: NumberedState) => ({ rest, automations: automations ?? null, deskThreads: deskThreads ?? null });

/** The pane id at each number, the first nine of `panes` in their order, a pane counted once. */
export function numberedPanes(panes: readonly string[]): Map<Digit, string> {
  const numbered = new Map<Digit, string>();
  const seen = new Set<string>();
  panes.filter((pane) => !seen.has(pane) && !!seen.add(pane)).slice(0, DIGITS.length).forEach((pane, index) => numbered.set(DIGITS[index]!, pane));
  return numbered;
}

/**
 * The tab id at each number ⌘n selects: the tabs of the Agent area in use,
 * left to right, ⌘1 to ⌘8 the first eight and ⌘9 the last, as a browser's
 * ⌘9 is, so a strip of three answers ⌘3 and ⌘9 with the same tab.
 */
export function numberedTabs(layout: AgentLayout): Map<Digit, string> {
  const area = findArea(layout.root, layout.active_area) ?? areasOf(layout.root)[0];
  const tabs = area?.displays.map((display) => display.id) ?? [];
  const numbered = numberedPanes(tabs.slice(0, DIGITS.length - 1));
  const last = tabs.at(-1);
  if (last !== undefined) numbered.set(DIGITS[DIGITS.length - 1]!, last);
  return numbered;
}

/** The number an item holds, by its id, or null past the ninth. */
export function numberOf(numbered: Map<Digit, string>, id: string): Digit | null {
  for (const [digit, held] of numbered) if (held === id) return digit;
  return null;
}

/**
 * The 프로젝트 list's numbered lines in draw order, the list ⌥n numbers whichever list is on screen (B2): the front
 * device's. A line is a
 * session's root row, named by its pane, or in a raised section a mission's, an automation's or a Hide Bot thread's own
 * line, named by `ownAskRowId`, each where the section draws it (`standOwnAsks`); a folded section numbers nothing.
 */
function sidebarLineOrder(state: NumberedState, folds: Pick<SidebarFolds, "raisedOpen" | "raisedFolded">, groupClosed: ReadonlySet<string>): { id: string; place: string | null }[] {
  const { rest } = state;
  const front = frontDeviceId(rest);
  const scope = deviceScope(rest, front);
  const agents = contextAgents(rest, state.agents);
  const workspaces = contextWorkspaces(rest);
  const listed = deviceListedAgents(rest?.status?.remote, rest?.navigator?.devices, state.agents, front);
  const asks = frontOwnAsks(ownLineState(state), front);
  const projects = projectRows(workspaces, { inactive_projects: rest?.navigator?.inactive_projects, missions: rest?.missions }, listed, scope, folds.raisedOpen, asks, elsewhereNeedsYou(rest, state.agents, front));
  const rows: { id: string; place: string | null }[] = [];
  const append = (agent: AgentRow, place: string | null = null) => rows.push({ id: agent.pane_id, place });
  for (const row of projects) {
    if (row.kind !== "raised" || folds.raisedFolded?.includes(row.group)) continue;
    for (const line of standOwnAsks(row.agents, row.asks, front, (item) => item.deviceId ?? front, (item) => item.agent.state.request_since)) {
      if ("row" in line) append(line.row.agent);
      else rows.push({ id: ownAskRowId(line.own), place: null });
    }
    if (row.expanded) for (const item of row.more) append(item.agent);
  }
  const collapsed = rest?.ui_state?.session_collapsed_checkout_ids ?? [];
  const treeAgents = everyPaneAgent(state.agents, rest?.status?.remote);
  const checkout = (workspace: Workspace, value: Checkout) => {
    const grouped = sidebarTabGroups(value, workspace.device_id, sidebarRows(workspace, treeAgents).checkouts.get(value.id) ?? [], agents);
    // A group's segments as the tree draws them after its folds: a folded thread tab's sessions and the sleeping threads' fold take none (`drawnCollection`).
    const ordered = value.agent_groups && !collapsed.includes(value.id) ? sidebarNamedGroups(value, grouped, agents).filter(({ group }) => !groupClosed.has(groupFoldKey(workspace.device_id, value.id, group.id))).flatMap((collection) => drawnSegments(drawnCollection(value, workspace.device_id, collection, groupClosed))) : grouped;
    for (const row of ordered.flatMap((group) => group.rows)) {
      // Digits number the roots; an opened root's children and grandchildren take none.
      if (row.depth === 0 && (!collapsed.includes(value.id) || asksOperator(row.agent))) append(row.agent, value.id);
    }
  };
  for (const row of projects) {
    if (row.kind !== "workspace") continue;
    const workspace = row.workspace;
    // The pinned sessions stand right under the project's row, whether it is open or folded.
    for (const { agent, depth } of sidebarRows(workspace, treeAgents).pinned) if (depth === 0) append(agent, pinnedPlace(workspace));
    const folder = folderCheckout(workspace);
    if (folder) {
      // A folder has no project fold of its own, only the sleeping one (D-03).
      const asleep = workspace.agent_presence?.asleep;
      if (!workspace.session_folds?.cleanup.includes(folder.id) && (!asleep || asleep.expanded)) checkout(workspace, folder);
      continue;
    }
    if (!projectExpanded(workspace)) continue;
    // A checkout Hide AI made with no operator agent in it has no row, so the numbers follow the drawing without a rule of their own.
    for (const value of activeCheckouts(workspace)) checkout(workspace, value);
    if (workspace.session_folds?.empty_open) for (const value of workspace.checkouts.filter((value) => workspace.session_folds!.empty.includes(value.id))) checkout(workspace, value);
    if (workspace.inactive_checkouts.expanded) for (const value of inactiveCheckouts(workspace)) checkout(workspace, value);
  }
  for (const workspace of workspaces) if (workspace.session_folds?.cleanup_open) for (const value of workspace.checkouts.filter((value) => workspace.session_folds!.cleanup.includes(value.id))) checkout(workspace, value);
  return rows;
}

/** Where a pinned session's row stands, as `checkout` ids name the other rows' places. */
export function pinnedPlace(workspace: Pick<Workspace, "id">): string {
  return `pinned:${workspace.id}`;
}

/** Sidebar order is the actual drawn order, including each open fold: each numbered line's id, a pane or an own line's. */
export function agentListOrder(state: NumberedState, folds: Pick<SidebarFolds, "raisedOpen" | "raisedFolded"> = { raisedOpen: [] }, groupClosed: ReadonlySet<string> = useGroupFolds.getState().closed): string[] {
  return sidebarLineOrder(state, folds, groupClosed).map(({ id }) => id);
}

/** A line gets a keycap only at its first visible appearance: a pane raised in 내 차례 keeps it there, not in its checkout too. */
export function sidebarAgentNumbers(state: NumberedState, folds: Pick<SidebarFolds, "raisedOpen" | "raisedFolded">, groupClosed: ReadonlySet<string> = useGroupFolds.getState().closed) {
  const entries = sidebarLineOrder(state, folds, groupClosed);
  const numbers = numberedPanes(entries.map(({ id }) => id));
  const first = new Map<string, string | null>();
  for (const { id, place } of entries) if (!first.has(id)) first.set(id, place);
  return (id: string, place: string | null) => first.has(id) && first.get(id) === place ? numberOf(numbers, id) : null;
}

/** Which sidebar list ⌥n counts: the one the `프로젝트 | 태스크` switch shows, whether or not the sidebar is open. */
export function numberedList(rest: SnapshotRest | null): "projects" | "tasks" {
  return sidebarLensOf(rest?.ui_state?.sidebar_lens);
}

/**
 * The 태스크 list's rows top to bottom as the page draws them (PRD
 * sidebar-task-lens B4-B6), each by `taskRowId`: each group's, the ones of the
 * 쉬는 중 and 정리할 것 folds the page opened, a task's children never among them.
 */
export function taskListOrder(state: NumberedState, taskFoldsOpen: readonly string[]): string[] {
  const { rest } = state;
  const front = frontDeviceId(rest);
  const view = rest?.ui_state?.task_view ?? "status";
  const { project, scope, lines, rests } = frontTasks(ownLineState(state), front);
  // Another device's task takes no number, but the rows after it stand by it.
  const elsewhere = project ? [] : elsewhereTasks(tileDevices(rest, front), front, (id) => id);
  const list = taskList(scope?.tasks, front, agentsByPane(everyPaneAgent(state.agents, rest?.status?.remote)), listedCatalog(rest), view, [], lines, elsewhere, rests, rest?.ui_state?.task_pr_only === true);
  return drawnRows(taskSections(list, view, new Set(taskFoldsOpen))).map(taskRowId);
}

/** The lines with no agent row of their own among the rows ⌥n numbers now, by which a press finds the one it names. */
export function numberedOwnAsks(state: NumberedState): OwnAsk[] {
  const front = frontDeviceId(state.rest);
  if (numberedList(state.rest) === "projects") return frontOwnAsks(ownLineState(state), front);
  const { lines, rests } = frontTasks(ownLineState(state), front);
  return [...lines, ...rests];
}

/** The line at each ⌥n now, by its pane or its own id: the 태스크 list's rows while the switch shows that list, else the 프로젝트 list's roots. */
export function sidebarNumbers(state: NumberedState, folds: SidebarFolds): Map<Digit, string> {
  return numberedList(state.rest) === "tasks" ? numberedPanes(taskListOrder(state, folds.taskFoldsOpen)) : numberedPanes(agentListOrder(state, folds));
}

/** The number ⌥n selects an agent by now, or null past the ninth row. */
export function agentNumber(state: NumberedState, paneId: string, folds: SidebarFolds = { raisedOpen: [], taskFoldsOpen: [] }): Digit | null {
  return numberOf(sidebarNumbers(state, folds), paneId);
}
