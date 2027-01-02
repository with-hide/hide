// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { issueDetailOf, useIssueDetail } from "./issueDetails";
import type { IssueDetail } from "./snapshot";
import { useShellStore } from "./store";

const project = { id: "project-on-node", device_id: "node" };
const key = "local:/repo#1";
const detail = (phase: IssueDetail["phase"]): IssueDetail => ({
  workspace_id: project.id, device_id: project.device_id, task_key: key, phase,
  body: phase === "ready" ? "Node's private memo" : null, failure: null,
  labels: [], author: null, created_at_unix_ms: null, assignees: [], comment_count: null, comments: [], comments_cursor: null, comments_has_more: false, comments_limited: false, comments_loading: false,
});

describe("the active detail's project and device identity", () => {
  it.each(["reading", "ready", "failed"] as const)("reuses %s only for the exact project, device and task", (phase) => {
    const answer = detail(phase);
    expect(issueDetailOf(answer, project, key)).toBe(answer);
    expect(issueDetailOf(answer, { ...project, id: "project-on-core" }, key)).toBeNull();
    expect(issueDetailOf(answer, { ...project, device_id: "core" }, key)).toBeNull();
    expect(issueDetailOf(answer, project, "local:/repo#2")).toBeNull();
  });

  it("returns no body before a project is resolved or for an older unscoped snapshot", () => {
    expect(issueDetailOf(detail("ready"), null, key)).toBeNull();
    expect(issueDetailOf(undefined, project, key)).toBeNull();
    expect(issueDetailOf({ ...detail("ready"), workspace_id: undefined, device_id: undefined } as unknown as IssueDetail, project, key)).toBeNull();
  });
});

// The core's one slot: a memo is answered at once, a GitHub issue after a read that another item's answer ends.
it("ends every read when an edit's answer takes the slot from it, and two readers never ask in turn", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const before = useShellStore.getState();
  const asked: string[] = [];
  const put = (task_key: string, phase: IssueDetail["phase"]) =>
    useShellStore.setState({ rest: { issue_work: { detail: { ...detail(phase), task_key, body: task_key } } } as never });
  const actions = { requestIssueDetail: (_: string, task: string) => { asked.push(task); } } as unknown as Actions;
  const shown: Record<string, string | null | undefined> = {};
  const Reader = ({ task }: { task: string }) => {
    const { detail: read } = useIssueDetail(actions, project, task, 1);
    shown[task] = read?.phase === "ready" ? read.body : read?.phase;
    return null;
  };
  useShellStore.setState({ connection: "live", rest: null });
  const root = createRoot(document.createElement("div"));
  const [issue, memo] = ["github:acme/app#7", "local:/repo#1"];
  await act(async () => root.render(createElement(Reader, { task: issue })));
  await act(async () => put(issue!, "reading"));
  // The memo's place closed: its last edit goes out half a second later, and its answer takes the slot.
  await act(async () => put(memo!, "ready"));
  expect(asked).toEqual([issue, issue]);
  await act(async () => put(issue!, "reading"));
  await act(async () => put(issue!, "ready"));
  expect(shown[issue!]).toBe(issue);
  await act(async () => root.render([createElement(Reader, { key: 1, task: issue! }), createElement(Reader, { key: 2, task: memo! })]));
  await act(async () => root.render([createElement(Reader, { key: 1, task: issue! }), createElement(Reader, { key: 2, task: memo! })]));
  const since = asked.length;
  await act(async () => put(memo!, "ready"));
  await act(async () => put(issue!, "ready"));
  await act(async () => put(memo!, "ready"));
  expect(asked).toHaveLength(since);
  expect(shown).toEqual({ [issue!]: issue, [memo!]: memo });
  await act(async () => root.unmount());
  useShellStore.setState(before, true);
  vi.unstubAllGlobals();
});
