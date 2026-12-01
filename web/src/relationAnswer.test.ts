import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { clientI18n } from "./i18n/translator";
import type { Relation } from "./lineage";
import "./relationAnswer";
import type { PaneFocusRequest, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// How a relationship focus ends (docs/ui-behavior/agent-rows.md, Pane header
// lineage and ownership; docs/ui-behavior/workspace.md, Notices): in flight
// until the core's receipt names it, nothing once it landed, and a failure
// said once in the window's corner, with Retry when the core says it can be
// retried. The core keeps one receipt, which the next focus asked from any
// page replaces.

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const savedLanguage = clientI18n.language;
beforeEach(async () => { await clientI18n.changeLanguage("en"); });
afterEach(async () => {
  await clientI18n.changeLanguage(savedLanguage);
  vi.useRealTimers();
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
});

const relation: Relation = { requestId: "r1", sourcePaneId: "parent", targetPaneId: "child", label: "child task" };

function receipt(requestId: string, phase: string, message: string | null = null, retryable = false): PaneFocusRequest {
  return { request_id: requestId, target_pane_id: requestId === "r1" ? "child" : "other", phase, message, retryable };
}

function publish(outcome: PaneFocusRequest | null): void {
  useShellStore.setState({ rest: { status: { pane_focus_request: outcome } } as SnapshotRest });
}

function ask(): void {
  publish(null);
  useUiStore.setState({ relation, notices: [] });
}

const corner = () => useUiStore.getState().notices.map(({ level, text, retryFocus }) => ({ level, text, retryFocus }));

it("stays in flight until the receipt names it, and leaves nothing once it landed", () => {
  ask();
  publish(receipt("r0", "failed", "an older refusal", true));
  publish(receipt("r1", "pending"));
  expect(useUiStore.getState().relation).toEqual(relation);
  publish(receipt("r1", "succeeded"));
  publish(receipt("r2", "pending"));
  publish(null);
  expect(useUiStore.getState().relation).toBeNull();
  expect(corner()).toEqual([]);
});

it("says a failure in the corner with Retry when the core says it can be retried", () => {
  ask();
  publish(receipt("r1", "failed", "Pane child is no longer available.", true));
  expect(useUiStore.getState().relation).toBeNull();
  expect(corner()).toEqual([{ level: "important", text: "Pane child is no longer available.", retryFocus: { requestId: "r1", sourcePaneId: "parent", targetPaneId: "child", label: "child task" } }]);
  // The next focus replacing the receipt leaves the failure as it was said.
  publish(receipt("r2", "succeeded"));
  expect(corner()).toHaveLength(1);
});

it("names the target in the selected language when the core gave no reason, without Retry when it cannot be retried", async () => {
  await clientI18n.changeLanguage("ko");
  ask();
  publish(receipt("r1", "failed", null, false));
  expect(corner()).toEqual([{ level: "info", text: "child task 에이전트를 열지 못했어요", retryFocus: undefined }]);
});

it("says a move with no answer in time as a failure that can be retried, and a new ask takes its notice away", () => {
  vi.useFakeTimers();
  publish(null);
  const sent: unknown[] = [];
  const actions = createActions((event) => { sent.push(event); return true; });
  actions.followRelation("parent", "child", "child task");
  const asked = useUiStore.getState().relation!.requestId;
  vi.advanceTimersByTime(15_000);
  expect(useUiStore.getState().relation).toBeNull();
  expect(corner()).toEqual([{ level: "important", text: "child task did not open: Hide did not answer in time.", retryFocus: { requestId: asked, sourcePaneId: "parent", targetPaneId: "child", label: "child task" } }]);
  actions.followRelation("parent", "child", "child task");
  expect(sent).toHaveLength(2);
  expect(corner()).toEqual([]);
  expect(useUiStore.getState().relation).toMatchObject({ sourcePaneId: "parent", targetPaneId: "child" });
});

it("takes a not-answered-in-time notice away when the core lands that move after all", () => {
  vi.useFakeTimers();
  publish(null);
  const actions = createActions(() => true);
  actions.followRelation("parent", "child", "child task");
  const asked = useUiStore.getState().relation!.requestId;
  vi.advanceTimersByTime(15_000);
  expect(corner()).toHaveLength(1);
  publish({ request_id: "someone-else", target_pane_id: "other", phase: "succeeded", message: null, retryable: false });
  expect(corner()).toHaveLength(1);
  publish({ request_id: asked, target_pane_id: "child", phase: "succeeded", message: null, retryable: false });
  expect(corner()).toEqual([]);
});
