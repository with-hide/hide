import { PlusIcon, RepeatIcon } from "lucide-react";
import { deskAgentText } from "../../AutomationBotFields";
import { ToneMark, useWords } from "../../automationMarks";
import { recordText, scheduleText, whenText } from "../../automationWords";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { Automation, DeskAutomationMention, DeskSection } from "../../snapshot";
import { useShellStore } from "../../store";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";

// A bot's 개요 `자동화 N` part (PRD bot-automation B5, B6, Doop ③): the
// automations that write to this bot, each its name and next time over its
// schedule, the agent its posts take (`봇 설정대로` while it follows the
// bot), its newest marks and its last thread; `+` opens a new automation's
// form on this bot. The automations are the core's `automations` section.

/** How many of the newest results a row draws as marks. */
const MARKS = 5;

/** The automations that write to bot `bot`, in the section's order. */
export function botAutomations(items: readonly Automation[] | undefined, bot: string): Automation[] {
  return (items ?? []).filter((automation) => automation.bot?.id === bot);
}

export function GlanceAutomations({ automations, desk, onOpen, onNew }: {
  automations: readonly Automation[];
  desk: DeskSection | null;
  onOpen: (id: string) => void;
  onNew: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const label = t("desk.glance.automations", { count: automations.length });
  return (
    <section aria-label={label} data-desk-glance-part="automations">
      <h3 className="flex items-center gap-xs px-xs pb-xxs text-caption font-semibold text-muted-foreground">
        <span className="min-w-0 flex-1 truncate">{label}</span>
        <Hint label={t("desk.glance.automationNew")}>
          <Button variant="ghost" size="icon-xs" className="text-subtle-foreground" aria-label={t("desk.glance.automationNew")} onClick={onNew} data-desk-glance-automation-new="true"><PlusIcon /></Button>
        </Hint>
      </h3>
      {automations.map((automation) => <AutomationRow key={automation.id} automation={automation} desk={desk} onOpen={onOpen} />)}
    </section>
  );
}

/**
 * An automation a bot's reply names (`@automation(<id> <name>)`, PRD bot-automation B7): one chip of its name, schedule and
 * next time, pressed to open it on the automation screen. One the app no longer holds is its name as the reply wrote it.
 */
export function AutomationMentionChip({ mention, onOpen }: { mention: DeskAutomationMention; onOpen?: (id: string) => void }) {
  const words = useWords();
  const { t } = words;
  const automation = useShellStore((s) => s.automations?.items.find((one) => one.id === mention.id) ?? null);
  if (!automation || !onOpen) return <span className="font-semibold text-foreground" data-desk-automation-mention={mention.id}>{mention.name}</span>;
  const next = automation.paused ? null : automation.next_run_at_unix_ms;
  const parts = [automation.name, scheduleText(automation.reads_as, words.language, t), next != null ? whenText(next, words.now, words.zone, words.language, t) : null].filter(Boolean);
  return (
    <button
      type="button"
      aria-label={parts.join(" · ")}
      className="relative z-10 inline-flex max-w-full min-w-0 items-center gap-xxs rounded-xs bg-secondary px-xs align-middle text-caption text-subtle-foreground outline-none hover:fill-hovered focus-visible:ring-1 focus-visible:ring-ring"
      onClick={(event) => {
        event.stopPropagation();
        onOpen(automation.id);
      }}
      data-desk-automation-chip={automation.id}
    >
      <RepeatIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="truncate font-semibold text-foreground">{automation.name}</span>
      <span className="truncate">· {parts.slice(1).join(" · ")}</span>
    </button>
  );
}

function AutomationRow({ automation, desk, onOpen }: { automation: Automation; desk: DeskSection | null; onOpen: (id: string) => void }) {
  const words = useWords();
  const { t } = words;
  const pick = automation.bot?.agent?.agent ? automation.bot.agent : null;
  const agent = pick && desk ? deskAgentText(desk.agents, pick.agent, pick.model) : null;
  const runs = automation.records.filter((record) => record.kind !== "missed").slice(0, MARKS);
  // The newest run's thread, `마지막 #57`, which the row's press does not open: the automation does.
  const last = automation.records.flatMap((record) => (record.kind === "run" && record.thread ? [record.thread.number] : []))[0];
  const next = automation.paused ? null : automation.next_run_at_unix_ms;
  return (
    <RowButton className={cn("items-start gap-xs py-xs", automation.paused && "opacity-(--opacity-dimmed)")} aria-label={automation.name} onClick={() => onOpen(automation.id)} data-desk-glance-automation={automation.id}>
      <span className="flex h-(--size-sidebar-line) shrink-0 items-center"><RepeatIcon aria-hidden="true" className="size-(--size-icon-sm) text-muted-foreground" /></span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-xs">
          <span className="min-w-0 flex-1 truncate text-body font-semibold text-foreground">{automation.name}</span>
          {next != null ? <span className="shrink-0 text-caption tabular-nums text-muted-foreground">{whenText(next, words.now, words.zone, words.language, t)}</span> : null}
        </span>
        <span className="flex min-w-0 items-center gap-xxs text-caption text-subtle-foreground">
          <span className="min-w-0 truncate">{scheduleText(automation.reads_as, words.language, t)} · {agent ?? t("automationScreen.detail.botOwn")}</span>
          {runs.length > 0 ? (
            <span aria-hidden="true" className="flex shrink-0 items-center">
              <span className="px-xxs">·</span>
              {[...runs].reverse().map((record, index) => <ToneMark key={index} tone={recordText(record, words.now, words.zone, words.language, t).tone} />)}
            </span>
          ) : null}
          {last !== undefined ? <span className="shrink-0">· {t("desk.glance.automationLast", { thread: last })}</span> : null}
        </span>
      </span>
    </RowButton>
  );
}
