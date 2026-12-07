// The chips a phone page head draws for what a session belongs to or made (mission-131, mission-135): a mission's and a pull
// request's, each the desktop's face inside the phone's chip (`PhoneChip`) in a press a touch target tall, so a row of them stays
// light. An agent's detail (`DetailLinks`) and a Hide Bot thread's head draw the same chips; `place` names the page in their
// test marks.

import { pullLabel } from "../codeHost";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { PR_LOOK } from "../prMark";
import { progress } from "./missionModel";
import { PhoneChip } from "./parts";
import type { PhoneMission, PhonePr } from "./protocol";

/** Each chip sits inside a press area of a touch target's height. */
export const LINK_PRESS = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";

/** A mission's chip: its mark, `!` for the operator's turn and `k/n`; its name says the mission's title and the step `step` names. */
export function MissionLinkChip({ mission, turn, step = null, place, onOpen }: { mission: PhoneMission; turn: boolean; step?: string | null; place: string; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const { done, total } = progress(mission);
  return (
    <Button variant="ghost" className={LINK_PRESS} {...{ [`data-phone-${place}-mission`]: mission.id }}
      aria-label={[t("mobile.tab.missions"), mission.title, step, `${done}/${total}`].filter(Boolean).join(" · ")} onClick={onOpen}>
      <PhoneChip className={cn("font-mono", TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))])} {...{ [`data-phone-${place}-mission-progress`]: `${done}/${total}` }}>
        <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
      </PhoneChip>
    </Button>
  );
}

/** A pull request's chip: its state mark and `#number`; its name says its title. */
export function PrLinkChip({ pr, place, onOpen }: { pr: Pick<PhonePr, "key" | "state" | "title" | "number" | "url" | "reference">; place: string; onOpen: () => void }) {
  const { icon: Icon, tone } = PR_LOOK[pr.state];
  return (
    <Button variant="ghost" className={LINK_PRESS} {...{ [`data-phone-${place}-pr`]: pr.key }} aria-label={`${pullLabel(pr)} ${pr.title}`} onClick={onOpen}>
      <PhoneChip className="font-mono text-subtle-foreground">
        <Icon aria-hidden="true" className={cn("size-(--size-pr-icon) shrink-0", tone)} />
        {pullLabel(pr)}
      </PhoneChip>
    </Button>
  );
}
