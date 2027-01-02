// The operator's to-dos as the task board and the sidebar's `할 일` line read
// them: the core's one list (`navigator.task_board`, there only while the
// board is on), which says each one's column and stands them in order. This
// joins each to its project and leaves out another device's; nothing here
// orders them.

import { type IssueAnswer, type SnapshotRest, type TodoColumn, type TodoCriterion, type TodoSnapshot, type Workspace } from "./snapshot";

/** What an event names a to-do of no project's project with, and the folder such a to-do has. */
export const NO_PROJECT = "";

/** A to-do with its project; none for `내 일`. */
export type Todo = { task: TodoSnapshot; project: Workspace | null; column: TodoColumn };

const NONE: readonly Todo[] = [];

/** The core's answer to this window's own edit or start; none until it came, and again once newer ones took its place. */
export function issueAnswer(rest: SnapshotRest | null, requestId: string | null | undefined): IssueAnswer | null {
  return rest?.issue_work?.answers?.find((answer) => answer.request_id === requestId) ?? null;
}

/** The `workspace_id` an event names a to-do by. */
export function todoWorkspace(todo: Pick<Todo, "project">): string {
  return todo.project?.id ?? NO_PROJECT;
}

/** Whether the operator turned the board on in Settings › Labs. */
export function taskBoardOn(rest: SnapshotRest | null): boolean {
  return rest?.ui_state?.task_board === true;
}

/**
 * The to-dos of `deviceId` in the board's order: its projects', and on the core's own machine the ones of no project.
 * `projects` are the projects the list draws; one the list no longer has keeps its to-dos to itself.
 */
export function deviceTodos(rest: SnapshotRest | null, projects: readonly Workspace[], deviceId: string): readonly Todo[] {
  const board = rest?.navigator?.task_board;
  if (!board) return NONE;
  const byPath = new Map(projects.filter((project) => project.device_id === deviceId).map((project) => [project.path, project]));
  return board.todos.flatMap((task) => {
    if (task.device_id !== deviceId) return [];
    const project = task.project_path === NO_PROJECT ? null : byPath.get(task.project_path);
    return project === undefined ? [] : [{ task, project, column: task.column }];
  });
}

/** The to-do `key` names, wherever it stands now. */
export function todoOf(todos: readonly Todo[], open: { workspaceId: string; key: string }): Todo | null {
  return todos.find((todo) => todo.task.key === open.key && todoWorkspace(todo) === open.workspaceId) ?? null;
}

/** The projects of `deviceId` a to-do can go to: the ones this core keeps memos for (`sources`). */
export function todoProjects(projects: readonly Workspace[], deviceId: string): Workspace[] {
  return projects.filter((project) => project.device_id === deviceId && project.tasks?.sources.some((source) => source.kind === "local"));
}

/** Where the next to-do goes when the operator picks nothing: where the newest open one stands, else to no project. */
export function lastTodoProject(todos: readonly Todo[]): Workspace | null {
  return todos.find((todo) => todo.column === "todo")?.project ?? null;
}

/** Whether the file the to-dos are kept in could not be read, so their absence says nothing. */
export function todosUnread(rest: SnapshotRest | null): boolean {
  return rest?.navigator?.task_board?.unread === true;
}

/** A criterion as its field shows it, with the two fixed ones in `words`; empty while none is written. */
export function criterionText(criterion: TodoCriterion | null | undefined, words: { confirm: string; merge: string }): string {
  return !criterion ? "" : criterion.kind === "said" ? criterion.text : words[criterion.kind];
}

/** The criterion a field's words name: one of the fixed ones word for word, else the operator's own sentence, blank for none. */
export function criterionOf(text: string, words: { confirm: string; merge: string }): TodoCriterion {
  const said = text.trim();
  return said === words.confirm ? { kind: "confirm" } : said === words.merge ? { kind: "merge" } : { kind: "said", text };
}
