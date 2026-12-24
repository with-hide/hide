// What a gathered list's rows need of the computer each came from (`OtherComputers`), by its room: another computer's missions and
// notice list, from its own frames (`Presence.frames`, `Presence.notices`), so a row's mission ids, its computer's own, find that
// computer's missions and whether one waits on the operator, never the open computer's, and its devices and the way a row's Done goes
// to it; and what a thread's mission does now, in
// the one line its thread says (`useMissionWords`).

import { createContext, useMemo } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { missionOpen } from "../missions";
import { missionListed, type Notices } from "../notices";
import { childMissionLine, childProgress } from "../threadChildWork";
import type { Presence } from "./presence";
import type { PhoneMission } from "./protocol";
import { usePhone } from "./store";

export const OtherComputers = createContext<Readonly<Record<string, { missions: readonly PhoneMission[]; notices: Pick<Notices, "items"> | null } & Pick<Presence, "devices" | "finishTurn">>>>({});

/**
 * What a thread's mission (`ids`, its row's) does now, the line's second line while it works (drawing 14-1): `미션 2/5 · 자막 넣는 중`, from the missions
 * the computer sent the phone; null for a thread whose open mission the phone does not hold.
 */
export function useMissionWords(ids: readonly string[] | undefined): string | null {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const mission = ids?.flatMap((id) => missions?.find((one) => one.id === id && missionOpen(one)) ?? [])[0];
  const asks = usePhone((s) => (mission && s.notices ? missionListed(s.notices, mission.id) : false));
  return useMemo(() => {
    if (!mission) return null;
    const line = childMissionLine(mission, asks, t);
    const { done, total } = childProgress(mission, line.state);
    const words = [line.words, line.more > 0 ? t("desk.running.more", { count: line.more }) : null].filter(Boolean).join(" ");
    return [total > 0 ? t("desk.row.mission", { done, total }) : t("mobile.bots.missionPlain"), words].filter(Boolean).join(" · ");
  }, [mission, asks, t]);
}
