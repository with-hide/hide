import { afterEach, beforeAll, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { createInterfaceI18n } from "./i18n/instance";
import { relationState, type Relation } from "./lineage";
import "./relationAnswer";
import type { PaneFocusRequest, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The core keeps one focus receipt, and the next focus asked from any page
// replaces it (docs/ui-behavior/agent-rows.md, Pane header lineage and
// ownership): a relationship focus that was answered must not read as in
// flight again once that happens.

let t: TFunction<"translation">;
beforeAll(async () => {
  t = (await createInterfaceI18n("en")).t;
});

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
afterEach(() => {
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

/** What the Agent area, the pane header and the tree popover draw for the focus now. */
function shown() {
  return relationState(useUiStore.getState().relation, useShellStore.getState().rest?.status?.pane_focus_request, t);
}

function ask(): void {
  publish(null);
  useUiStore.setState({ relation });
}

it("shows no in-flight line once the focus landed, though a later open replaces the receipt", () => {
  ask();
  publish(receipt("r1", "pending"));
  expect(shown()).toEqual({ phase: "pending" });
  publish(receipt("r1", "succeeded"));
  publish(receipt("r2", "pending"));
  expect(shown()).toBeNull();
  publish(null);
  expect(shown()).toBeNull();
});

it("keeps a failure's reason and Retry after a later open replaces the receipt", () => {
  ask();
  publish(receipt("r1", "failed", "Pane child is no longer available.", true));
  publish(receipt("r2", "succeeded"));
  expect(shown()).toEqual({ phase: "failed", message: "Pane child is no longer available.", retryable: true });
  publish(null);
  expect(shown()).toEqual({ phase: "failed", message: "Pane child is no longer available.", retryable: true });
});

it("stays in flight while the receipt still answers an older request", () => {
  ask();
  publish(receipt("r0", "succeeded"));
  expect(shown()).toEqual({ phase: "pending" });
  expect(useUiStore.getState().relation).toEqual(relation);
});
