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
  const children = new Map<string, string>();
  for (const mission of missions.items) {
    const lead = mission.conductor.pane_id;
    const home = roots.get(lead);
    if (!home || home.id !== mission.workspace_id || home.device_id !== mission.device_id) continue;
    if (!mission.conductor.present || agents.get(lead)?.device_id !== home.device_id) continue;
    const include = (pane: string | null | undefined, machine: string | null | undefined) => {
      if (!pane || (machine ?? mission.device_id) !== home.device_id) return;
      const agent = agents.get(pane);
      if (agent?.device_id === home.device_id && agent.delegated && agent.lineage_path_pane_ids?.[0] === lead) children.set(pane, agent.device_id);
    };
    for (const node of mission.nodes) {
      if (node.agent_runtime !== "ended") include(node.pane_id, node.machine);
      for (const line of node.criteria) {
        for (const checker of line.checkers ?? []) include(checker.pane_id, checker.machine);
      }
    }
  }
  if (!children.size) return workspaces;

  return workspaces.filter((project) => {
    if (!candidate(project)) return true;
    let hasPane = false;
    for (const checkout of project.checkouts) {
      if (checkout.agent_scope.sidebar_tree.rows.length || (checkout.has_panes && !checkout.tabs.length)) return true;
      if (checkout.agent_groups?.drafts.length || checkout.strip.some((tab) => tab.kind !== "engine")) return true;
      for (const tab of checkout.tabs) {
        if (tab.sidebar?.named_by_operator || !tab.panes.length) return true;
        for (const pane of tab.panes) {
          if (pane.device_id !== project.device_id || children.get(pane.id) !== project.device_id) return true;
          hasPane = true;
        }
      }
    }
    return !hasPane;
  });
}
