// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { DeskPaneList } from "./DeskPaneList";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { ToolRail } from "./Tools";
import { useUiStore } from "./ui";
import { ViewAreas } from "./ViewAreas";
import type { WorkspaceView } from "./workspace";
import type { DispatchFn } from "./ws";
import { emptyScope } from "../test/legacyAgentScope";
import { blankWorkspaceView } from "./blankRows";

// Mission-152 (operator decision 2026-12-12, Hide Bot thread 105): on a Workspace the file tree is the viewing
// column's list column, which the head's folder, the rail's folder and ⇧⌘E turn on and off together; with nothing
// open yet its desk says where a file opens.

const view = (explorer: boolean): WorkspaceView => ({ ...blankWorkspaceView(),
  device_id: "local", path: "/p", open: true, tray: { tab_id: "t1", shown: true, count: 0, floats: false }, tool: null, explorer, document_width: null, panel_width: null, lane_called: 0, lane_calls: 0, lane_called_side: "view",
  layout: { root: { area: { id: "a1", active: "", displays: [] } }, active_area: "a1", display_count: 0, limits: { areas: 6, depth: 3, displays: 32 } },
});
const rest = (explorer: boolean) => ({
  navigator: {
    focused_device_id: "local", focused_checkout_id: "c", focused_workspace_id: "p",
    devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
    workspaces: [{ id: "p", label: "herdr-ide", device_id: "local", agent_scope: emptyScope(), checkouts: [{ id: "c", workspace_id: "p", path: "/p", label: "main", branch: "main", tabs: [], active_tab_id: null, strip: [] }] }],
  },
  ui_state: { expanded_paths: [] },
  workspace_view: view(explorer),
}) as unknown as SnapshotRest;

describe("the file tree in the viewing column's list column", () => {
  let container: HTMLDivElement;
  let root: Root;
  let events: Parameters<DispatchFn>[0][];
  let saved: ReturnType<typeof useShellStore.getState>;
  let savedUi: ReturnType<typeof useUiStore.getState>;

  beforeEach(() => {
    saved = useShellStore.getState();
    savedUi = useUiStore.getState();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    events = [];
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    vi.unstubAllGlobals();
  });

  async function render(explorer: boolean) {
    const actions = createActions((event) => { events.push(event); return true; });
    await act(async () => {
      useShellStore.setState({ connection: "live", rest: rest(explorer), memory: { project: null }, listings: { "/p": { kind: "file_list", root_path: "/p", entries: [], truncated: false } } });
      // What the Workspace screen draws, as it tells the rail (`setDrawnLane`).
      useUiStore.setState({ screen: { kind: "workspace" }, drawnLane: { mode: "docked", view: "documents", tool: null, explorer, stacked: false } });
      root.render(<TooltipProvider><ToolRail actions={actions} /><DeskPaneList actions={actions}><ViewAreas actions={actions} /></DeskPaneList></TooltipProvider>);
    });
  }
  const q = (selector: string) => container.querySelector<HTMLElement>(selector);
  const sentLane = () => events.filter((event) => event.kind === "workspace_view").map((event) => event.payload);

  it("draws the tree under its open folder and project, the head's list icon and the rail's folder both pressed, and the empty desk where a file opens", async () => {
    await render(true);
    const head = q('[data-pane-list-head="tree"]')!;
    expect(head.textContent).toBe("herdr-ide");
    expect(q('[data-lane="tree"] [data-explorer-tree]')).not.toBeNull();
    const back = q("[data-pane-list-files]")!;
    expect([back.dataset.listFiles, back.getAttribute("aria-label")]).toEqual(["tree", "Back to the list"]);
    expect(q('[data-lane-tool="explorer"]')!.getAttribute("aria-pressed")).toBe("true");
    expect(q('[data-area-empty="pick"]')!.textContent).toBe("Pick a file to open it here");
    // Both take the tree away with one event; the tool column is never named.
    await act(async () => back.click());
    await act(async () => q('[data-lane-tool="explorer"]')!.click());
    expect(sentLane()).toEqual([{ explorer: false }, { explorer: false }]);
    // The head's fold beside the list icon puts the column away: the tree goes and the list column folds to its rail,
    // in one event (operator, 2026-12-19).
    const fold = q('[data-pane-list-head="tree"] [data-list-fold="fold"]')!;
    expect(fold.getAttribute("aria-label")).toBe("Fold the list");
    await act(async () => fold.click());
    expect(sentLane().at(-1)).toEqual({ explorer: false, list_folded: true });
    expect(events.filter((event) => event.kind === "desk_lane")).toEqual([]);
  });

  it("opens the tree from the rail's folder while no list stands, the Explorer no tool of the tool column", async () => {
    await render(false);
    expect(q("[data-explorer-tree]")).toBeNull();
    expect(q('[data-lane-tool="explorer"]')!.getAttribute("aria-pressed")).toBe("false");
    await act(async () => q('[data-lane-tool="explorer"]')!.click());
    expect(sentLane()).toEqual([{ explorer: true }]);
    expect(q('[data-lane="explorer"], [data-tool="explorer"]')).toBeNull();
  });
});
