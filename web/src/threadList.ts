// A Hide Bot thread's list, the column of its left (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page
// rDxwRPDU0I, frames 1, 4, 5; mission-141 decisions D-A, D-B): what the thread opened, in five groups in a fixed order,
// 볼 것, 미션, 작업, PR, 브라우저, an empty one not drawn and a dot that lights never moving a row. Every value is one the
// core or the window already decided (the thread row's `made`, the missions' records, the sessions' marks and words, the
// thread desk's tabs); this module only places them, once, so the column and the head's toggle count the same lines.

import type { DeskOutput } from "./desk";
import type { Mission, RowMark, SessionPull, ViewDisplaySnapshot } from "./snapshot";

/** How many 볼 것 lines the list shows; the rest are one `이전 N개 ›` line (frame 4). */
export const VIEW_LINES = 5;

/** How many lines a folded group (PR, 브라우저) shows once unfolded, before its `더 보기` (frame 2, 많아지면 접기). */
export const FOLD_LINES = 3;

/** One session as the list draws it: its sidebar row's mark and the task list's word for it, or its card's when it ended. */
export type ListSession = {
  pane: string;
  name: string;
  mark: RowMark | null;
  read: boolean;
  words: string;
  /** Its card says it ended (failed, cancelled, closed, archived, moved out): the row is dimmed and `×` clears it. */
  ended: boolean;
};

export type ListMission = { mission: Mission; sessions: ListSession[] };

export type ThreadListModel = {
  /** The first `VIEW_LINES` of the thread's Views in the core's order (not looked at first, then the newest), and how many more there are. */
  views: { lines: DeskOutput[]; older: number; total: number; all: DeskOutput[] } | null;
  missions: ListMission[];
  work: ListSession[];
  pulls: SessionPull[];
  browser: ViewDisplaySnapshot[];
  /** Every line the list holds, folded ones included: the number the head's panel toggle wears. */
  count: number;
};

export type ThreadListInput = {
  /** `row.made.outputs`, which the core keeps one per file or page (`made.rs`, `shown_key`) in its order. */
  outputs: readonly DeskOutput[];
  /** The missions the thread records, as the store holds them, in the thread's order. */
  missions: readonly Mission[];
  /** The panes of the sessions the thread started, in the order it started them. */
  started: readonly string[];
  /** The sessions opened at this left, newest last (`DeskLeft.opened`). */
  opened: readonly string[];
  /** Each pane's line; a pane with none is not drawn (its row and its card are both gone). */
  lines: ReadonlyMap<string, ListSession>;
  /** The lines the operator cleared from this list with `×` (`listKey`). */
  cleared: ReadonlySet<string>;
  pulls: readonly SessionPull[];
  /** The thread desk's tabs. */
  displays: readonly ViewDisplaySnapshot[];
};

/**
 * The list of a thread. Under each mission its Conductor, then the workers opened at this left (D-A, D-B), and a session
 * placed there is never listed again in 작업, which holds the rest of the sessions the thread started. The desk's browser
 * tabs come newest first, the last one placed leading.
 */
export function threadList(input: ThreadListInput): ThreadListModel {
  const placed = new Set<string>();
  const line = (pane: string | null) => {
    if (pane === null || placed.has(pane)) return null;
    const found = input.lines.get(pane);
    if (!found || (found.ended && input.cleared.has(listKey({ session: pane })))) return null;
    placed.add(pane);
    return found;
  };
  const missions = input.missions.map((mission) => {
    const workers = new Set(mission.nodes.flatMap((node) => (node.pane_id ? [node.pane_id] : [])));
    const sessions = [line(mission.conductor.pane_id), ...input.opened.filter((pane) => workers.has(pane)).map(line)].filter((one): one is ListSession => one !== null);
    return { mission, sessions };
  });
  const work = input.started.map(line).filter((one): one is ListSession => one !== null);
  const outputs = input.outputs.filter((output) => !input.cleared.has(listKey({ view: output })));
  const total = outputs.length;
  const views = total > 0 ? { lines: outputs.slice(0, VIEW_LINES), older: Math.max(0, total - VIEW_LINES), total, all: outputs } : null;
  const browser = input.displays.filter((display) => display.kind === "browser").reverse();
  const count = total + missions.reduce((sum, one) => sum + 1 + one.sessions.length, 0) + work.length + input.pulls.length + browser.length;
  return { views, missions, work, pulls: [...input.pulls], browser, count };
}

/**
 * The key a line cleared with `×` is kept by (decision D-C): an ended session's pane; a View's id with whether it was
 * looked at then, so the View an agent opens again, which the core marks not looked at, comes back on the list.
 */
export function listKey(line: { session: string } | { view: Pick<DeskOutput, "id" | "seen"> }): string {
  return "session" in line ? `session:${line.session}` : `view:${line.view.seen ? "seen" : "new"}:${line.view.id}`;
}

/** Every display of an area tree, in the order the tree holds them. */
export function layoutDisplays<I>(node: { area: { displays: I[] } } | { split: { first: unknown; second: unknown } }): I[] {
  if ("area" in node) return node.area.displays;
  const split = node.split as { first: typeof node; second: typeof node };
  return [...layoutDisplays<I>(split.first), ...layoutDisplays<I>(split.second)];
}
