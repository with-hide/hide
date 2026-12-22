import { ChevronDownIcon, ChevronRightIcon, ClockIcon, EllipsisIcon, RotateCwIcon, XIcon } from "lucide-react";
import { createContext, useContext, useMemo, useState, type ComponentProps, type ReactNode } from "react";
import { autoKind, autoMark, autoNotify, autoState, endText, lastText, notifyText, NOTIFY_HINTS, NOTIFY_NAMES, NOTIFY_VALUES, bottomAskHead, rowLine, rowNext, rowOften, rowWhen, WHEN_PICKS, whenLine, type AutoFacts, type BottomAsk, type AutoKind, type AutoMark, type ReplyCard, type Words } from "../../autoCard";
import type { AnsweredHere } from "../../answeredHere";
import type { DraftRegistration, DraftValues } from "../../automationDraft";
import { onceText, scheduleText, whenText } from "../../automationWords";
import { useWordsIn } from "../../automationMarks";
import { useInterfaceTranslation } from "../../i18n/client";
import { composingKey } from "../../keys";
import { cn } from "../../lib/utils";
import { FoldedWords } from "../conversation/folded-words";
import type { AutomationDraftCard, AutomationMethod, AutomationNotify, AutomationSchedule, AutomationUntil } from "../../snapshot";
import { useAwayAsks } from "../open-asks";
import { DeskUserMessage } from "./desk-chat";
import { EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { Input } from "../ui/input";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "../ui/toggle-group";
import { Switch } from "../ui/switch";

// The automation card (round-3 카드, Doop part AutoCard; scenarios S1-S3, 정한 것 1, 3, 12; decisions 25, 26): one part that stands
// under the bot's reply that made or changed it, and opens from its row in the 자동화 tab and in 개요's 다가오는 자동화.
// Its lines from the start are 언제, 할 일 (the operator's words, two lines with `더 보기` past them; `고치기` opens the edit
// window), 확인 (`자세히` opens how it checks and when a run counts as 못 봄), 알림 (three values) and 언제까지 (끌 때까지 · 날짜까지 ·
// 조건이면, the last two written in the line itself); a registered card has its switch, `마지막 확인`, `지금 한 번 해보기` and `⋯`. A menu's pick changes the card where it
// stands through the automation's edit call; a change said in words gives a new card under the bot's answer, the older one
// folded to `바뀜 · 새 카드 아래`.

/** What a card's presses reach. */
export type AutoCardPresses = {
  /** The automation screen's own actions: `remove` asks for the confirm, which the caller holds; `edit` the form over the bot. */
  onAction: (id: string, action: "run" | "pause" | "resume" | "remove" | "edit") => void;
  /** A pick in its 알림 or 끝 menu: the automation's edit call with that field alone; none where the screen cannot change it (the phone before its call), which draws no menu. */
  onChange: ((id: string, change: AutoChange) => void) | null;
  /** Whether `⋯` offers 편집 and 삭제, the automation screen's own form and confirm; the phone has neither. */
  edits?: boolean;
  /** `고치기` on a registered card: the edit window `⋯ 편집` opens, its task field focused (decision 26); null where the screen has no form (the phone), whose `고치기` puts the change into the conversation's box. */
  onEditTask: ((id: string) => void) | null;
  /** Words put into the bot's conversation box, not sent: `직접`, the phone's `고치기`. */
  onCompose: (text: string) => void;
};

/** A card at the phone's size takes presses a touch target tall (DESIGN_GUIDE); its root says so to every press inside. */
const Touch = createContext(false);
const TOUCH = "h-auto min-h-(--size-touch-target)";
function useTouch(): string | undefined {
  return useContext(Touch) ? TOUCH : undefined;
}

/** What a card's menus change: its notify, or its end (`null` runs it until turned off). */
export type AutoChange = { notify: AutomationNotify } | { until: AutomationUntil | null };

export type AutoCardSize = "desk" | "phone";

/** ↻ for one that repeats or waits, ◷ for a once time (정한 것 16). */
export function AutoKindIcon({ kind, className }: { kind: AutoKind; className?: string }) {
  const Icon = kind === "clock" ? ClockIcon : RotateCwIcon;
  return <Icon aria-hidden="true" data-auto-kind={kind} className={cn("size-(--size-icon-sm) shrink-0", className)} />;
}

/**
 * One automation as its card: whole (`look="full"`) or, under
 * an older reply whose card a newer one took the place of (`changed`, 정한 것 3), its head with `바뀜 · 새 카드 아래` and its one
 * line, dimmed.
 */
export function AutoCard({ automation, zone, look = "full", size = "desk", presses }: { automation: AutoFacts; zone: string | undefined; look?: "full" | "changed"; size?: AutoCardSize; presses: AutoCardPresses }) {
  const words = useWordsIn(zone);
  const { t } = words;
  const touch = size === "phone" ? TOUCH : undefined;
  const state = autoState(automation);
  const name = automation.name;
  const menuLabel = t("autoCard.menu", { name });
  const items: MenuEntry<"edit" | "remove">[] = [
    { id: "edit", label: t("automationScreen.edit"), unavailable: null },
    { id: "remove", label: t("automationScreen.remove"), unavailable: null, separated: true, destructive: true },
  ];
  if (look === "changed") {
    return (
      <section className={cn(cardFrame(size), "opacity-(--opacity-dimmed)")} aria-label={name} data-auto-card={automation.id} data-auto-card-state={state} data-auto-card-look={look}>
        <span className="flex min-w-0 items-center gap-sm">
          <AutoKindIcon kind={autoKind(automation)} className="text-subtle-foreground" />
          <span className="min-w-0 truncate text-title font-semibold text-foreground">{name}</span>
          <span className="min-w-0 flex-1" />
          <span className="shrink-0 text-caption text-muted-foreground" data-auto-card-changed="true">{t("autoCard.changed")}</span>
        </span>
        <span className="mt-xxs min-w-0 text-body text-subtle-foreground" data-auto-card-sum="true">{whenLine(automation, words)}</span>
      </section>
    );
  }
  const head = (
    <span className="flex min-w-0 items-center gap-sm">
      <AutoKindIcon kind={autoKind(automation)} className="text-subtle-foreground" />
      <span className={cn("min-w-0 truncate text-title font-semibold text-foreground", state === "off" && "opacity-(--opacity-dimmed)")}>{name}</span>
      <span className="min-w-0 flex-1" />
      {state === "ended" ? <span className="shrink-0 text-caption text-muted-foreground" data-auto-card-ended="true">{t("autoCard.ended")}</span> : (
        <Switch checked={state === "made"} aria-label={t(state === "made" ? "autoCard.switchOff" : "autoCard.switchOn", { name })} onCheckedChange={(on) => presses.onAction(automation.id, on ? "resume" : "pause")} data-auto-card-switch={state === "made" ? "on" : "off"} />
      )}
    </span>
  );
  return (
    <Touch.Provider value={size === "phone"}>
    <section className={cardFrame(size)} aria-label={name} data-auto-card={automation.id} data-auto-card-state={state} data-auto-card-look={look}>
      {head}
      <AutoLines
        size={size}
        dimmed={state !== "made"}
        when={<span data-auto-card-when="true">{whenLine(automation, words)}</span>}
        task={automation.task ?? null}
        method={automation.method ?? null}
        notify={autoNotify(automation)}
        end={endText(automation, t, words.language)}
        until={automation.until ?? null}
        words={words}
        onTask={state === "ended" ? null : presses.onEditTask ? () => presses.onEditTask!(automation.id) : () => presses.onCompose(t("autoCard.prompt.task", { name, task: automation.task ?? "" }))}
        onNotify={state === "ended" || !presses.onChange ? null : (notify) => presses.onChange!(automation.id, { notify })}
        onUntil={state === "ended" || !presses.onChange ? null : (until) => presses.onChange!(automation.id, { until })}
      />
      <p className="mt-sm min-w-0 text-caption text-muted-foreground" data-auto-card-last="true">
        <span className="mr-xs">{t("autoCard.lastLabel")}</span>
        {lastText(automation, words)}
      </p>
      {/* 지금 한 번 해보기 on a card that runs; 편집 and 삭제 stay on a stopped or ended one too. */}
      {state === "made" || presses.edits !== false ? (
        <span className="mt-md flex min-w-0 items-center gap-sm">
          {state === "made" ? <Button variant="secondary" size="sm" className={touch} disabled={automation.running} onClick={() => presses.onAction(automation.id, "run")} data-auto-card-try={automation.id}>{t("autoCard.tryNow")}</Button> : null}
          <span className="min-w-0 flex-1" />
          {presses.edits === false ? null : <EntryDropdown
            label={menuLabel}
            items={items}
            onSelect={(action) => presses.onAction(automation.id, action)}
            trigger={<Button variant="ghost" size="icon-sm" className={cn("shrink-0 text-subtle-foreground", size === "phone" && "size-(--size-touch-target)")} aria-label={menuLabel} data-auto-card-more={automation.id}><EllipsisIcon /></Button>}
          />}
        </span>
      ) : null}
    </section>
    </Touch.Provider>
  );
}

/** The card's frame: unfilled, its edge and radius, as wide as a turn's card on the desktop and the screen's width on the phone. */
export function cardFrame(size: AutoCardSize): string {
  return cn("flex min-w-0 flex-col rounded-lg border border-border bg-background break-keep", size === "phone" ? "w-full p-md" : "w-full max-w-(--size-turn-card) px-lg py-md");
}

/**
 * The card's five lines, a draft's and a registered card's alike: the label column, the value, and its action at the right.
 * `when` is the 언제 line's value (a draft's picks, a card's words); an action handed null is not drawn.
 */
export function AutoLines({ size, dimmed, when, whenGap = false, task, method, notify, end, until, words, onTask, onNotify, onUntil }: {
  size: AutoCardSize;
  dimmed: boolean;
  when: ReactNode;
  /** 언제 is the blank still to fill: its line alone on the warning fill. */
  whenGap?: boolean;
  task: string | null;
  method: AutomationMethod | null;
  notify: AutomationNotify;
  end: string;
  until: AutomationUntil | null;
  words: Words;
  onTask: (() => void) | null;
  onNotify: ((notify: AutomationNotify) => void) | null;
  onUntil: ((until: AutomationUntil | null) => void) | null;
}) {
  const { t } = words;
  const [open, setOpen] = useState(false);
  /** Which end the 언제까지 line is asking for in place: a last day or a condition. */
  const [ending, setEnding] = useState<"date" | "done" | null>(null);
  const steps = method?.steps ?? [];
  return (
    <div className={cn("mt-sm grid min-w-0 grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-sm gap-y-xs text-body", size === "phone" && "gap-x-xs", dimmed && "opacity-(--opacity-dimmed)")} data-auto-card-lines="true">
      <Label>{t("autoCard.field.when")}</Label>
      <div className={cn("col-span-2 flex min-w-0 flex-wrap items-center gap-xs", whenGap && "rounded-md bg-warning/10 px-xs py-xxs")} data-auto-card-gap={whenGap ? "when" : undefined}>{when}</div>
      <Label>{t("autoCard.field.todo")}</Label>
      {/* The operator's words in one or two sentences (decision 26); a longer one shows two lines with `더 보기`. */}
      <div className="min-w-0 text-foreground" data-auto-card-task="true"><FoldedWords lines={TASK_LINES} size="caption">{task}</FoldedWords></div>
      {onTask ? <LineAction onClick={onTask} data-auto-card-edit-task="true">{t("autoCard.editTask")}</LineAction> : <span />}
      {/* A call checks nothing, and an older Mac names no way: no 확인 line then. */}
      {method ? (
        <>
          <Label>{t("autoCard.field.check")}</Label>
          <div className="flex min-w-0 flex-col gap-xs">
            <span className="min-w-0 text-foreground" data-auto-card-check="true">{method.line}</span>
            {open ? (
              <div className="flex min-w-0 flex-col gap-xxs rounded-md bg-card px-sm py-xs text-caption text-subtle-foreground" data-auto-card-steps="true">
                <span className="font-semibold text-foreground">{t("autoCard.method")}</span>
                <ol className="flex min-w-0 list-decimal flex-col gap-xxs pl-lg">
                  {steps.map((step, index) => <li key={index} className="min-w-0 whitespace-pre-wrap">{step}</li>)}
                </ol>
                {method?.miss ? <span className="min-w-0" data-auto-card-miss="true"><span className="font-semibold text-foreground">{t("autoCard.miss")}</span> · {method.miss}</span> : null}
              </div>
            ) : null}
          </div>
          {steps.length > 0 || method.miss ? <LineAction aria-expanded={open} onClick={() => setOpen((now) => !now)} data-auto-card-detail={open ? "open" : "closed"}>{t(open ? "autoCard.detailFold" : "autoCard.detail")}</LineAction> : <span />}
        </>
      ) : null}
      <Label>{t("autoCard.field.notify")}</Label>
      <span className="min-w-0 text-foreground" data-auto-card-notify={notify}>{notifyText(notify, t)}</span>
      {onNotify ? <NotifyMenu notify={notify} words={words} onPick={onNotify} /> : <span />}
      <Label>{t("autoCard.field.end")}</Label>
      {ending && onUntil ? (
        ending === "date"
          ? <EndDay until={until} words={words} onSave={(day) => { onUntil({ date: day }); setEnding(null); }} onClose={() => setEnding(null)} />
          : <EndCondition until={until} words={words} onSave={(done) => { onUntil({ done }); setEnding(null); }} onClose={() => setEnding(null)} />
      ) : <span className="min-w-0 text-foreground" data-auto-card-end="true">{end}</span>}
      {onUntil ? <EndMenu until={until} words={words} onPick={(next) => { setEnding(null); onUntil(next); }} onDate={() => setEnding("date")} onDone={() => setEnding("done")} /> : <span />}
    </div>
  );
}

function Label({ children }: { children: ReactNode }) {
  return <span className="whitespace-nowrap text-muted-foreground">{children}</span>;
}

/** A line's action at its right: words in the caption size, as a row's own word action is. */
function LineAction({ children, className, ...props }: ComponentProps<typeof Button>) {
  return <Button variant="text" size="inline" className={cn("shrink-0 gap-xxs justify-self-end text-caption font-medium text-subtle-foreground", useTouch(), className)} {...props}>{children}</Button>;
}

/** `바꾸기 ▾` on 알림 (S3 1): the three values only, the one it has checked, each with what it does. */
function NotifyMenu({ notify, words, onPick }: { notify: AutomationNotify; words: Words; onPick: (notify: AutomationNotify) => void }) {
  const touch = useTouch();
  const { t } = words;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <LineAction data-auto-card-notify-menu="true">{t("autoCard.change")}<ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /></LineAction>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" data-auto-card-notify-items="true">
        <DropdownMenuRadioGroup value={notify} onValueChange={(value) => onPick(value as AutomationNotify)}>
          {NOTIFY_VALUES.map((value) => (
            <DropdownMenuRadioItem key={value} value={value} indicator="check" className={touch} data-auto-card-notify-item={value}>
              <span className="shrink-0">{t(NOTIFY_NAMES[value])}</span>
              <span className="min-w-0 truncate text-caption text-muted-foreground">{t(NOTIFY_HINTS[value])}</span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * `바꾸기 ▾` on 언제까지 (S3 2, decision 25): 끌 때까지, 날짜까지…, which asks for the last day in the line itself (`onDate`), and
 * 조건이면…, which asks for the condition there the same way (`onDone`; operator 2026-12-20), each showing the one it has.
 */
function EndMenu({ until, words, onPick, onDate, onDone }: { until: AutomationUntil | null; words: Words; onPick: (until: AutomationUntil | null) => void; onDate: () => void; onDone: () => void }) {
  const touch = useTouch();
  const { t } = words;
  const value = until === null ? "keep" : "date" in until ? "date" : "done";
  const pick = (next: string) => (next === "keep" ? onPick(null) : next === "date" ? onDate() : onDone());
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <LineAction data-auto-card-end-menu="true">{t("autoCard.change")}<ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /></LineAction>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" data-auto-card-end-items="true">
        <DropdownMenuRadioGroup value={value} onValueChange={pick}>
          <DropdownMenuRadioItem value="keep" indicator="check" className={touch} data-auto-card-end-item="keep">
            <span className="shrink-0">{t("autoCard.endMenu.keep")}</span>
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="date" indicator="check" className={touch} data-auto-card-end-item="date">
            <span className="shrink-0">{t("autoCard.endMenu.date")}</span>
            {until && "date" in until ? <span className="min-w-0 truncate text-caption text-muted-foreground">{until.date.slice(5)}</span> : null}
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="done" indicator="check" className={touch} data-auto-card-end-item="done">
            <span className="shrink-0">{t("autoCard.endMenu.done")}</span>
            <span className="min-w-0 truncate text-caption text-muted-foreground">{until && "done" in until ? until.done : t("autoCard.endMenu.doneHint")}</span>
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** The last day `날짜까지…` asks for, in the 끝 line: a day and `저장`, which sets it; Escape or another pick leaves it. */
function EndDay({ until, words, onSave, onClose }: { until: AutomationUntil | null; words: Words; onSave: (day: string) => void; onClose: () => void }) {
  const touch = useTouch();
  const { t } = words;
  const [day, setDay] = useState(until && "date" in until ? until.date : "");
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-xs" data-auto-card-end-date="true">
      <Input type="date" className={cn("w-auto", touch)} value={day} autoFocus aria-label={t("autoCard.endDate")} onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }} onChange={(event) => setDay(event.target.value)} data-auto-card-end-day="true" />
      <Button variant="secondary" size="sm" className={touch} disabled={day === ""} onClick={() => onSave(day)} data-auto-card-end-save="true">{t("autoCard.endSave")}</Button>
    </span>
  );
}

/** The core's cap on a condition's words (`UNTIL_CAP` in `hide-core/src/automations.rs`). */
const CONDITION_CAP = 200;

/**
 * The condition `조건이면…` asks for, in the 언제까지 line as the last day is (operator 2026-12-20): its words and `저장`, which
 * sets it through the automation's edit call with no turn of the bot; Enter saves once the input method has finished, Escape or
 * another pick leaves it. Each run's bot reads it and reports done when it holds.
 */
function EndCondition({ until, words, onSave, onClose }: { until: AutomationUntil | null; words: Words; onSave: (condition: string) => void; onClose: () => void }) {
  const touch = useTouch();
  const { t } = words;
  const [condition, setCondition] = useState(until && "done" in until ? until.done : "");
  const said = condition.trim();
  return (
    <span className="flex min-w-0 flex-col gap-xxs" data-auto-card-end-condition="true">
      <span className="flex min-w-0 items-center gap-xs">
        <Input
          className={cn("min-w-0 flex-1", touch)}
          value={condition}
          autoFocus
          maxLength={CONDITION_CAP}
          placeholder={t("autoCard.endDonePlaceholder")}
          aria-label={t("autoCard.endDone")}
          onKeyDown={(event) => {
            if (event.key === "Escape") { event.stopPropagation(); onClose(); }
            else if (event.key === "Enter" && !composingKey(event) && said !== "") { event.preventDefault(); onSave(said); }
          }}
          onChange={(event) => setCondition(event.target.value)}
          data-auto-card-end-words="true"
        />
        <Button variant="secondary" size="sm" className={touch} disabled={said === ""} onClick={() => onSave(said)} data-auto-card-end-save="true">{t("autoCard.endSave")}</Button>
      </span>
      <span className="min-w-0 text-caption text-muted-foreground">{t("autoCard.endMenu.doneHint")}</span>
    </span>
  );
}

/** The 할 일 line folds past two lines to two (decision 26). */
const TASK_LINES = { past: 2, shown: 2 } as const;

const ROW_DOT: Record<AutoMark, string> = {
  ask: "bg-warning",
  read: "bg-success",
  rest: "border border-muted-foreground",
  off: "border border-border",
  end: "border border-border",
};

/** A row's dot (정한 것 33): the operator's turn, a found last run, at rest, off, ended. */
export function AutoDot({ mark }: { mark: AutoMark }) {
  return <span aria-hidden="true" className={cn("size-(--size-rail-dot) shrink-0 rounded-full", ROW_DOT[mark])} data-auto-mark={mark} />;
}

/**
 * The 자동화 tab's row and 개요's (Doop part AutoRow; 정한 것 10, 34; operator 2026-12-20, option A, Doop page `C0recfoH_I`):
 * the card folded to two lines, its dot, ↻ or ◷, its name and at the right when it runs next (`23분 뒤 · 00:00`); under them
 * how often it runs and the one line the core's values give. A press opens the card in its place (`open`); one that is off
 * offers `켜기` at its right (`onTurnOn`).
 */
export function AutoRow({ automation, zone, open, size = "desk", onToggle, onThread, onTurnOn }: { automation: AutoFacts; zone: string | undefined; open: boolean; size?: AutoCardSize; onToggle: () => void; /** A row with something to say opens its thread, where it says it, instead of its card (`#n 스레드로 ›`). */ onThread?: (thread: number) => void; onTurnOn?: () => void }) {
  const words = useWordsIn(zone);
  const mark = autoMark(automation);
  const line = rowLine(automation, words);
  const next = rowNext(automation, words);
  const dim = mark === "off" || mark === "end";
  const { t } = words;
  const thread = onThread && automation.thread?.ask ? automation.thread.number : null;
  const press = thread !== null
    ? { "aria-label": `${automation.name} · ${t("autoCard.threadGo", { thread })}`, onClick: () => onThread!(thread), "data-auto-row-thread": thread }
    : { "aria-label": automation.name, "aria-expanded": open, onClick: onToggle };
  return (
    <div className="relative flex min-w-0" data-auto-row={automation.id} data-auto-row-mark={mark}>
      <RowOverlayButton className="rounded-md" {...press} reach={size === "phone" ? "touch" : "row"} data-auto-row-press="true" />
      <div className={cn("pointer-events-none relative flex w-full min-w-0 items-start gap-sm px-sm py-xs", size === "phone" ? "min-h-(--size-touch-target) text-body" : "text-body")}>
        <span className="flex h-lh shrink-0 items-center gap-sm">
          <AutoDot mark={mark} />
          <AutoKindIcon kind={autoKind(automation)} className={cn("text-subtle-foreground", mark === "off" && "opacity-(--opacity-dimmed)")} />
        </span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="flex min-w-0 items-baseline gap-sm">
            <span className={cn("min-w-0 flex-1 truncate", dim ? "font-medium text-muted-foreground" : "font-semibold text-foreground")}>{automation.name}</span>
            {thread !== null ? (
              <span className="flex shrink-0 items-center gap-xxs text-caption font-medium text-foreground" data-auto-row-go={thread}>{t("autoCard.threadGo", { thread })}<ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /></span>
            ) : next ? <span className="shrink-0 text-caption tabular-nums text-muted-foreground" data-auto-row-next="true">{next}</span> : null}
          </span>
          <span className={cn("min-w-0 truncate text-caption text-muted-foreground", mark === "off" && "opacity-(--opacity-dimmed)")} data-auto-row-line="true">
            {rowOften(automation, words)}
            {line.text ? <span className={cn(line.turn && "text-warning")}> · {line.text}</span> : null}
          </span>
        </span>
        {onTurnOn && mark === "off" ? (
          <Button variant="secondary" size="sm" aria-label={t("autoCard.switchOn", { name: automation.name })} className={cn("pointer-events-auto shrink-0", size === "phone" && TOUCH)} onClick={onTurnOn} data-auto-row-on="true">
            {t("autoCard.turnOn")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

export type { DraftRegistration, DraftValues };

/**
 * A draft the bot put on its reply (S2, S4, 정한 것 1, 2): the card's lines from the start with `초안` at its head, 언제 alone on the
 * warning fill while it is the blank, offering picks and `직접` (said in words); `[등록]` and `[등록하고 지금 한 번 해보기]` stay
 * dimmed until it is filled. A register the core refused keeps the card and logs why. `고치기` opens the new automation's
 * window filled with its lines as they stand (`onEdit`, decision 26), whose save registers it as `[등록]` does.
 */
export function AutoDraftCard({ card, zone, size = "desk", onRegister, onEdit, onCompose }: { card: AutomationDraftCard; zone: string | undefined; size?: AutoCardSize; /** None where the screen cannot register it (the phone before its call): its buttons stay dimmed. */ onRegister: ((registration: DraftRegistration) => Promise<boolean>) | null; /** None where the screen has no form (the phone): `고치기` puts the change into the conversation's box. */ onEdit: ((values: DraftValues) => void) | null; onCompose: (text: string) => void }) {
  const touch = size === "phone" ? TOUCH : undefined;
  const words = useWordsIn(zone);
  const { t, language } = words;
  const [picked, setPicked] = useState<AutomationSchedule | null>(null);
  const [notify, setNotify] = useState<AutomationNotify>(card.notify ?? "found");
  const [until, setUntil] = useState<AutomationUntil | null>(card.until ?? null);
  const [sending, setSending] = useState(false);
  const schedule = card.schedule ?? picked;
  const kind: AutoKind = schedule?.kind === "once" ? "clock" : "repeat";
  const register = (runNow: boolean) => {
    if (!schedule || sending || !onRegister) return;
    setSending(true);
    void onRegister({ card, schedule, notify, until, runNow }).then(() => setSending(false));
  };
  const when = card.schedule ? (
    <span data-auto-card-when="true">{card.schedule.kind === "once" ? t("autoCard.when.once", { when: onceText(card.schedule, language, t) }) : scheduleText(card.schedule, language, t)}</span>
  ) : (
    <ToggleGroup
      type="single"
      variant="pill"
      className="flex-wrap gap-xs"
      value={picked === null ? "" : String(WHEN_PICKS.findIndex((pick) => scheduleText(pick, language, t) === scheduleText(picked, language, t)))}
      onValueChange={(value) => (value === OWN ? onCompose(t("autoCard.prompt.when", { name: card.name })) : setPicked(value === "" ? null : WHEN_PICKS[Number(value)]!))}
      aria-label={t("autoCard.field.when")}
      data-auto-when-picks="true"
    >
      {WHEN_PICKS.map((pick, index) => <ToggleGroupItem key={index} variant="pill" size="sm" className={touch} value={String(index)} data-auto-when-pick={index}>{scheduleText(pick, language, t)}</ToggleGroupItem>)}
      <ToggleGroupItem variant="pill" size="sm" className={touch} value={OWN} data-auto-when-pick="own">{t("autoCard.whenOwn")}</ToggleGroupItem>
    </ToggleGroup>
  );
  return (
    <Touch.Provider value={size === "phone"}>
    <section className={cardFrame(size)} aria-label={card.name} data-auto-draft={card.name}>
      <span className="flex min-w-0 items-center gap-sm">
        <AutoKindIcon kind={kind} className="text-subtle-foreground" />
        <span className="min-w-0 truncate text-title font-semibold text-foreground">{card.name}</span>
        <span className="min-w-0 flex-1" />
        <span className="shrink-0 text-caption text-muted-foreground">{t("autoCard.draft")}</span>
      </span>
      <AutoLines
        size={size}
        dimmed={false}
        when={when}
        whenGap={!card.schedule && picked === null}
        task={card.task}
        method={card.method ?? null}
        notify={notify}
        end={endText({ until: until ?? undefined, schedule: schedule ?? { kind: "daily", time: "" }, notify }, t, language)}
        until={until}
        words={words}
        onTask={onEdit ? () => onEdit({ card, schedule, notify, until }) : () => onCompose(t("autoCard.prompt.task", { name: card.name, task: card.task }))}
        onNotify={setNotify}
        onUntil={setUntil}
      />
      <span className={cn("mt-md flex min-w-0 items-center gap-sm", size === "phone" && "flex-wrap")} data-auto-draft-ready={schedule ? "yes" : "no"}>
        {/* Desk draws no lime button of its own (DESIGN_GUIDE): both answers are secondary, as the approval card's are. */}
        <Button variant="secondary" size="sm" className={touch} disabled={!schedule || sending || !onRegister} onClick={() => register(false)} data-auto-draft-register="true">{t("autoCard.register")}</Button>
        <Button variant="secondary" size="sm" className={touch} disabled={!schedule || sending || !onRegister} onClick={() => register(true)} data-auto-draft-register-try="true">{t("autoCard.registerTry")}</Button>
      </span>
    </section>
    </Touch.Provider>
  );
}

/** The draft's `직접`: a time the picks do not hold is said in words. */
const OWN = "own";

/**
 * The cards under a bot's reply (decision 13, 정한 것 3, 19): each draft, or the automation registered from it in its place, then
 * the automations made outright from it and those it names; one a newer reply holds too folds to `바뀜 · 새 카드 아래`. Under
 * them stand the reply's thread lines, the automation's thread among them.
 */
export function ReplyAutomationCards<A extends AutoFacts>({ cards, zone, size = "desk", presses, onRegister, onEditDraft }: { cards: readonly ReplyCard<A>[]; zone: string | undefined; size?: AutoCardSize; presses: AutoCardPresses; onRegister: ((draft: number, registration: DraftRegistration) => Promise<boolean>) | null; onEditDraft: ((draft: number, values: DraftValues) => void) | null }) {
  if (cards.length === 0) return null;
  return (
    <div className="flex min-w-0 flex-col gap-sm pt-xs" data-auto-reply-cards={cards.length}>
      {cards.map((one) => (one.automation ? (
        <AutoCard key={one.automation.id} automation={one.automation} zone={zone} size={size} look={one.changed ? "changed" : "full"} presses={presses} />
      ) : (
        <AutoDraftCard key={`draft-${one.draft}`} card={one.card!} zone={zone} size={size} onRegister={onRegister ? (registration) => onRegister(one.draft!, registration) : null} onEdit={onEditDraft ? (values) => onEditDraft(one.draft!, values) : null} onCompose={presses.onCompose} />
      )))}
    </div>
  );
}

/** What a bottom question's presses reach: one of its choices sent as the thread's answer, the stopped automation on again, its thread. */
export type BottomAskPresses = {
  onAnswer: (ask: Extract<BottomAsk, { kind: "ask" | "call" }>, choice: string) => Promise<boolean>;
  onResume: (id: string) => void;
  onThread: (thread: number) => void;
  /** `답하기`: the conversation's box answers the question with the operator's own words. */
  onWrite?: (ask: ThreadBottomAsk) => void;
  /** `×` and `되돌리기` on the question, its thread's own fold; without it the card has no `×`. */
  onFold?: (id: string, status: "open" | "dismissed") => void;
};

type ThreadBottomAsk = Extract<BottomAsk, { kind: "ask" | "call" }>;

/**
 * The questions at the foot of a bot's conversation, each put away with `×` keeping its place as a struck line with
 * `되돌리기` while the conversation stays drawn (`useAwayAsks`, the tray's own rule), then the answers sent from here
 * (`AnsweredHere`); null with none. `answering` is the question the conversation's box answers now.
 */
export function useBottomAsks({ asks, answered, answering, zone, size = "desk", presses }: { asks: readonly BottomAsk[]; answered: readonly AnsweredHere[]; answering: string | null; zone: string | undefined; size?: AutoCardSize; presses: BottomAskPresses }): ReactNode {
  const { t } = useInterfaceTranslation();
  const { onFold, onThread } = presses;
  const named = useMemo(() => asks.flatMap((ask) => (ask.kind !== "stop" && ask.id !== null ? [{ id: ask.id, text: ask.question, at_unix_ms: ask.at }] : [])), [asks]);
  const { lines, isAway, putAway, bringBack } = useAwayAsks(named, onFold ?? (() => undefined));
  const cards = asks.flatMap((ask) => {
    const id = ask.kind === "stop" ? null : ask.id;
    if (id !== null && isAway(id)) return [];
    const line = lines.find((one) => one.id === id);
    return [{ at: ask.at, node: <BottomAskCard key={id ?? `${ask.kind}:${ask.automation.id}`} ask={ask} zone={zone} size={size} answering={id !== null && id === answering} presses={presses} onAway={onFold && line ? () => putAway(line) : undefined} /> }];
  });
  const away = lines.filter((line) => isAway(line.id)).map((line) => ({ at: line.at_unix_ms, node: (
    <div key={line.id} className={cn("flex min-w-0 items-center gap-sm text-body text-muted-foreground", size === "phone" ? "px-md" : "px-lg")} data-auto-bottom-ask-away={line.id}>
      <span className="min-w-0 flex-1 truncate line-through">{line.text}</span>
      <span className="shrink-0 text-caption">{t("desk.asks.dismissed")}</span>
      <Button variant="text" size="inline" className={cn("shrink-0 px-xxs text-caption", size === "phone" && TOUCH)} onClick={() => bringBack(line.id)} data-auto-bottom-ask-undo="true">{t("backlog.panel.undo")}</Button>
    </div>
  ) }));
  if (cards.length + away.length + answered.length === 0) return null;
  return (
    <>
      {answered.map((one, index) => <div key={`answered:${index}`} className="flex min-w-0 flex-col items-end" data-answered-here={one.thread}><DeskUserMessage text={one.text} mentions={one.mentions} mine onFind={() => onThread(one.thread)} /></div>)}
      {[...cards, ...away].sort((a, b) => a.at - b.at).map((one) => one.node)}
    </>
  );
}

/**
 * A question Hide places at the bottom of a bot's conversation (Doop part BottomAsk; S7, S12, S13; 정한 것 9, 35-37): the same
 * question its automation's thread asks, word for word, on the ask surface, its head saying where it comes from; a choice
 * answers the thread's one question wherever else it stands, the first on the ask's amber; a stop offers `다시 켜기` and
 * `스레드로`. `답하기` answers it in the operator's own words from the conversation's box, but not a call, whose two answers
 * are Hide's, and `×` puts it away. Its head opens the thread that asks. Once answered the core takes it away; the thread
 * keeps the answer.
 */
export function BottomAskCard({ ask, zone, size = "desk", answering = false, presses, onAway }: { ask: BottomAsk; zone: string | undefined; size?: AutoCardSize; answering?: boolean; presses: BottomAskPresses; onAway?: () => void }) {
  const touch = size === "phone" ? TOUCH : undefined;
  const words = useWordsIn(zone);
  const { t } = words;
  const [sending, setSending] = useState(false);
  const answer = (choice: string) => {
    if (ask.kind === "stop" || sending) return;
    setSending(true);
    void presses.onAnswer(ask, choice).then(() => setSending(false));
  };
  const choices = ask.kind === "stop" ? null : ask.choices;
  const { onWrite } = presses;
  const write = onWrite && ask.kind === "ask" && ask.id !== null ? <Button variant="secondary" size="sm" className={touch} aria-pressed={answering} onClick={() => onWrite(ask)} data-auto-bottom-ask-write="true">{t("desk.asks.answer")}</Button> : null;
  return (
    <section className={cn("flex min-w-0 flex-col gap-xs rounded-lg border bg-warning/10 break-keep", answering ? "border-warning" : "border-warning/50", size === "phone" ? "p-md" : "px-lg py-md")} aria-label={bottomAskHead(ask, words)} data-auto-bottom-ask={ask.kind} data-auto-bottom-ask-of={ask.automation.id} data-answering={answering || undefined}>
      <span className="flex min-w-0 items-center gap-xs text-caption font-medium text-warning">
        <AutoKindIcon kind={ask.kind === "call" ? "clock" : "repeat"} />
        {ask.thread !== null ? (
          <span className="flex min-w-0 flex-1">
            <Button variant="text-link" size="inline" className="min-w-0 truncate text-warning hover:text-warning" onClick={() => presses.onThread(ask.thread!)} data-auto-bottom-ask-head={ask.thread}>{bottomAskHead(ask, words)}</Button>
          </span>
        ) : <span className="min-w-0 flex-1 truncate">{bottomAskHead(ask, words)}</span>}
        {onAway ? <Button variant="row-action" size="icon-xs" className={cn("shrink-0", size === "phone" && "-my-sm -mr-md size-(--size-touch-target)")} aria-label={t("sessionWork.dismiss")} onClick={onAway} data-auto-bottom-ask-dismiss="true"><XIcon aria-hidden="true" /></Button> : null}
      </span>
      <p className="min-w-0 whitespace-pre-wrap text-subhead text-foreground" data-auto-bottom-ask-question="true">{ask.question}</p>
      <span className="flex min-w-0 flex-wrap items-center gap-sm pt-xxs">
        {choices === null ? (
          <>
            <Button variant="ask" size="sm" className={touch} onClick={() => presses.onResume(ask.automation.id)} data-auto-bottom-ask-resume="true">{t("autoCard.stop.resume")}</Button>
            {ask.thread !== null ? <Button variant="secondary" size="sm" className={touch} onClick={() => presses.onThread(ask.thread!)} data-auto-bottom-ask-thread="true">{t("autoCard.stop.thread")}</Button> : null}
          </>
        ) : choices.length > 0 ? choices.map((choice, index) => (
          <Button key={choice} variant={index === 0 ? "ask" : "secondary"} size="sm" className={touch} disabled={sending} onClick={() => answer(choice)} data-auto-bottom-ask-choice={index}>{choice}</Button>
        )) : null}
        {write}
        {choices !== null && choices.length === 0 && ask.thread !== null ? <Button variant="secondary" size="sm" className={touch} onClick={() => presses.onThread(ask.thread!)} data-auto-bottom-ask-thread="true">{t("autoCard.stop.thread")}</Button> : null}
      </span>
    </section>
  );
}

/**
 * 자동화 → 스레드 (round-3, one automation = one thread; the operator's 자동화 ⇄ 스레드 mockup, 9): the line at the top of an
 * automation's screen, `↻ 이 자동화의 스레드 #n · 답글 N · <time> · 스레드 열기 ›`, which opens its thread. Its replies and time
 * come with the thread's row where the screen holds it, and stay out where it does not.
 */
export function AutomationThreadLine({ kind, thread, row, zone, size = "desk", onOpen }: { kind: AutoKind; thread: number; row: { replies: number; last_at_unix_ms: number } | null; zone: string | undefined; size?: AutoCardSize; onOpen: () => void }) {
  const words = useWordsIn(zone);
  const { t, language, now } = words;
  const parts = [t("autoCard.threadLine", { thread }), ...(row ? [t("autoCard.threadReplies", { count: row.replies }), whenText(row.last_at_unix_ms, now, zone, language, t)] : [])];
  return (
    <RowButton className={cn("gap-xs rounded-md border border-border px-md text-body", size === "phone" ? "min-h-(--size-touch-target)" : "min-h-(--size-control)")} aria-label={`${parts.join(" · ")} · ${t("autoCard.threadOpen")}`} onClick={onOpen} data-auto-thread-line={thread}>
      <AutoKindIcon kind={kind} className="text-subtle-foreground" />
      <span className="min-w-0 flex-1 truncate text-foreground">{parts.join(" · ")}</span>
      <span className="flex shrink-0 items-center gap-xxs text-caption font-medium text-subtle-foreground">{t("autoCard.threadOpen")}<ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /></span>
    </RowButton>
  );
}

/**
 * 스레드 → 자동화 (the same mockup, 10): the band under an automation's thread's head, `↻ 자동화 · <언제> · <알림> · <state> ·
 * 자동화 보기 ›`, which opens the automation; its state is said only while it is off or ended.
 */
export function AutomationThreadBand({ automation, zone, size = "desk", onOpen }: { automation: AutoFacts; zone: string | undefined; size?: AutoCardSize; onOpen: () => void }) {
  const words = useWordsIn(zone);
  const { t } = words;
  const state = autoState(automation);
  const parts = [t("autoCard.automation"), rowWhen(automation, words), notifyText(autoNotify(automation), t), ...(state === "off" ? [t("autoCard.stateOff")] : state === "ended" ? [t("autoCard.ended")] : [])];
  return (
    <RowButton className={cn("shrink-0 gap-xs rounded-none border-b border-border px-md text-caption", size === "phone" ? "min-h-(--size-touch-target)" : "min-h-(--size-control)")} aria-label={`${parts.join(" · ")} · ${t("autoCard.automationOpen")}`} onClick={onOpen} data-auto-thread-band={automation.id}>
      <AutoKindIcon kind={autoKind(automation)} className="text-subtle-foreground" />
      <span className="min-w-0 flex-1 truncate text-subtle-foreground">{parts.join(" · ")}</span>
      <span className="flex shrink-0 items-center gap-xxs font-medium text-foreground">{t("autoCard.automationOpen")}<ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /></span>
    </RowButton>
  );
}
