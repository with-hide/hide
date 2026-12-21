import type { ListedAgent } from "./navigation";
import type { MissionsSnapshot, Workspace } from "./snapshot";

/**
 * A mission can open a Git worktree outside its home. Keep the catalog intact,
 * but omit the extra Projects row while every pane is already reachable through
 * its conductor's tree. A pane id alone can outlive the agent that used it.
 */
export function sidebarProjects(workspaces: Workspace[], listed: ListedAgent[], missions?: MissionsSnapshot): Workspace[] {
  const candidate = (project: Workspace) => project.is_git && project.registered === false && !project.pinned;
  if (!missions?.items.length || missions.failed || !workspaces.some(candidate)) return workspaces;

  const roots = new Map<string, Workspace>();
  for (const project of workspaces) {
    for (const checkout of project.checkouts) {
      for (const root of checkout.agent_scope.sidebar_tree.rows) roots.set(root.pane_id, project);
    }
  }
  const agents = new Map(listed.map(({ agent }) => [agent.pane_id, agent]));
  const workByLead = new Map<string, { device: string; projects: Set<string>; panes: Set<string> }>();
  for (const mission of missions.items) {
    if (mission.conductor.thread || !mission.conductor.present) continue;
    const lead = mission.conductor.pane_id;
    const home = roots.get(lead);
    if (!home || home.id !== mission.workspace_id || home.device_id !== mission.device_id) continue;
    if (agents.get(lead)?.device_id !== home.device_id) continue;

    const owned = workByLead.get(lead) ?? { device: home.device_id, projects: new Set<string>(), panes: new Set<string>() };
    workByLead.set(lead, owned);
    for (const repo of mission.repos ?? []) {
      if (repo.worked && repo.workspace_id) owned.projects.add(repo.workspace_id);
    }
    // A repository need not have a project id in the mission's table.
    // An ended worker still identifies its worktree while its child row exists.
    const include = (pane: string | null | undefined, machine: string | null | undefined) => {
      if (pane && (machine ?? mission.device_id) === owned.device) owned.panes.add(pane);
    };
    for (const node of mission.nodes) {
      include(node.pane_id, node.machine);
      for (const line of node.criteria) {
        for (const checker of line.checkers ?? []) include(checker.pane_id, checker.machine);
      }
    }
  }
  if (!workByLead.size) return workspaces;

  return workspaces.filter((project) => {
    if (!candidate(project)) return true;
    // A node only names its latest worker. A replacement in another checkout
    // can establish the same conductor's work here for both panes, in either order.
    const leads = new Set<string>();
    const matched = new Set<string>();
    for (const checkout of project.checkouts) {
      if (checkout.agent_scope.sidebar_tree.rows.length || (checkout.has_panes && !checkout.tabs.length)) return true;
      if (checkout.agent_groups?.drafts.length || checkout.strip.some((tab) => tab.kind !== "engine")) return true;
      for (const tab of checkout.tabs) {
        if (tab.sidebar?.named_by_operator || !tab.panes.length) return true;
        for (const pane of tab.panes) {
          const agent = agents.get(pane.id);
          if (!agent?.delegated || pane.device_id !== project.device_id || agent.device_id !== project.device_id) return true;
          const lead = agent.lineage_path_pane_ids?.[0];
          if (!lead) return true;
          const owned = workByLead.get(lead);
          if (!owned || owned.device !== project.device_id) return true;
          leads.add(lead);
          if (owned.projects.has(project.id) || owned.panes.has(pane.id)) matched.add(lead);
        }
      }
    }
    return !leads.size || matched.size !== leads.size;
  });
}
