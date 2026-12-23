import { useState } from "react";
import type { Actions } from "../actions";
import { Group, Note, Row } from "../components/settings-rows";
import { Switch } from "../components/ui/switch";
import { coreErrorText } from "../coreError";
import { deskOn } from "../desk";
import { useErrorSince } from "../errorSince";
import { useInterfaceTranslation } from "../i18n/client";
import { HIDEABLE_SIDEBAR_SECTIONS, sidebarSectionLabel, type HideableSidebarSection } from "../sidebarSections";
import { sidebarSectionsOf } from "../snapshot";
import { useShellStore } from "../store";

/**
 * Settings › General › Sidebar (mission-170): one switch per hideable sidebar
 * section (`바로가기`, `봇`) so a hidden section comes back here and nowhere
 * else. The list block (`목록`) cannot be hidden, so it has no switch.
 */
export function SidebarGroup({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rawSections = useShellStore((s) => s.rest?.ui_state?.sidebar_sections);
  const connected = useShellStore((s) => s.connection === "live");
  const deskShown = useShellStore((s) => deskOn(s.desk));
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const error = useErrorSince(changedAt, ["sidebar_sections."]);
  const sections = sidebarSectionsOf(rawSections);

  const toggle = (section: HideableSidebarSection, shown: boolean) => {
    setChangedAt(Date.now());
    actions.setSidebarSectionHidden(section, !shown);
  };

  return (
    <Group title={t("settings.sidebar")} data-settings-group="sidebar">
      {HIDEABLE_SIDEBAR_SECTIONS.map((section, index) => {
        const label = sidebarSectionLabel(section, t);
        const shown = !sections.hidden.includes(section);
        const noteText = section === "shortcuts"
          ? t("settings.sidebar.shortcutsDetail")
          : deskShown
            ? t("settings.sidebar.botsDetail")
            : t("settings.sidebar.botsDisabled");
        return (
          <Row
            key={section}
            label={label}
            data-sidebar-section-row={section}
            detail={
              index === 0 && error ? (
                <Note tone="error" data-core-error={error.kind}>
                  {coreErrorText(error, t, "coreError.settings.notSaved")}
                </Note>
              ) : (
                <Note>{noteText}</Note>
              )
            }
          >
            <Switch
              aria-label={label}
              checked={shown}
              disabled={!connected}
              data-sidebar-section-switch={section}
              onCheckedChange={(checked) => toggle(section, checked)}
            />
          </Row>
        );
      })}
    </Group>
  );
}
