import type { Actions } from "../actions";
import { useInterfaceTranslation } from "../i18n/client";
import type { Mission } from "../snapshot";
import { menuSymbols } from "./menu-symbols";
import { Button } from "./ui/button";

const PutAwayIcon = menuSymbols.put_away;

/**
 * 치우기 on the mission's own 내 차례, at the head of what it asks: the map's and a Hide Bot thread's card
 * (with-hide/hide issue 3995). It is the sidebar row's menu item in sight, the same words, icon and event, so a caller draws it
 * only while the mission stands in 내 차례; what the mission asks stays open, and a newer ask brings the mission back.
 */
export function MissionPutAway({ mission, actions }: { mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="text" size="inline" className="ml-auto shrink-0 gap-xxs text-caption" onClick={() => actions.putAwayMission(mission.id)} data-mission-put-away={mission.id}>
      <PutAwayIcon aria-hidden="true" className="size-(--size-icon-sm)" />
      {t("taskLens.menu.putAway")}
    </Button>
  );
}
