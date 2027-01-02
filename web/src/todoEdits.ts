// What the operator types into a to-do, kept as it is typed and with no save
// button (docs/ui-behavior/task-board.md). A change waits here, in the
// window, until the core says it kept it: it is sent once the typing rests,
// and at once when its field is left or the page goes. One edit is on its
// way at a time, since the core answers in one slot (`issue_work.update`);
// an answer another window's edit took the place of is asked for again with
// the same words, which changes nothing when they were kept. A refused edit
// keeps its words with the reason, and a lost connection sends them once it
// is back.

import type { CodedFailure, TodoCriterion } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** The parts of a to-do an edit names; one left out stays as it is. */
export type TodoParts = { title?: string; work?: string; body?: string; criterion?: TodoCriterion };

export type TodoEdit = { workspaceId: string; parts: TodoParts; failure: CodedFailure | null };

/** What waits, by the to-do's key. */
export type TodoEdits = Readonly<Record<string, TodoEdit>>;

/** How long the typing rests before it is sent. */
const REST_MS = 500;

/** Refusals no other words change: the to-do is gone, and its edit goes with it. */
const GONE = new Set(["local_issue.missing", "local_issue.project_unknown"]);

type Send = (requestId: string, workspaceId: string, key: string, parts: TodoParts) => boolean;

let send: Send = () => false;
let sent: { request: string; key: string; parts: TodoParts } | null = null;
let timer: number | undefined;

/** How an edit reaches the core; the page gives it once its socket stands. */
export function configureTodoEdits(next: Send): void {
  send = next;
  sent = null;
}

const edits = () => useUiStore.getState().todoEdits;

function put(key: string, edit: TodoEdit | null): void {
  const next = { ...edits() };
  if (edit) next[key] = edit;
  else delete next[key];
  useUiStore.setState({ todoEdits: next });
}

/** Takes a change; it is sent once the typing rests. */
export function editTodo(workspaceId: string, key: string, parts: TodoParts): void {
  put(key, { workspaceId, parts: { ...edits()[key]?.parts, ...parts }, failure: null });
  window.clearTimeout(timer);
  timer = window.setTimeout(flushTodoEdits, REST_MS);
}

/** What of an edit can go: an empty title is no title yet, so it waits for its next letter rather than being refused. */
function sendable({ parts: { title, ...parts }, failure }: TodoEdit): TodoParts | null {
  const ready = title?.trim() ? { title, ...parts } : parts;
  return failure === null && Object.keys(ready).length > 0 ? ready : null;
}

/** Sends what waits now: a field left, the place closed, or the page going. */
export function flushTodoEdits(): void {
  window.clearTimeout(timer);
  if (sent) return;
  for (const [key, edit] of Object.entries(edits())) {
    const parts = sendable(edit);
    if (!parts) continue;
    const request = crypto.randomUUID();
    if (send(request, edit.workspaceId, key, parts)) sent = { request, key, parts };
    return;
  }
}

function settle(failure: CodedFailure | null): void {
  if (!sent) return;
  const { key, parts } = sent;
  sent = null;
  const edit = edits()[key];
  if (edit) {
    // What was typed since the send stays for the next one.
    const left = Object.fromEntries(Object.entries(edit.parts).filter(([part, value]) => value !== parts[part as keyof TodoParts])) as TodoParts;
    const same = Object.keys(left).length === 0;
    if (failure && !GONE.has(failure.code)) put(key, { ...edit, failure: same ? failure : null });
    else put(key, failure || same ? null : { ...edit, parts: left });
  }
  flushTodoEdits();
}

useShellStore.subscribe((state, previous) => {
  if (state.connection !== previous.connection) {
    sent = null;
    if (state.connection === "live") flushTodoEdits();
    return;
  }
  const answer = state.rest?.issue_work?.update;
  if (!sent || !answer || answer === previous.rest?.issue_work?.update) return;
  if (answer.request_id === sent.request) return settle(answer.phase === "failed" ? (answer.failure ?? { code: "local_issue.store_unreadable" }) : null);
  sent = null;
  flushTodoEdits();
});

if (typeof window !== "undefined") window.addEventListener("pagehide", flushTodoEdits);
