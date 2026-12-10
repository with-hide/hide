import { useCallback } from "react";
import type { Actions } from "../actions";
import type { MessageKey } from "../i18n/catalogs";
import { useInterfaceTranslation } from "../i18n/client";
import type { Mission, MissionNode } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { NameField, type RenameReceipt } from "./name-field";

/** The longest title a person gives a mission or a node, in characters (`missions::GIVEN_TITLE_CHARS`). */
export const MISSION_TITLE_CHARS = 200;

/** The words a refused rename shows after `이름을 바꾸지 못했어요`, by the core's refusal. */
const REASON: Record<string, MessageKey> = {
  mission_title_invalid: "mission.rename.reason.invalid",
  mission_node_unknown: "mission.rename.reason.gone",
  mission_unknown: "mission.rename.reason.missing",
  mission_closed: "mission.rename.reason.missing",
};

/**
 * Whether the mission's, or with `node` that node's, title is the field now,
 * and the way to open and close it: one at a time on the screen, opened by
 * the mission's ⋯, the node panel's ⋯ or a card's right-click.
 */
export function useMissionRenaming(mission: string, node: string | null) {
  const renaming = useUiStore((s) => s.missionRenaming?.mission === mission && s.missionRenaming.node === node);
  const start = useCallback(() => useUiStore.getState().setMissionRenaming({ mission, node }), [mission, node]);
  const end = useCallback(() => {
    const now = useUiStore.getState().missionRenaming;
    if (now?.mission === mission && now.node === node) useUiStore.getState().setMissionRenaming(null);
  }, [mission, node]);
  return { renaming, start, end };
}

/**
 * A mission's or a node's title as a field in the place that showed it
 * (issue 3465): the shared `NameField` with up to 200 characters,
 * counted from its last 20. Emptied, it shows the plan's title, and Enter
 * goes back to it; Enter sends the person's title as one `mission_rename`,
 * and a refusal says why.
 */
export function MissionTitleField({ mission, node = null, onDone, actions, className, boxClassName }: { mission: Pick<Mission, "id" | "title" | "planned_title">; node?: Pick<MissionNode, "key" | "title" | "planned_title"> | null; onDone: () => void; actions: Actions; className?: string; boxClassName?: string }) {
  const { t } = useInterfaceTranslation();
  const receipt = useShellStore((s) => s.rest?.status?.mission_rename);
  const shown = node ?? mission;
  const failure = (answer: RenameReceipt) => t("mission.rename.failed", { reason: t(REASON[answer.reason ?? ""] ?? "mission.rename.reason.other") });
  return (
    <NameField
      name={shown.title}
      placeholder={shown.planned_title ?? shown.title}
      limit={MISSION_TITLE_CHARS}
      counted
      receipt={receipt}
      failure={failure}
      label={t(node ? "mission.rename.nodeField" : "mission.rename.field")}
      onSend={(value, requestId) => actions.renameMission(mission.id, node?.key ?? null, value.trim() === "" ? null : value, requestId)}
      onDone={onDone}
      className={className}
      boxClassName={boxClassName}
      data={{ "data-mission-renaming": node ? `${mission.id}:${node.key}` : mission.id }}
    />
  );
}
