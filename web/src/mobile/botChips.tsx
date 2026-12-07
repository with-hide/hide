// What a bot thread's reply names, as the phone can open it (PRD Hide Bot 2 B40, B49; bot-automation B7, B20): the
// desktop's reply (`DeskReply`) reads its chips through `ReplyChips`, and the phone answers from its own frames, a
// mission and an automation in the phone's chip with the desktop's face inside (`PhoneChip`), and a `@` chip opening
// only another thread whose row the phone holds; a session opens nothing on the phone.

import { RepeatIcon } from "lucide-react";
import { useMemo } from "react";
import type { ReplyChipSource } from "../components/desk/desk-chat";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { Button } from "../components/ui/button";
import type { DeskMention } from "../desk";
import { useInterfaceTranslation } from "../i18n/translator";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { missionEntries } from "./missionModel";
import { PhoneChip } from "./parts";
import { usePhone } from "./store";

const CHIP_PRESS = "-my-sm inline-flex h-auto min-h-(--size-touch-target) max-w-full px-none py-none align-middle font-normal hover:bg-transparent";

/** A mission a reply names that the phone holds: its chip, opening the phone's page of it. */
function PhoneMissionChip({ id, title, onOpen }: { id: string; title: string; onOpen: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  const mission = usePhone((s) => s.missions?.find((one) => one.id === id) ?? null);
  const notices = usePhone((s) => s.notices);
  if (!mission) return <span className="font-semibold text-foreground" data-desk-mission-mention={id}>{title}</span>;
  const turn = (missionEntries([mission], notices)[0]?.turn.length ?? 0) > 0;
  return (
    <Button variant="ghost" className={CHIP_PRESS} aria-label={t("mobile.bots.mission", { title })} data-phone-bot-mission={id} onClick={() => onOpen(id)}>
      <PhoneChip className={TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))]}>
        <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
        <span className="min-w-0 truncate text-foreground">{title}</span>
      </PhoneChip>
    </Button>
  );
}

/** An automation a reply names: its chip while the phone holds it, opening its page on the automations tab; its name otherwise. */
function PhoneAutomationChip({ id, name, onOpen }: { id: string; name: string; onOpen?: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  const held = usePhone((s) => s.automations?.some((one) => one.id === id) === true);
  if (!held || !onOpen) return <span className="font-semibold text-foreground" data-phone-bot-automation={id}>{name}</span>;
  return (
    <Button variant="ghost" className={CHIP_PRESS} aria-label={t("mobile.bots.automation", { name })} data-phone-bot-automation={id} onClick={() => onOpen(id)}>
      <PhoneChip className="text-subtle-foreground">
        <RepeatIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
        <span className="min-w-0 truncate text-foreground">{name}</span>
      </PhoneChip>
    </Button>
  );
}

/** The phone's answer to `ReplyChips`, following the frames it holds. */
export function usePhoneReplyChips(): ReplyChipSource {
  const missions = usePhone((s) => s.missions);
  const rows = usePhone((s) => s.bots?.rows);
  const older = usePhone((s) => s.botRoomOlder?.rows);
  return useMemo(() => ({
    heldMissions: (ids) => ids.filter((id) => missions?.some((one) => one.id === id)),
    mission: (mention, onOpen) => <PhoneMissionChip id={mention.id} title={mention.title} onOpen={onOpen} />,
    automation: (mention, onOpen) => <PhoneAutomationChip id={mention.id} name={mention.name} onOpen={onOpen} />,
    opens: (mention: DeskMention) => mention.kind === "thread" && [...(rows ?? []), ...(older ?? [])].some((row) => row.number === Number(mention.id)),
  }), [missions, rows, older]);
}
