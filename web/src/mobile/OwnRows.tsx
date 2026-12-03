// The lines with no agent row on this computer's agent list, by kind: each is drawn in the group its core puts it in
// (`own_groups`, operator decision 2026-12-03), which the list and the gathered view read from the frames.
import { AutomationAskRows, AutomationLookRows } from "./AutomationsScreen";
import { BotAskRows } from "./BotsScreen";
import { MissionAskRows } from "./MissionsScreen";
import type { GroupId, OwnLineKind } from "./protocol";
/** This computer's own lines of one kind, in the group its core puts them in. */
export function OwnRows({ kind, group, computer }: { kind: OwnLineKind; group: GroupId; computer?: string }) {
  switch (kind) {
    case "desk_asks":
      return <BotAskRows computer={computer} />;
    case "automation_asks":
      return <AutomationAskRows computer={computer} />;
    case "mission_asks":
      return <MissionAskRows computer={computer} />;
    case "automation_looks":
      return <AutomationLookRows computer={computer} group={group} />;
  }
}
