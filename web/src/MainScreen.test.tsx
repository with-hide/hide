// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { MainScreen } from "./MainScreen";
import { useHistoryStore } from "./overviewHistoryState";
import type { SessionWorkSearch, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// This view never draws a terminal. Answer xterm's canvas capability probe
// at the browser boundary while retaining the real screen and actions.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
const savedHistory = useHistoryStore.getState();

afterEach(() => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  useHistoryStore.setState(savedHistory, true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

it("searches a disconnected device's retained records while live views keep their reconnect state", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  initializeInterfaceI18n("en");
  const rest = {
    navigator: { devices: [{ id: "local", kind: "local" }, { id: "mini", kind: "remote", label: "Mini" }], workspaces: [] },
    status: { remote: [{ target_id: "mini", state: "unreachable", message: "Mini is disconnected" }] },
  } as unknown as SnapshotRest;
  useShellStore.setState({ rest, agents: [], connection: "live", sessionWorkSearch: null });
  useUiStore.getState().setMainView("history");
  useUiStore.getState().setOverview({ projectId: null, panel: null });
  const events: { kind: string; payload: unknown }[] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () => root.render(<TooltipProvider><MainScreen actions={actions} deviceId="mini" /></TooltipProvider>));
    expect(container.querySelector("[data-overview-history]")).not.toBeNull();
    expect(container.querySelector("[data-device-unavailable]")).toBeNull();
    await act(async () => vi.advanceTimersByTime(180));
    const request = events.find((event) => event.kind === "session_work_search")?.payload as Pick<SessionWorkSearch, "query" | "options">;
    expect(request).toMatchObject({ query: "", options: { device_id: "mini" } });
    await act(async () => useShellStore.setState({ sessionWorkSearch: {
      next_cursor: null, ...request, loading: false, failure: null, results: [{
        session: { device_id: "mini", agent: "codex", session_id: "retained" }, title: "Retained work", matched: "Please preserve this request", at_unix_ms: 1_790_000_000_000, cwd: null, status: "archived", project_root: null, matches: [], match_count: 0, request_count: 0,
      }],
    } }));
    expect(container.textContent).toContain("Retained work");
    await act(async () => useUiStore.getState().setMainView("work"));
    expect(container.querySelector('[data-device-unavailable="mini"]')).not.toBeNull();
  } finally { await act(async () => root.unmount()); }
});

// UI_BEHAVIOR, Overview: a device that has not answered yet, or is not
// connected, shows that in the live tabs' place, with no count it has not read.
it("draws a device on its way or not connected in place of the live tabs, with no count it has not read", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  const rest = (remote: unknown[]) => ({
    navigator: { devices: [{ id: "local", kind: "local" }, { id: "window", kind: "remote", label: "window" }], workspaces: [] },
    status: { remote },
  }) as unknown as SnapshotRest;
  useShellStore.setState({ rest: rest([]), agents: [], connection: "live", sessionWorkSearch: null });
  useUiStore.getState().setMainView("work");
  useUiStore.getState().setOverview({ projectId: null, panel: null });
  const events: { kind: string; payload: unknown }[] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const tabCounts = () => [...container.querySelectorAll("[data-main-tab]")].map((tab) => tab.textContent);
  try {
    await act(async () => root.render(<TooltipProvider><MainScreen actions={actions} deviceId="window" /></TooltipProvider>));
    expect(container.querySelector("[data-device-loading] [role=status]")?.textContent).toBe("Connecting…");
    expect(container.querySelector("[data-overview-graph], [data-graph-welcome], [data-main-empty-home]")).toBeNull();
    expect(tabCounts()).toEqual(["Work", "Screens", "PRs", "Projects", "Backlog", "History", "Usage"]);

    await act(async () => useShellStore.setState({ rest: rest([{ target_id: "window", state: "not_connected", message: "Reconnecting to the device", unreachable_since_unix_ms: null }]) }));
    expect(container.querySelector("[data-device-loading]")).toBeNull();
    expect(container.querySelector('[data-device-unavailable="window"]')?.textContent).toContain("window is not responding");
    await act(async () => container.querySelector<HTMLButtonElement>('[data-device-retry="window"]')!.click());
    expect(events.at(-1)).toMatchObject({ kind: "retry_connect", payload: { target_id: "window" } });
    expect(tabCounts()).toEqual(["Work", "Screens", "PRs", "Projects", "Backlog", "History", "Usage"]);
  } finally { await act(async () => root.unmount()); }
});

// docs/ui-behavior/devices.md, Device rail: account usage is the core's machine's, so a device reached over SSH alone has no Usage tab.
it("dims Usage with its reason for a device reached over SSH alone, and shows Work where Usage was chosen", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  useShellStore.setState({
    rest: {
      navigator: { devices: [{ id: "local", kind: "local", label: "Desk" }, { id: "box", kind: "remote", label: "build-box", ssh_alias: "box" }], workspaces: [] },
      status: { remote: [] },
    } as unknown as SnapshotRest,
    agents: [], connection: "live", sessionWorkSearch: null,
  });
  useUiStore.getState().setMainView("usage");
  useUiStore.getState().setOverview({ projectId: null, panel: null });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const tab = (choice: string) => container.querySelector<HTMLElement>(`[data-main-tab="${choice}"]`)!;
  const choose = (choice: string) => act(async () => { tab(choice).dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })); tab(choice).focus(); });
  try {
    await act(async () => root.render(<TooltipProvider><MainScreen actions={createActions(() => true)} deviceId="box" /></TooltipProvider>));
    expect(tab("work").getAttribute("aria-selected")).toBe("true");
    expect(tab("usage").getAttribute("aria-disabled")).toBe("true");
    expect(tab("usage").getAttribute("aria-label")).toContain("This is the usage of");
    await choose("projects");
    expect(tab("projects").getAttribute("aria-selected")).toBe("true");
    await choose("usage");
    expect(tab("projects").getAttribute("aria-selected")).toBe("true");
    expect(tab("backlog").getAttribute("aria-disabled")).toBeNull();
  } finally { await act(async () => root.unmount()); }
});
