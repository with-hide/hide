// Settings › 봇 (PRD external-connections B30, B43, D-41): the settings Hide's
// bots share, moved out of Labs: the Hide Bot switch, on from the start
// (D-42), then the agent and place a new bot starts with and both caps. One
// line on top says each bot's own settings are the ⚙ at its room's top. The page is
// Hide Bot's own component, drawn here so its room and its settings stay one
// module.

import type { Actions } from "../actions";
import { DeskSettingsPage } from "../DeskScreen";
import { botsOf } from "../deskBots";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";

export function BotsTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // The bots by name, as the line names whose settings these are.
  const names = useShellStore((s) => botsOf(s.desk).map((bot) => bot.name).join(", "));
  return (
    <div className="flex flex-col" data-settings-bots="true">
      <p className="break-keep pb-sm text-body text-muted-foreground" data-settings-bots-lead="true">{t("desk.settings.lead", { bots: names })}</p>
      <DeskSettingsPage actions={actions} />
    </div>
  );
}
