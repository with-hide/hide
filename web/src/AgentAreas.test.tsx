// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { AgentAreas } from "./AgentAreas";
import { InlineStartHost } from "./AgentTabStart";
import { WorkspaceNotices } from "./WorkspaceDialogs";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";
import type { AgentLayout } from "./agentLayout";
import type { AgentStartReceiptSnapshot } from "./generated/snapshot";
import { TooltipProvider } from "./components/ui/tooltip";
import { inlineStartKey, useInlineStarts } from "./startDraft";
import { receiptTarget } from "./inlineStart";
import type { Checkout, DeskBot, DeskThreadRow, PaneRow, Tab, TaskOperation } from "./snapshot";
import { useShellStore } from "./store";
import { emptyScope, legacyRest } from "../test/legacyAgentScope";
import { blankCheckout, blankDevice, blankPane, blankWorkspace } from "./blankRows";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const pane: PaneRow = { ...blankPane(), id: "p1", device_id: "local", device_pane_id: "p1", engine_label: "p1", terminal_title: null, cwd: "/fixture", status_code: "approval", requires_close_confirmation: false, requires_close_status_check: false, identity_label: null };
const tab: Tab = { id: "t1", workspace_id: "project", checkout_id: "checkout", label: "Claude", empty: false, delegated: false, panes: [pane], sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: "p1", program: null }, agent: null };
// The start that filled draft `draft-1` with the live tab `t1`, whose pane p1 runs.
const started: AgentStartReceiptSnapshot = { request_id: "request-1", group_id: null, area_id: "a1", draft_tab_id: "draft-1", live_tab_id: "t1", pane_id: "p1", add_pane: false, state: "ready", agent_kind: "claude", agent_phase: "started" };

let root: Root;
let container: HTMLDivElement;
let saved: ReturnType<typeof useShellStore.getState>;
let ui: ReturnType<typeof useUiStore.getState>;
let events: Parameters<DispatchFn>[0][];
beforeEach(() => {
  saved = useShellStore.getState(); ui = useUiStore.getState(); events = [];
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  // The area tree lays its areas out in the size it measures; jsdom measures none.
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  for (const [name, value] of [["--size-tab-preferred", "180"], ["--size-tab-title-min", "104"], ["--size-tab-selected-max", "240"], ["--size-tab-icon-identity", "40"], ["--size-control-sm", "24"]] as const) document.documentElement.style.setProperty(name, value);
  useInlineStarts.setState({ drafts: {}, retired: new Set() });
  container = document.createElement("div"); document.body.append(container); root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount()); container.remove();
  useInlineStarts.setState({ drafts: {}, retired: new Set() }); useShellStore.setState(saved, true); useUiStore.setState(ui, true);
  document.documentElement.removeAttribute("style");
  vi.restoreAllMocks(); vi.unstubAllGlobals();
});

const unrelated: TaskOperation = { id: 9, request_id: "another-start", kind: "agent_start", phase: "ready", repository_root: null, branch: null, base_branch: null, path: "/fixture", pane_id: "p9", agent_kind: "codex", failure: null, agent_phase: "started", agent_reason: null, agent_line: null, device_id: null };

type Origin = "after a restart" | "beside another start's answer" | "on the page that sent it";
const show = async (receipt: AgentStartReceiptSnapshot, origin: Origin) => {
  const checkout: Checkout = { ...blankCheckout(), id: "checkout", workspace_id: "project", label: "Fixture", path: "/fixture", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "t1", strip: [{ id: "s1", kind: "engine", source_id: "t1", label: "Claude", preview: false, agent_identity: null }], next_tab_label: "2", tabs: [tab], agent_scope: emptyScope(), agent_groups: { selected: null, groups: [{ id: null, name: null, tabs: ["t1"] }], drafts: [], start_receipts: [receipt] } };
  const layout: AgentLayout = { root: { area: { id: "a1", active: "t1", displays: [{ id: "t1" }] } }, active_area: "a1", canvases: {}, group_id: null, groups: [{ id: null, name: null, tabs: ["t1"] }], drafts: [], limits: { areas: 6, depth: 3, displays: 64 }, display_count: 1, start_receipts: [receipt] };
  const rest = legacyRest({ navigator: { devices: [{ ...blankDevice(), id: "local", kind: "local", label: "Fixture", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() }], workspaces: [{ ...blankWorkspace(), id: "project", path: "/fixture", device_id: "local", label: "Fixture", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }] } }, []);
  // The page that sent the start still holds its draft, keyed by the draft tab
  // the start filled; after a restart the page holds nothing.
  if (origin === "on the page that sent it") {
    const target = receiptTarget(receipt);
    useInlineStarts.getState().put(inlineStartKey("local", "/fixture", target), { text: "say hi", selection: { kind: "claude", model: null, effort: null }, request: { id: receipt.request_id, sentAt: Date.now(), provider: "claude", launch: { model: null, effort: null }, prompt: "say hi", target }, phase: "pending", taskId: null, failure: null });
  }
  await act(async () => useShellStore.setState({ connection: "live", rest: { ...rest, ...(origin === "beside another start's answer" ? { task_operation: unrelated } : {}), workspace_view: { device_id: "local", path: "/fixture", open: false, tray: { tab_id: "t1", shown: false, count: 0 }, tool: null, document_width: null, explorer: false, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view", agent_layout: layout } } as never }));
  await act(async () => {
    const actions = createActions((event) => { events.push(event); return true; });
    root.render(<TooltipProvider><InlineStartHost /><AgentAreas checkout={checkout} actions={actions} /><WorkspaceNotices actions={actions} /></TooltipProvider>);
  });
};

// with-hide/hide issue 2927: a device's Claude stood on its folder-trust question, so
// its first prompt was never confirmed and the start form covered the terminal
// the operator had to answer it in. A tab whose pane is alive shows that pane
// whatever its start's receipt says, and the terminal is where it is answered.
const receipts: [string, Partial<AgentStartReceiptSnapshot>][] = [
  ["an unconfirmed first prompt", { agent_phase: "unknown" }],
  ["an agent still starting", { agent_phase: "starting" }],
  ["a start still being confirmed", { state: "pending", agent_phase: null }],
  ["an agent that failed to start", { agent_phase: "failed" }],
];
const origins: Origin[] = ["after a restart", "beside another start's answer", "on the page that sent it"];
it.each(receipts.flatMap(([label, receipt]) => origins.map((origin) => [label, origin, receipt] as const)))("a live tab with %s, %s, shows its pane and no start form", async (_label, origin, receipt) => {
  await show({ ...started, ...receipt }, origin);
  expect(container.querySelector('[data-canvas="t1"], [data-canvas="empty"]')).not.toBeNull();
  expect(container.querySelector("[data-agent-tab-start]")).toBeNull();
  // No start form is held for the live tab out of sight either: only the
  // sending page's own draft remains, and a reloaded page restores none.
  expect(Object.keys(useInlineStarts.getState().drafts)).toHaveLength(origin === "on the page that sent it" ? 1 : 0);
});

// The terminal answers what the agent shows, but not why its start failed or
// how to retry it. After a restart, or once another start took the core's one
// task slot, only the saved receipt is left; the start notice draws it and its
// check recovers the original intent in the same pane, whose answer comes back
// as the ordinary task notice: Retry for a failed agent, the terminal otherwise.
it.each((["after a restart", "beside another start's answer"] as const).flatMap((origin) => (["unknown", "failed"] as const).map((phase) => [phase, origin] as const)))("a live tab's %s start, %s, is reported and recovered from the start notice", async (phase, origin) => {
  await show({ ...started, agent_phase: phase }, origin);
  expect(container.querySelector("[data-agent-tab-start]")).toBeNull();
  const notice = container.querySelector(`[data-live-start="${started.request_id}"]`);
  expect(notice?.getAttribute("data-task-agent")).toBe(phase);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-live-start-check]")!.click());
  const check = events.filter((event) => event.kind === "agent_start_in_checkout");
  expect(check).toHaveLength(1);
  expect(check[0]!.payload).toMatchObject({ checkout_path: "/fixture", provider: "claude", request_id: started.request_id, confirm_only: true, target: { group_id: null, area_id: "a1", tab_id: "draft-1", add_pane: false } });

  // The core recovers the original intent and answers it in the one task slot.
  const answer: TaskOperation = { ...unrelated, id: 12, request_id: started.request_id, pane_id: "p1", agent_kind: "claude", agent_phase: phase, agent_reason: phase === "failed" ? "agent_start.pane_restored" : "agent_start.pane_restored_unconfirmed" };
  await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, task_operation: answer } }));
  expect(container.querySelector("[data-live-start]")).toBeNull();
  expect(container.querySelector(`[data-task-agent="${phase}"]`)).not.toBeNull();
  const retry = container.querySelector<HTMLButtonElement>("[data-task-agent-retry]");
  if (phase === "failed") {
    await act(async () => retry!.click());
    expect(events.at(-1)).toMatchObject({ kind: "task_agent_retry", payload: { id: 12 } });
  } else expect(retry).toBeNull();
  expect(container.querySelector('[data-canvas="t1"], [data-canvas="empty"]')).not.toBeNull();

  // Dismissed, the answer stays gone for this page, from the task and the receipt alike.
  await act(async () => container.querySelector<HTMLButtonElement>(`[data-task-agent="${phase}"] [aria-label="Dismiss"]`)!.click());
  await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, task_operation: unrelated } }));
  expect(container.querySelector("[data-task-agent]")).toBeNull();
});

// A check can itself fail (the original terminal could not be proven, the
// device dropped) or be refused; the notice keeps the start, says why at once,
// and offers the same intent's check again, while the terminal stays in view.
it.each(["unknown", "failed"] as const)("a live tab's %s start keeps its notice through a check that runs, fails and is refused", async (phase) => {
  await show({ ...started, agent_phase: phase }, "after a restart");
  const notice = () => container.querySelector(`[data-live-start="${started.request_id}"]`);
  const check = () => container.querySelector<HTMLButtonElement>("[data-live-start-check]")!;
  const shows = () => [...notice()!.querySelectorAll("button")].some((button) => button.textContent === "Show pane");
  const checks = () => events.filter((event) => event.kind === "agent_start_in_checkout");
  const answer = async (patch: Record<string, unknown>) => act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, ...patch } }));
  const working: TaskOperation = { ...unrelated, id: 13, request_id: started.request_id, phase: "working", pane_id: null, agent_kind: "claude", agent_phase: null };

  await act(async () => check().click());
  await answer({ task_operation: working });
  expect(notice()?.getAttribute("data-live-start-checking")).toBe("true");
  expect(check().disabled).toBe(true);
  expect(shows()).toBe(true);

  await answer({ task_operation: { ...working, phase: "failed", failure: "agent_start.terminal_unchecked" } });
  expect(notice()?.querySelector("[data-live-start-failure]")?.getAttribute("data-live-start-failure")).toBe("agent_start.terminal_unchecked");
  expect(check().disabled).toBe(false);
  expect(shows()).toBe(true);
  await act(async () => check().click());

  // The next check is refused while the failed one still holds the task slot: the refusal is the newer answer.
  const refusal = (kind: string) => ({ status: { ...useShellStore.getState().rest!.status, last_error: { kind, message: "", retryable: true, occurred_at: 1, request_id: started.request_id } } });
  await answer(refusal("agent_start.device_unavailable"));
  expect(notice()?.querySelector("[data-live-start-failure]")?.getAttribute("data-live-start-failure")).toBe("agent_start.device_unavailable");
  expect(check().disabled).toBe(false);
  expect(shows()).toBe(true);
  await act(async () => check().click());

  // Refused again after another start took the slot.
  await answer({ task_operation: unrelated, ...refusal("agent_start.confirmation_unavailable") });
  expect(notice()?.querySelector("[data-live-start-failure]")?.getAttribute("data-live-start-failure")).toBe("agent_start.confirmation_unavailable");
  expect(check().disabled).toBe(false);
  expect(shows()).toBe(true);
  await act(async () => check().click());

  // Every check is the original intent, confirmed only, at its original target.
  expect(checks()).toHaveLength(4);
  for (const event of checks()) expect(event.payload).toMatchObject({ request_id: started.request_id, confirm_only: true, provider: "claude", target: { tab_id: "draft-1", area_id: "a1", add_pane: false } });
  expect(container.querySelector("[data-agent-tab-start]")).toBeNull();
  expect(container.querySelector('[data-canvas="t1"], [data-canvas="empty"]')).not.toBeNull();
});

// Operator decision 2026-12-04 (Doop 'Bot group tab 12-04'): a thread tab in its bot's group reads its thread's name with
// no count of its sessions, its bar draws no group chooser, and the crumb above its panes and the first item of its
// menu both open the thread in its bot's room.
it("leads a thread tab back to its thread from its menu, its panes right under the strip, with no group chooser or session count", async () => {
  const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  const bot = { id: "b1", name: "리뷰 봇", default: false, look: null, photo: null } as unknown as DeskBot;
  const thread = { number: 12, bot: "b1", title: "1.3.3 릴리스 점검", mark: null, mark_read: true } as unknown as DeskThreadRow;
  const group = { id: "g1", name: "리뷰 봇", tabs: ["t1"], role: "desk" as const, bot: "b1", threads: [{ thread: 12, tab_id: "t1" }] };
  const groups = [{ id: null, name: null, tabs: [] }, group];
  const sessions: Tab = { ...tab, panes: [{ ...pane, identity_label: "Claude" }, { ...pane, id: "p2", device_pane_id: "p2", engine_label: "p2", identity_label: "Claude" }] };
  const checkout: Checkout = { ...blankCheckout(), id: "checkout", workspace_id: "project", label: "Fixture", path: "/fixture", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "t1", strip: [{ id: "s1", kind: "engine", source_id: "t1", label: "Claude", preview: false, agent_identity: null }], next_tab_label: "2", tabs: [sessions], agent_scope: emptyScope(), agent_groups: { selected: "g1", groups, drafts: [], start_receipts: [] } };
  const layout: AgentLayout = { root: { area: { id: "a1", active: "t1", displays: [{ id: "t1" }] } }, active_area: "a1", canvases: {}, group_id: "g1", groups, drafts: [], limits: { areas: 6, depth: 3, displays: 64 }, display_count: 1 };
  const rest = legacyRest({ navigator: { devices: [{ ...blankDevice(), id: "local", kind: "local", label: "Fixture", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() }], workspaces: [{ ...blankWorkspace(), id: "project", path: "/fixture", device_id: "local", label: "Fixture", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }] } }, []);
  await act(async () => useShellStore.setState({ connection: "live", desk: { bots: [bot], settings: { enabled: true } } as never, deskThreads: { rows: [thread], live_rows: [] } as never, rest: { ...rest, workspace_view: { device_id: "local", path: "/fixture", open: false, tray: { tab_id: "t1", shown: false, count: 0 }, tool: null, document_width: null, explorer: false, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view", agent_layout: layout } } as never }));
  await act(async () => root.render(<TooltipProvider><AgentAreas checkout={checkout} actions={createActions((event) => { events.push(event); return true; })} /></TooltipProvider>));
  expect(container.querySelector("[data-agent-group-selector]")).toBeNull();
  const title = container.querySelector('[data-tab="t1"] [data-tab-title][data-tab-thread="12"]')!;
  expect([...title.children].map((part) => part.textContent).slice(0, 2)).toEqual(["#12", "1.3.3 릴리스 점검"]);
  expect(container.querySelector("[data-agent-pane-count]")).toBeNull();
  // Its panes stand right under the tab strip, as any tab's do: no `<bot> › #n` row above them (operator, 2026-12-13).
  expect(container.querySelector("[data-thread-tab-crumb]")).toBeNull();

  await act(async () => { container.querySelector('[data-tab="t1"]')!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  await settle();
  const items = [...document.body.querySelectorAll<HTMLElement>("[data-menu-item]")].map((item) => item.dataset.menuItem);
  expect(items[0]).toBe("thread:open");
  expect(items).not.toContain("rename_tab");
  await act(async () => document.body.querySelector<HTMLElement>('[data-menu-item="thread:open"]')!.click());
  expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "b1", thread: 12 });

  // Fifty newer threads push it out of the rows and nothing keeps it live: its tab keeps its name, which the core sends with it.
  const titled = { ...checkout, agent_groups: { ...checkout.agent_groups!, groups: [groups[0]!, { ...group, threads: [{ thread: 12, tab_id: "t1", title: "1.3.3 릴리스 점검" }] }] } };
  await act(async () => useShellStore.setState({ deskThreads: { rows: [], live_rows: [] } as never }));
  await act(async () => root.render(<TooltipProvider><AgentAreas checkout={titled} actions={createActions(() => true)} /></TooltipProvider>));
  const kept = container.querySelector('[data-tab="t1"] [data-tab-title][data-tab-thread="12"]')!;
  expect([...kept.children].map((part) => part.textContent).slice(0, 2)).toEqual(["#12", "1.3.3 릴리스 점검"]);
});
