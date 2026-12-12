// The list beside a Workspace's desk (operator decision 2026-12-11, mockup ②-b of agents/runs/focus-list-column): a Hide
// Bot thread's list for the session in use, the pane focus mode shows or else the one the keyboard was last on, so the
// usual screen, focus mode and a thread draw one list. Pressing another pane moves it there; there is no switcher of its
// own. This module only hands that pane's facts to `threadList`, which places them as it places a thread's: its children
// as the sessions it started, the mission it conducts, its pull requests, and the desk's tabs the operator opened. Its
// Views stand apart in the shape the core sends a pane's (`feedback.opened`), drawn by the same 볼 것 group.

import { childrenOf } from "./components/agent-tree-popover";
import { rowPulls } from "./prMark";
import type { AgentRow, Mission, OpenedView, RowMark, ViewDisplaySnapshot } from "./snapshot";
import { threadList, type ListSession, type ThreadListModel } from "./threadList";

export type PaneList = {
  pane: string;
  /** Its sidebar row's name, or a shell's title. */
  name: string;
  /** Its agent's kind, whose logo names it at the list's head; null for a shell. */
  agent: string | null;
  /** What it made as a thread's list places it, its Views left out. */
  model: ThreadListModel;
  /** The Views it opened, as its `뷰 N` menu lists them, newest open first. */
  views: OpenedView[];
  /** Every line of the list. */
  count: number;
};

export type PaneListInput = {
  /** The session in use, with a shell's title; null while the desk's tab has none. */
  pane: { id: string; title: string } | null;
  rows: ReadonlyMap<string, AgentRow>;
  /** The Workspace's Views by the pane that opened them (`feedback.opened`). */
  views: readonly OpenedView[];
  /** The mission the pane conducts. */
  mission: Mission | null;
  /** A child's state in the task list's words. */
  words: (mark: RowMark | null) => string;
  /** The desk: the place the core keeps it at and its tabs in the order its areas hold them. */
  desk: { device_id: string; path: string; displays: readonly ViewDisplaySnapshot[] } | null;
};

/**
 * The list of the session in use, or null while it made nothing: then the desk takes the width, the operator's own
 * tabs standing on its strip alone, since a column of them would only repeat it.
 */
export function paneList(input: PaneListInput): PaneList | null {
  if (!input.pane) return null;
  const pane = input.pane.id;
  const row = input.rows.get(pane);
  const views = input.views.filter((view) => view.pane_id === pane);
  // Its direct children, in the order its children chip's tree lists them (`childrenOf`), are the sessions it started.
  const children = row ? childrenOf(row, input.rows) : [];
  const lines = new Map(children.map((child): [string, ListSession] => [child.pane_id, { pane: child.pane_id, name: child.identity_label, mark: child.mark, read: false, words: input.words(child.mark), ended: false, agent: child.agent_kind, rank: child.state.tree_rank }]));
  const missions = row && input.mission ? [input.mission] : [];
  const pulls = row ? rowPulls(row) : [];
  if (views.length + missions.length + children.length + pulls.length === 0) return null;
  // The tabs no pane owns are the operator's, at the foot as a thread's own files are; a file its Views already show is
  // left out, its changes and the rest kept.
  const shown = new Set(views.map((view) => view.path).filter(Boolean));
  const desk = input.desk ? { ...input.desk, displays: input.desk.displays.filter((display) => !display.owner_pane && !(display.kind === "file" && shown.has(display.path))) } : null;
  const model = threadList({ outputs: [], more: false, stamps: new Map(), missions, started: children.map((child) => child.pane_id), opened: [], lines, cleared: new Set(), pulls, desk });
  return { pane, name: row?.identity_label ?? input.pane.title, agent: row?.agent_kind ?? null, model, views, count: model.count + views.length };
}
