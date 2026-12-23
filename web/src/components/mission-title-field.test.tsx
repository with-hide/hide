// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { clientI18n } from "../i18n/translator";
import type { SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { MissionTitleField } from "./mission-title-field";
import { TooltipProvider } from "./ui/tooltip";

// A mission's and a node's title field as docs/ui-behavior/missions.md describes it (issue 3465): Enter sends one
// `mission_rename`, an emptied field goes back to the plan's title, its last 20 of 200 characters are counted, past which
// Enter sends nothing, and a refusal keeps the words with its reason.
const MISSION = { id: "mission-3", title: "결제 정리", planned_title: "Billing" };
const NODE = { key: "fix", title: "재시도 고치기", planned_title: undefined };

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

afterEach(async () => {
  await clientI18n.changeLanguage("en");
  useShellStore.setState({ rest: null });
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

async function field(onDone: () => void, node: typeof NODE | null = null) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><MissionTitleField mission={MISSION} node={node} onDone={onDone} actions={actions} /></TooltipProvider>));
  const input = container.querySelector<HTMLInputElement>("[data-mission-renaming]")!;
  const type = (value: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const press = (key: string) => act(async () => { input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
  const answer = (phase: "succeeded" | "failed", reason?: string) => act(async () => {
    const request = (events.at(-1)!.payload as { request_id: string }).request_id;
    useShellStore.setState({ rest: { status: { mission_rename: { request_id: request, phase, reason } } } as unknown as SnapshotRest });
  });
  return { container, input, events, type, press, answer, unmount: () => act(async () => root.unmount()) };
}

it("sends a node's title once, keeps the words with the refusal's reason, and closes once the core saved it", async () => {
  const onDone = vi.fn();
  const view = await field(onDone, NODE);
  try {
    expect(view.input.value).toBe("재시도 고치기");
    expect(view.input.getAttribute("aria-label")).toBe("Node name");
    await view.type("결제 재시도");
    await view.press("Enter");
    await view.press("Enter");
    expect(view.events).toEqual([{ schema_version: 2, kind: "mission_rename", payload: { request_id: expect.any(String), mission: "mission-3", node: "fix", title: "결제 재시도" } }]);
    await view.answer("failed", "mission_node_unknown");
    expect(view.input.value).toBe("결제 재시도");
    expect(document.body.textContent).toContain("Couldn't rename · This node is no longer in the plan");
    await view.press("Enter");
    expect(view.events).toHaveLength(2);
    await view.answer("succeeded");
    expect(onDone).toHaveBeenCalledTimes(1);
  } finally {
    await view.unmount();
  }
});

it("shows the plan's title when emptied and goes back to it on Enter", async () => {
  const view = await field(vi.fn());
  try {
    expect(view.input.getAttribute("placeholder")).toBe("Billing");
    await view.type("  ");
    await view.press("Enter");
    expect(view.events).toEqual([{ schema_version: 2, kind: "mission_rename", payload: { request_id: expect.any(String), mission: "mission-3", node: null, title: null } }]);
  } finally {
    await view.unmount();
  }
});

it("counts the last 20 characters and sends nothing past 200", async () => {
  const view = await field(vi.fn());
  const left = () => view.container.querySelector("[data-name-field-left]")?.textContent ?? null;
  try {
    await view.type("가".repeat(179));
    expect(left()).toBeNull();
    await view.type("가".repeat(185));
    expect(left()).toBe("15");
    await view.type("가".repeat(214));
    expect(left()).toBe("-14");
    expect(view.input.getAttribute("aria-invalid")).toBe("true");
    await view.press("Enter");
    expect(view.events).toEqual([]);
    await view.type("가".repeat(200));
    await view.press("Enter");
    expect(view.events).toHaveLength(1);
  } finally {
    await view.unmount();
  }
});
