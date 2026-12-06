// Settings › 봇 (PRD external-connections B30, B43, D-41): the settings Hide's
// bots share, moved out of Labs: the Hide Bot switch, on from the start
// (D-42), then the agent and place a new bot starts with and both caps. One
// line on top says each bot's own settings are its overview's ⚙. The page is
// Hide Bot's own component, drawn here so its room and its settings stay one
// module.

import type { Actions } from "../actions";
import { DeskSettingsPage } from "../DeskScreen";
import { useInterfaceTranslation } from "../i18n/client";

export function BotsTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex flex-col" data-settings-bots="true">
      <p className="break-keep pb-sm text-body text-muted-foreground" data-settings-bots-lead="true">{t("desk.settings.lead")}</p>
      <DeskSettingsPage actions={actions} />
    </div>
  );
}
