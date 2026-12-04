import { useState } from "react";
import type { Actions } from "../actions";
import { Group, Note, Row } from "../components/settings-rows";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";
import type { LinkOpen } from "../generated/hided-ws";
import { keySystem } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import { modifierLabel } from "../shortcuts";
import { useShellStore } from "../store";

const LINK_OPENS: readonly LinkOpen[] = ["hide", "browser"];

/**
 * Where a plain click on a web link opens, in every window (Settings >
 * General > Opening, operator decision 2026-12-04): in Hide or in the default
 * browser, the modifier opening it the other way (`linkWhere`). The shown
 * choice is the core's, never an optimistic edit.
 */
export function OpeningGroup({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const choice = useShellStore((s) => s.rest?.ui_state?.link_open ?? "hide");
  const connected = useShellStore((s) => s.connection === "live");
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const error = useErrorSince(changedAt, ["ui_state."]);
  const system = keySystem();
  const key = modifierLabel({ ctrl: system === "pc", meta: system === "mac" }, system);
  const detail = error ? <Note tone="error" data-core-error={error.kind}>{coreErrorText(error, t, "coreError.settings.notSaved")}</Note> : <Note>{t("settings.linkOpen.note", { key })}</Note>;
  return (
    <Group title={t("settings.opening")} data-settings-group="opening">
      <Row label={t("settings.linkOpen")} data-opening-row="link" detail={detail}>
        <ToggleGroup
          type="single"
          value={choice}
          aria-label={t("settings.linkOpen")}
          data-link-open-choice={choice}
          // A choice made while the socket reconnects would be dropped; wait for it, as Language does.
          disabled={!connected}
          onValueChange={(value) => {
            // A second press on the chosen item would clear it; a place is always chosen.
            if (!value || value === choice) return;
            const next = LINK_OPENS.find((one) => one === value);
            if (!next) throw new Error(`unknown link opening ${value}`);
            setChangedAt(Date.now());
            actions.setLinkOpen(next);
          }}
        >
          {LINK_OPENS.map((one) => (
            <ToggleGroupItem key={one} value={one} aria-label={t(`settings.linkOpen.${one}`)} data-link-open-option={one}>
              {t(`settings.linkOpen.${one}`)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </Row>
    </Group>
  );
}
