// What the operator types into a to-do, kept as it is typed and with no save
// button (docs/ui-behavior/task-board.md). A change waits here, in the
// window, until the core says it kept it: it is sent once the typing rests,
// and at once when its field is left or the page goes. One edit is on its
// way at a time, until its own answer comes (`issueAnswer`), whatever other
// windows are answered meanwhile: words once kept are never sent again, since
// another window may have written over them. Only a connection that comes back
// with no answer to it sends it again. A refused edit keeps its words with the
// reason.

import type { CodedFailure, TodoCriterion } from "./snapshot";
import { useShellStore } from "./store";
import { issueAnswer } from "./todos";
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

/** Takes a change; it is sent once the typing rests. An emptied title is no title: nothing waits for it, and the to-do keeps the one it has. */
export function editTodo(workspaceId: string, key: string, parts: TodoParts): void {
  const { title, ...others } = { ...edits()[key]?.parts, ...parts };
  const waiting: TodoParts = title?.trim() ? { title, ...others } : others;
  put(key, Object.keys(waiting).length > 0 ? { workspaceId, parts: waiting, failure: null } : null);
  window.clearTimeout(timer);
  timer = window.setTimeout(flushTodoEdits, REST_MS);
}

/** Sends what waits now: a field left, or the place closed. */
export function flushTodoEdits(): void {
  window.clearTimeout(timer);
  if (sent) return;
  const next = Object.entries(edits()).find(([, { failure }]) => failure === null);
  if (!next) return;
  const [key, { workspaceId, parts }] = next;
  const request = crypto.randomUUID();
  if (send(request, workspaceId, key, parts)) sent = { request, key, parts };
}

/** What of `key`'s edit was typed since the one on its way was sent. */
function unsent(key: string, parts: TodoParts): TodoParts {
  return Object.fromEntries(Object.entries(parts).filter(([part, value]) => sent?.key !== key || value !== sent.parts[part as keyof TodoParts]));
}

/** Sends every edit that waits as the page goes: no answer comes back to send the next one after. */
function sendAllTodoEdits(): void {
  window.clearTimeout(timer);
  for (const [key, { workspaceId, parts, failure }] of Object.entries(edits())) {
    const left = unsent(key, parts);
    if (failure === null && Object.keys(left).length > 0) send(crypto.randomUUID(), workspaceId, key, left);
  }
}

/** What waits for `key`, taken out to go with another event of the same to-do, such as the edit that moves it. */
export function takeTodoEdit(key: string): TodoParts {
  const parts = edits()[key]?.parts ?? {};
  put(key, null);
  return parts;
}

function settle(failure: CodedFailure | null): void {
  if (!sent) return;
  const { key } = sent;
  const edit = edits()[key];
  const left = edit ? unsent(key, edit.parts) : {};
  sent = null;
  if (edit) {
    // What was typed since the send stays for the next one.
    const same = Object.keys(left).length === 0;
    if (failure && !GONE.has(failure.code)) put(key, { ...edit, failure: same ? failure : null });
    else put(key, failure || same ? null : { ...edit, parts: left });
  }
  flushTodoEdits();
}

useShellStore.subscribe((state, previous) => {
  if (state.connection !== "live") return;
  const answer = sent && issueAnswer(state.rest, sent.request);
  if (answer) return settle(answer.phase === "failed" ? (answer.failure ?? { code: "local_issue.store_unreadable" }) : null);
  if (previous.connection === "live") return;
  // Back, and what stands there says nothing of it: it never came there.
  sent = null;
  flushTodoEdits();
});

if (typeof window !== "undefined") window.addEventListener("pagehide", sendAllTodoEdits);
