import { ChevronDownIcon, ChevronRightIcon, PlusIcon } from "lucide-react";
import { cn } from "../../lib/utils";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { AUTO_GROUPS, autoGroups, upcomingAutomations, type AutoFacts, type AutoGroup } from "../../autoCard";
import { useWordsIn } from "../../automationMarks";
import { scheduleText, whenText } from "../../automationWords";
import { useInterfaceTranslation } from "../../i18n/client";
import type { Automation, DeskAutomationMention } from "../../snapshot";
import { AutomationRemoveDialog } from "../automation-remove-dialog";
import { Button } from "../ui/button";
import { Dialog, DialogContent } from "../ui/dialog";
import { AutomationIcon } from "../automation-mark";
import { RowButton } from "../ui/row-button";
import { AutoCard, AutoRow, type AutoCardPresses, type AutoCardSize } from "./auto-card";
import { GLANCE_ROW, GlanceEmpty, GlanceGroup, GlanceMore, GlanceSlot } from "./glance-panel";
import type { ChipSize } from "../mission-chip";

// A bot's automations in its room (PRD bot-automation B5, B6; mission-168, Doop frames 8 and 17; round-3, mission-169 S1, S4,
// S16, S17; operator 2026-12-20, option A, Doop page `C0recfoH_I`): the 자동화 tab lists them as rows in four groups, 할 말
// 있음, 켜짐 (the soonest first), 꺼짐 (each with `켜기`) and 끝남 (folded), each row the automation's card folded, which a press
// opens in its place (`AutoRow`, `AutoCard`); with none, what the bot can be handed, three examples a press puts into the
// conversation's box. 개요's `다가오는 자동화` is the next three of them that will run on its own, as the same rows. The
// automations are the core's `automations` section; which group and mark each takes is `autoCard.ts`'s.

/** The automations that write to bot `bot`, in the section's order. */
export function botAutomations(items: readonly Automation[] | undefined, bot: string): Automation[] {
  return (items ?? []).filter((automation) => automation.bot?.id === bot);
}

/** How many 개요's 다가오는 자동화 lists. */
const UPCOMING = 3;

/** What a card does: the automation screen's own actions. */
export type AutomationRowAction = "edit" | "run" | "pause" | "resume" | "remove";

/** What a card's presses reach in the room. */
export type AutomationPresses = AutoCardPresses;

/** The new automation's form a `＋ 새 자동화` opens in a dialog over the bot, handed what closes it; null: a `+` with nothing behind it (a scene). */
export type NewAutomationForm = ((close: () => void) => ReactNode) | null;

/**
 * `＋ 새 자동화` under an empty 다음 자동화 (mission-132 three-asks 3, mission-168): the form in a dialog over the bot, its bot
 * this one; the press that opens it, the button focus goes back to, and the dialog.
 */
function useNewAutomation(newForm: NewAutomationForm) {
  const [creating, setCreating] = useState(false);
  const add = useRef<HTMLButtonElement>(null);
  const dialog = newForm ? <AutomationDialog open={creating} onClose={() => setCreating(false)} returnFocusTo={() => add.current}>{creating ? newForm(() => setCreating(false)) : null}</AutomationDialog> : null;
  return { add, open: () => { if (newForm) setCreating(true); }, dialog };
}

/** A card's presses with `삭제` asking first: the automation screen's own confirm, held here for the card it was pressed on. */
/** `삭제` asks first (`AutomationRemoveDialog`): its presses, whose remove opens the dialog, and the dialog to draw. */
export function useRemoveConfirm(automations: readonly Automation[], presses: AutomationPresses) {
  const [removing, setRemoving] = useState<string | null>(null);
  const automation = removing === null ? null : (automations.find((one) => one.id === removing) ?? null);
  const asked = useMemo<AutomationPresses>(() => ({ ...presses, onAction: (id, action) => (action === "remove" ? setRemoving(id) : presses.onAction(id, action)) }), [presses]);
  const dialog = automation ? <AutomationRemoveDialog automation={automation} open onOpenChange={(open) => (open ? undefined : setRemoving(null))} onConfirm={() => presses.onAction(automation.id, "remove")} /> : null;
  return { presses: asked, dialog };
}


/**
 * The 자동화 tab (S16 나, S17): its rows in their four groups, 끝남 folded behind `› 끝남 n`; a row opens into its card in
 * place, one at a time. With none, the empty tab's line and its examples (S4).
 */
export function AutomationsTab({ automations, bot, zone, presses, size = "desk", onThread }: { automations: readonly Automation[]; bot: string; zone: string | undefined; presses: AutomationPresses; size?: AutoCardSize; onThread?: (thread: number) => void }) {
  const { t } = useInterfaceTranslation();
  const confirm = useRemoveConfirm(automations, presses);
  const label = t("desk.roomPanel.tab.automations");
  if (automations.length === 0) {
    return (
      <section className="flex min-h-0 flex-1 flex-col overflow-y-auto p-lg" aria-label={label} data-desk-automations-tab={0}>
        <AutomationExamples bot={bot} onPick={presses.onCompose} />
      </section>
    );
  }
  return (
    <section className="flex min-h-0 flex-1 flex-col overflow-y-auto p-lg" aria-label={label} data-desk-automations-tab={automations.length}>
      <AutoGroupsList automations={automations} zone={zone} size={size} presses={confirm.presses} onThread={onThread} />
      {confirm.dialog}
    </section>
  );
}

const GROUP_WORDS = { say: "autoCard.group.say", on: "autoCard.group.on", off: "autoCard.group.off", ended: "autoCard.group.ended" } as const satisfies Record<AutoGroup, string>;

/** Rows that open into their card in place, one at a time: the row a press opened and the row it draws. */
function useOpenRows<A extends AutoFacts>(zone: string | undefined, size: AutoCardSize, presses: AutomationPresses, onThread?: (thread: number) => void) {
  const [open, setOpen] = useState<string | null>(null);
  return (automation: A) => (
    <div key={automation.id} className="flex min-w-0 flex-col gap-xs">
      <AutoRow automation={automation} zone={zone} size={size} open={open === automation.id} onToggle={() => setOpen((now) => (now === automation.id ? null : automation.id))} onThread={onThread} onTurnOn={() => presses.onAction(automation.id, "resume")} />
      {open === automation.id ? <AutoCard automation={automation} zone={zone} size={size} presses={presses} /> : null}
    </div>
  );
}

/**
 * The automations in their four groups (S16 나, S17; the phone's list too, frame `_SE5CABJbz`; operator 2026-12-20, option A):
 * 할 말 있음, 켜짐 the soonest first and 꺼짐, then 끝남 folded behind its count; a row opens into its card in place, one at a time,
 * but a row whose thread asks the operator opens that thread (`onThread`), where the question waits.
 */
export function AutoGroupsList<A extends AutoFacts>({ automations, zone, size = "desk", presses, onThread }: { automations: readonly A[]; zone: string | undefined; size?: AutoCardSize; presses: AutomationPresses; onThread?: (thread: number) => void }) {
  const { t } = useInterfaceTranslation();
  const [ended, setEnded] = useState(false);
  const groups = autoGroups(automations);
  const row = useOpenRows<A>(zone, size, presses, onThread);
  return (
    <div className="flex min-w-0 flex-col gap-lg" data-auto-groups={automations.length}>
      {AUTO_GROUPS.map((group) => {
        const rows = groups[group];
        if (rows.length === 0) return null;
        const name = t(GROUP_WORDS[group]);
        if (group === "ended") {
          const Chevron = ended ? ChevronDownIcon : ChevronRightIcon;
          return (
            <section key={group} className="flex min-w-0 flex-col" aria-label={name} data-auto-group={group}>
              <RowButton className={cn(GLANCE_ROW, "py-xxs text-muted-foreground", size === "phone" ? "min-h-(--size-touch-target) text-body" : "text-caption")} aria-expanded={ended} onClick={() => setEnded(!ended)} data-auto-group-more="ended">
                <GlanceSlot><Chevron aria-hidden="true" className="size-(--size-icon-sm)" /></GlanceSlot>
                {name} <span className="tabular-nums">{rows.length}</span>
              </RowButton>
              {ended ? rows.map(row) : null}
            </section>
          );
        }
        return <GlanceGroup key={group} name={name} label={name} count={rows.length} data-auto-group={group}>{rows.map(row)}</GlanceGroup>;
      })}
    </div>
  );
}

/** The examples an empty 자동화 tab offers (S4, 정한 것 5): a press puts its words into the conversation's box, never sends them. */
const EXAMPLES = [
  { words: "autoCard.example.daily", hint: "autoCard.example.dailyHint" },
  { words: "autoCard.example.watch", hint: "autoCard.example.watchHint" },
  { words: "autoCard.example.until", hint: "autoCard.example.untilHint" },
] as const;

export function AutomationExamples({ bot, onPick }: { bot: string; onPick: (text: string) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 flex-col gap-sm" data-auto-examples="true">
      <div className="flex min-w-0 flex-col gap-xxs">
        <h2 className="text-subhead font-semibold text-foreground break-keep">{t("autoCard.empty.title", { bot })}</h2>
        <p className="text-caption text-muted-foreground break-keep">{t("autoCard.empty.body")}</p>
      </div>
      {EXAMPLES.map((example) => (
        <RowButton key={example.words} className="min-h-(--size-touch-target) flex-col items-start gap-xxs rounded-lg border border-border px-md py-sm" onClick={() => onPick(t(example.words))} data-auto-example={example.words}>
          <span className="min-w-0 text-body text-foreground break-keep">{t(example.words)}</span>
          <span className="min-w-0 text-caption text-muted-foreground">{t(example.hint)}</span>
        </RowButton>
      ))}
    </div>
  );
}

/**
 * 개요's `다가오는 자동화` (frame 17, S17; operator 2026-12-20, option A): the next three that will run on their own as the
 * 자동화 tab's rows, the soonest first, each opening into its card in place, with `자동화 n ›` to the tab (`onAll`); with none
 * that will run on its own, what automations do and `＋ 새 자동화` (`newForm`).
 */
export function NextAutomationPart({ automations, zone, presses, onAll, newForm }: { automations: readonly Automation[]; zone: string | undefined; presses: AutomationPresses; onAll: () => void; newForm: NewAutomationForm }) {
  const { t } = useInterfaceTranslation();
  const { add, open, dialog } = useNewAutomation(newForm);
  const confirm = useRemoveConfirm(automations, presses);
  const upcoming = upcomingAutomations(automations, UPCOMING);
  const row = useOpenRows<Automation>(zone, "desk", confirm.presses);
  const title = t("desk.glance.nextAutomation");
  return (
    <GlanceGroup name={title} label={title} end={automations.length > 0 ? <GlanceMore label={t("desk.glance.automations", { count: automations.length })} onOpen={onAll} data-desk-glance-automations-all={automations.length} /> : null} data-desk-glance-part="automations">
      {upcoming.length > 0 ? <div className="flex min-w-0 flex-col" data-desk-glance-upcoming={upcoming.length}>{upcoming.map(row)}</div> : (
        <div className="flex min-w-0 flex-col gap-xs" data-desk-glance-automations-empty="true">
          <GlanceEmpty>{t("desk.glance.automationEmpty")}</GlanceEmpty>
          <Button variant="text" size="inline" className="gap-sm self-start py-xs text-body font-normal text-subtle-foreground" ref={add} onClick={open} data-desk-glance-automation-new="true">
            <PlusIcon aria-hidden="true" className="size-(--size-icon)" />
            {t("desk.glance.automationAdd")}
          </Button>
        </div>
      )}
      {dialog}
      {confirm.dialog}
    </GlanceGroup>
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
      <AutomationIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="truncate font-semibold text-foreground">{automation.name}</span>
      {size === "phone" ? null : <span className="truncate">· {parts.slice(1).join(" · ")}</span>}
    </Button>
  );
}
