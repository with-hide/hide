// The task board as data: the sidebar's 태스크 list (`taskList`) cut into the
// board's four columns (docs/ui-behavior/task-board.md). 내 차례 is the
// list's 내 차례 and then its 읽을 것, 작업 중 its 작업 중, both in the list's
// own order; the operator's to-dos stand each in the column the core stands it
// in, one with its agent's row as that row's one card. Nothing here decides
// where a card stands.

import { peerCount, type PeerMachine } from "./guestWork";
import { ownAskProject } from "./ownAsks";
import type { TaskGroup } from "./agentScope";
import type { SnapshotRest, Workspace } from "./snapshot";
import type { BandRow, TaskGroupState, TaskList } from "./taskList";
import type { Todo } from "./todos";

/** What the chips at the top narrow the board to: everything, the to-dos of no project, or one project. */
export type BoardChip = { kind: "all" } | { kind: "own" } | { kind: "project"; id: string };

export const ALL_CARDS: BoardChip = { kind: "all" };

/** One card of a column the list shares: its row, with the to-do its agent works on, or a to-do with no row yet. */
export type BoardRow = (BandRow & { todo: Todo | null }) | { kind: "todo"; todo: Todo };

/** A group of the list on the board, with the connected machines' own rows that stand after this computer's. */
export type BoardGroup = { state: TaskGroupState; rows: BoardRow[]; peers: readonly PeerMachine[] };

export type Board = {
  turn: BoardGroup[];
  working: BoardGroup;
  todo: Todo[];
  ended: Todo[];
  past: Todo[];
};

/** How many cards a group counts, as the list's head counts its rows. */
export function groupCount({ rows, peers }: BoardGroup): number {
  return rows.length + peerCount(peers);
}

function rowProject(row: BoardRow): string | null {
  return row.kind === "todo" ? (row.todo.project?.id ?? null) : row.kind === "task" ? (row.entry.project?.id ?? null) : ownAskProject(row.own);
}

const ENDED = new Set(["ended_today", "past"]);

/** The board of `list` (상태별, unfiltered) and `todos`, narrowed to `chip`. A connected machine's own rows name no project of this computer, so only 전체 has them. */
export function boardOf(list: TaskList, todos: readonly Todo[], peers: { needs_you: readonly PeerMachine[]; done: readonly PeerMachine[] }, chip: BoardChip): Board {
  const byPane = new Map(todos.flatMap((todo) => (todo.task.pane_id ? [[todo.task.pane_id, todo] as const] : [])));
  const todoOf = (row: BandRow) => (row.kind === "task" ? (byPane.get(row.entry.agent.pane_id) ?? null) : null);
  const drawn = new Set<Todo>();
  const group = (state: TaskGroupState, of: readonly PeerMachine[] = []): BoardGroup => ({
    state,
    rows: list.groups.filter((one) => one.state === state).flatMap((one) => one.bands.flatMap((band) => band.rows))
      .map((row): BoardRow => ({ ...row, todo: todoOf(row) }))
      // The work of a to-do that ended is its card in 오늘 끝남, not its agent's last turn beside it.
      .filter((row) => !(row.todo && ENDED.has(row.todo.column)))
      .filter((row) => chip.kind === "all" || (chip.kind === "project" && rowProject(row) === chip.id))
      .map((row) => { if (row.todo) drawn.add(row.todo); return row; }),
    peers: chip.kind === "all" ? of : [],
  });
  const mine = todos.filter(({ project }) => chip.kind === "all" || (chip.kind === "own" ? project === null : project?.id === chip.id));
  // A to-do whose agent has no row in the list yet, as one being started, leads its column.
  const alone = (column: "turn" | "working") => mine.filter((todo) => todo.column === column && !drawn.has(todo)).map((todo): BoardRow => ({ kind: "todo", todo }));
  const turn = [group("needs_you", peers.needs_you), group("done", peers.done)];
  const working = group("working");
  return {
    turn: turn.map((one, index) => (index === 0 ? { ...one, rows: [...alone("turn"), ...one.rows] } : one)),
    working: { ...working, rows: [...alone("working"), ...working.rows] },
    todo: mine.filter(({ column }) => column === "todo"),
    ended: mine.filter(({ column }) => column === "ended_today"),
    past: mine.filter(({ column }) => column === "past"),
  };
}

/** The group the task of `paneId`, a task's own agent, stands in on whichever device holds it; null for any other pane. */
export function paneGroup(rest: SnapshotRest | null, paneId: string): TaskGroup | null {
  for (const device of rest?.navigator?.devices ?? []) {
    const card = device.agent_scope.tasks?.cards.find((one) => one.root === paneId);
    if (card) return card.group;
  }
  return null;
}

/** The chips that have a card on `board`, the whole one: 내 일 and the projects, in the catalog's order. */
export function boardChips(board: Board, projects: readonly Workspace[]): { own: boolean; projects: Workspace[] } {
  const todos = [...board.todo, ...board.ended];
  const held = new Set([...[...board.turn, board.working].flatMap(({ rows }) => rows.map(rowProject)), ...todos.map(({ project }) => project?.id ?? null)]);
  return { own: todos.some(({ project }) => project === null), projects: projects.filter((project) => held.has(project.id)) };
}
