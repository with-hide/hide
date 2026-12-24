// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, expect, it, vi } from "vitest";
import tokensText from "../../design/tokens.json?raw";
import { emptyScope, legacyRest } from "../test/legacyAgentScope";
import { notice, noticesOf } from "../test/notices";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { Sidebar } from "./sidebar";
import type { Checkout, DeskBot, DeskThreadRow, DeskThreadsSection, Device, Tab, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { useGroupFolds } from "./groupTabs";
import type { DispatchFn } from "./ws";
import { blankCheckout, blankDevice, blankPane, blankWorkspace } from "./blankRows";

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

it("opens groups and drafts in a checkout with no live tabs or agents, and folding a group does not focus it", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
  const local: Device = { ...blankDevice(), id: "local", label: "This Mac", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() };
  const checkout: Checkout = { ...blankCheckout(), id: "checkout", workspace_id: "project", path: "/fixture", label: "Fixture", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: false, pull_request: null, active_tab_id: null, strip: [], next_tab_label: "1", tabs: [], agent_scope: emptyScope(), agent_groups: { selected: "work", drafts: ["draft-1"], groups: [{ id: null, name: null, tabs: [] }, { id: "empty", name: "Preparation", tabs: [] }, { id: "work", name: "Current task", tabs: ["draft-1"] }], start_receipts: [] } };
  const workspace: Workspace = { ...blankWorkspace(), id: "project", label: "Fixture", path: "/fixture", device_id: "local", registered: true, temporary: false, pinned: false, is_git: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] };
  const shell = useShellStore.getState(), ui = useUiStore.getState(), folds = useGroupFolds.getState();
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div"); document.body.append(container); const root = createRoot(container);
  try {
    useGroupFolds.setState({ closed: new Set() });
    useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
    useShellStore.setState({ connection: "live", agents: [], rest: legacyRest({ navigator: { devices: [local], workspaces: [workspace], focused_device_id: "local", focused_checkout_id: checkout.id } }, []) });
    await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));
    expect(container.querySelector('[data-checkout-toggle="checkout"]')).not.toBeNull();
    expect(container.querySelector('[data-sidebar-group-select="empty"]')?.textContent).toContain("Preparation");
    const selectedGroup = () => container.querySelector('[data-sidebar-group-select][aria-current="true"]');
    expect(selectedGroup()?.getAttribute("data-sidebar-group-select")).toBe("work");
    const rest = useShellStore.getState().rest!;
    await act(async () => useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, workspaces: [{ ...workspace, checkouts: [{ ...checkout, agent_groups: { ...checkout.agent_groups!, selected: "empty" } }] }] } } }));
    expect(selectedGroup()?.getAttribute("data-sidebar-group-select")).toBe("empty");
    expect(selectedGroup()?.classList.contains("font-medium")).toBe(true);
    expect(selectedGroup()?.querySelector("svg")?.classList.contains("text-foreground")).toBe(true);
    expect(container.querySelector('[data-sidebar-group-select="work"]')?.hasAttribute("aria-current")).toBe(false);
    const group = container.querySelector('[data-sidebar-named-group="work"]')!;
    expect(group.querySelector('[data-sidebar-tab="draft-1"]')).not.toBeNull();
    const before = events.length;
    await act(async () => group.querySelector<HTMLButtonElement>("[aria-expanded]")!.click());
    expect(group.querySelector('[data-sidebar-tab="draft-1"]')).toBeNull();
    expect(events).toHaveLength(before);
    await act(async () => group.querySelector<HTMLButtonElement>("[aria-expanded]")!.click());
    await act(async () => group.querySelector<HTMLButtonElement>('[data-sidebar-tab="draft-1"]')!.click());
    expect(events.at(-1)).toMatchObject({ kind: "agent_group", payload: { workspace: { device_id: "local", path: "/fixture" }, action: "select", group_id: "work", tab_id: "draft-1" } });
  } finally {
    await act(async () => root.unmount()); container.remove();
    useShellStore.setState(shell, true); useUiStore.setState(ui, true); useGroupFolds.setState(folds, true); vi.unstubAllGlobals();
    for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) document.documentElement.style.removeProperty(name);
  }
});

it("draws a bot's group under the operator's own tabs with no ungrouped header, folded while none of its thread tabs holds a session", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
  const local: Device = { ...blankDevice(), id: "local", label: "This Mac", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() };
  const tab = (id: string, number: number, name: string | null): Tab => ({ id, workspace_id: "engine", checkout_id: "checkout", label: name, empty: true, delegated: false, panes: [], sidebar: { manual_name: name, number, named_by_operator: name !== null, focused_pane_id: "", program: null }, agent: null });
  const botGroup = { id: "g1", name: "리뷰 봇", tabs: ["thread-12"], role: "desk" as const, bot: "b1", threads: [{ thread: 12, tab_id: "thread-12" }] };
  const checkout: Checkout = { ...blankCheckout(), id: "checkout", workspace_id: "project", path: "/fixture", label: "Fixture", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "mine", strip: [], next_tab_label: "3", tabs: [tab("mine", 1, "내 탭"), tab("thread-12", 2, null)], agent_scope: emptyScope(), agent_groups: { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["mine"] }, botGroup], start_receipts: [] } };
  const workspace: Workspace = { ...blankWorkspace(), id: "project", label: "Fixture", path: "/fixture", device_id: "local", registered: true, temporary: false, pinned: false, is_git: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] };
  const bot = { id: "b1", name: "리뷰 봇", default: false, look: null, photo: null } as unknown as DeskBot;
  const thread = { number: 12, bot: "b1", title: "1.3.3 릴리스 점검", text: "1.3.3 나가기 전에 서명이랑 공증 다 봐 줘", text_cut: true, mark: "turn", mark_read: false } as unknown as DeskThreadRow;
  const shell = useShellStore.getState(), ui = useUiStore.getState(), folds = useGroupFolds.getState();
  const actions = createActions(() => true);
  const container = document.createElement("div"); document.body.append(container); const root = createRoot(container);
  try {
    useGroupFolds.setState({ closed: new Set() });
    useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
    useShellStore.setState({ connection: "live", agents: [], desk: { bots: [bot], settings: { enabled: true }, lane: {} } as never, deskThreads: { rows: [thread], live_rows: [] } as unknown as DeskThreadsSection, rest: legacyRest({ navigator: { siblings_shown: 5, notices: noticesOf([notice("bot_thread_asks", { kind: "bot", device: "local", bot: "b1", thread: 12 }, "needs_you")]), devices: [local], workspaces: [workspace], focused_device_id: "local", focused_checkout_id: checkout.id } }, []) });
    await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));
    // The operator's own tab stays under the checkout: no ungrouped header, since a bot's group is not a named group.
    expect(container.querySelector('[data-sidebar-group-select="ungrouped"]')).toBeNull();
    expect(container.querySelector('[data-sidebar-tab="mine"]')?.closest("[data-sidebar-named-group]")).toBeNull();
    const group = container.querySelector('[data-sidebar-bot-group="b1"]')!;
    expect(group.querySelector('[data-sidebar-group-select="g1"]')?.textContent).toContain("리뷰 봇");
    expect(group.querySelector('[data-group-bot="b1"]')).not.toBeNull();
    // Its thread asks: the folded group's header still says so.
    expect(group.querySelector('[data-sidebar-bot-group-turn="true"]')).not.toBeNull();
    expect(group.querySelector('[data-sidebar-thread-tab="12"]')).toBeNull();
    await act(async () => group.querySelector<HTMLButtonElement>("[aria-expanded]")!.click());
    const line = group.querySelector('[data-sidebar-thread-tab="12"]')!;
    expect(line.textContent).toContain("#12");
    expect(line.textContent).toContain("1.3.3 릴리스 점검");
    expect(line.querySelector('[data-sidebar-thread-mark="turn"]')).not.toBeNull();
    // Its title is Hide AI's, and its first post shows on the line's hover, cut with `…` (PRD bot-thread-analysis B1, B2).
    vi.useFakeTimers();
    try {
      await act(async () => { line.querySelector("[data-sidebar-tab]")!.dispatchEvent(new MouseEvent("pointermove", { bubbles: true })); vi.advanceTimersByTime(1_000); });
      expect(document.querySelector("[data-thread-post-hint]")?.textContent).toBe("First post1.3.3 나가기 전에 서명이랑 공증 다 봐 줘…");
    } finally { vi.useRealTimers(); }
    // At rest the head wears no ring: it says a state the thread has, never that it has none (final.html ⑤).
    await act(async () => useShellStore.setState({ deskThreads: { rows: [{ ...thread, mark: "quiet" }], live_rows: [] } as unknown as DeskThreadsSection }));
    expect(group.querySelector('[data-sidebar-thread-tab="12"] [data-sidebar-thread-mark]')).toBeNull();
    expect(group.querySelector('[data-sidebar-thread-tab="12"] [data-mark]')).toBeNull();
    await act(async () => useShellStore.setState({ deskThreads: { rows: [{ ...thread, mark: "done" }], live_rows: [] } as unknown as DeskThreadsSection }));
    expect(group.querySelector('[data-sidebar-thread-tab="12"] [data-sidebar-thread-mark="done"]')).not.toBeNull();
    // Pushed out of the rows by fifty newer threads, its line keeps the title the core sends with the tab.
    const rest = useShellStore.getState().rest!;
    const titled = { ...checkout, agent_groups: { ...checkout.agent_groups!, groups: [checkout.agent_groups!.groups[0]!, { ...botGroup, threads: [{ thread: 12, tab_id: "thread-12", title: "1.3.3 릴리스 점검" }] }] } };
    await act(async () => useShellStore.setState({ deskThreads: { rows: [], live_rows: [] } as unknown as DeskThreadsSection, rest: { ...rest, navigator: { ...rest.navigator, workspaces: [{ ...workspace, checkouts: [titled] }] } } }));
    expect(container.querySelector('[data-sidebar-thread-tab="12"] [data-sidebar-tab-name]')?.textContent).toBe("1.3.3 릴리스 점검");
    // An ordinary group of the operator's brings the ungrouped header back.
    const grouped = { ...checkout, agent_groups: { ...checkout.agent_groups!, groups: [...checkout.agent_groups!.groups, { id: "work", name: "작업", tabs: [] }] } };
    await act(async () => useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, workspaces: [{ ...workspace, checkouts: [grouped] }] } } }));
    expect(container.querySelector('[data-sidebar-group-select="ungrouped"]')).not.toBeNull();
    expect(container.querySelector('[data-sidebar-bot-group="b1"]')).not.toBeNull();
  } finally {
    await act(async () => root.unmount()); container.remove();
    useShellStore.setState(shell, true); useUiStore.setState(ui, true); useGroupFolds.setState(folds, true); vi.unstubAllGlobals();
    for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) document.documentElement.style.removeProperty(name);
  }
});

it("names a terminal tab by what its focused pane runs, and Terminal, numbered from the second, while its shell waits", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  const sizes = ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"];
  for (const name of sizes) document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
  const local: Device = { ...blankDevice(), id: "local", label: "This Mac", kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() };
  const terminal = (id: string, program: string | null): Tab => ({ id, workspace_id: "project", checkout_id: "checkout", label: program ?? "Tab 1", empty: false, delegated: false, panes: [{ ...blankPane(), id: `${id}-pane` }], sidebar: { manual_name: null, number: 1, named_by_operator: false, focused_pane_id: `${id}-pane`, program }, agent: null } as Tab);
  const checkout: Checkout = { ...blankCheckout(), id: "checkout", workspace_id: "project", path: "/fixture", label: "Fixture", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "idle", strip: [], next_tab_label: "Tab 3", tabs: [terminal("idle", null), terminal("server", "node"), terminal("second", null)], agent_scope: emptyScope(), agent_groups: { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: ["idle", "server", "second"] }], start_receipts: [] } };
  const workspace: Workspace = { ...blankWorkspace(), id: "project", label: "Fixture", path: "/fixture", device_id: "local", registered: true, temporary: false, pinned: false, is_git: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] };
  const shell = useShellStore.getState(), ui = useUiStore.getState();
  const container = document.createElement("div"); document.body.append(container); const root = createRoot(container);
  try {
    useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
    useShellStore.setState({ connection: "live", agents: [], rest: legacyRest({ navigator: { siblings_shown: 5, devices: [local], workspaces: [workspace], focused_device_id: "local", focused_checkout_id: checkout.id } }, []) });
    await act(async () => root.render(<TooltipProvider><Sidebar actions={createActions(() => true)} /></TooltipProvider>));
    const line = (tab: string) => container.querySelector(`[data-sidebar-tab-line="${tab}"] [data-sidebar-tab-name]`);
    expect(line("idle")?.textContent).toBe("Terminal");
    expect(line("idle")?.hasAttribute("data-sidebar-tab-program")).toBe(false);
    expect(line("server")?.textContent).toBe("node");
    expect(line("server")?.getAttribute("data-sidebar-tab-program")).toBe("node");
    expect(line("second")?.textContent).toBe("Terminal 2");
    const mark = (tab: string) => container.querySelector(`[data-sidebar-tab-line="${tab}"] [data-sidebar-tab-mark]`)?.getAttribute("data-sidebar-tab-mark");
    expect([mark("idle"), mark("server"), mark("second")]).toEqual(["quiet", "waiting", "quiet"]);
  } finally {
    await act(async () => root.unmount()); container.remove();
    useShellStore.setState(shell, true); useUiStore.setState(ui, true); vi.unstubAllGlobals();
    for (const name of sizes) document.documentElement.style.removeProperty(name);
  }
});
