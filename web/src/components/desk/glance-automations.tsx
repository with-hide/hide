import { EllipsisIcon, PlusIcon, RepeatIcon } from "lucide-react";
import { useRef, useState, type ReactNode } from "react";
import { deskAgentText } from "../../AutomationBotFields";
import { ToneMark, useWords, useWordsIn } from "../../automationMarks";
import { nextRunText, onceTaken, onceText, recordText, scheduleText, whenText } from "../../automationWords";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { Automation, DeskAutomationMention, DeskSection } from "../../snapshot";
import { AutomationRemoveDialog } from "../automation-remove-dialog";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { StatusMark } from "../status-mark";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Dialog, DialogContent } from "../ui/dialog";
import { RowOverlayButton } from "../ui/row-button";
import { Switch } from "../ui/switch";
import { CountedName, Folded, GlanceEmpty, GlanceGroup, GlanceMore } from "./glance-panel";
import type { ChipSize } from "../mission-chip";

// A bot's automations in its room (PRD bot-automation B5, B6; mission-168, Doop frames 8 and 17): the 자동화 tab draws one
// card per automation that writes to this bot under `자동화 N` and `＋ 새 자동화`, which opens the automation screen's own
// form in a dialog over the bot, 실행할 것 this bot; 개요 draws the next of them as the same card. A card says the
// automation's name (`도는 중` while a run goes), its switch, which pauses or turns it on again, its schedule and the agent
// its posts take (`봇 설정대로` while it follows the bot), its last run with the thread that run posted in, which a press
// opens in the 스레드 tab, its next time and `지금 실행`; its `⋯` and right-click edit it in a dialog over the bot or delete
// it after the automation screen's own confirm, and a press on the card opens its detail in the tab (mission-135
// bot-side-automation). A paused one is dimmed. A once automation reads as a booking, `예약` by its name and `한 번 ·
// <date time>` under it; one whose time was taken folds behind `› 끝남 n` at the foot, dimmed. The automations are the
// core's `automations` section.

/** The automations that write to bot `bot`, in the section's order. */
export function botAutomations(items: readonly Automation[] | undefined, bot: string): Automation[] {
  return (items ?? []).filter((automation) => automation.bot?.id === bot);
}

/** The automation 개요 names as the next to run: the soonest of those that will run on their own, none while none will. */
export function nextAutomation(automations: readonly Automation[]): Automation | null {
  let next: Automation | null = null;
  for (const automation of automations) {
    if (automation.paused || automation.next_run_at_unix_ms == null) continue;
    if (next === null || automation.next_run_at_unix_ms < next.next_run_at_unix_ms!) next = automation;
  }
  return next;
}

/** A once automation whose one time was taken and whose run is over: it folds behind `› 끝남 n`. */
function onceEnded(automation: Automation): boolean {
  return onceTaken(automation) && !automation.running;
}

/** What a card does: the automation screen's own actions. */
export type AutomationRowAction = "edit" | "run" | "pause" | "resume" | "remove";

/** What a card's presses reach: its detail, an action, and the thread a run posted in. */
export type AutomationPresses = {
  onOpen: (id: string) => void;
  /** An action, `remove` only after its confirm. */
  onAction: (id: string, action: AutomationRowAction) => void;
  onThread: (thread: number, bot: string) => void;
};

/**
 * The 자동화 tab (frame 8): `자동화 N` over what automations are for, `＋ 새 자동화`, then one card each, the ended once
 * automations behind `› 끝남 n`; with none, the line that says what one does.
 */
/** The new automation's form a `＋ 새 자동화` opens in a dialog over the bot, handed what closes it; null: a `+` with nothing behind it (a scene). */
export type NewAutomationForm = ((close: () => void) => ReactNode) | null;

/**
 * `＋ 새 자동화`, in the 자동화 tab and under an empty 다음 자동화 alike (mission-132 three-asks 3, mission-168): the form in a
 * dialog over the bot, its bot this one; the press that opens it, the button focus goes back to, and the dialog.
 */
function useNewAutomation(newForm: NewAutomationForm) {
  const [creating, setCreating] = useState(false);
  const add = useRef<HTMLButtonElement>(null);
  const dialog = newForm ? <AutomationDialog open={creating} onClose={() => setCreating(false)} returnFocusTo={() => add.current}>{creating ? newForm(() => setCreating(false)) : null}</AutomationDialog> : null;
  return { add, open: () => { if (newForm) setCreating(true); }, dialog };
}

export function AutomationsTab({ automations, desk, newForm, presses }: {
  automations: readonly Automation[];
  desk: DeskSection | null;
  newForm: NewAutomationForm;
  presses: AutomationPresses;
}) {
  const { t } = useInterfaceTranslation();
  const { add, open, dialog } = useNewAutomation(newForm);
  const label = automations.length > 0 ? t("desk.glance.automations", { count: automations.length }) : t("desk.glance.automationsNone");
  return (
    <section className="flex min-h-0 flex-1 flex-col gap-lg overflow-y-auto p-lg" aria-label={label} data-desk-automations-tab={automations.length}>
      <div className="flex min-w-0 items-start gap-md">
        <div className="flex min-w-0 flex-1 flex-col">
          <h2 className="truncate text-subhead font-semibold text-foreground">{automations.length > 0 ? <CountedName phrase={(options) => t("desk.glance.automations", options)} count={automations.length} /> : label}</h2>
          <p className="text-caption text-muted-foreground">{t("desk.glance.automationEmpty")}</p>
        </div>
        <Button variant="secondary" size="sm" className="shrink-0" ref={add} onClick={open} data-desk-glance-automation-new="true">
          <PlusIcon aria-hidden="true" />
          {t("desk.glance.automationAdd")}
        </Button>
      </div>
      <div className="flex min-w-0 flex-col gap-sm">
        <Folded rows={automations} ended={onceEnded} more={(count) => t("desk.glance.ended", { count })} data="automations">
          {(automation) => <AutomationCard key={automation.id} automation={automation} desk={desk} presses={presses} />}
        </Folded>
      </div>
      {dialog}
    </section>
  );
}

/**
 * 개요's `다음 자동화` (frame 17): the next automation to run as its card, with `자동화 n ›` to the 자동화 tab (`onAll`);
 * with none that will run on its own, what automations do and `＋ 새 자동화` (`onNew`).
 */
export function NextAutomationPart({ automations, desk, presses, onAll, newForm }: { automations: readonly Automation[]; desk: DeskSection | null; presses: AutomationPresses; onAll: () => void; newForm: NewAutomationForm }) {
  const { t } = useInterfaceTranslation();
  const { add, open, dialog } = useNewAutomation(newForm);
  const next = nextAutomation(automations);
  const title = t("desk.glance.nextAutomation");
  return (
    <GlanceGroup name={title} label={title} end={automations.length > 0 ? <GlanceMore label={t("desk.glance.automations", { count: automations.length })} onOpen={onAll} data-desk-glance-automations-all={automations.length} /> : null} data-desk-glance-part="automations">
      {next ? <AutomationCard automation={next} desk={desk} presses={presses} /> : (
        <div className="flex min-w-0 flex-col gap-xs" data-desk-glance-automations-empty="true">
          <GlanceEmpty>{t("desk.glance.automationEmpty")}</GlanceEmpty>
          <Button variant="text" size="inline" className="gap-sm self-start py-xs text-body font-normal text-subtle-foreground" ref={add} onClick={open} data-desk-glance-automation-new="true">
            <PlusIcon aria-hidden="true" className="size-(--size-icon)" />
            {t("desk.glance.automationAdd")}
          </Button>
        </div>
      )}
      {dialog}
    </GlanceGroup>
  );
}

/**
 * One automation as a card (frames 8, 17): the 자동화 tab draws one for each, 개요 the next to run. A press on the card
 * opens its detail; its switch, `지금 실행`, `⋯`, and the thread its last run posted in act alone.
 */
export function AutomationCard({ automation, desk, presses }: { automation: Automation; desk: DeskSection | null; presses: AutomationPresses }) {
  const words = useWords();
  const { t } = words;
  const [removing, setRemoving] = useState(false);
  const pick = automation.bot?.agent?.agent ? automation.bot.agent : null;
  const agent = pick && desk ? deskAgentText(desk.agents, pick.agent, pick.model) : null;
  const ended = onceEnded(automation);
  const taken = onceTaken(automation);
  // A once automation whose time is still ahead is a booking: `예약`, and its date under its name.
  const booked = automation.schedule.kind === "once" && !taken ? automation.schedule : null;
  const last = automation.records.find((record) => record.kind !== "missed") ?? null;
  const said = last ? recordText(last, words.now, words.zone, words.language, t) : null;
  const lastAt = last === null ? null : last.kind === "run" ? last.started_at_unix_ms : last.at_unix_ms;
  const thread = said?.thread !== undefined && !said.gone ? said.thread : null;
  const menuLabel = t("desk.glance.automationMenu", { name: automation.name });
  const items: MenuEntry<AutomationRowAction>[] = [
    { id: "edit", label: t("automationScreen.edit"), unavailable: null },
    { id: "remove", label: t("automationScreen.remove"), unavailable: null, separated: true, destructive: true },
  ];
  const select = (action: AutomationRowAction) => (action === "remove" ? setRemoving(true) : presses.onAction(automation.id, action));
  return (
    <>
      <EntryContextMenu asChild label={menuLabel} items={() => items} onSelect={select} data-desk-glance-automation-context={automation.id}>
        <div className={cn("relative flex min-w-0 flex-col gap-xs rounded-lg border border-border bg-card p-md hover:bg-accent", (automation.paused || ended) && "opacity-(--opacity-dimmed)")} data-desk-glance-automation={automation.id} data-desk-glance-automation-once={booked ? "booked" : ended ? "ended" : undefined}>
          <RowOverlayButton aria-label={automation.name} hover={false} className="rounded-lg" onClick={() => presses.onOpen(automation.id)} />
          <span className="pointer-events-none relative flex min-w-0 items-center gap-xs">
            <span className="min-w-0 truncate text-body font-semibold text-foreground">{automation.name}</span>
            {automation.running ? <span className="flex shrink-0 items-center gap-xxs text-caption text-status-working" data-desk-glance-automation-running="true"><StatusMark mark="going" />{t("automation.next.running")}</span> : null}
            {booked ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-automation-booked="true">{t("automationScreen.glance.booked")}</Badge> : null}
            <span className="min-w-0 flex-1" />
            {taken ? null : <Switch className="pointer-events-auto" checked={!automation.paused} aria-label={t(automation.paused ? "automationScreen.resume" : "automationScreen.pause")} onCheckedChange={(on) => presses.onAction(automation.id, on ? "resume" : "pause")} data-desk-glance-automation-switch={automation.paused ? "off" : "on"} />}
          </span>
          <span className="pointer-events-none relative min-w-0 truncate text-caption text-subtle-foreground">
            {booked ? `${scheduleText(booked, words.language, t)} · ${onceText(booked, words.language, t)}` : `${scheduleText(automation.reads_as, words.language, t)} · ${agent ?? t("automationScreen.detail.botOwn")}`}
          </span>
          {said && lastAt !== null ? (
            <span className="pointer-events-none relative flex min-w-0 items-center gap-xs text-caption text-subtle-foreground" data-desk-glance-automation-last="true">
              <span className="shrink-0 text-muted-foreground">{t("desk.glance.automationLastRun")}</span>
              <ToneMark tone={said.tone} />
              <span className="shrink-0 tabular-nums">{whenText(lastAt, words.now, words.zone, words.language, t)}</span>
              {thread !== null && automation.bot ? (
                <Button variant="text-link" size="inline" className="pointer-events-auto min-w-0 truncate" onClick={() => presses.onThread(thread, automation.bot!.id)} data-desk-glance-automation-thread={thread}>{said.text}</Button>
              ) : <span className="min-w-0 truncate">{said.text}</span>}
            </span>
          ) : null}
          <span className="pointer-events-none relative flex min-w-0 items-center gap-xs text-caption">
            <span className="shrink-0 text-muted-foreground">{t("desk.glance.automationNext")}</span>
            <span className="min-w-0 flex-1 truncate tabular-nums text-foreground" data-desk-glance-automation-next="true">{nextRunText(automation, words.now, words.zone, words.language, t)}</span>
            <Button variant="secondary" size="sm" className="pointer-events-auto shrink-0" disabled={automation.running} onClick={() => presses.onAction(automation.id, "run")} data-desk-glance-automation-run={automation.id}>{t("automationScreen.runNow")}</Button>
            <EntryDropdown
              label={menuLabel}
              items={items}
              onSelect={select}
              data-desk-glance-automation-menu={automation.id}
              trigger={<Button variant="ghost" size="icon" className="pointer-events-auto shrink-0 text-muted-foreground" aria-label={menuLabel} data-desk-glance-automation-more={automation.id}><EllipsisIcon /></Button>}
            />
          </span>
        </div>
      </EntryContextMenu>
      <AutomationRemoveDialog automation={automation} open={removing} onOpenChange={setRemoving} onConfirm={() => presses.onAction(automation.id, "remove")} />
    </>
  );
}

/** An automation as a reply's chip draws it, as the window's store or the phone's holds it. */
export type MentionedAutomation = Pick<Automation, "id" | "name" | "paused" | "next_run_at_unix_ms" | "reads_as">;

/**
 * The dialog over a bot's screen that holds the automation screen's own form (`AutomationForm` with `dialog`): `＋ 새
 * 자동화` in 개요 and `편집` pressed inside the room open it (mission-132 three-asks 3, mission-135 bot-side-automation).
 */
export function AutomationDialog({ open, onClose, returnFocusTo, children }: { open: boolean; onClose: () => void; returnFocusTo?: () => HTMLElement | null; children: ReactNode }) {
  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      {open ? (
        <DialogContent aria-describedby={undefined} className="w-(--size-dialog-wide)" returnFocusTo={returnFocusTo} data-desk-glance-automation-dialog="true">
          {children}
        </DialogContent>
      ) : null}
    </Dialog>
  );
}

/**
 * An automation a bot's reply names (`@automation(<id> <name>)`, PRD bot-automation B7): one chip of its name, schedule and
 * next time read in `zone`, pressed to open it (`onOpen`: at the bot's right in its room, on the automation screen elsewhere);
 * at the phone's size (`size="phone"`, operator 2026-12-07) its name alone, the schedule and next time in its label. One the
 * screen does not hold (`automation` null) is its name as the reply wrote it.
 */
export function AutomationMentionChip({ mention, automation, zone, size, onOpen }: { mention: DeskAutomationMention; automation: MentionedAutomation | null; zone: string | undefined; size?: ChipSize; onOpen?: (id: string) => void }) {
  const words = useWordsIn(zone);
  const { t } = words;
  if (!automation || !onOpen) return <span className="font-semibold text-foreground" data-desk-automation-mention={mention.id}>{mention.name}</span>;
  const next = automation.paused ? null : automation.next_run_at_unix_ms;
  const parts = [automation.name, scheduleText(automation.reads_as, words.language, t), next != null ? whenText(next, words.now, words.zone, words.language, t) : null].filter(Boolean);
  return (
    <Button
      variant="text"
      size="inline"
      aria-label={parts.join(" · ")}
      className="relative z-10 inline-flex max-w-full min-w-0 gap-xxs bg-secondary px-xs align-middle text-caption text-subtle-foreground hover:fill-hovered"
      onClick={(event) => {
        event.stopPropagation();
        onOpen(automation.id);
      }}
      data-desk-automation-chip={automation.id}
    >
      <RepeatIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="truncate font-semibold text-foreground">{automation.name}</span>
      {size === "phone" ? null : <span className="truncate">· {parts.slice(1).join(" · ")}</span>}
    </Button>
  );
}
