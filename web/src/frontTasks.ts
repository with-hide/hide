// What the sidebar's 태스크 list draws for the device in front, read once from
// the stores: the list itself (`TaskLens.tsx`) and ⌥n, which numbers its rows
// and opens the one pressed (`numbering.ts`, `keyboard.ts`), so a number never
// names another row than the one it stands on.

import { deviceScope, type AgentScope } from "./agentScope";
import { missionAsks, projectAsks } from "./missions";
import { noticesOf } from "./notices";
import { listedRests, listedWorks, missionOwnAsks, type OwnAsk } from "./ownAsks";
import { catalogWorkspaces, localDeviceId, type AutomationsSection, type DeskThreadsSection, type SidebarProject, type SnapshotRest } from "./snapshot";
import { frontOwnAsks } from "./useSidebarAsks";

/** The project the sidebar's lists are narrowed to on `deviceId`, or null for every project, as it is while the device's catalog does not hold the project. */
export function sidebarProjectOf(rest: SnapshotRest | null, deviceId: string): SidebarProject | null {
  const project = rest?.ui_state?.sidebar_project;
  if (!project || project.device_id !== deviceId) return null;
  return catalogWorkspaces(rest).some((row) => row.id === project.workspace_id && row.device_id === deviceId) ? project : null;
}

export type FrontTasks = {
  /** The project that narrows the list, whose own scope its tasks are then read from (PRD lane-two-columns B27). */
  project: SidebarProject | null;
  scope: AgentScope | null;
  /** The rows with no agent row of their own, each in the group its scope counts it in. */
  lines: OwnAsk[];
  /** Those that rest in 쉬는 중. */
  rests: OwnAsk[];
};

/**
 * 내 차례 and 읽을 것 list what the device's tile counts (`frontOwnAsks`), any other device's named on its row. On the
 * machine that runs them, whose core keeps the automations and the threads this window reads, a Hide Bot thread at work
 * stands in 작업 중 as its one row, for itself and the sessions it started (operator decision 2026-12-11), and what the
 * operator looked at or read there rests in 쉬는 중. An automation, a thread and a paired machine's failed update are no
 * project's, so a project that narrows the list leaves it its missions alone. The task board passes no project, since its
 * own chips narrow it.
 */
export function frontTasks(state: { rest: SnapshotRest | null; automations: AutomationsSection | null; deskThreads: DeskThreadsSection | null }, deviceId: string, project: SidebarProject | null = sidebarProjectOf(state.rest, deviceId)): FrontTasks {
  const { rest, automations, deskThreads } = state;
  const device = deviceScope(rest, deviceId);
  if (project) {
    const scope = catalogWorkspaces(rest).find((row) => row.id === project.workspace_id && row.device_id === deviceId)?.agent_scope ?? null;
    const missions = (rest?.missions?.failed ? null : rest?.missions?.items) ?? [];
    return { project, scope, lines: missionOwnAsks(device?.own_groups, projectAsks(missionAsks(missions, device?.mission_asks ?? []), project.workspace_id)), rests: [] };
  }
  const asks = frontOwnAsks(state, deviceId);
  if (deviceId !== localDeviceId(rest)) return { project, scope: device, lines: asks, rests: [] };
  const notices = noticesOf(rest);
  return { project, scope: device, lines: [...asks, ...listedWorks(notices, deskThreads, deviceId)], rests: listedRests(notices, automations, deskThreads, deviceId) };
}
