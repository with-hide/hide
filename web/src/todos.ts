// The operator's to-dos as the task board and the sidebar's `할 일` line read
// them: a project's memos among its tasks and the ones of no project beside
// them (`navigator.own_todos`). The core says which column each stands in
// (`column`, there only while the board is on); this joins each to its
// project and puts the newest first across projects.

import { localDeviceId, type SnapshotRest, type Task, type TodoCriterion, type Workspace } from "./snapshot";
import type { TodoColumn } from "./generated/snapshot";

/** What an event names a to-do of no project's project with. */
export const NO_PROJECT = "";

/** A to-do with its project; none for `내 일`. */
export type Todo = { task: Task; project: Workspace | null; column: TodoColumn };

/** The `workspace_id` an event names a to-do by. */
export function todoWorkspace(todo: Pick<Todo, "project">): string {
  return todo.project?.id ?? NO_PROJECT;
}

/** Whether the operator turned the board on in Settings › Labs. */
export function taskBoardOn(rest: SnapshotRest | null): boolean {
  return rest?.ui_state?.task_board === true;
}

/** When a to-do stands by: written for an open one, ended for the rest, whose older ends no store recorded. */
export function todoSince({ task, column }: Pick<Todo, "task" | "column">): number | null {
  return (column === "todo" ? task.created_at_unix_ms : task.closed_at_unix_ms) ?? null;
}

/**
 * The to-dos of the device in front, newest first: its projects', and on the core's own machine the ones of no project.
 * `projects` are the projects the list draws.
 */
export function deviceTodos(rest: SnapshotRest | null, projects: readonly Workspace[], deviceId: string): Todo[] {
  const stands = (task: Task, project: Workspace | null): Todo[] => (task.column ? [{ task, project, column: task.column }] : []);
  const own = deviceId === localDeviceId(rest) ? (rest?.navigator?.own_todos ?? []).flatMap((task) => stands(task, null)) : [];
  return [...own, ...projects.filter((project) => project.device_id === deviceId).flatMap((project) => (project.tasks?.tasks ?? []).flatMap((task) => stands(task, project)))]
    .sort((a, b) => (todoSince(b) ?? 0) - (todoSince(a) ?? 0));
}

/** The to-do `key` names, wherever it stands now. */
export function todoOf(todos: readonly Todo[], open: { workspaceId: string; key: string }): Todo | null {
  return todos.find((todo) => todo.task.key === open.key && todoWorkspace(todo) === open.workspaceId) ?? null;
}

/** The projects of `deviceId` a to-do can go to: the ones this core keeps memos for (`sources`). */
export function todoProjects(projects: readonly Workspace[], deviceId: string): Workspace[] {
  return projects.filter((project) => project.device_id === deviceId && project.tasks?.sources.some((source) => source.kind === "local"));
}

/** Where the next to-do goes when the operator picks nothing: where the last one written went, else to no project. */
export function lastTodoProject(todos: readonly Todo[]): Workspace | null {
  const at = (todo: Todo) => todo.task.created_at_unix_ms ?? 0;
  return todos.reduce<Todo | null>((last, todo) => (last === null || at(todo) > at(last) ? todo : last), null)?.project ?? null;
}

/** Whether the file the to-dos are kept in could not be read, so their absence says nothing. */
export function todosUnread(projects: readonly Workspace[], deviceId: string): boolean {
  return projects.some((project) => project.device_id === deviceId && project.tasks?.sources.some((source) => source.kind === "local" && source.failure !== null));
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
