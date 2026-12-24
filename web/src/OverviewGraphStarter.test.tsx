// @vitest-environment jsdom
// A connection's agent that waits on a person stands in the operator's own Overview: its card in `Waiting on you`
// and its node's line lead with the starter's name, as its sidebar row does (PRD external-connections D-12).
import { ReactFlowProvider } from "@xyflow/react";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { OverviewGraph } from "./OverviewGraph";
import type { GraphAgent } from "./overviewGraphModel";
import { SessionGraphNode } from "./overviewGraphNodes";
import type { BoardProject } from "./projectBoard";
import type { AgentRow, Checkout, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { blankCheckout, blankWorkspace } from "./blankRows";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
// The force layout needs a real browser; a placed map with no session points still draws its centre.
vi.mock("./overviewGraphLayout", () => ({
  useOverviewGraphLayout: () => ({ phase: "ready", size: { root: { width: 160, height: 40, orb: 40 }, child: { width: 120, height: 32, orb: 32 }, operator: 64, label: { width: 320, height: 16 }, gap: 8 }, points: new Map(), map: null, reset: () => {}, scale: 1 }),
  useGraphTheme: () => "light",
}));

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
afterEach(() => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

const NIGHTLY = { connection: "c0ffee00c0ffee00", name: "nightly" };
const WAITING_ON_PERSON = legacyAgentRow({ id: "h", pane_id: "h", identity_label: "helper", agent_kind: "claude", session_id: "native-h", group: "needs_you", activity: "stopped", detail: "Sign-in · github.com/login", tool: NIGHTLY, human_turn: { id: "agent-3.1", kind: "auth", place: "github.com/login", pane_id: "h", title: "helper", since_unix_ms: 1, own: true } });

async function map(agents: AgentRow[]) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  const row: Checkout = { ...blankCheckout(), id: "alpha-main", workspace_id: "alpha", label: "main", path: "/fixture/alpha", branch: "main", purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, tabs: [], active_tab_id: null, next_tab_label: "Tab 1", strip: [], agent_scope: emptyScope() };
  const members = agents.map((agent) => ({ pane_id: agent.pane_id, project_id: "alpha", checkout_id: row.id }));
  const device: BoardProject[] = [{ agents, device: null, workspace: { ...blankWorkspace(), id: "alpha", label: "alpha", device_id: "local", path: "/fixture/alpha", registered: true, temporary: false, pinned: false, checkouts: [row], inactive_checkouts: { expanded: false, checkout_ids: [] }, agent_scope: { ...emptyScope(), members } } }];
  const projects = device;
  const rest = { navigator: { devices: [{ id: "local", kind: "local", agent_scope: emptyScope() }], workspaces: projects.map((project) => project.workspace), focused_device_id: "local" }, status: { remote: [] }, missions: { items: [], failed: false }, overview_graph: { available: true, limit: 2000, retained_count: 0, truncated: false, retention_ms: 86400000, letters: [], sessions: agents.map((agent) => ({ device_id: "local", pane_id: agent.pane_id, session_digest: `digest-${agent.pane_id}` })) } } as unknown as SnapshotRest;
  useShellStore.setState({ rest, agents, focusedPaneId: null, connection: "live", linkSummaries: null });
  useUiStore.getState().setOverview({ projectId: null, panel: null });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><OverviewGraph projects={projects} deviceId="local" actions={createActions(() => true)} /></TooltipProvider>));
  const seen = {
    asks: [...container.querySelectorAll<HTMLElement>("[data-graph-ask]")].map((ask) => ({ pane: ask.dataset.graphAsk, line: ask.querySelector("p")?.textContent ?? null })),
    filter: [...container.querySelectorAll<HTMLElement>("[data-focus]")].map((chip) => chip.textContent?.replace(/\s+/g, " ").trim()),
    heading: container.querySelector(".og-waiting h3")?.firstChild?.textContent?.trim() ?? null,
  };
  await act(async () => root.unmount());
  return seen;
}

/** A session node of the map, drawn alone. */
async function node(agent: AgentRow) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  initializeInterfaceI18n("en");
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const row = { agent, id: "session:h", projectId: "project:alpha", deviceId: "local", digest: null, launchModel: null, launchEffort: null, activity: "turn", device: null, project: { label: "alpha" }, checkout: { label: "main" } } as unknown as GraphAgent;
  const props = { id: "session:h", data: { row, root: true, branch: null, choose: () => {}, highlight: () => {}, team: null, current: false, context: false, muted: false, highlighted: false }, selected: false } as unknown as Parameters<typeof SessionGraphNode>[0];
  await act(async () => root.render(<TooltipProvider><ReactFlowProvider><SessionGraphNode {...props} /></ReactFlowProvider></TooltipProvider>));
  const line = container.querySelectorAll<HTMLElement>(".og-session-line");
  const seen = line.length === 1 ? { text: line[0]!.textContent, asking: line[0]!.classList.contains("og-asking") } : { lines: line.length };
  await act(async () => root.unmount());
  return seen;
}

it("leads the operator's Waiting on you card and the node's line with the tool's name, as the sidebar row does", async () => {
  const { asks } = await map([WAITING_ON_PERSON]);
  expect(asks).toHaveLength(1);
  expect(asks[0]!.line).toMatch(/^nightly·/);
  expect(await node(WAITING_ON_PERSON)).toEqual({ text: "nightly·Sign-in · github.com/login", asking: true });
  // A row no connection started names none, and keeps its asking colour.
  expect(await node({ ...WAITING_ON_PERSON, tool: undefined })).toEqual({ text: "Sign-in · github.com/login", asking: true });
});
