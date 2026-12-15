import { EllipsisIcon, PlusIcon, RepeatIcon } from "lucide-react";
import { useRef, useState, type ReactNode } from "react";
import { deskAgentText } from "../../AutomationBotFields";
import { ToneMark, useWords, useWordsIn } from "../../automationMarks";
import { onceTaken, onceText, recordText, scheduleText, whenText } from "../../automationWords";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { Automation, DeskAutomationMention, DeskSection } from "../../snapshot";
import { AutomationRemoveDialog } from "../automation-remove-dialog";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Dialog, DialogContent } from "../ui/dialog";
import { RowOverlayButton } from "../ui/row-button";
import { CountedName, Folded, GLANCE_ROW, GlanceEmpty, GlanceSlot, PartHead } from "./glance-panel";
import type { ChipSize } from "../mission-chip";

// A bot's 개요 automations (PRD bot-automation B5, B6, Doop ③; mission-134
// decision 3): drawn whether the bot has any or not, `자동화 N` with
// `＋ 새 자동화`, which opens the automation screen's own form in a dialog
// over the bot, 실행할 것 this bot, and one quiet line while there is none
// (mission-132 three-asks 3). Each row is an automation that writes to
// this bot, its name and next time over its schedule, the agent its posts
// take (`봇 설정대로` while it follows the bot), its newest marks and its
// last thread; its press opens its detail at the room's right, and its `⋯`
// edits it in a dialog over the bot, runs it now, pauses or resumes it, or
// deletes it after the automation screen's own confirm (mission-135
// bot-side-automation). The part's name carries the automation
// icon once and no row repeats it (operator 2026-12-06, Doop `YGr_N3Z_iL` A).
// A once automation reads as a booking, `예약` by its name, its time in the
// name's ink and `한 번 · <date time>` under it; one whose time was taken
// folds behind `› 끝남 n` at the part's foot as an ended mission does, dimmed
// with its result's mark, when it ran and its thread (Doop `tpdLtpGW1w`).
// The automations are the core's `automations` section.

/** How many of the newest results a row draws as marks. */
const MARKS = 5;

/** The automations that write to bot `bot`, in the section's order. */
export function botAutomations(items: readonly Automation[] | undefined, bot: string): Automation[] {
  return (items ?? []).filter((automation) => automation.bot?.id === bot);
}

/** A once automation whose one time was taken and whose run is over: it folds behind `› 끝남 n`. */
function onceEnded(automation: Automation): boolean {
  return onceTaken(automation) && !automation.running;
}

/** What a row's `⋯` does: the automation screen's own actions. */
export type AutomationRowAction = "edit" | "run" | "pause" | "resume" | "remove";

export function GlanceAutomations({ automations, desk, onOpen, newForm, onAction }: {
  automations: readonly Automation[];
  desk: DeskSection | null;
  onOpen: (id: string) => void;
  /** The new automation's form the `+` opens in a dialog, handed what closes it; null draws the `+` with nothing behind it (a scene). */
  newForm: ((close: () => void) => ReactNode) | null;
  /** A pick in a row's `⋯`; `remove` only after its confirm. */
  onAction: (id: string, action: AutomationRowAction) => void;
}) {
  const { t } = useInterfaceTranslation();
  const label = automations.length > 0 ? t("desk.glance.automations", { count: automations.length }) : t("desk.glance.automationsNone");
  const [creating, setCreating] = useState(false);
  const add = useRef<HTMLButtonElement>(null);
  return (
    <section className="flex min-w-0 flex-col" aria-label={label} data-desk-glance-part="automations">
      <PartHead
        icon={<RepeatIcon />}
        label={automations.length > 0 ? <CountedName phrase={(options) => t("desk.glance.automations", options)} count={automations.length} /> : label}
        end={(
          <Button variant="text" size="inline" className="gap-xxs text-caption font-normal text-subtle-foreground" aria-label={t("desk.glance.automationNew")} onClick={() => newForm && setCreating(true)} ref={add} data-desk-glance-automation-new="true">
            <PlusIcon aria-hidden="true" className="size-(--size-icon-sm)" />
            {t("desk.glance.automationAdd")}
          </Button>
        )}
      />
      {automations.length === 0 ? <GlanceEmpty data-desk-glance-automations-empty="true">{t("desk.glance.automationEmpty")}</GlanceEmpty> : null}
      <Folded rows={automations} ended={onceEnded} more={(count) => t("desk.glance.ended", { count })} data="automations">
        {(automation) => <AutomationRow key={automation.id} automation={automation} desk={desk} onOpen={onOpen} onAction={onAction} />}
      </Folded>
      {newForm ? <AutomationDialog open={creating} onClose={() => setCreating(false)} returnFocusTo={() => add.current}>{creating ? newForm(() => setCreating(false)) : null}</AutomationDialog> : null}
    </section>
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

function AutomationRow({ automation, desk, onOpen, onAction }: { automation: Automation; desk: DeskSection | null; onOpen: (id: string) => void; onAction: (id: string, action: AutomationRowAction) => void }) {
  const words = useWords();
  const { t } = words;
  const [removing, setRemoving] = useState(false);
  const [menu, setMenu] = useState(false);
  const pick = automation.bot?.agent?.agent ? automation.bot.agent : null;
  const agent = pick && desk ? deskAgentText(desk.agents, pick.agent, pick.model) : null;
  const runs = automation.records.filter((record) => record.kind !== "missed").slice(0, MARKS);
  // The newest run's thread, `마지막 #57`, which the row's press does not open: the automation does.
  const last = automation.records.flatMap((record) => (record.kind === "run" && record.thread ? [record.thread.number] : []))[0];
  const next = automation.paused ? null : automation.next_run_at_unix_ms;
  const ended = onceEnded(automation);
  // A once automation whose time is still ahead is a booking: `예약`, its time in the name's ink, and its date under it;
  // one whose run is going now is neither booked nor ended.
  const booked = automation.schedule.kind === "once" && !onceTaken(automation) ? automation.schedule : null;
  // An ended one says when its run started and the thread it posted in.
  const ran = ended ? automation.records.find((record) => record.kind === "run") ?? null : null;
  const newest = ended ? automation.records[0] ?? null : null;
  const items: MenuEntry<AutomationRowAction>[] = [
    { id: "edit", label: t("automationScreen.edit"), unavailable: null },
    { id: "run", label: t("automationScreen.runNow"), unavailable: automation.running ? t("automationScreen.runGoing") : null },
    // A once automation whose time was taken has none left to pause for, as on its detail (S-3).
    ...(onceTaken(automation) ? [] : [automation.paused ? { id: "resume" as const, label: t("automationScreen.resume"), unavailable: null } : { id: "pause" as const, label: t("automationScreen.pause"), unavailable: null }]),
    { id: "remove", label: t("automationScreen.remove"), unavailable: null, separated: true, destructive: true },
  ];
  const time = ran && ran.kind === "run" ? ran.started_at_unix_ms : next;
  const menuLabel = t("desk.glance.automationMenu", { name: automation.name });
  const select = (action: AutomationRowAction) => (action === "remove" ? setRemoving(true) : onAction(automation.id, action));
  // A right-click on the row opens the `⋯`'s menu at the pointer.
  return (
    <>
      <EntryContextMenu asChild label={menuLabel} items={() => items} onSelect={select} data-desk-glance-automation-context={automation.id}>
        <div className={cn("group/automation relative flex min-w-0 items-start rounded-xs py-xs hover:bg-accent", GLANCE_ROW, (automation.paused || ended) && "opacity-(--opacity-dimmed)")} data-desk-glance-automation={automation.id} data-desk-glance-automation-once={booked ? "booked" : ended ? "ended" : undefined}>
          <RowOverlayButton aria-label={automation.name} hover={false} onClick={() => onOpen(automation.id)} />
          <GlanceSlot className="pointer-events-none relative h-(--size-sidebar-line)">{newest ? <ToneMark tone={recordText(newest, words.now, words.zone, words.language, t).tone} /> : null}</GlanceSlot>
          <span className="pointer-events-none relative flex min-w-0 flex-1 flex-col">
            <span className="flex min-w-0 items-center gap-xs">
              <span className="min-w-0 truncate text-body font-semibold text-foreground">{automation.name}</span>
              {booked ? <Badge variant="outline" className="shrink-0 text-micro font-normal text-muted-foreground" data-desk-glance-automation-booked="true">{t("automationScreen.glance.booked")}</Badge> : null}
              <span className="min-w-0 flex-1" />
              {time != null ? <span className={cn("shrink-0 text-caption tabular-nums", booked ? "text-foreground" : "text-muted-foreground", menu ? "hidden" : "group-hover/automation:hidden group-focus-within/automation:hidden hoverless:hidden")}>{whenText(time, words.now, words.zone, words.language, t)}</span> : null}
              <span className={cn("pointer-events-auto shrink-0 items-center", menu ? "flex" : "hidden group-hover/automation:flex group-focus-within/automation:flex hoverless:flex")}>
                <EntryDropdown
                  label={menuLabel}
                  items={items}
                  onOpenChange={setMenu}
                  onSelect={select}
                  data-desk-glance-automation-menu={automation.id}
                  trigger={<Button variant="row-action" size="icon-xs" aria-label={menuLabel} data-desk-glance-automation-more={automation.id}><EllipsisIcon /></Button>}
                />
              </span>
            </span>
            <span className="flex min-w-0 items-center gap-xxs text-caption text-subtle-foreground">
              {booked ? (
                <span className="min-w-0 truncate">{scheduleText(booked, words.language, t)} · {onceText(booked, words.language, t)}</span>
              ) : ended ? (
                <span className="min-w-0 truncate">{scheduleText(automation.schedule, words.language, t)}{last !== undefined ? ` · #${last}` : ""}</span>
              ) : (
                <>
                  <span className="min-w-0 truncate">{scheduleText(automation.reads_as, words.language, t)} · {agent ?? t("automationScreen.detail.botOwn")}</span>
                  {runs.length > 0 ? (
                    <span aria-hidden="true" className="flex shrink-0 items-center">
                      <span className="px-xxs">·</span>
                      {[...runs].reverse().map((record, index) => <ToneMark key={index} tone={recordText(record, words.now, words.zone, words.language, t).tone} />)}
                    </span>
                  ) : null}
                  {last !== undefined ? <span className="shrink-0">· {t("desk.glance.automationLast", { thread: last })}</span> : null}
                </>
              )}
            </span>
          </span>
        </div>
      </EntryContextMenu>
      <AutomationRemoveDialog automation={automation} open={removing} onOpenChange={setRemoving} onConfirm={() => onAction(automation.id, "remove")} />
    </>
  );
}
