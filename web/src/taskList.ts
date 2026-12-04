// The sidebar's 태스크 list as data (PRD sidebar-task-lens B4-B9): the rail's
// device's tasks in the core's order (`agent_scope.tasks` of the device),
// cut into the groups the list draws. The core decides each task's state and
// order for open tasks; this places a task under its state or its project,
// orders resting rows by the request age they display, and folds them.

import type { ProjectTasksScope, TaskCardScope, TaskState } from "./agentScope";
import { archivedProject } from "./archive";
import { runAutomationId } from "./hideAiOrigin";
import { ownAskGroup, ownAskProject, ownAskSince, standOwnAsks, type OwnAsk } from "./ownAsks";
import type { AgentRow, ArchivedSession, Device, TaskView, Workspace } from "./snapshot";

/**
 * The open groups of the 상태별 view and the bands of a 프로젝트별 group, in
 * the order they are drawn (status-marks D-22, B32): 내 차례 (a question, an
 * approval or a block), 읽을 것, whose tasks want the operator's look, 다시 볼 것
 * (PRD revisit-group D-01), a task the operator starred (a read ask rests
 * in 쉬는 중, operator decision 2026-11-23),
 * above 작업 중, whose tasks are in progress: the ones whose agent works first,
 * then the ones that wait on proven work (CI, children, a reply), since
 * neither asks anything of the operator.
 */
export type TaskGroupState = "needs_you" | "done" | "revisit" | "working";
export const TASK_GROUPS: readonly TaskGroupState[] = ["needs_you", "done", "revisit", "working"];

/** `device` and `deviceId`: the name and id of another device than the one in front, whose 내 차례 task this is (`elsewhereTasks`); null for the device's own. */
export type TaskEntry = { card: TaskCardScope; agent: AgentRow; project: Workspace | null; device: string | null; deviceId: string | null };

/** Another device's task in 내 차례, with that device's name for its row's chip. */
export type ElsewhereTask = { card: TaskCardScope; device: string; deviceId: string };

/** An archived root under `보관됨` (PRD session-archive B14, B15). */
export type ArchivedEntry = { row: ArchivedSession; project: Workspace | null };

export type TaskGroup = {
  /** `state:<state>` or `project:<id>`, also the folds' key. */
  key: string;
  state: TaskGroupState | null;
  project: Workspace | null;
  /** The open rows, band by band, each band in the core's order (B9). */
  entries: TaskEntry[];
  /**
   * The open rows cut by state in `TASK_GROUPS` order; a 상태별 group has one band, a 프로젝트별 group labels each (B32).
   * A band's `asks` are the items with no agent row the core counts in its state (`ownAskGroup`), drawn among its rows (`rows`).
   */
  bands: TaskBand[];
  /** Per state, the open rows and own-ask rows a project's head counts (B6). */
  counts: Partial<Record<TaskGroupState, number>>;
  resting: TaskEntry[];
  /** The items that rest with no agent row of their own, drawn in 쉬는 중 among its tasks (`restingRows`). */
  rests: OwnAsk[];
  cleanup: TaskEntry[];
  /** The project's archived roots, newest archived first, folded below 정리할 것 (프로젝트별 only). */
  archived: ArchivedEntry[];
};

/** One row of a band or of 쉬는 중 in the order drawn: a task, or an item with no agent row of its own (`OwnAsk`). */
export type BandRow = { kind: "task"; entry: TaskEntry } | { kind: "item"; own: OwnAsk };

export type TaskBand = { state: TaskGroupState; entries: TaskEntry[]; asks: OwnAsk[]; rows: BandRow[] };

/** The rows a band or a group draws: its tasks and its own-ask rows. */
export function rowCount(bands: readonly TaskBand[]): number {
  return bands.reduce((sum, band) => sum + band.entries.length + band.asks.length, 0);
}

export type TaskList = {
  /** The device's own open tasks, the folded ones and other devices' not counted. */
  total: number;
  groups: TaskGroup[];
  /** The 상태별 view's folds, drawn once under every group; `보관됨` the very last. */
  resting: TaskEntry[];
  rests: OwnAsk[];
  cleanup: TaskEntry[];
  archived: ArchivedEntry[];
};

/** Which open group a state stands in: a block is the operator's turn (B32), and a wait is work in progress. */
export function groupOf(state: TaskState): TaskGroupState | "resting" | "cleanup" {
  return state === "blocked" ? "needs_you" : state === "waiting" ? "working" : state;
}

/** A group's open rows in the core's order, a working agent's above a waiting one's. */
function inGroup(open: readonly TaskEntry[], state: TaskGroupState): TaskEntry[] {
  const entries = open.filter(({ card }) => groupOf(card.state) === state);
  return state === "working" ? [...entries.filter(({ card }) => card.state !== "waiting"), ...entries.filter(({ card }) => card.state === "waiting")] : entries;
}

/** A band of `state`, holding the `asks` the core counts in it: 내 차례's, and 읽을 것's once automation results (`ownAskGroup`). */
function band(state: TaskGroupState, entries: TaskEntry[], asks: readonly OwnAsk[], deviceId: string): TaskBand {
  const held = asks.filter((own) => ownAskGroup(own) === state);
  return { state, entries, asks: held, rows: bandRows(entries, held, deviceId) };
}

/** A band's rows in the order drawn: the own asks stand among the tasks by `standOwnAsks`'s rule, and an unread task waits since its request. The tasks keep the core's order (each ask newest first). */
function bandRows(entries: readonly TaskEntry[], asks: readonly OwnAsk[], deviceId: string): BandRow[] {
  return standOwnAsks(entries, asks, deviceId, (entry) => entry.deviceId ?? deviceId, (entry) => (entry.card.state === "needs_you" ? entry.agent.state.request_since : null))
    .map((line): BandRow => ("own" in line ? { kind: "item", own: line.own } : { kind: "task", entry: line.row }));
}

/**
 * The list for one view. A card whose root row the snapshot no longer holds
 * is left out until it does, rather than drawn without a title. `asks`
 * are the device's items with no agent row (`ownAsks.ts`): its missions and
 * automations that are their own Needs You item, drawn in 내 차례 with the
 * tasks, and its once automations' results, drawn in 읽을 것 (`ownAskGroup`),
 * under their project in 프로젝트별 (an automation under none). `elsewhere` are other devices' 내 차례 tasks,
 * after the device's own in 내 차례 and under their own projects in 프로젝트별
 * (operator decision 2026-11-08); the total leaves them out. `rests` are the
 * automation runs the operator looked at after they came to Needs You or
 * 읽을 것 (`automationRests`) and the Hide Bot lines the operator read
 * (`deskRests`), in 쉬는 중 with no project; an automation that stands in
 * either, by a run's row or its own line, rests nowhere else, so the list
 * draws it once.
 */
export function taskList(tasks: ProjectTasksScope | null | undefined, deviceId: string, rows: ReadonlyMap<string, AgentRow>, projects: readonly Workspace[], view: TaskView, archivedRows: readonly ArchivedSession[] = [], asks: readonly OwnAsk[] = [], elsewhere: readonly ElsewhereTask[] = [], rests: readonly OwnAsk[] = []): TaskList {
  const byCheckout = new Map(projects.flatMap((project) => project.checkouts.map((checkout) => [checkout.id, project] as const)));
  const entries: TaskEntry[] = [];
  const cards = [...(tasks?.cards ?? []).map((card) => ({ card, device: null, deviceId: null })), ...elsewhere];
  for (const { card, device, deviceId: from } of cards) {
    const agent = rows.get(card.root);
    if (!agent) continue;
    entries.push({ card, agent, device, deviceId: from, project: card.checkouts.map((id) => byCheckout.get(id)).find((row) => row !== undefined) ?? null });
  }
  const open = entries.filter(({ card }) => card.state !== "resting" && card.state !== "cleanup");
  const resting = entries.filter(({ card }) => card.state === "resting").sort(restingOrder);
  const cleanup = entries.filter(({ card }) => card.state === "cleanup");
  const archived = archivedRows.map((row) => ({ row, project: archivedProject(row, projects) }));
  const inTurn = new Set([...open.filter(({ card }) => groupOf(card.state) === "needs_you").map(({ agent }) => runAutomationId(agent)), ...asks.map(automationOf)]);
  const restingItems = rests.filter((own) => {
    const automation = automationOf(own);
    return automation === null || !inTurn.has(automation);
  });
  if (view === "status") {
    const groups = TASK_GROUPS.map((state) => {
      const entries = inGroup(open, state);
      return { key: `state:${state}`, state, project: null, entries, bands: [band(state, entries, asks, deviceId)], counts: {}, resting: [], rests: [], cleanup: [], archived: [] };
    }).filter((group) => rowCount(group.bands) > 0);
    return { total: open.filter((entry) => entry.device === null).length, groups, resting, rests: restingItems, cleanup, archived };
  }
  // One group per project, the projects that ask first, then in the order their first task stands (B6).
  const order: (Workspace | null)[] = [];
  const askProject = (own: OwnAsk) => projects.find((project) => project.id === ownAskProject(own)) ?? null;
  for (const { project } of entries) if (!order.includes(project)) order.push(project);
  for (const own of [...asks, ...restingItems]) if (!order.includes(askProject(own))) order.push(askProject(own));
  // A project whose sessions are all archived still stands, after the ones with work.
  for (const { project } of archived) if (!order.includes(project)) order.push(project);
  const asking = (project: Workspace | null) => asks.some((own) => ownAskGroup(own) === "needs_you" && askProject(own) === project) || open.some((entry) => entry.project === project && groupOf(entry.card.state) === "needs_you");
  const sorted = [...order.filter(asking), ...order.filter((project) => !asking(project))];
  const groups = sorted.map((project) => {
    const mine = (list: TaskEntry[]) => list.filter((entry) => entry.project === project);
    const shown = mine(open);
    const asked = asks.filter((own) => askProject(own) === project);
    const bands = TASK_GROUPS.map((state) => band(state, inGroup(shown, state), asked, deviceId)).filter((band) => rowCount([band]) > 0);
    const counts: Partial<Record<TaskGroupState, number>> = Object.fromEntries(bands.map((band) => [band.state, rowCount([band])]));
    return { key: `project:${project?.id ?? ""}`, state: null, project, entries: bands.flatMap((band) => band.entries), bands, counts, resting: mine(resting), rests: restingItems.filter((own) => askProject(own) === project), cleanup: mine(cleanup), archived: archived.filter((entry) => entry.project === project) };
  });
  return { total: open.filter((entry) => entry.device === null).length, groups, resting: [], rests: [], cleanup: [], archived: [] };
}

/** The automation an item is about; null for a mission's or a Hide Bot thread's. */
function automationOf(own: OwnAsk): string | null {
  return own.kind === "mission" || own.kind === "desk" ? null : own.ask.automation.id;
}

/**
 * The rows of 쉬는 중 in the order drawn: its tasks in `restingOrder`, and
 * each item among them by when its run ended, newest first, as the tasks stand
 * by the time they show, so the ages read in order down the fold; an item
 * stands before a row with no known time.
 */
export function restingRows(entries: readonly TaskEntry[], items: readonly OwnAsk[]): BandRow[] {
  const waiting = [...items].sort((a, b) => ownAskSince(b) - ownAskSince(a));
  const rows: BandRow[] = [];
  let next = 0;
  for (const entry of entries) {
    while (next < waiting.length && ownAskSince(waiting[next]!) >= (restingSince(entry) ?? -Infinity)) rows.push({ kind: "item", own: waiting[next++]! });
    rows.push({ kind: "task", entry });
  }
  for (const own of waiting.slice(next)) rows.push({ kind: "item", own });
  return rows;
}

/**
 * The time a resting row shows and stands by: a read ask's since its ask
 * (operator decision 2026-11-14), every other row's its latest actual prompt.
 */
export function restingSince({ agent, card }: TaskEntry): number | null | undefined {
  return card.read === true ? (agent.revisit?.since_unix_ms ?? agent.last_prompt_at_unix_ms) : agent.last_prompt_at_unix_ms;
}

/**
 * The order of 쉬는 중: newest first by the time each row shows, a read ask
 * among the rest rather than above them (operator decision 2026-11-26,
 * replacing the read asks first of 2026-11-23), so the order matches the age
 * on each row; unknown times stand last and equal times keep their order.
 */
function restingOrder(a: TaskEntry, b: TaskEntry): number {
  const at = restingSince(a);
  const bt = restingSince(b);
  if (at == null) return bt == null ? 0 : 1;
  if (bt == null) return -1;
  return bt - at;
}

/** A fold's key in the page's open set (B5): `rest:`, `cleanup:` or `archived:` and the group it belongs to, the empty group being the 상태별 view's folds under every group. */
export function taskFoldKey(kind: "rest" | "cleanup" | "archived", group: string): string {
  return `${kind}:${group}`;
}

export type TaskSection = {
  group: TaskGroup;
  /** The group's open rows, then the rows of each of its folds the page opened (프로젝트별 only). */
  resting: TaskEntry[];
  rests: OwnAsk[];
  cleanup: TaskEntry[];
  archived: ArchivedEntry[];
};

export type TaskSections = {
  sections: TaskSection[];
  /** The 상태별 view's folds under every group, their rows only while open. */
  resting: TaskEntry[];
  rests: OwnAsk[];
  cleanup: TaskEntry[];
  archived: ArchivedEntry[];
};

/**
 * What the list draws for one page: every group's rows and the rows of the
 * folds in `open`. The list draws from this, and the ⌥n numbers read it, so
 * a number always names a row the operator can see.
 */
export function taskSections(list: TaskList, view: TaskView, open: ReadonlySet<string>): TaskSections {
  const folded = <T,>(entries: T[], key: string): T[] => (open.has(key) ? entries : []);
  const sections = list.groups.map((group) => ({
    group,
    resting: view === "project" ? folded(group.resting, taskFoldKey("rest", group.key)) : [],
    rests: view === "project" ? folded(group.rests, taskFoldKey("rest", group.key)) : [],
    cleanup: view === "project" ? folded(group.cleanup, taskFoldKey("cleanup", group.key)) : [],
    archived: view === "project" ? folded(group.archived, taskFoldKey("archived", group.key)) : [],
  }));
  return {
    sections,
    resting: view === "status" ? folded(list.resting, taskFoldKey("rest", "")) : [],
    rests: view === "status" ? folded(list.rests, taskFoldKey("rest", "")) : [],
    cleanup: view === "status" ? folded(list.cleanup, taskFoldKey("cleanup", "")) : [],
    archived: view === "status" ? folded(list.archived, taskFoldKey("archived", "")) : [],
  };
}

/**
 * The device's own task rows top to bottom as the page draws them, a task's
 * children and other devices' 내 차례 rows not among them: what ⌥1 to ⌥9 count.
 */
export function drawnTasks(drawn: TaskSections): TaskEntry[] {
  return [...drawn.sections.flatMap(({ group, resting, cleanup }) => [...group.entries, ...resting, ...cleanup]), ...drawn.resting, ...drawn.cleanup].filter((entry) => entry.device === null);
}

/**
 * The 내 차례 tasks of `devices` but `frontId`, in their order and each
 * device's own, with the device's name: the devices are the ones the front
 * device's tile counts (`tileDevices`, operator decision 2026-12-03), so this
 * is this computer's work on a connected paired machine while this computer
 * is in front, and nothing while any other device is.
 */
export function elsewhereTasks(devices: readonly Device[], frontId: string, name: (deviceId: string) => string): ElsewhereTask[] {
  return devices.flatMap((device) => device.id === frontId ? [] : (device.agent_scope.tasks?.cards ?? []).filter((card) => groupOf(card.state) === "needs_you").map((card) => ({ card, device: name(device.id), deviceId: device.id })));
}
