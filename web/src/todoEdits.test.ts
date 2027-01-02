// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CodedFailure } from "./snapshot";
import { useShellStore } from "./store";
import { configureTodoEdits, editTodo, flushTodoEdits, type TodoParts } from "./todoEdits";
import { useUiStore } from "./ui";

// What is typed into a to-do reaches the core without a save button and is never lost on the way
// (docs/ui-behavior/task-board.md): it waits in the window until the core says it kept it.

let sent: { request: string; workspace: string; key: string; parts: TodoParts }[] = [];
let live = true;
const waiting = () => useUiStore.getState().todoEdits;
const answer = (request: string, failure: CodedFailure | null = null) =>
  useShellStore.setState({ rest: { issue_work: { detail: null, name: null, update: { request_id: request, task_key: "k", phase: failure ? "failed" : "ready", failure } } } as never });

beforeEach(() => {
  vi.useFakeTimers();
  sent = [];
  live = true;
  useUiStore.setState({ todoEdits: {} });
  useShellStore.setState({ rest: null, connection: "live" });
  configureTodoEdits((request, workspace, key, parts) => { if (live) sent.push({ request, workspace, key, parts }); return live; });
});
afterEach(() => { vi.useRealTimers(); });

it("sends one edit once the typing rests, and what was typed meanwhile in the next", () => {
  for (const title of ["우", "우유", "우유 사기"]) editTodo("", "a", { title });
  expect(sent).toEqual([]);
  vi.runAllTimers();
  expect(sent.map(({ workspace, key, parts }) => ({ workspace, key, parts }))).toEqual([{ workspace: "", key: "a", parts: { title: "우유 사기" } }]);
  editTodo("", "a", { title: "우유 두 팩 사기" });
  vi.runAllTimers();
  expect(sent, "one edit is on its way at a time").toHaveLength(1);
  answer(sent[0]!.request);
  expect(sent[1]!.parts).toEqual({ title: "우유 두 팩 사기" });
  answer(sent[1]!.request);
  expect(waiting()).toEqual({});
});

it("loses nothing when a field is left, the connection drops, or another window's answer takes the slot", () => {
  editTodo("shop", "a", { work: "세 장 고르기" });
  flushTodoEdits();
  expect(sent).toHaveLength(1);
  // The connection went before the answer: the edit may not have landed, so it is sent again once it is back.
  useShellStore.setState({ connection: "connecting" });
  live = false;
  editTodo("shop", "a", { body: "어두운 것은 빼기" });
  vi.runAllTimers();
  live = true;
  useShellStore.setState({ connection: "live" });
  expect(sent[1]!.parts).toEqual({ work: "세 장 고르기", body: "어두운 것은 빼기" });
  answer("another-window");
  expect(sent[2]!.parts).toEqual(sent[1]!.parts);
  answer(sent[2]!.request);
  expect(waiting()).toEqual({});
});

it("keeps a refused edit's words with the reason until they change, and drops those of a to-do that is gone", () => {
  editTodo("", "a", { criterion: { kind: "said", text: "길다" } });
  flushTodoEdits();
  const refused = { code: "local_issue.criterion_invalid", limit: 256 };
  answer(sent[0]!.request, refused);
  expect(waiting().a).toEqual({ workspaceId: "", parts: { criterion: { kind: "said", text: "길다" } }, failure: refused });
  vi.runAllTimers();
  expect(sent, "the same words are not sent again").toHaveLength(1);
  editTodo("", "a", { criterion: { kind: "merge" } });
  vi.runAllTimers();
  answer(sent[1]!.request, { code: "local_issue.missing" });
  expect(waiting()).toEqual({});
});

it("keeps nothing of an emptied title, and sends the next one", () => {
  editTodo("", "a", { title: " " });
  vi.runAllTimers();
  expect(sent).toEqual([]);
  editTodo("", "a", { work: "두 팩" });
  vi.runAllTimers();
  expect(sent[0]!.parts, "the other parts do not wait for it").toEqual({ work: "두 팩" });
  answer(sent[0]!.request);
  editTodo("", "a", { title: "새 이름" });
  vi.runAllTimers();
  expect(sent[1]!.parts).toEqual({ title: "새 이름" });
});

it("sends every waiting edit as the page goes", () => {
  editTodo("shop", "a", { work: "세 장 고르기" });
  flushTodoEdits();
  editTodo("shop", "b", { title: "새 이름" });
  editTodo("", "c", { body: "어두운 것은 빼기" });
  window.dispatchEvent(new Event("pagehide"));
  expect(sent.slice(1).map(({ parts }) => parts)).toEqual([{ work: "세 장 고르기" }, { title: "새 이름" }, { body: "어두운 것은 빼기" }]);
});
