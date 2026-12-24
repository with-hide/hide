import type { AgentRef, AgentScope } from "./generated/snapshot";
import type { AgentRow, SnapshotRest } from "./snapshot";

/** What the core derives for one scope: its membership, counts and display order, which the screen never rebuilds. */
export type {
  AgentGroup as OwnGroup, AgentRef, AgentScope, AgentTreeScope, CloseScope, CloseSubtree, IncomingTaskScope, OwnGroups, PeerUpdateLine, PrBoard, PrGroupId, PrReason, PrReasonKind, ProjectStatus, ProjectStray, ProjectTasksScope, TaskCardScope, TaskGroup, TaskState
} from "./generated/snapshot";

/** No snapshot yet means no known scope; a received scope is never rebuilt here. */
export function deviceScope(rest: SnapshotRest | null, id: string): AgentScope | null {
  return rest?.navigator?.devices?.find((device) => device.id === id)?.agent_scope ?? null;
}

export function scopeRows(ids: readonly string[], agents: readonly AgentRow[]): AgentRow[] {
  const byPane = new Map(agents.map((agent) => [agent.pane_id, agent]));
  return ids.map((id) => {
    const row = byPane.get(id);
    if (!row) throw new Error(`Agent scope references a missing row: ${id}`);
    return row;
  });
}

/** Resolve physical occurrences without changing their core-selected membership. */
export function scopeOccurrences(refs: readonly AgentRef[], agents: readonly AgentRow[]): AgentRow[] {
  const byPane = new Map<string, AgentRow[]>();
  for (const row of agents) { const found = byPane.get(row.pane_id) ?? []; found.push(row); byPane.set(row.pane_id, found); }
  return refs.map((ref) => {
    const row = byPane.get(ref.pane_id)?.[ref.occurrence];
    if (!row) throw new Error(`Missing agent occurrence: ${ref.pane_id}/${ref.occurrence}`);
    return row;
  });
}

