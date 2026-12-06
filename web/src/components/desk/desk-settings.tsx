import { useRef, useState } from "react";
import type { DeskLocation, DeskSettings } from "../../desk";
import { typedThreadsCap } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { composingKey } from "../../keys";
import { useShellStore } from "../../store";
import { Group, Row } from "../settings-rows";
import { Input } from "../ui/input";
import { RadioGroup, RadioGroupItem } from "../ui/radio-group";
import { Select, SelectContent, SelectItem, SelectSeparator, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";

const LOCATIONS = ["desk", "worktree", "checkout"] as const;
/** The conversation cap's numbers in its menu, then `직접 입력` and `제한 없음` last (hide-bot-threads D-07, mission-135). */
const CAP_CHOICES = [1, 2, 3, 4, 5, 6, 7, 8];
const TYPED = "typed";
const NO_LIMIT = "none";

/**
 * Settings › 봇 (D-20, D-23, D-76, B4, B19, B21, B41; mission-135): what
 * every Hide bot shares, with no heading of its own, since the line above
 * says so: the switch that shows Hide Bot, where its tasks run (Hide Bot
 * decides, by default) and how many threads it answers at once, no limit by
 * default (hide-bot-threads B27). A bot's agent is its ⚙'s, and how Desk
 * answers its agent's requests is chosen under Desk's box (D-92).
 */
export function DeskSettingsTab({ settings, onChange }: { settings: DeskSettings; onChange: (settings: DeskSettings) => void }) {
  const { t } = useInterfaceTranslation();
  // While Hide Bot is off its automations rest, said once under the switch (PRD bot-automation D-17).
  const resting = useShellStore((s) => (s.automations?.items ?? []).filter((automation) => automation.bot !== undefined).length);
  return (
    <div className="flex min-w-0 flex-col" data-desk-settings="true" data-desk-enabled={String(settings.enabled)}>
      <Group data-settings-group="desk-use">
        <Row
          label={
            <span className="flex min-w-0 flex-col gap-xxs">
              <span>{t("desk.settings.use")}</span>
              <span className="text-body text-muted-foreground">{t("desk.settings.useDescription")}</span>
              {!settings.enabled && resting > 0 ? <span className="text-body text-muted-foreground" data-desk-bot-automations-rest={resting}>{t("desk.settings.automationsRest", { count: resting })}</span> : null}
            </span>
          }
        >
          <Switch checked={settings.enabled} onCheckedChange={(enabled) => onChange({ ...settings, enabled })} aria-label={t("desk.settings.use")} data-desk-use={String(settings.enabled)} />
        </Row>
      </Group>
      {/* Off dims the rest and takes it out of reach; the values stay stored, as Hide AI's do. */}
      <div inert={!settings.enabled} className={settings.enabled ? undefined : "opacity-(--opacity-dimmed)"} data-desk-settings-body="true">
        <Group note={t("desk.settings.accounts")}>
          <Row label={t("desk.settings.location")} detail={(
            <RadioGroup value={settings.location} onValueChange={(value) => onChange({ ...settings, location: value as DeskLocation })} aria-label={t("desk.settings.location")} className="gap-xs">
              {LOCATIONS.map((location) => (
                <label key={location} className="flex items-start gap-sm text-body" data-desk-settings-location={location}>
                  <RadioGroupItem value={location} className="mt-xxs" />
                  <span className="flex min-w-0 flex-col">
                    <span className="text-foreground">{t(`desk.settings.location.${location}`)}</span>
                    {location === "desk" ? <span className="whitespace-normal break-keep text-caption text-muted-foreground">{t("desk.settings.location.deskDetail")}</span> : null}
                  </span>
                </label>
              ))}
            </RadioGroup>
          )} />
          <Row label={t("desk.settings.threadsCap")} detail={<span className="text-caption text-muted-foreground">{t("desk.settings.threadsCapDetail")}</span>}>
            <ThreadsCap cap={settings.threads_cap} onChange={(threads_cap) => onChange({ ...settings, threads_cap })} />
          </Row>
        </Group>
      </div>
    </div>
  );
}

/**
 * The conversation cap (mission-135): a number from the menu, one the
 * operator types after `직접 입력` (1 to 1000, kept on Enter or on leaving
 * the field, Escape puts the cap back), or `제한 없음`, the last choice and
 * the default. A typed number past eight is listed after eight, so the menu
 * shows it.
 */
function ThreadsCap({ cap, onChange }: { cap: number | null; onChange: (cap: number | null) => void }) {
  const { t } = useInterfaceTranslation();
  const [typing, setTyping] = useState<string | null>(null);
  // The menu hands focus back to its button as it closes; after `직접 입력` it goes to the field instead.
  const toField = useRef(false);
  const field = useRef<HTMLInputElement>(null);
  const shown = typing !== null ? TYPED : cap === null ? NO_LIMIT : String(cap);
  const numbers = cap !== null && !CAP_CHOICES.includes(cap) ? [...CAP_CHOICES, cap] : CAP_CHOICES;
  const keep = () => {
    const typed = typing === null ? null : typedThreadsCap(typing);
    setTyping(null);
    if (typed !== null && typed !== cap) onChange(typed);
  };
  return (
    <span className="flex items-center gap-xs">
      {typing !== null ? (
        <Input
          ref={field}
          inputMode="numeric"
          value={typing}
          aria-label={t("desk.settings.threadsCapTyped")}
          className="w-(--size-number-field-w)"
          data-desk-settings-threads-cap-typed="true"
          onChange={(event) => setTyping(event.target.value.replace(/\D/g, "").slice(0, 4))}
          onBlur={keep}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !composingKey(event)) keep();
            if (event.key === "Escape") {
              event.stopPropagation();
              setTyping(null);
            }
          }}
        />
      ) : null}
      <Select
        value={shown}
        onValueChange={(value) => {
          if (value === TYPED) {
            toField.current = true;
            return setTyping(cap === null ? "" : String(cap));
          }
          setTyping(null);
          onChange(value === NO_LIMIT ? null : Number(value));
        }}
      >
        <SelectTrigger size="sm" aria-label={t("desk.settings.threadsCap")} className="w-auto" data-desk-settings-threads-cap={cap ?? NO_LIMIT}><SelectValue /></SelectTrigger>
        <SelectContent
          onCloseAutoFocus={(event) => {
            if (!toField.current) return;
            toField.current = false;
            event.preventDefault();
            field.current?.focus();
          }}
        >
          {numbers.map((number) => <SelectItem key={number} value={String(number)}>{number}</SelectItem>)}
          <SelectSeparator />
          <SelectItem value={TYPED} data-desk-settings-threads-cap-choice="typed">{t("desk.settings.threadsCapType")}</SelectItem>
          <SelectItem value={NO_LIMIT} data-desk-settings-threads-cap-choice="none">{t("desk.settings.threadsCapNone")}</SelectItem>
        </SelectContent>
      </Select>
    </span>
  );
}
