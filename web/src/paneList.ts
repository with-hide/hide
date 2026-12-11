// The list column beside a Workspace's desk (operator decision 2026-12-11, mockup ⑤ of
// agents/runs/focus-list-column): what each pane of the desk's Agent tab made, grouped by pane as a Hide Bot thread's
// list is by kind, the pane the operator is on open and every other folded to one line. Focus mode draws the same list,
// its left pane the open one. Every value is one the core or the window already decided (the pane's Views, the mission
// it conducts, its children's rows, its pull requests, the desk's tabs and who owns each); this module only places
// them, once, so the column, its rail and the tests count the same lines.

import { childrenOf } from "./components/agent-tree-popover";
import type { ListSession } from "./threadList";
import { rowPulls } from "./prMark";
import type { AgentRow, Mission, OpenedView, RowMark, SessionPull, ViewDisplaySnapshot } from "./snapshot";

/** How many 볼 것 lines an open pane shows before its `모두 보기`, as a thread's list shows before `이전 N개`. */
export const PANE_VIEW_LINES = 5;

/** One pane of the desk's Agent tab and what it made. */
export type PaneSection = {
  pane: string;
  /** Its sidebar row's name, or a shell's title. */
  name: string;
  /** Its agent's kind, whose logo stands beside its mark; null for a shell. */
  agent: string | null;
  /** Its sidebar row's mark; a shell's is the 볼 것 dot while a View it opened is not looked at. */
  mark: RowMark | null;
  /** The pane the operator is on: drawn open, every other folded to its head. */
  open: boolean;
  /** The Views it opened, as its `뷰 N` menu lists them. */
  views: OpenedView[];
  /** The mission it conducts. */
  mission: Mission | null;
  /** Its direct children, as its children chip lists them. */
  children: ListSession[];
  /** Its own and its descendants' pull requests, newest first. */
  pulls: SessionPull[];
  /** The lines under its head: the folded head's number. */
  count: number;
};

export type PaneListModel = {
  sections: PaneSection[];
  /** The desk's browser tabs no pane owns: what the operator opened there. */
  browser: ViewDisplaySnapshot[];
  /** The desk's file tabs no pane owns. */
  files: ViewDisplaySnapshot[];
  /**
   * Every line, and none while no pane made anything: the operator's own tabs alone would only repeat the desk's strip,
   * so they draw no column of their own.
   */
  count: number;
};

export type PaneListInput = {
  /** The panes of the desk's Agent tab, in its order, with a shell's title. */
  panes: readonly { id: string; title: string }[];
  /** The pane the list opens: focus mode's left pane, else the pane the keyboard was last on. */
  open: string | null;
  rows: ReadonlyMap<string, AgentRow>;
  /** The Workspace's Views by the pane that opened them (`feedback.opened`), newest open first. */
  views: readonly OpenedView[];
  /** The mission a pane conducts. */
  mission: (pane: string) => Mission | null;
  /** A child's state in the task list's words. */
  words: (mark: RowMark | null) => string;
  /** The desk's tabs, in the order its areas hold them. */
  displays: readonly ViewDisplaySnapshot[];
};

export function paneList(input: PaneListInput): PaneListModel {
  const sections = input.panes.flatMap((pane): PaneSection[] => {
    const row = input.rows.get(pane.id);
    const views = input.views.filter((view) => view.pane_id === pane.id);
    const mission = row ? input.mission(pane.id) : null;
    // In the order its children chip's tree lists them (`childrenOf`).
    const children = row ? childrenOf(row, input.rows).map((child): ListSession => ({ pane: child.pane_id, name: child.identity_label, mark: child.mark, read: false, words: input.words(child.mark), ended: false, agent: child.agent_kind })) : [];
    const pulls = row ? [...rowPulls(row)].sort((a, b) => b.number - a.number) : [];
    const count = views.length + (mission ? 1 : 0) + children.length + pulls.length;
    if (count === 0) return [];
    const mark = row ? row.mark : views.some((view) => view.unseen) ? "look" : null;
    return [{ pane: pane.id, name: row?.identity_label ?? pane.title, agent: row?.agent_kind ?? null, mark, open: pane.id === input.open, views, mission, children, pulls, count }];
  });
  // What the operator opened on the desk belongs to no pane: it stands at the foot, newest first, as a thread's does.
  const unowned = [...input.displays].reverse().filter((display) => !display.owner_pane);
  const browser = unowned.filter((display) => display.kind === "browser");
  const files = unowned.filter((display) => display.kind === "file");
  const count = sections.length === 0 ? 0 : sections.reduce((sum, section) => sum + 1 + section.count, 0) + browser.length + files.length;
  return { sections, browser, files, count };
}
