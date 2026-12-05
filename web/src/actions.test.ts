// @vitest-environment jsdom
import { afterAll, afterEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { clearProbeCache } from "./terminalLinkProvider";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { frontDeviceId } from "./devices";
import { overviewDeviceOf } from "./overviewTasks";
import { frontTool } from "./toolCells";
import { workspaceKey } from "./viewLayout";
import type { DispatchFn } from "./ws";
import { SHOW_ANSWER_MS } from "./remoteView";
import { FindBar } from "./Overlays";
import { TooltipProvider } from "./components/ui/tooltip";
import type { Checkout, SnapshotRest } from "./snapshot";
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { WorkspaceScreen } from "./WorkspaceScreen";
import { attachTerminal, terminalFor } from "./terminals";
import { installKeyboardOwner, keyboardCommandOwner, noteCommandDelivered, noteKeyboardOwner, type KeyboardOwner } from "./viewFocus";
import { emptyScope } from "../test/legacyAgentScope";

// jsdom has no canvas. Keep real actions and terminals while answering
// xterm's canvas capability probe at the browser boundary.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
afterEach(() => useUiStore.getState().setViewFocusRequest(null));

it.each([
  { arrival: "before", folded: false, input: "terminal" },
  { arrival: "after", folded: false, input: "terminal" },
  { arrival: "after", folded: true, input: "terminal" },
  { arrival: "after", folded: true, input: "tool" },
  { arrival: "after", folded: false, input: "popup" },
])("returns a hidden native page's keyboard without replacing newer input ($arrival, folded=$folded, input=$input)", async ({ arrival, folded, input }) => {
  const saved = useShellStore.getState();
  const savedUi = useUiStore.getState();
  const previousHost = window.hideHost;
  const previousStyle = document.documentElement.getAttribute("style");
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.documentElement.style.setProperty("--font-mono", "monospace");
  let nativeFocus: (event: import("./host").BrowserHostEvent) => void = () => {};
  const workspace = { device_id: "local", path: "/repo" };
  const scope = emptyScope();
  scope.closes["p"] = { decision: { action: "close" }, subtree: null, subtree_all: null, stop_work: { rows: [], unknown: null } };
  const checkout: Checkout = {
    id: "c", workspace_id: "w", path: "/repo", label: "repo", branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, agent_scope: scope, next_tab_label: "Tab 2",
    tabs: [{ id: "t", workspace_id: "w", checkout_id: "c", label: "Tab 1", empty: false, delegated: false, panes: [{ id: "p", device_id: "local", device_pane_id: "p", cwd: "/repo", engine_label: null, terminal_title: null, identity_label: null, status_code: "idle", requires_close_confirmation: false, requires_close_status_check: false }] }], active_tab_id: "t", strip: [],
  };
  const rest: SnapshotRest = {
    navigator: { focused_device_id: "local", focused_checkout_id: "c", focused_workspace_id: "w", agent_scope: scope, devices: [], workspaces: [{ id: "w", label: "repo", device_id: "local", path: "/repo", registered: true, temporary: false, pinned: false, inactive_checkouts: { expanded: false, checkout_ids: [] }, agent_scope: scope, checkouts: [checkout] }] },
    workspace_view: { ...workspace, open: true, tray: { tab_id: "t1", shown: true, count: 0 }, tool: folded ? "explorer" : null, document_width: null, explorer_width: null, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view", layout: { active_area: "a1", limits: { areas: 8, depth: 4, displays: 32 }, display_count: 1, root: { area: { id: "a1", active: "b", displays: [{ id: "b", tab_id: null, path: "", committed: null, preview: false, reason: null, kind: "browser", state: "open", label: "page", url: "https://page.test/" }] } } } },
    ui_state: {},
  };
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1024);
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Object.assign(window, { hideHost: { kind: "electron", browser: { onEvent: (listener: typeof nativeFocus) => { nativeFocus = listener; return () => {}; }, sync() {}, command() {} } } });
  document.body.innerHTML = '<div data-workspace-screen="c"><div data-pane-view="p"></div><aside data-lane="explorer"><input data-live-tool /></aside></div><div role="dialog"><input data-popup /></div><div data-screen></div>';
  const root = createRoot(document.querySelector("[data-screen]")!);
  const sent: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { sent.push(event); return true; });
  useShellStore.setState({ rest, connection: "live", focusedPaneId: "p", agents: [], editor: null });
  useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
  let detach: (() => void) | undefined;
  let remove: (() => void) | undefined;
  try {
    detach = attachTerminal("p", document.querySelector("[data-pane-view]")!, (event) => { sent.push(event); return true; }, actions, 1);
    const terminal = terminalFor("p")!.textarea!;
    remove = installKeyboardOwner();
    await act(async () => root.render(createElement(TooltipProvider, null, createElement(WorkspaceScreen, { actions }))));
    expect(useUiStore.getState().drawnLane.mode).not.toBe("closed");
    act(() => terminal.focus());
    // Reopening the lane requested native focus, but its report has not yet
    // reached the shell when the next menu command closes the lane.
    const focus = () => act(() => nativeFocus({ kind: "focus", workspace: workspaceKey(workspace), id: "b" }));
    if (arrival === "before") focus();
    act(() => {
      if (folded) actions.setWorkspaceView({ documents: false });
      else actions.closeLane();
      noteCommandDelivered();
    });
    if (arrival === "after") focus();
    expect(keyboardCommandOwner()).toMatchObject({ kind: arrival === "after" ? "view" : "pane", workspace: "c" });
    const destination = input === "terminal" ? terminal : document.querySelector<HTMLInputElement>(input === "tool" ? "[data-live-tool]" : "[data-popup]")!;
    if (input !== "terminal") act(() => destination.focus());
    await act(async () => useShellStore.setState({ rest: { ...rest, workspace_view: { ...rest.workspace_view!, ...(folded ? { tray: { ...rest.workspace_view!.tray, shown: false } } : { open: false }) } } }));
    // The terminal remained the shell's active element throughout native
    // focus. Returning it cannot depend on another DOM focus event.
    expect(document.activeElement).toBe(destination);
    act(() => actions.closeFocused());
    expect(sent.filter((event) => event.kind === "close_pane")).toEqual(input === "terminal" ? [{ schema_version: 2, kind: "close_pane", payload: { pane_id: "p", confirmed: false } }] : []);
    expect(keyboardCommandOwner()).toEqual(input === "terminal" ? { kind: "pane", workspace: "c", paneId: "p" } : input === "tool" ? { kind: "tool", workspace: "c" } : { kind: "none" });
  } finally {
    await act(async () => root.unmount());
    remove?.();
    detach?.();
    Object.assign(window, { hideHost: previousHost });
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
    width.mockRestore();
    if (previousStyle === null) document.documentElement.removeAttribute("style");
    else document.documentElement.setAttribute("style", previousStyle);
  }
});

describe("which pages the keyboard follows", () => {
  const workspace = { device_id: "local", path: "/repo" };
  const opened = () => {
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    const requestIds = () => sent.filter((event) => event.kind === "browser_open").map((event) => (event.payload as { request_id?: string }).request_id);
    return { actions, requestIds };
  };

  it("names a page the operator opens and waits for the display the core answers with", () => {
    const { actions, requestIds } = opened();
    actions.openBrowser("https://a.test/", workspace, undefined, undefined, "pane-1");
    actions.openBrowser("https://pr.test/", workspace);
    const [fromLink, fromRow] = requestIds();
    expect(fromLink).toMatch(/^follow:/);
    expect(fromRow).toMatch(/^follow:/);
    expect(fromRow).not.toBe(fromLink);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey(workspace), browserOpen: fromRow });
  });

  it("leaves the keyboard alone for a New tab and a page's own new tab", () => {
    const { actions, requestIds } = opened();
    actions.openBrowser("", workspace, "a1");
    actions.openBrowser("https://b.test/", workspace, undefined, "page-1");
    expect(requestIds()).toEqual([undefined, undefined]);
    expect(useUiStore.getState().viewFocusRequest).toBeNull();
  });
});

// In another computer's screen a ⌘-click or Open in default browser on that
// computer's loopback, LAN or local name would reach nothing: the showing
// window's default browser opens only public addresses. Such a link opens
// as a page in the Workspace in front, which reaches it through that
// computer (docs/BROWSER_DISPLAYS.md, A page in another computer's screen).
describe("a link of another computer's screen", () => {
  it("opens that computer's local address as a page in front, and a public one in the default browser", () => {
    const saved = useShellStore.getState();
    const savedUi = useUiStore.getState();
    const opened = vi.fn();
    vi.stubGlobal("hideRemote", { bridge: 1, socket: {}, clipboardWrite: async () => true, onMenuCommand: () => {}, onVisible: () => {} });
    vi.spyOn(window, "open").mockImplementation((...args) => { opened(...args); return null; });
    try {
      useShellStore.setState({ rest: { workspace_view: { device_id: "mini", path: "/web", layout: null } } as never });
      useUiStore.setState({ screen: { kind: "workspace" } as never });
      const sent: Parameters<DispatchFn>[0][] = [];
      const actions = createActions((event) => { sent.push(event); return true; });
      for (const url of ["http://localhost:5173/", "http://192.168.0.4:8080/", "http://printer.local/"]) actions.openLink(url, true);
      expect(sent.filter((event) => event.kind === "browser_open").map((event) => (event.payload as { url: string; workspace: unknown }).url)).toEqual(["http://localhost:5173/", "http://192.168.0.4:8080/", "http://printer.local/"]);
      expect(opened).not.toHaveBeenCalled();
      actions.openLink("https://github.com/with-hide/hide", true);
      expect(opened).toHaveBeenCalledExactlyOnceWith("https://github.com/with-hide/hide", "_blank", "noopener,noreferrer");
    } finally {
      useShellStore.setState(saved, true);
      useUiStore.setState(savedUi, true);
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    }
  });
});

// A modified local-network link belongs beside the device pane.
// Public modified links still use the showing computer's default browser.
describe("a link of an SSH device's pane", () => {
  it("opens device local-network links beside the pane and public modified links externally", () => {
    const saved = useShellStore.getState();
    const savedUi = useUiStore.getState();
    const opened = vi.fn();
    vi.spyOn(window, "open").mockImplementation((...args) => { opened(...args); return null; });
    try {
      const device = { session: { agents: [], workspaces: [{ checkouts: [{ tabs: [{ panes: [{ id: "w2:p1", device_id: "devbox" }] }] }] }] } };
      useShellStore.setState({ rest: { workspace_view: { device_id: "devbox", path: "/srv/web", layout: null }, status: { remote: [device] } } as never });
      useUiStore.setState({ screen: { kind: "workspace" } as never });
      const sent: Parameters<DispatchFn>[0][] = [];
      const actions = createActions((event) => { sent.push(event); return true; });
      for (const url of ["http://localhost:5173/", "http://127.0.0.1:8080/x", "http://[::1]:3000/", "http://192.168.0.4:8080/", "http://printer.local/", "http://printer/", "http://100.64.0.1/", "http://169.254.169.254/", "http://0.0.0.0:8080/"]) actions.openLink(url, true, "w2:p1");
      const pages = sent.filter((event) => event.kind === "browser_open").map((event) => event.payload as { url: string; workspace: { device_id: string }; opener_pane?: string });
      expect(pages.map((page) => [page.url, page.workspace.device_id, page.opener_pane])).toEqual([
        ["http://localhost:5173/", "devbox", "w2:p1"],
        ["http://127.0.0.1:8080/x", "devbox", "w2:p1"],
        ["http://[::1]:3000/", "devbox", "w2:p1"],
        ...["http://192.168.0.4:8080/", "http://printer.local/", "http://printer/", "http://100.64.0.1/", "http://169.254.169.254/", "http://0.0.0.0:8080/"].map((url) => [url, "devbox", "w2:p1"]),
      ]);
      expect(opened).not.toHaveBeenCalled();
      for (const url of ["https://github.com/with-hide/hide"]) actions.openLink(url, true, "w2:p1");
      actions.openLink("http://localhost:5173/", true, "w1:p1");
      expect(opened.mock.calls.map(([url]) => url)).toEqual(["https://github.com/with-hide/hide", "http://localhost:5173/"]);
      expect(sent.filter((event) => event.kind === "browser_open")).toHaveLength(9);

      // In Desk's room a page of its desk opened from here would load this
      // machine's loopback, and on another screen there is no Workspace to
      // show one: the link opens nothing, never this machine's default
      // browser.
      useShellStore.setState({ rest: { workspace_view: { device_id: "devbox", path: "/srv/web", layout: null }, desk_view: { device_id: "mac", path: "hide:desk", layout: null }, status: { remote: [device] } } as never });
      for (const screen of ["desk", "missions"]) {
        useUiStore.setState({ screen: { kind: screen } as never });
        for (const external of [true, false]) actions.openLink("http://localhost:5173/", external, "w2:p1");
      }
      expect(sent.filter((event) => event.kind === "browser_open")).toHaveLength(9);
      expect(opened).toHaveBeenCalledTimes(2);
    } finally {
      useShellStore.setState(saved, true);
      useUiStore.setState(savedUi, true);
      vi.restoreAllMocks();
    }
  });
});

describe("Find while an agent answers its own search request", () => {
  it.each([false, true])("follows the answer only while the keyboard stays at its origin (moved: %s)", async (moved) => {
    const { act, createElement } = await import("react");
    const { createRoot } = await import("react-dom/client");
    const { installKeyboardOwner, keyboardCommandOwner, keyboardOwner, noteKeyboardOwner } = await import("./viewFocus");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    useUiStore.setState({ overlay: "none", agentFindRequest: null, screen: { kind: "workspace" } });
    useShellStore.setState({ rest: { navigator: { agents: [{ pane_id: "pane-1", own_find: true }] } } as never, focusedPaneId: "pane-1", find: null });
    document.body.innerHTML = '<div data-workspace-screen="c"><div data-pane-view="pane-1"><textarea></textarea></div><div data-view-area-id="a1"><input data-document /></div></div><button role="menu">Find</button><div data-find-host></div>';
    const remove = installKeyboardOwner();
    const root = createRoot(document.querySelector("[data-find-host]")!);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    try {
      act(() => root.render(createElement(TooltipProvider, null, createElement(FindBar, { actions, paneId: "pane-1" }))));
      document.querySelector("textarea")!.focus();
      // A menu borrows focus; its command still belongs to the pane.
      document.querySelector<HTMLButtonElement>('[role="menu"]')!.focus();
      expect(keyboardCommandOwner()).toEqual({ kind: "pane", workspace: "c", paneId: "pane-1" });
      expect(keyboardOwner()).toEqual({ kind: "none" });
      act(() => actions.openFind());
      const pending = useUiStore.getState().agentFindRequest!;
      expect(sent).toEqual([{ schema_version: 2, kind: "pane_find_open", payload: { pane_id: "pane-1", request_id: pending.id } }]);
      expect(document.querySelector("[data-find-bar]")).toBeNull();
      const documentInput = document.querySelector<HTMLInputElement>("[data-document]")!;
      if (moved) documentInput.focus();
      act(() => useShellStore.setState({ find: { pane_id: "pane-1", term: "", index: 0, total: 0, opened: { request_id: pending.id, route: "bar" } } as never }));
      expect(useUiStore.getState().agentFindRequest).toBeNull();
      if (moved) {
        expect(document.querySelector("[data-find-bar]")).toBeNull();
        expect(document.activeElement).toBe(documentInput);
      } else {
        expect(document.querySelector("[data-find-bar] input")).not.toBeNull();
        expect(document.activeElement).toBe(document.querySelector("[data-find-bar] input"));
      }
    } finally {
      act(() => root.unmount());
      remove();
      noteKeyboardOwner({ kind: "none" });
      document.body.innerHTML = "";
      useUiStore.setState({ overlay: "none", agentFindRequest: null });
      useShellStore.setState({ rest: null, focusedPaneId: null, find: null });
      vi.unstubAllGlobals();
    }
  });
});

describe("Find over a pane that shows its conversation", () => {
  it("searches the conversation's whole record on Enter, going older, and ends the find on close", async () => {
    const { act, createElement } = await import("react");
    const { createRoot } = await import("react-dom/client");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    const thread = { generation: 4, state: "ready", pane_id: "pane-1", machine: "mac", failure: null, pane: "same", connected: true, has_older: true, older: "idle", tail: null, input: null, queue: null, choice: {} };
    // The agent has its own find, which the conversation's find stands in for while the conversation is shown.
    useShellStore.setState({ rest: { navigator: { agents: [{ pane_id: "pane-1", own_find: true }] } } as never, focusedPaneId: "pane-1", find: null, sessionThread: thread as never, sessionThreadFind: null });
    useUiStore.setState({ overlay: "none", agentFindRequest: null, paneConversation: { paneId: "pane-1", session: "s" } });
    document.body.innerHTML = "<div data-find-host></div>";
    const root = createRoot(document.querySelector("[data-find-host]")!);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    const finds = () => sent.filter((event) => event.kind === "session_thread_find").map((event) => event.payload);
    try {
      act(() => root.render(createElement(TooltipProvider, null, createElement(FindBar, { actions, paneId: "pane-1" }))));
      act(() => actions.openFind());
      expect(sent.filter((event) => event.kind === "pane_find_open")).toEqual([]);
      const input = document.querySelector<HTMLInputElement>("[data-find-bar] input")!;
      expect(input.dataset.findConversation).toBe("true");
      act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "포트");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      act(() => { input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      act(() => { input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true })); });
      expect(finds()).toEqual([{ generation: 4, term: "포트", step: 1 }, { generation: 4, term: "포트", step: -1 }]);
      expect(sent.filter((event) => event.kind === "pane_find")).toEqual([]);
      const count = () => document.querySelector<HTMLElement>("[data-find-count]")!.textContent;
      act(() => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 0, total: 0, truncated: false, searching: true } }));
      expect(count()).toBe("Searching…");
      act(() => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 2, total: 64, truncated: true, searching: false, current: { record: "r", start: 0, update: 1 } } }));
      expect(count()).toBe("2/64+");
      act(() => document.querySelector<HTMLButtonElement>('[aria-label="Close find"]')!.click());
      expect(finds().at(-1)).toEqual({ generation: 4, term: "", step: 0 });
      expect(document.querySelector("[data-find-bar]")).toBeNull();
    } finally {
      act(() => root.unmount());
      document.body.innerHTML = "";
      useUiStore.setState({ overlay: "none", agentFindRequest: null, paneConversation: null });
      useShellStore.setState({ rest: null, focusedPaneId: null, find: null, sessionThread: null, sessionThreadFind: null });
      vi.unstubAllGlobals();
    }
  });
});

// mission-132 `find`: ⌘F on Hide Bot's screen opens the bar a session's conversation opens, over the conversation the
// keyboard is in (`deskFindPlace`, the room's right side by `focusedPlace`): the room's posts, a thread's replies, or a
// session standing there, each searched over its whole record by the core.
describe("Find on Hide Bot's screen", () => {
  it("opens the conversation's find bar where the keyboard is, searches that conversation on Enter, and ends it on close", async () => {
    const { act, createElement } = await import("react");
    const { createRoot } = await import("react-dom/client");
    const { DeskFindBar } = await import("./Overlays");
    const { DESK_ROOM_CLOSED } = await import("./deskRoom");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    const thread = { generation: 4, state: "ready", pane_id: "w1:p2", machine: "mac", failure: null, pane: "same", connected: true, has_older: true, older: "idle", tail: null, input: null, queue: null, choice: {} };
    useShellStore.setState({ rest: null, find: null, sessionThread: thread as never, sessionThreadFind: null });
    useUiStore.setState({ overlay: "none", deskFind: null, screen: { kind: "desk" }, deskRoom: { ...DESK_ROOM_CLOSED, bot: "b2", thread: 7 } });
    document.body.innerHTML = [
      '<div data-desk-find-scope="room"><div data-room-bar></div><textarea data-desk-composer-input data-room-box></textarea></div>',
      '<aside data-escape-place="true" data-desk-find-scope="side"><div data-thread-bar></div><div data-session-bar></div><textarea data-desk-composer-input data-side-box></textarea></aside>',
    ].join("");
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    const finds = () => sent.filter((event) => event.kind === "session_thread_find").map((event) => event.payload);
    const roots = [
      ["[data-room-bar]", { bot: { room: "b2" } }],
      ["[data-thread-bar]", { bot: { thread: 7 } }],
      ["[data-session-bar]", { session: "w1:p2" }],
    ].map(([host, place]) => {
      const root = createRoot(document.querySelector(host as string)!);
      act(() => root.render(createElement(TooltipProvider, null, createElement(DeskFindBar, { actions, place: place as never }))));
      return root;
    });
    const bar = () => document.querySelector<HTMLElement>("[data-find-bar]");
    const type = (term: string, shiftKey = false) => {
      const input = bar()!.querySelector("input")!;
      act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, term);
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      act(() => { input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey, bubbles: true })); });
    };
    try {
      // The keyboard in the room: the room's posts.
      document.querySelector<HTMLElement>("[data-room-box]")!.focus();
      act(() => actions.openFind());
      expect(bar()?.dataset.findBar).toBe("room:b2");
      expect(bar()!.querySelector("input")!.dataset.findConversation).toBe("true");
      expect(document.activeElement).toBe(bar()!.querySelector("input"));
      type("포트");
      type("포트", true);
      expect(finds()).toEqual([{ generation: 0, term: "포트", step: 1, bot: { room: "b2" } }, { generation: 0, term: "포트", step: -1, bot: { room: "b2" } }]);
      const count = () => bar()!.querySelector<HTMLElement>("[data-find-count]")!.textContent;
      // Another conversation's section counts nothing here; this room's does, as a session's find counts.
      act(() => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 1, total: 3, truncated: false, searching: false, bot: { thread: 7 }, item: 12 } }));
      expect(count()).toBe("");
      act(() => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 2, total: 3, truncated: false, searching: false, bot: { room: "b2" }, item: 5 } }));
      expect(count()).toBe("2/3");

      // The keyboard moves to the thread at the right: the room's find ends and the thread's bar opens.
      document.querySelector<HTMLElement>("[data-side-box]")!.focus();
      act(() => actions.openFind());
      expect(finds().at(-1)).toEqual({ generation: 0, term: "", step: 0, bot: { room: "b2" } });
      expect(document.querySelectorAll("[data-find-bar]")).toHaveLength(1);
      expect(bar()?.dataset.findBar).toBe("thread:7");
      type("deploy");
      expect(finds().at(-1)).toEqual({ generation: 0, term: "deploy", step: 1, bot: { thread: 7 } });
      // × ends it and gives the keyboard back to the thread's box.
      act(() => document.querySelector<HTMLButtonElement>('[aria-label="Close find"]')!.click());
      expect(finds().at(-1)).toEqual({ generation: 0, term: "", step: 0, bot: { thread: 7 } });
      expect(bar()).toBeNull();
      expect(document.activeElement).toBe(document.querySelector("[data-side-box]"));

      // A session tab of the thread: the session's own find, by its thread's generation.
      useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, bot: "b2", thread: 7, session: "w1:p2" } });
      act(() => actions.openFind());
      expect(bar()?.dataset.findBar).toBe("session:w1:p2");
      type("port");
      expect(finds().at(-1)).toEqual({ generation: 4, term: "port", step: 1 });
    } finally {
      for (const root of roots) act(() => root.unmount());
      document.body.innerHTML = "";
      useUiStore.setState({ overlay: "none", deskFind: null, screen: null, deskRoom: DESK_ROOM_CLOSED });
      useShellStore.setState({ rest: null, find: null, sessionThread: null, sessionThreadFind: null });
      vi.unstubAllGlobals();
    }
  });
});

// The MacBook's window after the core moved to the Mac mini: its own checkout
// is in the node's session, and the path a pane prints is the MacBook's.
describe("a terminal link to a file of this window's own checkout", () => {
  const checkout = { id: "remote:mbp:checkout:1", workspace_id: "remote:mbp:project:1", path: "/work/proj-m", exists: true };
  const rest = {
    navigator: { devices: [{ id: "core", kind: "local" }, { id: "mbp", kind: "remote", dials_in: true }], workspaces: [] },
    status: { remote: [{ target_id: "mbp", session: { workspaces: [{ id: checkout.workspace_id, device_id: "mbp", path: checkout.path, checkouts: [checkout] }] } }] },
  } as never;
  const revealed = async (hash: string) => {
    window.location.hash = hash;
    const sent: Parameters<DispatchFn>[0][] = [];
    createActions((event) => { sent.push(event); return true; }).openTerminalPath({ real: "/work/proj-m/README.md", kind: "file" }, null, null, false);
    await vi.waitFor(() => expect(sent.some((event) => event.kind === "reveal_path")).toBe(true));
    return sent.find((event) => event.kind === "reveal_path")?.payload;
  };

  afterEach(() => {
    window.location.hash = "";
    clearProbeCache();
    Reflect.deleteProperty(window, "hideHost");
    useShellStore.setState({ rest: null });
  });

  it("names the node, so the core's machine never judges the path against its own checkouts", async () => {
    Object.assign(window, { hideHost: { kind: "electron", probePaths: async (paths: string[]) => paths.map((path) => ({ real: path, kind: "directory" })), openPath: vi.fn() } });
    useShellStore.setState({ rest });
    expect(await revealed("#token=t&node=mbp")).toMatchObject({ path: "/work/proj-m/README.md", workspace_id: checkout.workspace_id, checkout_id: checkout.id, device_id: "mbp" });
  });

  it("names no device for a checkout of the core's own machine", async () => {
    Object.assign(window, { hideHost: { kind: "electron", probePaths: async (paths: string[]) => paths.map((path) => ({ real: path, kind: "directory" })), openPath: vi.fn() } });
    const own = { ...checkout, id: "c1", workspace_id: "w1" };
    useShellStore.setState({ rest: { navigator: { devices: [{ id: "core", kind: "local" }], workspaces: [{ id: "w1", device_id: "core", path: own.path, checkouts: [own] }] }, status: { remote: [] } } as never });
    const payload = await revealed("#token=t");
    expect(payload).toMatchObject({ checkout_id: "c1" });
    expect(payload).not.toHaveProperty("device_id");
  });
});

// PRD outside-path-in-hide: a file outside every checkout opens in Hide from
// a desktop window on the core's machine, by the grant its host gives it.
describe("a terminal link to a file outside every checkout", () => {
  const own = { id: "c1", workspace_id: "w1", path: "/repo", exists: true };
  const grant = { id: "0123456789abcdef0123456789abcdef", name: "shot.png", kind: "image" as const };
  const host = (granted: typeof grant | null) => {
    const external = { open: vi.fn(async () => granted), read: vi.fn(), describe: vi.fn(), live: vi.fn() };
    const openPath = vi.fn();
    Object.assign(window, { hideHost: { kind: "electron", probePaths: async (paths: string[]) => paths.map((path) => ({ real: path, kind: "directory" })), openPath, external } });
    return { external, openPath };
  };
  const clicked = (link = "/tmp/shot.png", node = "#token=t") => {
    window.location.hash = node;
    useShellStore.setState({ rest: { navigator: { devices: [{ id: "core", kind: "local" }, { id: "mbp", kind: "remote", dials_in: true }], workspaces: [{ id: "w1", device_id: "core", path: own.path, checkouts: [own] }] }, status: { remote: [] }, workspace_view: { device_id: "core", path: own.path } } as never });
    useUiStore.setState({ screen: { kind: "workspace" } } as never);
    const sent: Parameters<DispatchFn>[0][] = [];
    createActions((event) => { sent.push(event); return true; }).openTerminalPath({ real: link, kind: "file" }, 3, null, false, "auto", "pane-1");
    return sent;
  };

  afterEach(() => {
    window.location.hash = "";
    clearProbeCache();
    Reflect.deleteProperty(window, "hideHost");
    useShellStore.setState({ rest: null });
  });

  it("opens it as a tab of the Workspace in front named by its grant alone, the pressed pane its owner (B1, D-05, D-54)", async () => {
    const { external, openPath } = host(grant);
    const sent = clicked();
    await vi.waitFor(() => expect(sent.some((event) => event.kind === "external_open")).toBe(true));
    expect(external.open).toHaveBeenCalledWith("/tmp/shot.png", "auto");
    const open = sent.find((event) => event.kind === "external_open")!;
    expect(open.payload).toEqual({ grant: grant.id, name: "shot.png", kind: "image", request_id: expect.stringMatching(/^follow:/), workspace: { device_id: "core", path: "/repo" }, opener_pane: "pane-1" });
    expect(JSON.stringify(sent)).not.toContain("/tmp");
    expect(openPath).not.toHaveBeenCalled();
  });

  it("sends nothing to the core when the host hands the file to the system instead (B7, B8, B17)", async () => {
    const { external } = host(null);
    const sent = clicked("/tmp/song.mp3");
    await vi.waitFor(() => expect(external.open).toHaveBeenCalled());
    await Promise.resolve();
    expect(sent.some((event) => event.kind === "external_open")).toBe(false);
  });

  it("hands it to the system from a window on another machine, which opens no outside file (D-09)", async () => {
    const { external, openPath } = host(grant);
    clicked("/tmp/shot.png", "#token=t&node=mbp");
    await vi.waitFor(() => expect(openPath).toHaveBeenCalledWith("/tmp/shot.png"));
    expect(external.open).not.toHaveBeenCalled();
  });
});

describe("input after a confirmed View close", () => {
  const workspace = { device_id: "local", path: "/repo" };
  const frame = (ids: string[], selected: string) => ({ ...workspace, open: true, tray: { tab_id: "t1", shown: true, count: 0 }, tool: "explorer", layout: { active_area: "a1", display_count: ids.length, root: { area: { id: "a1", active: selected, displays: ids.map((id) => ({ id, kind: "browser", state: "open", label: id, url: "", tab_id: null })) } } } });
  const setup = async () => {
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    const { installKeyboardOwner } = await import("./viewFocus");
    const remove = installKeyboardOwner();
    const checkout = { id: "c", path: "/repo" };
    const rest = { navigator: { focused_checkout_id: "c", focused_workspace_id: "w", workspaces: [{ id: "w", device_id: "local", checkouts: [checkout] }] }, workspace_view: frame(["d1", "d2"], "d1") } as never;
    useShellStore.setState({ rest, connection: "live", editor: null });
    document.body.innerHTML = '<div data-workspace-screen="c"><div data-view-area-id="a1"><button role="tab" aria-selected="true">next</button><div class="cm-content" tabindex="0" contenteditable="true"></div></div><input data-other /></div>';
    const content = document.querySelector<HTMLElement>(".cm-content")!;
    content.focus();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    const land = () => useShellStore.setState({ rest: { ...useShellStore.getState().rest, workspace_view: frame(["d2"], "d2") } as never });
    return { remove, actions, content, land, sent };
  };
  afterEach(() => { useShellStore.setState({ rest: null }); vi.unstubAllGlobals(); document.body.innerHTML = ""; });

  it("waits for removal, then follows the replacement content", async () => {
    const { remove, actions, content, land } = await setup();
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return 1; });
    try {
      actions.closeView("d1");
      expect(frames).toHaveLength(0);
      content.blur();
      land();
      frames.forEach((callback) => callback(0));
      expect(document.activeElement).toBe(content);
    } finally { remove(); }
  });

  it("keeps newer input when a delayed close finally removes its View", async () => {
    const { remove, actions, land } = await setup();
    const other = document.querySelector<HTMLInputElement>("[data-other]")!;
    try {
      actions.closeView("d1");
      other.focus();
      land();
      expect(document.activeElement).toBe(other);
    } finally { remove(); }
  });

  it("ends its pending focus follow when the save reports a failure", async () => {
    const { remove, actions, content, land } = await setup();
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return 1; });
    try {
      actions.closeView("d1");
      useShellStore.setState({ rest: { ...useShellStore.getState().rest, status: { last_error: { occurred_at: 1 } } } as never });
      content.blur();
      land();
      expect(frames).toHaveLength(0);
      expect(document.activeElement).not.toBe(content);
    } finally { remove(); }
  });

  it("keeps View commands in its toolbar while suppressing canvas input ownership", async () => {
    const { remove, actions, content, sent } = await setup();
    const { keyboardOwner, keyboardCommandOwner, noteDrawnViews } = await import("./viewFocus");
    const header = document.createElement("div");
    header.dataset.browserToolbar = "";
    header.innerHTML = "<input />";
    content.parentElement!.append(header);
    useUiStore.setState({ screen: { kind: "workspace" }, drawnLane: { mode: "overlay", view: "documents", tool: null, stacked: false } });
    noteDrawnViews({ workspace, layout: frame(["d1", "d2"], "d1").layout } as never);
    try {
      header.querySelector("input")!.focus();
      expect(keyboardOwner().kind).toBe("tool");
      expect(keyboardCommandOwner()).toEqual({ kind: "view", workspace: "c", areaId: "a1" });
      actions.newTabFocused();
      expect(sent.at(-1)?.kind).toBe("browser_open");
      actions.closeFocused();
      expect(sent.at(-1)).toMatchObject({ kind: "view_layout", payload: { action: "close", display_id: "d1" } });
    } finally { noteDrawnViews(null); remove(); }
  });

  it("routes a host Find command from a View toolbar to its document", async () => {
    const { remove, actions, content } = await setup();
    const { installKeyboard } = await import("./keyboard");
    const { noteDrawnViews, keyboardOwner } = await import("./viewFocus");
    let command: (id: string) => void = () => {};
    const previousHost = window.hideHost;
    Object.assign(window, { hideHost: { kind: "electron", platform: "darwin", onCommand: (listener: typeof command) => { command = listener; return () => {}; }, reportBindings: vi.fn(), reportLanguage: vi.fn(), reportDesk: vi.fn() } });
    useUiStore.setState({ screen: { kind: "workspace" }, drawnLane: { mode: "overlay", view: "documents", tool: null, stacked: false } });
    useShellStore.setState({ editor: { active_tab_id: "d1" } as never });
    noteDrawnViews({ workspace, layout: frame(["d1", "d2"], "d1").layout, geometry: { areas: [{ id: "a1" }] } } as never);
    const stopKeyboard = installKeyboard(actions);
    const header = document.createElement("div");
    header.dataset.documentHeader = "";
    header.innerHTML = "<button>Find in document</button>";
    content.parentElement!.append(header);
    try {
      header.querySelector("button")!.focus();
      expect(keyboardOwner().kind).toBe("tool");
      const before = useUiStore.getState().editorFindRequest;
      command("find_in_pane");
      expect(useUiStore.getState().editorFindRequest).toBe(before + 1);
      expect(useUiStore.getState().editorFindDisplay).toBe("d1");
      expect(useUiStore.getState().overlay).not.toBe("find");
    } finally { stopKeyboard(); noteDrawnViews(null); window.hideHost = previousHost; remove(); }
  });

  it("toggles the pane owning the composer while the last core focus still names another pane", async () => {
    const { remove, actions } = await setup();
    useUiStore.setState({ screen: { kind: "workspace" } });
    useShellStore.setState({ focusedPaneId: "w1:p2", agents: [
      { pane_id: "w1:p1", thread_capability: "ready", thread_identity: "one" },
      { pane_id: "w1:p2", thread_capability: "ready", thread_identity: "two" },
    ] as never });
    noteKeyboardOwner({ kind: "pane", workspace: workspace.path, paneId: "w1:p1" });
    try {
      actions.deskTerminal();
      expect(useUiStore.getState().paneConversation).toEqual({ paneId: "w1:p1", session: "one" });
      actions.deskTerminal();
      expect(useUiStore.getState().paneConversation).toBeNull();
    } finally { noteKeyboardOwner({ kind: "none" }); remove(); }
  });

  it("toggles a ready pane with Desk off or on, without returning it to Desk", async () => {
    const { remove, actions } = await setup();
    const { installKeyboard } = await import("./keyboard");
    let command: (id: string) => void = () => {};
    const reportDesk = vi.fn();
    const previousHost = window.hideHost;
    Object.assign(window, { hideHost: { kind: "electron", platform: "darwin", onCommand: (listener: typeof command) => { command = listener; return () => {}; }, reportBindings: vi.fn(), reportLanguage: vi.fn(), reportDesk } });
    const desk = (enabled: boolean) => ({ settings: { enabled, default_agent: null, location: "desk", cap: 8 }, lane: { view_width: null, session_width: null } }) as never;
    useUiStore.setState({ screen: { kind: "workspace" } });
    // Even a pane opened from Desk uses the general in-place conversation command.
    useShellStore.setState({ agents: [{ pane_id: "w1:p1", thread_capability: "ready", thread_identity: "session-one" }] as never, desk: desk(false), deskJobs: { jobs: [{ id: "job-1", pane_id: "w1:p1" }], workers: [] } as never, focusedPaneId: "w1:p1" });
    const stopKeyboard = installKeyboard(actions);
    try {
      expect(reportDesk).toHaveBeenLastCalledWith(false);
      command("desk_terminal");
      expect(useUiStore.getState().paneConversation).toEqual({ paneId: "w1:p1", session: "session-one" });
      actions.openDesk();
      expect(useUiStore.getState().screen).toEqual({ kind: "workspace" });

      useShellStore.setState({ desk: desk(true) });
      expect(reportDesk).toHaveBeenLastCalledWith(true);
      command("desk_terminal");
      expect(useUiStore.getState().paneConversation).toBeNull();
      expect(useUiStore.getState().screen).toEqual({ kind: "workspace" });
      useShellStore.setState({ agents: [{ pane_id: "w1:p1", thread_capability: "pending" }] as never });
      command("desk_terminal");
      expect(useUiStore.getState().paneConversation).toBeNull();
      useShellStore.setState({ agents: [] });
      command("desk_terminal");
      expect(useUiStore.getState().paneConversation).toBeNull();
    } finally { stopKeyboard(); window.hideHost = previousHost; remove(); }
  });

  it("continues a delayed menu close after automatic focus return", async () => {
    const { remove, actions, content, land } = await setup();
    const { act, createElement } = await import("react");
    const { createRoot } = await import("react-dom/client");
    const { useReturnFocus } = await import("./components/ui/layer");
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    let handback: (event: Event) => void = () => {};
    function Layer() { handback = useReturnFocus(true); return null; }
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return 1; });
    try {
      document.querySelector<HTMLElement>('[role="tab"]')!.focus();
      act(() => root.render(createElement(Layer)));
      const menu = document.createElement("button");
      menu.setAttribute("role", "menu");
      document.body.append(menu);
      menu.focus();
      actions.closeView("d1");
      act(() => root.unmount());
      menu.remove();
      handback(new Event("focusScopeAutoFocusOnUnmount", { cancelable: true }));
      expect(document.activeElement).toBe(document.querySelector('[role="tab"]'));
      land();
      frames.forEach((callback) => callback(0));
      expect(document.activeElement).toBe(content);
    } finally { remove(); }
  });
});

// PRD hide-external-control B44: a tool's cell stands over this window's own
// machine, which the window shows again once the cell goes (disconnect, leave
// or View only), whether the window is a node's or the Overview showed another device.
describe("selecting a tool's cell", () => {
  const TOOL = "c0ffee00c0ffee00";
  afterEach(() => {
    window.location.hash = "";
    useShellStore.setState({ rest: null });
    useUiStore.setState({ screen: null, overviewOpen: false });
  });
  // The tool whose cell is in front, read from what the center shows.
  const cellInFront = () => frontTool(useShellStore.getState().rest, useUiStore.getState().screen)?.connection ?? null;
  // `named` is the device a main page names, as a rail tile or a device's Overview opened as the page leaves it.
  const select = (hash: string, front: string, overview: string | null = null, named?: string) => {
    window.location.hash = hash;
    useShellStore.setState({ rest: { navigator: { focused_device_id: front, devices: [{ id: "core", kind: "local" }, { id: "node-window", kind: "remote" }, { id: "mini", kind: "remote" }], workspaces: [], tools: [{ connection: TOOL, name: "nightly", turn: 0, devices: [] }] }, status: { remote: [] } } as never });
    useUiStore.setState({ screen: { kind: "main", deviceId: named } } as never);
    useUiStore.getState().setOverview({ deviceId: overview });
    const sent: Parameters<DispatchFn>[0][] = [];
    createActions((event) => { sent.push(event); return true; }).focusTool(TOOL);
    return { focus: sent.filter((event) => event.kind === "focus_device").map((event) => (event.payload as { device_id: string }).device_id), overview: useUiStore.getState().overview.deviceId, cell: cellInFront() };
  };
  // The machine the Overview shows, as `useOverviewDevice` reads it, beside the one the rail and the sidebar show once no cell stands.
  const shown = () => {
    const { overview, screen } = useUiStore.getState();
    const now = useShellStore.getState().rest;
    return { overview: overviewDeviceOf(now, overview.deviceId, screen?.kind === "main" ? screen.deviceId : undefined), rail: frontDeviceId(now) };
  };
  // The core takes the focus the window asked for, then the tool leaves Act (a disconnect, a leave, View only) and its cell goes.
  const cellGoes = (focused: string) => {
    const now = useShellStore.getState().rest!;
    useShellStore.setState({ rest: { ...now, navigator: { ...now.navigator!, focused_device_id: focused, tools: [] } } });
  };

  it("brings this window's own machine to the front under the cell, never the core's from a node's window", () => {
    expect(select("#node=node-window", "core"), "a node's window").toEqual({ focus: ["node-window"], overview: null, cell: TOOL });
    expect(select("#node=node-window", "node-window"), "already in front").toEqual({ focus: [], overview: null, cell: TOOL });
    expect(select("", "mini", "mini"), "the core's window on a device's Overview").toEqual({ focus: ["core"], overview: null, cell: TOOL });
  });

  it("leaves the Overview on the machine the rail and the sidebar show once the cell goes, from a device's Overview page", () => {
    for (const [hash, own] of [["", "core"], ["#node=node-window", "node-window"]] as const) {
      expect(select(hash, "mini", null, "mini").focus, hash).toEqual([own]);
      cellGoes(own);
      expect(cellInFront(), hash).toBeNull();
      expect(useUiStore.getState().screen, hash).toEqual({ kind: "main" });
      expect(shown(), hash).toEqual({ overview: own, rail: own });
    }
  });

  it("names this window's own machine for the Overview under the cell, before the core answers the focus", () => {
    select("#node=node-window", "mini", null, "mini");
    expect(shown().overview).toBe("node-window");
  });

  it("drops a device the Overview named while the cell stood once the cell goes", () => {
    select("", "core");
    useUiStore.getState().setOverview({ deviceId: "mini" });
    cellGoes("core");
    expect(shown()).toEqual({ overview: "core", rail: "core" });
  });

  // PRD hide-external-control D-54, B47: the tile shows the tool's Overview as the center's page, never as a layer over
  // the Workspace or as This Mac's panes left in place; a device tile gives the center back.
  it("shows the tool's Overview as the center's page, from a Workspace and from its Overview layer, and a device tile takes the center back", () => {
    for (const layer of [false, true]) {
      select("", "core");
      useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: layer });
      createActions(() => true).focusTool(TOOL);
      const { screen, overviewOpen } = useUiStore.getState();
      expect({ screen: screen?.kind, overviewOpen, cell: cellInFront() }, `layer ${layer}`).toEqual({ screen: "main", overviewOpen: false, cell: TOOL });
    }
    // This Mac's Workspace, an operator's pane in front, is where the center goes back to.
    const now = useShellStore.getState().rest!;
    const checkout = { id: "c", workspace_id: "w", path: "/fixture", label: "fixture", tabs: [{ id: "t", panes: [{ id: "mine" }] }], agent_scope: emptyScope() };
    useShellStore.setState({ rest: { ...now, navigator: { ...now.navigator!, focused_checkout_id: "c", workspaces: [{ id: "w", device_id: "core", checkouts: [checkout] }] }, focused: { pane_id: "mine" }, workspace_view: { device_id: "core", path: "/fixture" } } as never });
    const sent: Parameters<DispatchFn>[0][] = [];
    createActions((event) => { sent.push(event); return true; }).focusDevice("core");
    expect({ screen: useUiStore.getState().screen?.kind, cell: cellInFront() }).toEqual({ screen: "workspace", cell: null });
    expect(sent).toEqual([]);
  });

  it("opens on the tool's Overview page its own session's record in its own panel, and another's on the device's Overview", () => {
    const actions = createActions(() => true);
    select("", "core");
    const now = useShellStore.getState().rest!;
    const cell = { connection: TOOL, name: "nightly", turn: 0, devices: [{ device_id: "core", tasks: { cards: [], needs_you: 0, recency: "" }, members: [{ pane_id: "tool-pane", project_id: "w", checkout_id: "c" }] }] };
    useShellStore.setState({ rest: { ...now, navigator: { ...now.navigator!, tools: [cell] } } as never, agents: [{ pane_id: "tool-pane", session_id: "s-tool" }, { pane_id: "mine", session_id: "s-mine" }] as never });
    actions.openSessionRecord({ device_id: "core", agent: "claude", session_id: "s-tool" });
    expect({ screen: useUiStore.getState().screen, panel: useUiStore.getState().overview.panel?.kind, cell: cellInFront() }).toEqual({ screen: { kind: "main", deviceId: "core", tool: TOOL }, panel: "record", cell: TOOL });
    actions.openSessionRecord({ device_id: "core", agent: "claude", session_id: "s-mine" });
    expect({ screen: useUiStore.getState().screen, cell: cellInFront() }).toEqual({ screen: { kind: "main", deviceId: "core" }, cell: null });
  });

  it("opens the 개요 and 미션 rows of a tool's cell on the tool's own pages, from the page and from a pane it keeps", () => {
    const actions = createActions(() => true);
    select("", "core");
    actions.openMissions();
    expect(useUiStore.getState().screen).toEqual({ kind: "missions", tool: TOOL });
    actions.toggleOverview();
    expect(useUiStore.getState().screen).toEqual({ kind: "main", tool: TOOL });
    // A device's tile from the tool's mission screen shows the device's missions.
    actions.openMissions();
    actions.focusDevice("core");
    expect({ screen: useUiStore.getState().screen, cell: cellInFront() }).toEqual({ screen: { kind: "missions" }, cell: null });
    actions.openMissions();
    expect(useUiStore.getState().screen).toEqual({ kind: "missions" });
  });
});

// Hide Bot, the mission screen and automations are the core's machine's; a device reached over SSH alone has none.
describe("a device reached over SSH alone", () => {
  const mission = { id: "mission-1", device_id: "box", workspace_id: "w", nodes: [] };
  const front = (id: string, screen: unknown) => {
    useShellStore.setState({
      connection: "live",
      agents: [],
      rest: {
        navigator: {
          focused_device_id: id,
          devices: [{ id: "core", kind: "local" }, { id: "box", kind: "remote", ssh_alias: "box" }, { id: "mini", kind: "remote", ssh_alias: "mini", peer_key: "k" }],
          workspaces: [],
          tools: [],
        },
        status: { remote: [] },
        missions: { items: [mission] },
      } as never,
    });
    useUiStore.setState({ screen, overviewOpen: false, missions: { ...useUiStore.getState().missions, deviceId: null, selected: null } } as never);
    const sent: Parameters<DispatchFn>[0][] = [];
    return { actions: createActions((event) => { sent.push(event); return true; }), focused: () => sent.filter((event) => event.kind === "focus_device").map((event) => (event.payload as { device_id: string }).device_id) };
  };
  afterEach(() => {
    useShellStore.setState({ rest: null });
    useUiStore.setState({ screen: null });
  });

  it.each(["automations", "missions", "desk"])("shows its own work when its tile is chosen from the %s screen, which another device keeps", (kind) => {
    const box = front("core", { kind });
    box.actions.focusDevice("box");
    expect({ screen: useUiStore.getState().screen, focused: box.focused() }).toEqual({ screen: { kind: "main", deviceId: "box" }, focused: ["box"] });
    const mini = front("core", { kind });
    mini.actions.focusDevice("mini");
    expect({ screen: useUiStore.getState().screen?.kind, focused: mini.focused() }).toEqual({ screen: kind, focused: ["mini"] });
  });

  it.each([
    ["missions", (actions: ReturnType<typeof createActions>) => actions.openMissions()],
    ["automations", (actions: ReturnType<typeof createActions>) => actions.openAutomations()],
    ["automations", (actions: ReturnType<typeof createActions>) => actions.openAutomation("a", null)],
  ] as const)("brings the core's machine forward with the %s screen a chord, ⌘K or a notice opens", (kind, open) => {
    const { actions, focused } = front("box", { kind: "workspace" });
    open(actions);
    expect({ screen: useUiStore.getState().screen?.kind, focused: focused() }).toEqual({ screen: kind, focused: ["core"] });
    const own = front("mini", { kind: "workspace" });
    open(own.actions);
    expect(own.focused()).toEqual([]);
  });

  it("shows its mission on the core's machine's mission screen", () => {
    const { actions, focused } = front("core", { kind: "missions" });
    actions.showMissionOnScreen("mission-1");
    expect({ place: useUiStore.getState().missions.deviceId, selected: useUiStore.getState().missions.selected, focused: focused() }).toEqual({ place: "core", selected: "mission-1", focused: [] });
  });
});

describe("a pane command pressed without pointing at a pane", () => {
  const checkout = {
    id: "c", workspace_id: "w", path: "/fixture", label: "fixture", active_tab_id: "t", agent_scope: emptyScope(),
    tabs: [{ id: "t", panes: [{ id: "left", cwd: "/fixture/left" }, { id: "right", cwd: "/fixture/right" }] }, { id: "behind", panes: [{ id: "elsewhere", cwd: "/fixture/elsewhere" }] }],
  };
  // The core still names the left pane: its answer to a click on another pane is on its way.
  const rest = { navigator: { focused_checkout_id: "c", focused_workspace_id: "w", workspaces: [{ id: "w", device_id: "local", checkouts: [checkout] }] }, focused: { pane_id: "left" } } as never;
  const pressed = (owner: KeyboardOwner) => {
    useShellStore.setState({ rest, connection: "live", focusedPaneId: "left" });
    noteKeyboardOwner(owner);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.toggleZoom();
    actions.split("right");
    return sent.map((event) => [event.kind, event.kind === "create_pane" ? event.payload.cwd : event.payload.pane_id]);
  };
  afterEach(() => {
    noteKeyboardOwner({ kind: "none" });
    useShellStore.setState({ rest: null, focusedPaneId: null });
  });

  it("acts on the pane the operator clicked before the core's answer arrives", () => {
    expect(pressed({ kind: "pane", workspace: "c", paneId: "right" })).toEqual([["toggle_zoom", "right"], ["create_pane", "/fixture/right"]]);
  });

  it.each<KeyboardOwner>([{ kind: "none" }, { kind: "pane", workspace: "c", paneId: "elsewhere" }])("acts on the core's focused pane with the keyboard on no pane of the tab on screen ($kind)", (owner) => {
    expect(pressed(owner)).toEqual([["toggle_zoom", "left"], ["create_pane", "/fixture/left"]]);
  });
});

// The mirror of remote-look on this machine (docs/status-model.md, Hide owns the read axis): a look chosen here counts
// only while a window of this machine shows its own screen, so the window tells which one it shows. The action that
// changes it tells it after its own events, on the same socket, so the core never reads a look the action passes through.
describe("which machine's screen this window shows", () => {
  const mini = "mini-machine";
  const live = (remoteScreen: string | null) => {
    useShellStore.setState({
      connection: "live",
      rest: {
        navigator: {
          focused_device_id: "core",
          devices: [{ id: "core", kind: "local" }, { id: "ssh-box", kind: "remote" }],
          workspaces: [],
          tools: [],
          peers: [{ key: "k".repeat(64), device_id: mini, name: "mini", opens: "open" }],
        },
        status: { remote: [] },
      } as never,
    });
    useUiStore.setState({ screen: { kind: "main" }, remoteScreen } as never);
  };
  const told = (sent: Parameters<DispatchFn>[0][]) => sent.map((event) => event.kind === "window_screen" ? `screen:${(event.payload as { screen: string }).screen}` : event.kind);
  afterEach(() => {
    window.hideHost = undefined;
    useUiStore.setState({ remoteScreen: null });
  });

  it("brings the device a tile chose forward before it says this machine's screen shows again", () => {
    live(mini);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowScreen();
    actions.focusDevice("ssh-box");
    expect(told(sent)).toEqual(["screen:computer", "focus_device", "screen:own"]);
    expect(useUiStore.getState().remoteScreen).toBeNull();

    // The device already in front sends no focus, and the screen is told once.
    sent.length = 0;
    actions.showScreen(mini);
    actions.focusDevice("core");
    actions.focusDevice("core");
    expect(told(sent)).toEqual(["screen:computer", "screen:own"]);
  });

  it("says another computer's screen when its tile or its work shows it, and this machine's again from a tool's tile", () => {
    live(null);
    const go = vi.fn();
    window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: () => () => {} } } as never;
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowScreen();
    actions.selectComputer(mini);
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    actions.focusTool("tool-connection");
    expect(actions.openComputerWork(mini, { op: "show", pane: "p" })).toBe("handed");
    expect(go).toHaveBeenCalledOnce();
    expect(told(sent)).toEqual(["screen:own", "screen:computer", "screen:own", "screen:computer"]);
  });

  it("tells after the action's own events, however the action ends", () => {
    live(mini);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowScreen();
    expect(() => actions.showScreen(null, () => {
      actions.openAgent("w1:p1");
      throw new Error("the open failed");
    })).toThrow("the open failed");
    expect(told(sent)).toEqual(["screen:computer", "focus_pane", "screen:own"]);
  });

  it("opens this machine's agent on this machine's own screen when it is asked for from another computer's", () => {
    live(mini);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowScreen();
    actions.openAgent("w1:p1");
    expect(useUiStore.getState().remoteScreen).toBeNull();
    actions.openAgent("w1:p1");
    expect(told(sent)).toEqual(["screen:computer", "focus_pane", "screen:own", "focus_pane"]);
  });

  it("tells a new connection first, then only what changes, and nothing while none is live", () => {
    live(mini);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    // Before the connection's first report a change is the report's to tell.
    actions.focusDevice("core");
    expect(told(sent)).toEqual([]);
    actions.showScreen(mini);
    actions.noteWindowScreen();
    actions.showScreen(mini);
    useShellStore.setState({ connection: "connecting" } as never);
    actions.noteWindowScreen();
    useShellStore.setState({ connection: "live" } as never);
    actions.showScreen(mini);
    actions.noteWindowScreen();
    expect(told(sent)).toEqual(["screen:computer", "screen:computer"]);
  });
});

// ADR 0063: a paired machine's page of this one is the operator, so it says which screen its keyboard draws as a
// window of this machine does; hided holds that on the view's seat, never as this machine's windows'. What machine's
// screen a window shows stays this machine's windows' own report.
describe("another machine's page of this one", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    useShellStore.setState({ connection: "connecting" } as never);
  });

  it("says its keyboard as any window does, and never which screen this machine's windows show", () => {
    vi.stubGlobal("hideRemote", { bridge: 1, socket: {}, clipboardWrite: async () => true, onMenuCommand: () => {}, onVisible: () => {} });
    useShellStore.setState({ connection: "live" } as never);
    useUiStore.setState({ remoteScreen: null } as never);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowFocus("workspace");
    actions.noteWindowFocus("desk");
    actions.noteWindowFocus(null);
    actions.noteWindowScreen();
    actions.followWindowScreen();
    expect(sent.map((event) => [event.kind, event.payload])).toEqual([
      ["window_focus", { focused: true, screen: "workspace" }],
      ["window_focus", { focused: true, screen: "desk" }],
      ["window_focus", { focused: false }],
    ]);
  });
});

// PRD device-connect-iroh D-55: this computer's work that runs on a paired machine opens in that
// machine's tile, on the guest pane its screen reads and types into; where that screen cannot be
// drawn or does not answer, it opens in this computer's tile as before.
describe("this computer's work that runs on a paired machine", () => {
  const mini = "mini-machine";
  const KEY = "k".repeat(64);
  const PANE = `remote:${mini}:pane:w1:p3`;
  const live = (peer: Record<string, unknown> = {}) => {
    useShellStore.setState({
      connection: "live",
      rest: {
        navigator: {
          focused_device_id: "core",
          devices: [{ id: "core", kind: "local" }, { id: mini, kind: "remote", peer_key: KEY }],
          workspaces: [],
          tools: [],
          peers: [{ key: KEY, device_id: mini, name: "mini", opens: "active", connected: true, ...peer }],
        },
        status: { remote: [{ target_id: mini, state: "connected", session: { agents: [{ pane_id: PANE, device_id: mini, device_pane_id: "w1:p3" }], workspaces: [], pane_layouts: [] } }] },
      } as never,
    });
    useUiStore.setState({ screen: { kind: "main" }, remoteScreen: null } as never);
  };
  const desktop = (over: Record<string, unknown> = {}) => {
    const go = vi.fn();
    let answer: ((result: { request: string; outcome: string; device: string }) => void) | null = null;
    window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: (listener: typeof answer) => ((answer = listener), () => (answer = null)), showAnswers: true, ...over } } as never;
    return { go, answer: (outcome: string) => answer?.({ request: (go.mock.lastCall![0] as { work: { request: string } }).work.request, outcome, device: mini }) };
  };
  const opens = (sent: Parameters<DispatchFn>[0][]) => sent.filter((event) => event.kind !== "window_screen").map((event) => event.kind);
  afterEach(() => {
    window.hideHost = undefined;
    useUiStore.setState({ remoteScreen: null });
    vi.useRealTimers();
  });

  it("opens in that machine's tile on its guest pane, and nothing opens here", () => {
    live();
    const { go } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    expect(go).toHaveBeenCalledWith({ device: mini, key: KEY, work: { op: "show", pane: "guest:core:pane:w1:p3", request: expect.any(String) } });
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    expect(opens(sent)).toEqual([]);
  });

  it("opens here once that machine's screen says it lists no such pane", () => {
    live();
    const { answer } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    answer("shown");
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    expect(opens(sent)).toEqual([]);

    actions.openAgent(PANE);
    answer("not_listed");
    expect(useUiStore.getState().remoteScreen).toBeNull();
    expect(opens(sent)).not.toEqual([]);
  });

  it("opens here when a screen of an older build there answers nothing in time", () => {
    vi.useFakeTimers();
    live();
    desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    vi.advanceTimersByTime(SHOW_ANSWER_MS);
    expect(useUiStore.getState().remoteScreen).toBeNull();
    expect(opens(sent)).not.toEqual([]);
  });

  it("leaves the operator where they went when the answer comes after they left that tile", () => {
    live();
    const { answer } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    actions.showScreen("other-machine");
    answer("not_listed");
    expect(useUiStore.getState().remoteScreen).toBe("other-machine");
    expect(opens(sent)).toEqual([]);
  });

  it("follows no earlier show once that machine's tile is asked for something else", () => {
    vi.useFakeTimers();
    live();
    const { go } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    actions.openComputerAgent(mini, "w2:p1");
    vi.advanceTimersByTime(SHOW_ANSWER_MS);
    expect(go).toHaveBeenCalledTimes(2);
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    expect(opens(sent)).toEqual([]);
  });

  it.each(["paused", "confirming"])("opens here at once while that machine's screen cannot show (%s)", (opens_) => {
    live({ opens: opens_ });
    const { go } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    expect(go).not.toHaveBeenCalled();
    expect(useUiStore.getState().remoteScreen).toBeNull();
    expect(opens(sent)).not.toEqual([]);
  });

  it("opens here at once while that machine is not connected", () => {
    live({ connected: false });
    const { go } = desktop();
    const actions = createActions(() => true);
    actions.openAgent(PANE);
    expect(go).not.toHaveBeenCalled();
    expect(useUiStore.getState().remoteScreen).toBeNull();
  });

  // The page there says which pane it shows; this window tells its core its own pane shown there, so the core reads it as looked at.
  it("tells the core this computer's pane that machine's screen shows, and no pane once it shows another", () => {
    live();
    desktop();
    useShellStore.setState({ rest: { ...useShellStore.getState().rest, navigator: { ...useShellStore.getState().rest!.navigator, devices: [{ id: "core", kind: "local" }, { id: mini, kind: "remote", peer_key: KEY }] } } as never });
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.noteWindowScreen();
    actions.openAgent(PANE);
    actions.noteRemoteShowing(mini, { device: "core", pane: "w1:p3" });
    actions.noteRemoteShowing(mini, { device: "core", pane: "w1:p3" });
    actions.noteRemoteShowing(mini, null);
    const screens = sent.filter((event) => event.kind === "window_screen").map((event) => event.payload);
    expect(screens).toEqual([{ screen: "own" }, { screen: "computer" }, { screen: "computer", shown_there: PANE }, { screen: "computer" }]);
  });

  it("opens it in that machine's tile from a child chip or a Return, as every open of it does", () => {
    live();
    const { go } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.followRelation("w1:p1", PANE, "worker");
    expect(go).toHaveBeenCalledWith(expect.objectContaining({ device: mini, work: expect.objectContaining({ pane: "guest:core:pane:w1:p3" }) }));
    expect(useUiStore.getState().remoteScreen).toBe(mini);
    expect(opens(sent)).toEqual([]);
  });

  it.each([
    ["a browser tab", null],
    ["an older desktop app", { showAnswers: undefined }],
  ])("opens in this computer's tile from %s", (_where, over) => {
    live();
    const handed = over === null ? null : desktop(over);
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE);
    expect(handed?.go ?? null).toSatisfy((go: ReturnType<typeof vi.fn> | null) => go === null || go.mock.calls.length === 0);
    expect(useUiStore.getState().remoteScreen).toBeNull();
    expect(opens(sent)).not.toEqual([]);
  });

  it("opens its Views in this computer's tile, from the pane head's 볼 것 mark", () => {
    live();
    const { go } = desktop();
    const sent: Parameters<DispatchFn>[0][] = [];
    const actions = createActions((event) => { sent.push(event); return true; });
    actions.openAgent(PANE, { view_id: "v1" } as never);
    expect(go).not.toHaveBeenCalled();
    expect(opens(sent)).not.toEqual([]);
  });
});

// Review round 1: `대화창에 @로 넣기` wrote into the box written in last even after its bot was deleted.
describe("deskMentionInBox", () => {
  it("puts the chip in the room in front when the box written in last belongs to a deleted bot", () => {
    const shell = useShellStore.getState();
    const ui = useUiStore.getState();
    const bot = (id: string) => ({ id, name: id, default: id === "hide" });
    useShellStore.setState({ desk: { settings: { enabled: true }, lane: {}, bots: [bot("hide")] } as never, deskThreads: null });
    useUiStore.setState({ deskLastBox: { kind: "post", bot: "gone" }, deskDrafts: {}, deskRoom: { ...ui.deskRoom, bot: "hide" } });
    const mention = { kind: "session" as const, id: "w1:p2", name: "fixer" };
    createActions(() => true).deskMentionInBox(mention);
    expect(useUiStore.getState().deskDrafts.gone).toBeUndefined();
    expect(useUiStore.getState().deskDrafts.hide?.mentions).toEqual([mention]);
    useShellStore.setState(shell);
    useUiStore.setState(ui);
  });
});
