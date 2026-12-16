import { setAskHotkey, useAskHotkey } from "../askHotkey";
import { Group, Note, Row } from "../components/settings-rows";
import { Kbd } from "../components/ui/kbd";
import { Switch } from "../components/ui/switch";
import { useInterfaceTranslation } from "../i18n/client";
import { AppNotes } from "./AppNotes";

/**
 * Features a person turns on themselves before they are everyone's (operator decision, 2026-12-15). One now: Ask with a
 * hotkey, whose switch the desktop app holds; a chord another app holds leaves it off and says so on its row.
 */
export function LabsTab() {
  const { t } = useInterfaceTranslation();
  const hotkey = useAskHotkey();
  if (!hotkey) return null;
  return (
    <Group data-settings-group="labs">
      <Row
        label={<span className="flex items-center gap-sm">{t("settings.labs.askHotkey")}<Kbd>{hotkey.chord}</Kbd></span>}
        detail={<><Note>{t("settings.labs.askHotkeyNote", { chord: hotkey.chord })}</Note>{hotkey.taken ? <Note tone="warn" data-ask-hotkey-taken="true">{t("settings.labs.askHotkeyTaken", { chord: hotkey.chord })}</Note> : null}</>}
      >
        <Switch aria-label={t("settings.labs.askHotkey")} checked={hotkey.on} onCheckedChange={setAskHotkey} data-ask-hotkey-switch="true" />
      </Row>
      {hotkey.on ? <AppNotes /> : null}
    </Group>
  );
}
