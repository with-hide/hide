// The sidebar's 태스크 list as data (PRD sidebar-task-lens B4-B9): the rail's
// device's tasks in the core's order (`agent_scope.tasks` of the device),
// cut into the groups the list draws. The core decides each task's group and
// its order inside the group (`tasks::TaskGroup`, `tasks::Standing`), the
// phone's list included; this places a task under its group or its project
// and folds the resting ones.

import { taskRowSince } from "./rowSince";
import type { ProjectTasksScope, TaskCardScope } from "./agentScope";
import { archivedProject } from "./archive";
import { runAutomationId } from "./hideAiOrigin";
import { ownAskGroup, ownAskProject, ownAskRowId, ownAskSince, standByDevice, standByTime, type OwnAsk } from "./ownAsks";
import { prMarkParts, rowPulls } from "./prMark";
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
  /** How many rows in the full unfiltered task list (open, resting, cleanup and archived) carry a pull request. */
  prCount: number;
  groups: TaskGroup[];
  /** The 상태별 view's folds, drawn once under every group; `보관됨` the very last. */
  resting: TaskEntry[];
  rests: OwnAsk[];
  cleanup: TaskEntry[];
  archived: ArchivedEntry[];
};

/** A group's open rows in the core's order, which stands a working agent's above a waiting one's. */
function inGroup(open: readonly TaskEntry[], state: TaskGroupState): TaskEntry[] {
  return open.filter(({ card }) => card.group === state);
}

/** A band of `state`, holding the `asks` the core counts in it: 내 차례's, and 읽을 것's once automation results (`ownAskGroup`). */
function band(state: TaskGroupState, entries: TaskEntry[], asks: readonly OwnAsk[], deviceId: string): TaskBand {
  const held = asks.filter((own) => ownAskGroup(own) === state);
  return { state, entries, asks: held, rows: bandRows(state, entries, held, deviceId) };
}

/** A band's rows in the order drawn: device by device (`standByDevice`), the own asks stand among the tasks by the one rule the phone reads too (`standItems`), a 내 차례 task waiting since its request. The tasks keep the core's order (each ask newest first). */
function bandRows(state: TaskGroupState, entries: readonly TaskEntry[], asks: readonly OwnAsk[], deviceId: string): BandRow[] {
  return standByDevice(entries, asks, deviceId, (entry) => entry.deviceId ?? deviceId, (rows, held) => standItems(state, rows, held, (entry) => entry.agent.state.request_since, ownAskSince))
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
 * (operator decision 2026-11-08); the total leaves them out. `rests` are what
 * the core's notice list rests on the device (`listedRests`): the automation
 * runs the operator looked at after they came to Needs You or 읽을 것 and the
 * Hide Bot lines the operator read, in 쉬는 중 with no project; an automation that stands in
 * either, by a run's row or its own line, rests nowhere else, so the list
 * draws it once.
 */
/** Whether a live task row carries a pull request, read from the same PR list its PR mark draws. */
export function taskHasPullRequest(agent: AgentRow): boolean {
  return prMarkParts(rowPulls(agent)) !== null;
}

/** Whether an archived task row carries a pull request, read from the same PR list its PR mark draws. */
export function archivedHasPullRequest(row: ArchivedSession): boolean {
  return prMarkParts(row.members.flatMap((member) => member.pulls)) !== null;
}

export function taskList(tasks: ProjectTasksScope | null | undefined, deviceId: string, rows: ReadonlyMap<string, AgentRow>, projects: readonly Workspace[], view: TaskView, archivedRows: readonly ArchivedSession[] = [], asks: readonly OwnAsk[] = [], elsewhere: readonly ElsewhereTask[] = [], rests: readonly OwnAsk[] = [], onlyPrs = false): TaskList {
  const byCheckout = new Map(projects.flatMap((project) => project.checkouts.map((checkout) => [checkout.id, project] as const)));
  const entries: TaskEntry[] = [];
  const cards = [...(tasks?.cards ?? []).map((card) => ({ card, device: null, deviceId: null })), ...elsewhere];
  let prCount = 0;
  for (const { card, device, deviceId: from } of cards) {
    const agent = rows.get(card.root);
    if (!agent) continue;
    const hasPr = taskHasPullRequest(agent);
    if (hasPr) prCount += 1;
    if (onlyPrs && !hasPr) continue;
    entries.push({ card, agent, device, deviceId: from, project: card.checkouts.map((id) => byCheckout.get(id)).find((row) => row !== undefined) ?? null });
  }
  const open = entries.filter(({ card }) => card.group !== "resting" && card.group !== "cleanup");
  const resting = entries.filter(({ card }) => card.group === "resting");
  const cleanup = entries.filter(({ card }) => card.group === "cleanup");
  const archived = archivedRows.flatMap((row) => {
    const hasPr = archivedHasPullRequest(row);
    if (hasPr) prCount += 1;
    return !onlyPrs || hasPr ? [{ row, project: archivedProject(row, projects) }] : [];
  });
  const shownAsks = onlyPrs ? [] : asks;
  const shownRests = onlyPrs ? [] : rests;
  const inTurn = new Set([...open.filter(({ card }) => card.group === "needs_you").map(({ agent }) => runAutomationId(agent)), ...shownAsks.map(automationOf)]);
  const restingItems = shownRests.filter((own) => {
    const automation = automationOf(own);
    return automation === null || !inTurn.has(automation);
  });
  if (view === "status") {
    const groups = TASK_GROUPS.map((state) => {
      const entries = inGroup(open, state);
      return { key: `state:${state}`, state, project: null, entries, bands: [band(state, entries, shownAsks, deviceId)], counts: {}, resting: [], rests: [], cleanup: [], archived: [] };
    }).filter((group) => rowCount(group.bands) > 0);
    return { total: open.filter((entry) => entry.device === null).length, prCount, groups, resting, rests: restingItems, cleanup, archived };
  }
  // One group per project, the projects that ask first, then in the order their first task stands (B6).
  const order: (Workspace | null)[] = [];
  const askProject = (own: OwnAsk) => projects.find((project) => project.id === ownAskProject(own)) ?? null;
  for (const { project } of entries) if (!order.includes(project)) order.push(project);
  for (const own of [...shownAsks, ...restingItems]) if (!order.includes(askProject(own))) order.push(askProject(own));
  // A project whose sessions are all archived still stands, after the ones with work.
  for (const { project } of archived) if (!order.includes(project)) order.push(project);
  const asking = (project: Workspace | null) => shownAsks.some((own) => ownAskGroup(own) === "needs_you" && askProject(own) === project) || open.some((entry) => entry.project === project && entry.card.group === "needs_you");
  const sorted = [...order.filter(asking), ...order.filter((project) => !asking(project))];
  const groups = sorted.map((project) => {
    const mine = (list: TaskEntry[]) => list.filter((entry) => entry.project === project);
    const shown = mine(open);
    const asked = shownAsks.filter((own) => askProject(own) === project);
    const bands = TASK_GROUPS.map((state) => band(state, inGroup(shown, state), asked, deviceId)).filter((band) => rowCount([band]) > 0);
    const counts: Partial<Record<TaskGroupState, number>> = Object.fromEntries(bands.map((band) => [band.state, rowCount([band])]));
    return { key: `project:${project?.id ?? ""}`, state: null, project, entries: bands.flatMap((band) => band.entries), bands, counts, resting: mine(resting), rests: restingItems.filter((own) => askProject(own) === project), cleanup: mine(cleanup), archived: archived.filter((entry) => entry.project === project) };
  });
  return { total: open.filter((entry) => entry.device === null).length, prCount, groups, resting: [], rests: [], cleanup: [], archived: [] };
}

/** The automation an item is about; null for a mission's, a Hide Bot thread's, or a paired machine's update. */
function automationOf(own: OwnAsk): string | null {
  return own.kind === "mission" || own.kind === "desk" || own.kind === "desk_thread" || own.kind === "peer_update" ? null : own.ask.automation.id;
}

/**
 * The rows of 쉬는 중 in the order drawn: its tasks in the core's order, by the time each shows (`restingSince`), and
 * each item among them by when its run ended, newest first (`standItems`).
 */
export function restingRows(entries: readonly TaskEntry[], items: readonly OwnAsk[]): BandRow[] {
  return standItems("resting", entries, items, restingSince, ownAskSince).map((line): BandRow => ("item" in line ? { kind: "item", own: line.item } : { kind: "task", entry: line.row }));
}

/**
 * Where a group's items with no agent row of their own stand among its rows, the rule this list draws by and the phone's list
 * reads (operator decision 2026-12-07): newest first, by `standByTime`. In 쉬는 중 a row stands by the time it shows and an item
 * of that same time stands before it, so the ages read in order down the fold (`restingRows`); in 내 차례 a row stands by when it
 * began to wait, since its request; a row of any other group stands by no time, so its items lead it (`bandRows`, both).
 */
export function standItems<R, I>(group: TaskGroupState | "resting", rows: readonly R[], items: readonly I[], rowSince: (row: R) => number | null | undefined, itemSince: (item: I) => number): Array<{ item: I } | { row: R }> {
  return standByTime(rows, items, group === "resting" || group === "needs_you" ? rowSince : () => null, itemSince, group === "resting");
}

/**
 * The time a resting row shows and stands by: a read ask's since its ask
 * (operator decision 2026-11-14), every other row's its latest actual prompt.
 * The core orders the resting tasks by the same time (`tasks::Standing`).
 */
export function restingSince({ agent, card }: TaskEntry): number | null | undefined {
  return taskRowSince({ needsYou: false, read: card.read === true, request: null, revisit: agent.revisit?.since_unix_ms, prompt: agent.last_prompt_at_unix_ms });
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
 * The rows of the list top to bottom as the page draws them, a task's children and other devices' 내 차례 tasks not among
 * them: what ⌥1 to ⌥9 count. A mission's, an automation's or a Hide Bot thread's own row counts where it stands.
 */
export function drawnRows(drawn: TaskSections): BandRow[] {
  const tasks = (entries: readonly TaskEntry[]) => entries.map((entry): BandRow => ({ kind: "task", entry }));
  return [
    ...drawn.sections.flatMap(({ group, resting, rests, cleanup }) => [...group.bands.flatMap((band) => band.rows), ...restingRows(resting, rests), ...tasks(cleanup)]),
    ...restingRows(drawn.resting, drawn.rests),
    ...tasks(drawn.cleanup),
  ].filter((row) => row.kind === "item" || row.entry.device === null);
}

/** The id ⌥n numbers a row by: its pane's, or its own line's (`ownAskRowId`). */
export function taskRowId(row: BandRow): string {
  return row.kind === "item" ? ownAskRowId(row.own) : row.entry.agent.pane_id;
}

/**
 * The 내 차례 tasks of `devices` but `frontId`, in their order and each
 * device's own, with the device's name: the devices are the ones the front
 * device's tile counts (`tileDevices`, operator decision 2026-12-03), so this
 * is this computer's work on a connected paired machine while this computer
 * is in front, and nothing while any other device is.
 */
export function elsewhereTasks(devices: readonly Device[], frontId: string, name: (deviceId: string) => string): ElsewhereTask[] {
  return devices.flatMap((device) => device.id === frontId ? [] : (device.agent_scope.tasks?.cards ?? []).filter((card) => card.group === "needs_you").map((card) => ({ card, device: name(device.id), deviceId: device.id })));
}
