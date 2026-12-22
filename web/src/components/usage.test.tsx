// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { ledgerScene } from "../gallery/usageHistorySceneData";
import { clientI18n } from "../i18n/translator";
import type { WindowOutcome } from "../generated/hided-ws";
import type { SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { TooltipProvider } from "./ui/tooltip";
import { Usage } from "./usage";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
afterEach(() => { document.body.innerHTML = ""; });

const node = ledgerScene({ node: "local", agents: [], history: null }, "reference");
// A checkout in front with its workspace drawn: Overview opens over it.
const inWorkspace = {
  navigator: {
    devices: [{ id: "local", kind: "local", label: "This Mac" }],
    focused_checkout_id: "app-main",
    workspaces: [{ id: "app", label: "app", path: "/app", device_id: "local", checkouts: [{ id: "app-main", tabs: [] }] }],
  },
  workspace_view: { checkout_id: "app-main" },
} as unknown as SnapshotRest;

// UI_BEHAVIOR.md, Usage: full history opens the device Overview's Usage tab with no project chosen.
async function clickHistory(rest: SnapshotRest | null) {
  useShellStore.setState({ connection: "live", usage: { nodes: [node] }, rest });
  useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false, mainView: "projects" });
  useUiStore.getState().setOverview({ projectId: "app" });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => { await clientI18n.changeLanguage("en"); root.render(<TooltipProvider><Usage actions={createActions(() => {})} /></TooltipProvider>); });
  await act(async () => document.querySelector<HTMLButtonElement>("[data-usage-trigger]")!.click());
  await act(async () => document.querySelector<HTMLButtonElement>("[data-usage-history-link]")!.click());
  return root;
}

it("opens Overview's Usage tab over the workspace from the popover's History", async () => {
  const root = await clickHistory(inWorkspace);
  try {
    await vi.waitFor(() => expect(useUiStore.getState().overviewOpen).toBe(true));
    const ui = useUiStore.getState();
    expect([ui.screen?.kind, ui.mainView, ui.overview.projectId]).toEqual(["workspace", "usage", null]);
    expect(document.querySelector("[data-usage-popover]")).toBeNull();
  } finally { await act(async () => root.unmount()); }
});

it("opens the Overview page on its Usage tab when no checkout is in front", async () => {
  const root = await clickHistory(null);
  try {
    await vi.waitFor(() => expect(useUiStore.getState().screen?.kind).toBe("main"));
    expect(useUiStore.getState().mainView).toBe("usage");
  } finally { await act(async () => root.unmount()); }
});

// UI_BEHAVIOR.md, Usage: a pinned window that could not be read stays as its named dim chip until a reading brings the number back.
it("keeps a pinned week that could not be read as a chip that says Unavailable, and draws its number once read", async () => {
  const show = (weekly: WindowOutcome) => useShellStore.setState({ connection: "live", rest: { ui_state: { usage: { pinned: [{ agent: "claude", window: "weekly" }], hidden: [] } } } as unknown as SnapshotRest,
    usage: { nodes: [{ node: "local", history: null, agents: [{ agent: "claude", consumption: { state: "unsupported" }, limits: { state: "reading", freshness: "fresh", observed_at_ms: 1000, value: { windows: [
      { kind: "five_hour", scope: { kind: "all" }, outcome: { state: "open", used_percent: 4, resets_at_s: 4_000_000_000 } }, { kind: "weekly", scope: { kind: "all" }, outcome: weekly },
    ] } } }] }] } });
  show({ state: "unreadable", cause: "format_changed" });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () => { await clientI18n.changeLanguage("en"); root.render(<TooltipProvider><Usage actions={createActions(() => {})} /></TooltipProvider>); });
    const chip = () => container.querySelector<HTMLElement>('[data-usage-chip="claude"]')!;
    expect([chip().getAttribute("aria-label"), chip().textContent]).toEqual(["Claude Code, 7 days, Unavailable", "7d"]);
    await act(async () => chip().click());
    expect(document.querySelector('[data-usage-window-row="five_hour"]')).not.toBeNull();
    expect(document.querySelector('[data-usage-window-row="weekly"]')).toBeNull();
    await act(async () => show({ state: "open", used_percent: 62, resets_at_s: 4_000_000_000 }));
    expect([chip().getAttribute("aria-label"), chip().textContent]).toEqual(["Claude Code, 7 days, 62%", "62%"]);
  } finally { await act(async () => root.unmount()); }
});
