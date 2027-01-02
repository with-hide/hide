// The task board as data: the sidebar's 태스크 list (`taskList`) cut into the
// board's four columns (docs/ui-behavior/task-board.md). 내 차례 is the
// list's 내 차례 and then its 읽을 것, 작업 중 its 작업 중, both in the list's
// own order; 할 일 and 오늘 끝남 are the operator's to-dos, each in the column
// the core stands it in. Nothing here decides where a card stands.

import type { PeerMachine } from "./guestWork";
import { ownAskProject } from "./ownAsks";
import type { TaskGroup } from "./agentScope";
import type { SnapshotRest, Workspace } from "./snapshot";
import type { BandRow, TaskGroupState, TaskList } from "./taskList";
import type { Todo } from "./todos";

/** What the chips at the top narrow the board to: everything, the to-dos of no project, or one project. */
export type BoardChip = { kind: "all" } | { kind: "own" } | { kind: "project"; id: string };

export const ALL_CARDS: BoardChip = { kind: "all" };

/** A group of the list on the board, with the connected machines' own rows that stand after this computer's. */
export type BoardGroup = { state: TaskGroupState; rows: BandRow[]; peers: readonly PeerMachine[] };

export type Board = {
  turn: BoardGroup[];
  working: BoardGroup;
  todo: Todo[];
  ended: Todo[];
  past: Todo[];
};

/** How many cards a group counts, as the list's head counts its rows. */
export function groupCount({ rows, peers }: BoardGroup): number {
  return rows.length + peers.reduce((sum, { count }) => sum + count, 0);
}

function rowProject(row: BandRow): string | null {
  return row.kind === "task" ? (row.entry.project?.id ?? null) : ownAskProject(row.own);
}

/** The board of `list` (상태별, unfiltered) and `todos`, narrowed to `chip`. A connected machine's own rows name no project of this computer, so only 전체 has them. */
export function boardOf(list: TaskList, todos: readonly Todo[], peers: { needs_you: readonly PeerMachine[]; done: readonly PeerMachine[] }, chip: BoardChip): Board {
  const group = (state: TaskGroupState, of: readonly PeerMachine[] = []): BoardGroup => ({
    state,
    rows: list.groups.filter((one) => one.state === state).flatMap((one) => one.bands.flatMap((band) => band.rows)).filter((row) => chip.kind === "all" || (chip.kind === "project" && rowProject(row) === chip.id)),
    peers: chip.kind === "all" ? of : [],
  });
  const mine = todos.filter(({ project }) => chip.kind === "all" || (chip.kind === "own" ? project === null : project?.id === chip.id));
  return {
    turn: [group("needs_you", peers.needs_you), group("done", peers.done)],
    working: group("working"),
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
