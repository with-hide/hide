import type { DeskAgent, DeskAgentId, DeskLocation, DeskSettings } from "../../desk";
import { agentPickable } from "../../desk";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { useShellStore } from "../../store";
import { Group, Row } from "../settings-rows";
import { RadioGroup, RadioGroupItem } from "../ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import { Switch } from "../ui/switch";

const LOCATIONS = ["desk", "worktree", "checkout"] as const;
/** Each cap's choices, 1..8 and 8 by default (desk-2-ui D-23; hide-bot-threads D-07): the sessions Hide Bot runs, and the threads it answers. */
const CAP_CHOICES = [1, 2, 3, 4, 5, 6, 7, 8];

/**
 * Settings › Labs › Desk (D-20, D-23, D-76, B4, B19, B21, B41): the switch that
 * shows Desk, off by default, then the agent Desk starts with, where its
 * tasks run (Desk decides, by default), how many sessions run at once and,
 * beside it, how many threads it answers at once (hide-bot-threads B27). An agent
 * switched off in Settings › Agents is not offered. How Desk answers its
 * agent's requests is chosen under Desk's box, not here (D-92).
 */
export function DeskSettingsTab({ settings, agents, onChange }: { settings: DeskSettings; agents: readonly DeskAgent[]; onChange: (settings: DeskSettings) => void }) {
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
        <Group title={t("desk.settings.title")} note={t("desk.settings.accounts")}>
          <Row label={t("desk.settings.defaultAgent")} detail={<span className="text-caption text-muted-foreground">{t("desk.settings.defaultAgentDetail")}</span>}>
            <Select value={settings.default_agent ?? undefined} onValueChange={(value) => onChange({ ...settings, default_agent: value as DeskAgentId })}>
              <SelectTrigger size="sm" aria-label={t("desk.settings.defaultAgent")}><SelectValue placeholder={t("desk.settings.defaultAgentNone")} /></SelectTrigger>
              <SelectContent>
                {agents.filter(agentPickable).map((agent) => (
                  <SelectItem key={agent.id} value={agent.id}><AgentMark kind={agent.id} />{agent.label}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Row>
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
          <Row label={t("desk.settings.cap")} detail={<span className="text-caption text-muted-foreground">{t("desk.settings.capDetail")}</span>}>
            <Select value={String(settings.cap)} onValueChange={(value) => onChange({ ...settings, cap: Number(value) })}>
              <SelectTrigger size="sm" aria-label={t("desk.settings.cap")} className="w-auto" data-desk-settings-cap={settings.cap}><SelectValue /></SelectTrigger>
              <SelectContent>
                {CAP_CHOICES.map((cap) => <SelectItem key={cap} value={String(cap)}>{cap}</SelectItem>)}
              </SelectContent>
            </Select>
          </Row>
          <Row label={t("desk.settings.threadsCap")} detail={<span className="text-caption text-muted-foreground">{t("desk.settings.threadsCapDetail")}</span>}>
            <Select value={String(settings.threads_cap)} onValueChange={(value) => onChange({ ...settings, threads_cap: Number(value) })}>
              <SelectTrigger size="sm" aria-label={t("desk.settings.threadsCap")} className="w-auto" data-desk-settings-threads-cap={settings.threads_cap}><SelectValue /></SelectTrigger>
              <SelectContent>
                {CAP_CHOICES.map((cap) => <SelectItem key={cap} value={String(cap)}>{cap}</SelectItem>)}
              </SelectContent>
            </Select>
          </Row>
        </Group>
      </div>
    </div>
  );
}
