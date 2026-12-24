// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { AgentAreas } from "./AgentAreas";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { PaneCanvas, RemotePaneCanvas } from "./PaneGrid";
import { PairLayer } from "./PairLayer";
import { PaneView } from "./PaneView";
import { frameStyle, type RemoteView } from "./remote";
import type { Checkout, PaneLayout, PaneRow, SnapshotRest, Tab, ViewDisplaySnapshot, ViewLayoutSnapshot } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { ViewAreas } from "./ViewAreas";
import { noteKeyboardOwner } from "./viewFocus";
import { emptyScope, legacyRest } from "../test/legacyAgentScope";
import { blankCheckout, blankDevice, blankPane, blankWorkspace } from "./blankRows";

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const terminalOptions = vi.hoisted(() => [] as Record<string, unknown>[]);
vi.mock("@xterm/xterm", () => ({
  Terminal: class MockTerminal {
    options: Record<string, unknown>;
    cols = 80;
    rows = 24;
    element: HTMLElement | null = null;
    textarea: HTMLTextAreaElement | null = null;
    constructor(opts: Record<string, unknown>) {
      this.options = { ...opts };
      terminalOptions.push(opts);
    }
    loadAddon() {}
    open(el: HTMLElement) {
      this.element = el;
      this.textarea = document.createElement("textarea");
      el.append(this.textarea);
    }
    focus() {}
    dispose() {}
    hasSelection() { return false; }
    attachCustomKeyEventHandler() {}
    onData() { return { dispose() {} }; }
    onBinary() { return { dispose() {} }; }
    onKey() { return { dispose() {} }; }
    onRender() { return { dispose() {} }; }
    onScroll() { return { dispose() {} }; }
    onSelectionChange() { return { dispose() {} }; }
    registerLinkProvider() { return { dispose() {} }; }
    parser = { registerOscHandler: () => ({ dispose() {} }), registerCsiHandler: () => ({ dispose() {} }) };
    buffer = { active: { type: "normal", viewportY: 0, baseY: 0, length: 24, getLine: () => null }, onBufferChange: () => ({ dispose() {} }) };
    modes = { mouseTrackingMode: "none" };
    unicode = { activeVersion: "11" };
  },
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: class { fit() {} proposeDimensions() { return { cols: 80, rows: 24 }; } } }));
vi.mock("@xterm/addon-unicode11", () => ({ Unicode11Addon: class {} }));
vi.mock("@xterm/addon-unicode-graphemes", () => ({ UnicodeGraphemesAddon: class {} }));
vi.mock("./terminalRenderer", () => ({ loadTerminalRenderer: () => null }));
vi.mock("./composedText", () => ({ followComposition: () => ({ pending: false, sendEnded() {}, leave() {} }) }));

const makePane = (id: string, label: string, device = "local"): PaneRow => ({ ...blankPane(),
  device_id: device,
  device_pane_id: id,
  id,
  engine_label: id,
  terminal_title: label,
  cwd: "/work/app",
  status_code: "idle",
  requires_close_confirmation: false,
  requires_close_status_check: false,
  identity_label: label,
});

let root: Root;
let container: HTMLDivElement;
let savedShell: ReturnType<typeof useShellStore.getState>;
let savedUi: ReturnType<typeof useUiStore.getState>;

beforeEach(() => {
  savedShell = useShellStore.getState();
  savedUi = useUiStore.getState();
  terminalOptions.length = 0;
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(900);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  for (const [name, value] of [
    ["--size-tab-preferred", "180"],
    ["--size-tab-title-min", "104"],
    ["--size-tab-selected-max", "240"],
    ["--size-tab-icon-identity", "40"],
    ["--size-control-sm", "24"],
    ["--size-workspace-area-min", "200"],
    ["--size-view-area-min-height", "120"],
    ["--size-resize-handle", "4"],
    ["--size-tab-strip", "32"],
    ["--text-terminal-base", "13"],
    ["--font-mono", "monospace"],
  ] as const) {
    document.documentElement.style.setProperty(name, value);
  }
  initializeInterfaceI18n("en");
  noteKeyboardOwner({ kind: "none" });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  noteKeyboardOwner({ kind: "none" });
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  document.documentElement.removeAttribute("style");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("pane focus depth, rounded cards, and View area veils", () => {
  it("veils unfocused panes, marks the keyboard pane's head with a lighter ground and no line, rings the pane arrived at once, and sets xterm cursorInactiveStyle to outline", async () => {
    const p1 = makePane("p1", "Claude Code");
    const p2 = makePane("p2", "zsh");
    const tab: Tab = {
      id: "t1",
      workspace_id: "ws1",
      checkout_id: "c1",
      label: "Claude",
      empty: false,
      delegated: false,
      panes: [p1, p2],
      sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: "p1", program: null }, agent: null,
    };
    const layout: PaneLayout = {
      workspace_id: "ws1",
      tab_id: "t1",
      focused_pane_id: "p1",
      zoomed: false,
      root: { type: "split", direction: "right", ratio: 0.5, first: { type: "pane", pane_id: "p1" }, second: { type: "pane", pane_id: "p2" } },
    };
    const checkout: Checkout = { ...blankCheckout(),
      id: "c1", workspace_id: "ws1", label: "app", path: "/work/app", branch: "main", purpose: null,
      is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "t1",
      strip: [{ id: "s1", kind: "engine", source_id: "t1", label: "Claude", preview: false, agent_identity: null }],
      next_tab_label: "2", tabs: [tab], agent_scope: emptyScope(),
    };
    const rest = legacyRest({
      navigator: {
        focused_device_id: "local",
        focused_checkout_id: "c1",
        devices: [{ ...blankDevice(), id: "local", kind: "local", label: "This Mac", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() }],
        workspaces: [{ ...blankWorkspace(), id: "ws1", path: "/work/app", device_id: "local", label: "app", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }],
      },
      pane_layouts: [layout],
      terminal: { panes: [], headers: {} },
    }, []);
    useShellStore.setState({ focusedPaneId: "p1", rest: rest as unknown as SnapshotRest });
    noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" });

    const actions = createActions(() => true);
    await act(async () => {
      root.render(<TooltipProvider><PaneCanvas tab={tab} actions={actions} /></TooltipProvider>);
    });

    // No lime focus outline and no pane boundary hairlines anywhere.
    expect(container.querySelector("[data-pane-focus-outline]")).toBeNull();
    expect(container.querySelector("[data-pane-boundary]")).toBeNull();

    // Canvas and split use the card canvas token and pane-gap token.
    const canvas = container.querySelector<HTMLElement>("[data-canvas='t1']")!;
    expect(canvas.className).toContain("bg-pane-canvas");
    expect(canvas.className).toContain("pt-(--size-pane-gap)");
    expect(canvas.className).toContain("pr-(--size-pane-gap)");
    expect(canvas.className).toContain("pb-(--size-pane-gap)");
    expect(canvas.className).toContain("pl-(--size-pane-gap)");
    const split = container.querySelector<HTMLElement>("[data-split='right']")!;
    expect(split.className).toContain("gap-(--size-pane-gap)");
    expect(split.style.gridTemplateColumns).toBe("minmax(0, 0.5fr) minmax(0, 0.5fr)");

    // Focused pane: card with rounded-lg, no lime header tint but a lighter head with no top line, unveiled (opacity-0), controls shown.
    const focusedView = container.querySelector<HTMLElement>("[data-pane-view='p1']")!;
    expect(focusedView.className).toContain("rounded-lg");
    expect(focusedView.className).toContain("overflow-hidden");
    const focusedHeader = focusedView.querySelector("header")!;
    expect(focusedHeader.className).not.toContain("bg-primary");
    expect(focusedHeader.className).toContain("bg-card");
    expect(focusedHeader.hasAttribute("data-pane-head-marked")).toBe(true);
    expect(focusedHeader.querySelector(".bg-primary")).toBeNull();
    expect(focusedHeader.className).toContain("text-foreground");
    const focusedVeil = focusedView.querySelector<HTMLElement>("[data-pane-veil]")!;
    expect(focusedVeil.dataset.paneVeil).toBe("false");
    expect(focusedVeil.className).toContain("bg-pane-veil");
    expect(focusedVeil.className).toContain("pointer-events-none");
    expect(focusedVeil.className).toContain("opacity-0");
    expect(focusedView.querySelector<HTMLElement>("[data-pane-menu='p1']")!.className).not.toContain("opacity-0");

    // Unfocused pane: veiled (opacity-100), muted header, menu hidden at rest until hover.
    const unfocusedView = container.querySelector<HTMLElement>("[data-pane-view='p2']")!;
    expect(unfocusedView.className).toContain("rounded-lg");
    const unfocusedHeader = unfocusedView.querySelector("header")!;
    expect(unfocusedHeader.className).toContain("text-muted-foreground");
    expect(unfocusedHeader.className).toContain("bg-background");
    expect(unfocusedHeader.hasAttribute("data-pane-head-marked")).toBe(false);
    const unfocusedVeil = unfocusedView.querySelector<HTMLElement>("[data-pane-veil]")!;
    expect(unfocusedVeil.dataset.paneVeil).toBe("true");
    expect(unfocusedVeil.className).toContain("opacity-100");
    expect(unfocusedView.querySelector<HTMLElement>("[data-pane-menu='p2']")!.className).toContain("opacity-0");

    // xterm instances explicitly pin hollow box cursor when inactive.
    expect(terminalOptions.length).toBeGreaterThanOrEqual(2);
    for (const opts of terminalOptions) {
      expect(opts.cursorInactiveStyle).toBe("outline");
    }

    // No ring at rest; an arrival at the keyboard pane rings it once, and one at a pane still waiting for the keys
    // rings it when the keys land there, then the ring is gone.
    expect(container.querySelector("[data-pane-arrive]")).toBeNull();
    await act(async () => { useUiStore.getState().setArrival("p1"); });
    expect(focusedView.querySelector("[data-pane-arrive]")).not.toBeNull();
    expect(useUiStore.getState().arrival).toBeNull();
    await act(async () => { focusedView.querySelector("[data-pane-arrive]")!.dispatchEvent(new Event("animationend", { bubbles: true })); });
    expect(container.querySelector("[data-pane-arrive]")).toBeNull();
    await act(async () => { useUiStore.getState().setArrival("p2"); });
    expect(container.querySelector("[data-pane-arrive]")).toBeNull();
    await act(async () => {
      useShellStore.setState({ focusedPaneId: "p2" });
      noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p2" });
    });
    expect(unfocusedView.querySelector("[data-pane-arrive]")).not.toBeNull();
    expect(focusedView.querySelector("[data-pane-arrive]")).toBeNull();
    await act(async () => {
      useShellStore.setState({ focusedPaneId: "p1" });
      noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" });
    });

    // Menus, search, tools, or an inactive app show no canvas emphasis: no pane is veiled.
    await act(async () => { noteKeyboardOwner({ kind: "none" }); });
    expect(container.querySelectorAll("[data-pane-veil='true']")).toHaveLength(0);
    expect(container.querySelectorAll("[data-pane-veil='false']")).toHaveLength(2);
    expect(container.querySelectorAll("[data-pane-head-marked]")).toHaveLength(0);

    // Zoomed pane keeps the exact same rule (unveiled when keyboard owner, veiled otherwise, no boundaries).
    await act(async () => {
      useShellStore.setState({
        rest: { ...useShellStore.getState().rest!, pane_layouts: [{ ...layout, zoomed: true }] } as unknown as SnapshotRest,
      });
      noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" });
    });
    expect(container.querySelectorAll("[data-pane-view]")).toHaveLength(1);
    expect(container.querySelector("[data-pane-boundary]")).toBeNull();
    expect(container.querySelector("[data-pane-veil='false']")).not.toBeNull();
    await act(async () => { noteKeyboardOwner({ kind: "view", workspace: "c1", areaId: "v1" }); });
    expect(container.querySelector("[data-pane-veil='true']")).not.toBeNull();
  });

  it("applies the same card gap, veil, and zero hairlines to connected-device panes", async () => {
    const p1 = makePane("remote:d1:p1", "Claude", "d1");
    const p2 = makePane("remote:d1:p2", "zsh", "d1");
    const remoteTab: Tab = {
      id: "rt1", workspace_id: "rws1", checkout_id: "rc1", label: "Remote", empty: false, delegated: false,
      panes: [p1, p2], sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: p1.id, program: null }, agent: null,
    };
    const view: RemoteView = {
      workspace: { ...blankWorkspace(), id: "rws1", path: "/srv/app", device_id: "d1", label: "srv", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [] },
      checkout: { ...blankCheckout(), id: "rc1", workspace_id: "rws1", label: "srv", path: "/srv/app", branch: "main", purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "rt1", strip: [], next_tab_label: "2", tabs: [remoteTab], agent_scope: emptyScope() },
      tab: remoteTab,
      focusedPaneId: p1.id,
      layout: {
        workspace_id: "rws1",
        tab_id: "rt1",
        focused_pane_id: p1.id,
        zoomed: false,
        frames: [
          { pane_id: p1.id, x: 0, y: 0, width: 0.5, height: 1 },
          { pane_id: p2.id, x: 0.5, y: 0, width: 0.5, height: 1 },
        ],
      },
    };
    useShellStore.setState({
      rest: { navigator: { devices: [{ id: "local", kind: "local", label: "This Mac", state: "local" }] }, terminal: { panes: [], headers: {} }, ui_state: {} } as unknown as SnapshotRest,
    });
    noteKeyboardOwner({ kind: "pane", workspace: "rc1", paneId: p1.id });

    await act(async () => {
      root.render(<TooltipProvider><RemotePaneCanvas view={view} connected actions={createActions(() => true)} /></TooltipProvider>);
    });

    const remoteCanvas = container.querySelector<HTMLElement>("[data-remote-canvas='true']")!;
    expect(remoteCanvas.className).toContain("bg-pane-canvas");
    expect(remoteCanvas.className).toContain("pt-(--size-pane-gap)");
    expect(remoteCanvas.className).toContain("pr-(--size-pane-gap)");
    expect(remoteCanvas.className).toContain("pb-(--size-pane-gap)");
    expect(remoteCanvas.className).toContain("pl-(--size-pane-gap)");
    expect(container.querySelector("[data-pane-boundary]")).toBeNull();
    expect(container.querySelector(`[data-pane-view="${p1.id}"] [data-pane-veil="false"]`)).not.toBeNull();
    expect(container.querySelector(`[data-pane-view="${p2.id}"] [data-pane-veil="true"]`)).not.toBeNull();

    // Internal edge insets by half a pane gap on each side so adjacent cards sit 1 gap apart.
    expect(frameStyle({ x: 0, y: 0, width: 0.5, height: 1 })).toEqual({
      left: "0%",
      top: "0%",
      width: "calc(50% - var(--size-pane-gap) / 2)",
      height: "100%",
    });
    expect(frameStyle({ x: 0.5, y: 0, width: 0.5, height: 1 })).toEqual({
      left: "calc(50% + var(--size-pane-gap) / 2)",
      top: "0%",
      width: "calc(50% - var(--size-pane-gap) / 2)",
      height: "100%",
    });
    // Single/zoomed frame keeps 100% inside the padded canvas.
    expect(frameStyle({ x: 0, y: 0, width: 1, height: 1 })).toEqual({
      left: "0%",
      top: "0%",
      width: "100%",
      height: "100%",
    });
  });

  it("moves View areas to the same depth veil with no accent border or lime selected-tab underline, and avoids double-veiling beside panes", async () => {
    const makeDisplay = (id: string, label: string): ViewDisplaySnapshot => ({
      id, label, kind: "file", state: "opening", tab_id: null, preview: false, path: `/work/app/${label}`,
    } as ViewDisplaySnapshot);
    const viewLayout: ViewLayoutSnapshot = {
      root: {
        split: {
          id: "vs1",
          axis: "row",
          ratio: 0.5,
          first: { area: { id: "v1", active: "d1", displays: [makeDisplay("d1", "README.md")] } },
          second: { area: { id: "v2", active: "d2", displays: [makeDisplay("d2", "notes.md")] } },
        },
      },
      active_area: "v1",
      display_count: 2,
      limits: { areas: 6, depth: 3, displays: 32 },
    };
    const checkout: Checkout = { ...blankCheckout(),
      id: "c1", workspace_id: "ws1", label: "app", path: "/work/app", branch: "main", purpose: null,
      is_worktree: false, exists: true, has_panes: false, pull_request: null, active_tab_id: null,
      strip: [], next_tab_label: "1", tabs: [], agent_scope: emptyScope(),
    };
    const rest = legacyRest({
      navigator: {
        focused_device_id: "local",
        focused_checkout_id: "c1",
        devices: [{ ...blankDevice(), id: "local", kind: "local", label: "This Mac", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() }],
        workspaces: [{ ...blankWorkspace(), id: "ws1", path: "/work/app", device_id: "local", label: "app", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }],
      },
    }, []);
    useShellStore.setState({
      rest: {
        ...rest,
        workspace_view: {
          device_id: "local", path: "/work/app", open: true, layout: viewLayout,
          tray: { tab_id: null, shown: true, count: 2 }, tool: null, document_width: null,
          explorer: false, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view",
        },
      } as unknown as SnapshotRest,
    });
    noteKeyboardOwner({ kind: "view", workspace: "c1", areaId: "v1" });

    await act(async () => {
      root.render(<TooltipProvider><ViewAreas actions={createActions(() => true)} /></TooltipProvider>);
    });

    const v1Body = container.querySelector<HTMLElement>("[data-view-body='v1']")!;
    const v2Body = container.querySelector<HTMLElement>("[data-view-body='v2']")!;
    // No accent border on the View area body.
    expect(v1Body.className).not.toContain("border-primary");
    expect(v1Body.className).not.toContain("border-2");
    // Split View areas keep outer pane-gap padding and omit internal split-edge padding so the separator provides one single gap.
    expect(v1Body.className).toContain("pt-(--size-pane-gap)");
    expect(v1Body.className).toContain("pl-(--size-pane-gap)");
    expect(v1Body.className).not.toContain("pr-(--size-pane-gap)");
    expect(v2Body.className).toContain("pt-(--size-pane-gap)");
    expect(v2Body.className).toContain("pr-(--size-pane-gap)");
    expect(v2Body.className).not.toContain("pl-(--size-pane-gap)");
    // Keyboard View area is unveiled; the other View area is veiled.
    expect(v1Body.querySelector<HTMLElement>("[data-view-veil]")!.dataset.viewVeil).toBe("false");
    expect(v2Body.querySelector<HTMLElement>("[data-view-veil]")!.dataset.viewVeil).toBe("true");
    // No lime selected-tab underline in either View tab bar.
    expect(container.querySelector("[data-view-tab-bar] .bg-primary")).toBeNull();

    // Moving keyboard to a terminal pane veils both View areas.
    await act(async () => { noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" }); });
    expect(container.querySelectorAll("[data-view-veil='true']")).toHaveLength(2);

    // Menus, search, tools, or an inactive window remove View area emphasis too.
    await act(async () => { noteKeyboardOwner({ kind: "none" }); });
    expect(container.querySelectorAll("[data-view-veil='true']")).toHaveLength(0);
    expect(container.querySelectorAll("[data-view-veil='false']")).toHaveLength(2);

    // Agent tab strip uses the same canvas background with no lime selected-tab underline.
    const agentTab: Tab = {
      id: "t1", workspace_id: "ws1", checkout_id: "c1", label: "Claude", empty: false, delegated: false,
      panes: [makePane("p1", "Claude")],
      sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: "p1", program: null }, agent: null,
    };
    const agentCheckout: Checkout = {
      ...checkout, active_tab_id: "t1", has_panes: true,
      strip: [{ id: "s1", kind: "engine", source_id: "t1", label: "Claude", preview: false, agent_identity: null }],
      tabs: [agentTab],
    };
    await act(async () => {
      useShellStore.setState({
        rest: {
          ...rest,
          pane_layouts: [{ tab_id: "t1", focused_pane_id: "p1", zoomed: false, root: { type: "pane", pane_id: "p1" } }],
          workspace_view: {
            ...useShellStore.getState().rest!.workspace_view,
            agent_layout: {
              root: { area: { id: "a1", active: "t1", displays: [{ id: "t1" }] } },
              active_area: "a1", canvases: {}, group_id: null, groups: [{ id: null, name: null, tabs: ["t1"] }],
              drafts: [], limits: { areas: 6, depth: 3, displays: 64 }, display_count: 1,
            },
          },
        } as unknown as SnapshotRest,
      });
      noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" });
      root.render(<TooltipProvider><AgentAreas checkout={agentCheckout} actions={createActions(() => true)} /></TooltipProvider>);
    });
    expect(container.querySelector("[data-agent-tab-bar] .bg-primary")).toBeNull();
    expect(container.querySelector<HTMLElement>("[data-agent-tab-bar]")!.className).toContain("bg-pane-canvas");

    // A PaneView drawn outside a pane canvas (an automation run terminal with `owned`, docs, gallery, or `beside` inside a View tab)
    // draws no focus veil and keeps the card head surface rather than canvas card rounding.
    const ownedPane = makePane("run-pane", "Automation run");
    await act(async () => {
      noteKeyboardOwner({ kind: "none" });
      root.render(
        <TooltipProvider>
          <PaneView pane={ownedPane} transport={undefined} focused={true} scale={1} actions={createActions(() => true)} agentKind="claude" markSymbol="quiet" markTone="" paneCount={1} zoomed={false} owned />
        </TooltipProvider>,
      );
    });
    const ownedSection = container.querySelector<HTMLElement>("[data-pane-view='run-pane']")!;
    expect(ownedSection.className).not.toContain("rounded-lg");
    expect(ownedSection.querySelector("header")!.className).toContain("bg-card");
    expect(container.querySelector("[data-pane-veil]")).toBeNull();

    const besidePane = makePane("pb", "Worker");
    await act(async () => {
      root.render(
        <TooltipProvider>
          <PaneView pane={besidePane} transport={undefined} focused={false} scale={1} actions={createActions(() => true)} agentKind="claude" markSymbol="quiet" markTone="" paneCount={1} zoomed={false} beside={{ onOwnTab: () => {} }} />
        </TooltipProvider>,
      );
    });
    expect(container.querySelector("[data-pane-veil]")).toBeNull();
  });

  it("draws no veil at all in focus mode on either the paired pane or its View areas, and restores the veil outside focus mode", async () => {
    const p1 = makePane("p1", "Claude Code");
    const p2 = makePane("p2", "zsh");
    const tab: Tab = {
      id: "t1",
      workspace_id: "ws1",
      checkout_id: "c1",
      label: "Claude",
      empty: false,
      delegated: false,
      panes: [p1, p2],
      sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: "p1", program: null }, agent: null,
    };
    const layout: PaneLayout = {
      workspace_id: "ws1",
      tab_id: "t1",
      focused_pane_id: "p1",
      zoomed: false,
      root: { type: "split", direction: "right", ratio: 0.5, first: { type: "pane", pane_id: "p1" }, second: { type: "pane", pane_id: "p2" } },
    };
    const makeDisplay = (id: string, label: string): ViewDisplaySnapshot => ({
      id, label, kind: "file", state: "opening", tab_id: null, preview: false, path: `/work/app/${label}`,
    } as ViewDisplaySnapshot);
    const viewLayout: ViewLayoutSnapshot = {
      root: {
        split: {
          id: "vs1",
          axis: "row",
          ratio: 0.5,
          first: { area: { id: "v1", active: "d1", displays: [makeDisplay("d1", "README.md")] } },
          second: { area: { id: "v2", active: "d2", displays: [makeDisplay("d2", "notes.md")] } },
        },
      },
      active_area: "v1",
      display_count: 2,
      limits: { areas: 6, depth: 3, displays: 32 },
    };
    const checkout: Checkout = { ...blankCheckout(),
      id: "c1", workspace_id: "ws1", label: "app", path: "/work/app", branch: "main", purpose: null,
      is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "t1",
      strip: [{ id: "s1", kind: "engine", source_id: "t1", label: "Claude", preview: false, agent_identity: null }],
      next_tab_label: "2", tabs: [tab], agent_scope: emptyScope(),
    };
    const baseRest = legacyRest({
      navigator: {
        focused_device_id: "local",
        focused_checkout_id: "c1",
        devices: [{ ...blankDevice(), id: "local", kind: "local", label: "This Mac", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null, agent_scope: emptyScope() }],
        workspaces: [{ ...blankWorkspace(), id: "ws1", path: "/work/app", device_id: "local", label: "app", registered: true, temporary: false, pinned: false, agent_scope: emptyScope(), inactive_checkouts: { expanded: false, checkout_ids: [] }, checkouts: [checkout] }],
      },
      pane_layouts: [layout],
      terminal: { panes: [], headers: {} },
    }, []);
    const workspaceView = {
      device_id: "local", path: "/work/app", open: true, layout: viewLayout,
      tray: { tab_id: "t1", shown: true, count: 2, pair: { tab_id: "t1", pane_id: "p1", alone: false, folded: [] } },
      tool: null, document_width: null,
      explorer: false, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view",
      pair_mode: { on: true, ratio: 0.5 },
    };
    useShellStore.setState({
      focusedPaneId: "p1",
      rest: { ...baseRest, workspace_view: workspaceView } as unknown as SnapshotRest,
    });
    const actions = createActions(() => true);

    await act(async () => {
      noteKeyboardOwner({ kind: "pane", workspace: "c1", paneId: "p1" });
      root.render(
        <TooltipProvider>
          <div className="relative flex h-full w-full">
            <PairLayer checkout={checkout} paneId="p1" alone={false} paneWidth={450} covered={false} actions={actions} />
            <ViewAreas actions={actions} />
          </div>
        </TooltipProvider>,
      );
    });

    // Keyboard in the paired pane: neither the pane nor either View area wears a veil.
    expect(container.querySelector("[data-pair-pane='p1'] [data-pane-view='p1']")).not.toBeNull();
    expect(container.querySelector("[data-pane-veil]")).toBeNull();
    expect(container.querySelector("[data-view-veil]")).toBeNull();

    // Moving keyboard to View area v1 or v2 still leaves the paired pane and all View areas unveiled.
    await act(async () => { noteKeyboardOwner({ kind: "view", workspace: "c1", areaId: "v1" }); });
    expect(container.querySelector("[data-pane-veil]")).toBeNull();
    expect(container.querySelector("[data-view-veil]")).toBeNull();

    await act(async () => { noteKeyboardOwner({ kind: "view", workspace: "c1", areaId: "v2" }); });
    expect(container.querySelector("[data-pane-veil]")).toBeNull();
    expect(container.querySelector("[data-view-veil]")).toBeNull();

    // A connected-device pane in focus mode also draws no veil while keyboard is on a View area.
    const rp1 = makePane("remote:d1:p1", "Remote Claude", "d1");
    const remoteTab: Tab = {
      id: "rt1", workspace_id: "rws1", checkout_id: "rc1", label: "Remote", empty: false, delegated: false,
      panes: [rp1], sidebar: { number: 1, manual_name: null, named_by_operator: false, focused_pane_id: rp1.id, program: null }, agent: null,
    };
    const remoteCheckout: Checkout = { ...blankCheckout(),
      id: "rc1", workspace_id: "rws1", label: "srv", path: "/srv/app", branch: "main", purpose: null,
      is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "rt1",
      strip: [], next_tab_label: "2", tabs: [remoteTab], agent_scope: emptyScope(),
    };
    await act(async () => {
      useShellStore.setState({
        focusedPaneId: rp1.id,
        rest: {
          ...baseRest,
          navigator: {
            ...baseRest.navigator,
            focused_device_id: "d1",
            focused_checkout_id: "rc1",
            devices: [
              ...(baseRest.navigator?.devices ?? []),
              { id: "d1", kind: "ssh", label: "srv", state: "connected", message: null, ssh_alias: "srv", agent_count: 1, test: null, agent_scope: emptyScope() },
            ],
          },
          status: {
            ...baseRest.status,
            remote: [{ target_id: "d1", state: "connected", session: { workspaces: [{ id: "rws1", checkouts: [remoteCheckout] }], agents: [], tabs: [remoteTab], layouts: [], focused_pane_id: rp1.id } }],
          },
          workspace_view: {
            ...workspaceView,
            device_id: "d1",
            path: "/srv/app",
            tray: { tab_id: "rt1", shown: true, count: 2, pair: { tab_id: "rt1", pane_id: rp1.id, alone: false, folded: [] } },
          },
        } as unknown as SnapshotRest,
      });
      noteKeyboardOwner({ kind: "view", workspace: "rc1", areaId: "v1" });
      root.render(
        <TooltipProvider>
          <PairLayer checkout={remoteCheckout} paneId={rp1.id} alone={false} paneWidth={450} covered={false} actions={actions} />
        </TooltipProvider>,
      );
    });
    expect(container.querySelector(`[data-pair-pane="${rp1.id}"] [data-pane-view="${rp1.id}"]`)).not.toBeNull();
    expect(container.querySelector("[data-pane-veil]")).toBeNull();

    // Leaving focus mode restores the depth veil on split panes and split View areas.
    await act(async () => {
      useShellStore.setState({
        rest: { ...baseRest, workspace_view: { ...workspaceView, tray: { tab_id: "t1", shown: true, count: 2, pair: null }, pair_mode: { on: false, ratio: 0.5 } } } as unknown as SnapshotRest,
      });
      noteKeyboardOwner({ kind: "view", workspace: "c1", areaId: "v1" });
      root.render(
        <TooltipProvider>
          <div className="relative flex h-full w-full">
            <PaneCanvas tab={tab} actions={actions} />
            <ViewAreas actions={actions} />
          </div>
        </TooltipProvider>,
      );
    });
    expect(container.querySelectorAll("[data-pane-veil='true']")).toHaveLength(2);
    expect(container.querySelector("[data-view-body='v1'] [data-view-veil='false']")).not.toBeNull();
    expect(container.querySelector("[data-view-body='v2'] [data-view-veil='true']")).not.toBeNull();
  });
});
