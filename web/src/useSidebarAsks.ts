import { useMemo } from "react";
import { deviceScope } from "./agentScope";
import { tileDevices } from "./devices";
import { missionAsks } from "./missions";
import { automationAsks, automationOwnAsks, connectionAsks, connectionOwnAsks, deskOwnAsks, frontDeskAsks, frontDeskReads, frontLooks, missionOwnAsks, peerUpdateAsks, peerUpdateOwnAsks, type OwnAsk } from "./ownAsks";
import type { AutomationsSection, DeskThreadsSection, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";

/**
 * The own asks that stand beside the front device's raised session rows, read once from the stores: what the 내 차례
 * and 읽을 것 sections draw, and so what ⌥n numbers among their rows (`numbering.ts`).
 */
export function frontOwnAsks(state: { rest: SnapshotRest | null; automations: AutomationsSection | null; deskThreads: DeskThreadsSection | null }, frontId: string): OwnAsk[] {
  const { rest, automations, deskThreads } = state;
  const groups = deviceScope(rest, frontId)?.own_groups;
  const devices = tileDevices(rest, frontId);
  const missions = (rest?.missions?.failed ? null : rest?.missions?.items) ?? null;
  return [
    ...connectionOwnAsks(groups, connectionAsks(devices)),
    ...peerUpdateOwnAsks(groups, peerUpdateAsks(devices)),
    ...missionOwnAsks(groups, missions ? devices.flatMap((device) => missionAsks(missions, device.agent_scope.mission_asks ?? [])) : []),
    ...automationOwnAsks(groups, devices.flatMap((device) => automationAsks(automations, device.agent_scope.automation_asks ?? [], device.id)), frontLooks(rest, automations, frontId)),
    ...deskOwnAsks(groups, frontDeskAsks(rest, deskThreads, frontId), frontDeskReads(rest, deskThreads, frontId)),
  ];
}

/** The own asks that stand beside the front device's raised session rows. */
export function useSidebarAsks(frontId: string): OwnAsk[] {
  const rest = useShellStore((s) => s.rest);
  const automations = useShellStore((s) => s.automations);
  const deskThreads = useShellStore((s) => s.deskThreads);
  return useMemo(() => frontOwnAsks({ rest, automations, deskThreads }, frontId), [rest, automations, deskThreads, frontId]);
}
