import { describe, expect, it } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { projectRows } from "./projects";
import type { Checkout, Mission, Tab, Workspace } from "./snapshot";

function checkout(id: string, ...panes: string[]): Checkout {
  return {
    id, exists: true, has_panes: panes.length > 0, agent_scope: emptyScope(), strip: [],
    tabs: panes.map((pane) => ({ id: pane, panes: [{ id: pane, device_id: "local" }] })),
  } as unknown as Checkout;
}

function sidebar() {
  const home = { id: "studio", device_id: "local", registered: true, pinned: true, checkouts: [checkout("home", "lead")] } as Workspace;
  home.checkouts[0]!.agent_scope.sidebar_tree.rows.push({ pane_id: "lead", occurrence: 0, depth: 0 });
  const repo = {
    id: "web", device_id: "local", is_git: true, registered: false, pinned: false,
    checkouts: [checkout("main"), checkout("branch", "worker")],
  } as Workspace;
  const mission = {
    id: "one", device_id: "local", workspace_id: home.id, status: "running",
    conductor: { pane_id: "lead", present: true },
    nodes: [{ status: "working", pane_id: "worker", machine: "local", agent_runtime: "running", criteria: [] }],
  } as unknown as Mission;
  const missions = { items: [mission] };
  const lead = legacyAgentRow({ pane_id: "lead", device_id: "local", group: "needs_you", lineage_collapsed: true });
  const child = (pane_id: string) => legacyAgentRow({ pane_id, device_id: "local", delegated: true, lineage_path_pane_ids: ["lead"] });
  const agents = [lead, child("worker")];
  const scope = emptyScope();
  scope.raised.push({ group: "needs_you", shown: [{ pane_id: "lead", occurrence: 0 }], more: [] });
  const rows = () => projectRows([home, repo], { missions }, agents.map((agent) => ({ agent, device: null })), scope)
    .map((row) => row.kind === "workspace" ? row.workspace.id : row.kind === "raised" ? row.agents[0]?.agent.pane_id : row.kind);
  return { repo, home, mission, missions, agents, child, rows };
}

describe("mission worktrees in Projects", () => {
  it("keeps the raised conductor and its project without a second project or a trailing divider when a worker is replaced", () => {
    const { repo, mission, agents, child, rows } = sidebar();
    expect(rows()).toEqual(["lead", "studio"]);
    repo.checkouts[1] = checkout("next", "replacement", "reviewer", "verifier");
    agents.splice(1, 1, child("replacement"), child("reviewer"), child("verifier"));
    const node = mission.nodes[0]!;
    node.pane_id = "replacement";
    node.criteria = (["review", "verify"] as const).map((kind, i) => ({
      kind, key: kind, state: "open", checkers: [{ worker: { agent: "codex", model: null, effort: null, effort_auto: false }, state: "open", pane_id: i ? "verifier" : "reviewer" }],
    }));
    expect(rows()).toEqual(["lead", "studio"]);
  });

  it("keeps an earlier worker under the conductor when its replacement starts in a different worktree", () => {
    const { repo, mission, agents, child, rows } = sidebar();
    repo.checkouts.push(checkout("next", "replacement"));
    agents.push(child("replacement"));
    mission.nodes[0]!.pane_id = "replacement";
    expect(rows()).toEqual(["lead", "studio"]);

    // Losing the old pane's route must restore the project even though its replacement still has one.
    agents[1]!.lineage_path_pane_ids = ["unrelated"];
    expect(rows()).toContain("web");
  });

  it("keeps the previous worker under its conductor only in a repository the mission works in", () => {
    const { repo, mission, rows } = sidebar();
    mission.nodes[0]!.pane_id = null;
    mission.repos = [{ key: "ui", label: "web", root: "/web", git: true, workspace_id: repo.id, worked: false }];
    expect(rows()).toContain("web");
    mission.repos[0]!.worked = true;
    expect(rows()).toEqual(["lead", "studio"]);
  });

  it("keeps an ended worker under its conductor only while the pane still holds that child", () => {
    const { mission, agents, rows } = sidebar();
    mission.nodes[0]!.agent_runtime = "ended";
    expect(rows()).toEqual(["lead", "studio"]);

    // A new root session or a shell in the same pane must keep the project.
    agents[1]!.delegated = false;
    expect(rows()).toContain("web");
    agents.pop();
    expect(rows()).toContain("web");
  });

  it("does not use a mission in another project to hide the same conductor's unrelated children", () => {
    const { repo, home, agents, child, rows } = sidebar();
    home.checkouts.push(repo.checkouts.pop()!);
    repo.checkouts.push(checkout("independent", "extra"));
    agents.push(child("extra"));
    expect(rows()).toContain("web");
  });

  it("leaves a Hide Bot thread's project visible even if a pane has the conductor's id", () => {
    const { mission, rows } = sidebar();
    mission.conductor.thread = { thread: 1 };
    expect(rows()).toContain("web");
  });

  it("keeps two missions sharing one repository under their respective conductors", () => {
    const { repo, home, mission, missions, agents, child, rows } = sidebar();
    home.checkouts[0]!.agent_scope.sidebar_tree.rows.push({ pane_id: "second", occurrence: 0, depth: 0 });
    agents.push(legacyAgentRow({ pane_id: "second", device_id: "local" }), { ...child("other"), lineage_path_pane_ids: ["second"] });
    repo.checkouts.push(checkout("another-branch", "other"));
    expect(rows()).toContain("web");
    missions.items.push({
      ...mission, id: "two", conductor: { ...mission.conductor, pane_id: "second" },
      nodes: [{ ...mission.nodes[0]!, pane_id: "elsewhere" }],
    });
    expect(rows()).toContain("web");
    missions.items[1]!.nodes[0]!.pane_id = "other";
    expect(rows()).toEqual(["lead", "studio"]);
    expect(repo.checkouts.map((one) => one.id)).toEqual(["main", "branch", "another-branch"]);
  });

  it("keeps a registered or pinned repository and any independent work in another checkout", () => {
    const { repo, rows } = sidebar();
    repo.registered = true;
    expect(rows()).toContain("web");
    repo.registered = false;
    repo.pinned = true;
    expect(rows()).toContain("web");
    repo.pinned = false;
    repo.checkouts.push(checkout("manual", "shell"));
    expect(rows()).toContain("web");
  });

  it("preserves a named tab, a draft or a shell sharing the worker's tab", () => {
    const { repo, rows } = sidebar();
    const branch = repo.checkouts[1]!;
    const tab = branch.tabs[0]!;
    tab.sidebar = { manual_name: "Keep", number: 1, named_by_operator: true, focused_pane_id: "", program: null };
    expect(rows()).toContain("web");
    delete (tab as Partial<Tab>).sidebar;
    branch.agent_groups = { drafts: ["draft"], groups: [], selected: null, start_receipts: [] };
    expect(rows()).toContain("web");
    branch.agent_groups = null;
    tab.panes.push({ ...tab.panes[0]!, id: "shell" });
    expect(rows()).toContain("web");
  });

  it("keeps the project until a current mission and a path through its conductor agree", () => {
    const { home, mission, agents, rows } = sidebar();
    mission.conductor.present = false;
    expect(rows()).toContain("web");
    mission.conductor.present = true;
    mission.nodes[0]!.machine = "other";
    expect(rows()).toContain("web");
    mission.nodes[0]!.machine = "local";
    agents[1]!.lineage_path_pane_ids = ["another"];
    expect(rows()).toContain("web");
    agents[1]!.lineage_path_pane_ids = ["lead"];
    home.checkouts[0]!.agent_scope.sidebar_tree.rows = [];
    expect(rows()).toContain("web");
  });
});
