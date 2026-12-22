import { emptyScope, legacyRest } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
// @vitest-environment jsdom
import { act, type ComponentProps } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, expect, it, vi } from "vitest";
import tokensText from "../../design/tokens.json?raw";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { Sidebar } from "./sidebar";
import type { AgentRow, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";

// One agent's state change redraws that agent's row and no other, though it moves to the front of every list: with
// fifty agents, drawing them all is most of what the change costs the window while a wheel waits.

const drawn = vi.hoisted(() => [] as string[]);
vi.mock("./components/sidebar-agent-row", async (original) => {
  const real = await original<typeof import("./components/sidebar-agent-row")>();
  return { ...real, SidebarAgentRow: (props: ComponentProps<typeof real.SidebarAgentRow>) => { drawn.push(props.agent.pane_id); return <real.SidebarAgentRow {...props} />; } };
});
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const PANES = ["a", "b", "c"];

function state(): SnapshotRest {
  const agents = PANES.map((pane) => legacyAgentRow({
    id: `agent:${pane}`, pane_id: pane, identity_label: `Task ${pane}`, agent_kind: "claude", mark: "going", group: "working", status_code: "working",
    changed_at_unix_ms: null, emphasized: false, unread: false, demand: "none", activity: "working",
  }) as AgentRow);
  const checkout = {
    agent_scope: emptyScope(), id: "checkout:main", workspace_id: "workspace:alpha", label: "main", path: "/fixture/alpha", branch: "main", is_primary: true, is_worktree: false,
    exists: true, active_tab_id: "t1", strip: [], worktree: { branch: "main", head_sha: null, last_commit_unix_seconds: null },
    tabs: [{ id: "t1", label: "agent", panes: PANES.map((id) => ({ id })) }],
  };
  const workspace = {
    agent_scope: emptyScope(), id: "workspace:alpha", label: "alpha", path: "/fixture/alpha", device_id: "local", is_git: true, registered: true, temporary: false, pinned: false,
    remote_target_id: null, inactive_checkouts: { expanded: true, checkout_ids: [] }, checkouts: [checkout],
  };
  return legacyRest({
    navigator: { siblings_shown: 5, devices: [{ id: "local", label: "This Mac", kind: "local", state: "local", message: null }], workspaces: [workspace], agents, focused_device_id: "local", focused_checkout_id: "checkout:main" },
  } as unknown as SnapshotRest, agents);
}

it("draws again only the row of the agent whose state changed", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const tokens = (JSON.parse(tokensText) as { tokens: Record<string, { value: number }> }).tokens;
  for (const name of ["--size-sidebar-ideal", "--size-sidebar-min", "--size-sidebar-max"]) document.documentElement.style.setProperty(name, `${tokens[name]?.value}px`);
  const store = useShellStore.getState();
  store.applyFrame({ type: "snapshot", payload: { revision: 1, rest_format: "semantic-rest-v1", rest: state() } });
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  const actions = createActions(() => true);
  await act(async () => root.render(<TooltipProvider><Sidebar actions={actions} /></TooltipProvider>));
  try {
    expect([...new Set(drawn)].sort()).toEqual(PANES);
    drawn.length = 0;
    await act(async () => {
      store.applyFrame({ type: "delta", payload: { revision: 2, rest_format: "semantic-rest-v1", rest: {}, rest_patch: { base: 1, navigator: {
        agents: { key: "pane_id", rows: { c: { in: { identity_label: { to: "Task c, again" } } } }, order: ["c", "a", "b"] },
        // The scope says which agent stands where in that list, so it moves with it, as the core sends it.
        agent_scope: { in: { listed: { key: "pane_id", rows: Object.fromEntries(["c", "a", "b"].map((id, index) => [id, { in: { index: { to: index } } }])) } } },
      } } } });
    });
    expect(container.querySelector('[data-pane="c"]')?.textContent).toContain("Task c, again");
    expect([...new Set(drawn)]).toEqual(["c"]);
  } finally {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  }
});
