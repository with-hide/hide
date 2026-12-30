// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskJob } from "../../desk";
import { StartTrail } from "./desk-job-card";

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
  return host;
}

const job = (extra: Partial<DeskJob>): DeskJob => ({
  id: "intent-1", agent_id: null, pane_id: null, title: "readme", agent_kind: "claude", project: { workspace_id: "w", label: "proj" }, location: { kind: "checkout", label: "main" },
  state: "failed", activity: null, queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [],
  outputs_more: false, thread: null, bot: null, ...extra,
});

// Review round 1 of pull request 3190, R3: 다시 시도 goes back to the queue, which holds only a start that failed there,
// so a session that started and then ended offers nothing at its line's end and its name opens it.
it("offers 다시 시도 only for a start that failed, never for a session that started and ended", async () => {
  const onRetry = vi.fn();
  const actions = { onCancel: vi.fn(), onRetry, onRequeue: vi.fn() };
  const failed = await render(<StartTrail job={job({ reason: "spawn_failed", failure: "agent_not_installed" })} actions={actions} />);
  const retry = failed.querySelector<HTMLElement>("[data-desk-job-action='retry']");
  expect(retry).not.toBeNull();
  await act(async () => retry!.click());
  expect(onRetry).toHaveBeenCalledTimes(1);
  expect((await render(<StartTrail job={job({ reason: "device_disconnected", failure: "device_unavailable" })} actions={actions} />)).querySelector("[data-desk-job-action='retry']")).not.toBeNull();
  const ended = await render(<StartTrail job={job({ state: "ended", pane_id: "w1:p2", agent_id: "agent-2" })} actions={actions} />);
  expect(ended.innerHTML).toBe("");
});

// Issue 4585: a failed start whose pane is gone meets that every time it is asked again, so its line says it
// failed and offers no press that cannot work.
it("says a start that cannot go on failed, with nothing to press", async () => {
  const actions = { onCancel: vi.fn(), onRetry: vi.fn(), onRequeue: vi.fn() };
  const gone = await render(<StartTrail job={job({ reason: "spawn_failed", no_retry: true })} actions={actions} />);
  expect(gone.querySelector("[data-desk-job-trail='failed']")?.textContent).toMatch(/^·\S/);
  expect(gone.querySelector("button")).toBeNull();
});
