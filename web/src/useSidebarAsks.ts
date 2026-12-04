import { useMemo } from "react";
import { useFrontAutomationAsks, useFrontAutomationLooks } from "./components/sidebar-automation-row";
import { useFrontDeskAsks } from "./components/sidebar-desk-ask-row";
import { useFrontMissionAsks } from "./components/sidebar-mission-row";
import { deviceScope } from "./agentScope";
import { automationOwnAsks, deskOwnAsks, missionOwnAsks } from "./ownAsks";
import { useShellStore } from "./store";

/** The own asks that stand beside the front device's raised session rows. */
export function useSidebarAsks(frontId: string) {
  const groups = useShellStore((s) => deviceScope(s.rest, frontId)?.own_groups);
  const missions = useFrontMissionAsks(frontId);
  const automations = useFrontAutomationAsks(frontId);
  const looks = useFrontAutomationLooks(frontId);
  const desk = useFrontDeskAsks(frontId);
  return useMemo(() => [...missionOwnAsks(groups, missions), ...automationOwnAsks(groups, automations, looks), ...deskOwnAsks(groups, desk)], [groups, missions, automations, looks, desk]);
}
