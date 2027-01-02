import { expect, it } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import type { TaskCardScope, TaskGroup } from "./agentScope";
import { dropOf } from "./boardDrop";
import { ALL_CARDS, boardChips, boardOf, groupCount, type BoardRow } from "./boardModel";
import type { OwnAsk } from "./ownAsks";
import type { TodoColumn, TodoSnapshot, Workspace } from "./snapshot";
import { taskList, type BandRow } from "./taskList";
import type { Todo } from "./todos";

// The board is the sidebar's 태스크 list in four columns (docs/ui-behavior/task-board.md): each row of its 내 차례,
// 읽을 것 and 작업 중 stands in one column, once and in the list's order, whatever kind it is.

const project = (id: string) => ({ id, label: id, path: `/${id}`, device_id: "local", agent_scope: emptyScope(), checkouts: [{ id: `${id}-main` }] }) as unknown as Workspace;
const SHOP = project("shop");
const COURSE = project("course");
const card = (root: string, group: TaskGroup, home: Workspace = SHOP): TaskCardScope => ({ root, group, state: group, members: [root], checkouts: [`${home.id}-main`], recency: "" });
const own = (kind: OwnAsk["kind"], group: "needs_you" | "done" | "working", at: number): OwnAsk =>
  ({ kind, group, ask: { mission: { id: "m1", workspace_id: "course", device_id: "local" }, automation: { id: `${kind}-1` }, thread: at, peer: "mini", device_id: "local", since_unix_ms: at } }) as unknown as OwnAsk;
const todo = (title: string, column: TodoColumn, home: Workspace | null): Todo => ({ column, project: home, task: { key: title, title, column } as TodoSnapshot });

const cards = [card("ask", "needs_you"), card("read", "done"), card("star", "revisit"), card("works", "working", COURSE), card("rest", "resting"), card("clean", "cleanup")];
const items = [own("mission", "needs_you", 9), own("automation", "needs_you", 8), own("desk", "needs_you", 7), own("peer_update", "needs_you", 6), own("automation_look", "done", 5), own("desk_thread", "done", 4), own("desk_thread", "working", 3)];
const rows = new Map(cards.map(({ root }) => [root, legacyAgentRow({ pane_id: root, state: undefined })]));
const list = taskList({ cards, needs_you: 1, recency: "" }, "local", rows, [SHOP, COURSE], "status", [], items);
const todos = [todo("photo", "todo", SHOP), todo("dentist", "todo", null), todo("receipt", "ended_today", SHOP), todo("old", "past", COURSE)];
const nobody = { needs_you: [], done: [] };
const names = (group: { rows: readonly (BoardRow | BandRow)[] }) => group.rows.map((row) => (row.kind === "task" ? row.entry.card.root : row.kind === "todo" ? row.todo.task.key : `${row.own.kind}:${row.own.ask.since_unix_ms}`));

it("stands every kind of row of 내 차례, 읽을 것 and 작업 중 in its column once, in the list's order, and nothing else of the list", () => {
  const board = boardOf(list, todos, nobody, ALL_CARDS);
  const listed = (state: TaskGroup) => list.groups.filter((group) => group.state === state).flatMap((group) => group.bands.flatMap((band) => names(band)));
  expect(board.turn.map(({ state }) => state)).toEqual(["needs_you", "done"]);
  expect(board.turn.map(names)).toEqual([listed("needs_you"), listed("done")]);
  expect(names(board.working)).toEqual(listed("working"));
  const all = [...board.turn.flatMap(names), ...names(board.working)];
  expect([...all].sort()).toEqual(["ask", "automation:8", "automation_look:5", "desk:7", "desk_thread:3", "desk_thread:4", "mission:9", "peer_update:6", "read", "works"]);
  expect([board.todo, board.ended, board.past].map((column) => column.map(({ task }) => task.key))).toEqual([["photo", "dentist"], ["receipt"], ["old"]]);
});

it("narrows to a project or to what has none, and offers only the chips that have a card", () => {
  const whole = boardOf(list, todos, nobody, ALL_CARDS);
  expect(boardChips(whole, [SHOP, COURSE, project("idle")])).toEqual({ own: true, projects: [SHOP, COURSE] });
  const shop = boardOf(list, todos, nobody, { kind: "project", id: "shop" });
  expect([...shop.turn.flatMap(names), ...names(shop.working)]).toEqual(["ask", "read"]);
  expect([...shop.todo, ...shop.ended, ...shop.past].map(({ task }) => task.key)).toEqual(["photo", "receipt"]);
  const mine = boardOf(list, todos, nobody, { kind: "own" });
  expect([...mine.turn, mine.working].map(groupCount)).toEqual([0, 0, 0]);
  expect(mine.todo.map(({ task }) => task.key)).toEqual(["dentist"]);
  // 지난 일 alone holds no chip: nothing of it is in sight.
  expect(boardChips(boardOf(taskList(null, "local", rows, [COURSE], "status"), [todo("old", "past", COURSE)], nobody, ALL_CARDS), [COURSE])).toEqual({ own: false, projects: [] });
});

it("stands a to-do and its agent as one card, in the to-do's column, and one being started with no row yet first", () => {
  const held = (title: string, column: TodoColumn, pane?: string): Todo => { const one = todo(title, column, SHOP); return { ...one, task: { ...one.task, pane_id: pane } }; };
  const mine = [held("asked", "turn", "ask"), held("making", "working"), held("made", "working", "works"), held("receipt", "ended_today", "read"), held("photo", "todo")];
  const board = boardOf(list, mine, nobody, ALL_CARDS);
  const of = (rows: readonly BoardRow[]) => rows.flatMap((row) => (row.kind === "item" ? [] : [[row.kind === "task" ? row.entry.card.root : null, row.todo?.task.key ?? null]]));
  expect(board.turn.map(({ rows }) => of(rows))).toEqual([[["ask", "asked"]], []]);
  expect(of(board.working.rows)).toEqual([[null, "making"], ["works", "made"]]);
  expect(board.ended.map(({ task }) => task.key)).toEqual(["receipt"]);
  expect(board.todo.map(({ task }) => task.key)).toEqual(["photo"]);
});

it("takes a drop only where it hands over, ends or brings back", () => {
  const drops = (from: TodoColumn) => (["todo", "working", "ended"] as const).map((to) => dropOf(from, to));
  expect(drops("todo")).toEqual([null, "hand", "end"]);
  expect(drops("turn")).toEqual([null, null, "end"]);
  expect(drops("working")).toEqual([null, null, "end"]);
  expect(drops("ended_today")).toEqual(["reopen", null, null]);
  expect(drops("past")).toEqual(["reopen", null, null]);
});
