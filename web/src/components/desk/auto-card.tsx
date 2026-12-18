import { ChevronDownIcon, ClockIcon, EllipsisIcon, RotateCwIcon } from "lucide-react";
import { useState, type ComponentProps, type ReactNode } from "react";
import { autoKind, autoMark, autoNotify, autoState, endText, lastText, notifyText, NOTIFY_HINTS, NOTIFY_NAMES, NOTIFY_VALUES, rowLine, rowWhen, whenLine, type AutoFacts, type AutoKind, type AutoMark, type Words } from "../../autoCard";
import { useWordsIn } from "../../automationMarks";
import { cn } from "../../lib/utils";
import type { AutomationMethod, AutomationNotify, AutomationUntil } from "../../snapshot";
import { EntryDropdown, type MenuEntry } from "../entry-menu";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { Input } from "../ui/input";
import { RowButton } from "../ui/row-button";
import { Switch } from "../ui/switch";

// The automation card (round-3 카드, Doop part AutoCard; scenarios S1-S3, 정한 것 1, 3, 12): one part that stands under the bot's
// reply that made it, opens from its row in the 자동화 tab, and stands folded in 개요's 다음 자동화. Its lines from the start are
// 언제, 할 일 (`고치기` puts the change into the conversation's box), 확인 (`자세히` opens how it checks), 알림 (three values) and 끝
// (계속 · 날짜까지 · 될 때까지); a registered card has its switch, `마지막 확인`, `지금 한 번 해보기` and `⋯`. A menu's pick changes
// the card where it stands through the automation's edit call; words go to the bot.

/** What a card's presses reach. */
export type AutoCardPresses = {
  /** The automation screen's own actions: `remove` asks for the confirm, which the caller holds; `edit` the form over the bot. */
  onAction: (id: string, action: "run" | "pause" | "resume" | "remove" | "edit") => void;
  /** A pick in its 알림 or 끝 menu: the automation's edit call with that field alone. */
  onChange: (id: string, change: AutoChange) => void;
  /** Words put into the bot's conversation box, not sent: `고치기`, `될 때까지…`. */
  onCompose: (text: string) => void;
};

/** What a card's menus change: its notify, or its end (`null` runs it until turned off). */
export type AutoChange = { notify: AutomationNotify } | { until: AutomationUntil | null };

export type AutoCardSize = "desk" | "phone";

/** ↻ for one that repeats or waits, ◷ for a once time (정한 것 16). */
export function AutoKindIcon({ kind, className }: { kind: AutoKind; className?: string }) {
  const Icon = kind === "clock" ? ClockIcon : RotateCwIcon;
  return <Icon aria-hidden="true" data-auto-kind={kind} className={cn("size-(--size-icon-sm) shrink-0", className)} />;
}

/** One automation as its card: whole (`look="full"`), or folded to its head, its one line and its last check (`fold`, 개요). */
export function AutoCard({ automation, zone, look = "full", size = "desk", presses }: { automation: AutoFacts; zone: string | undefined; look?: "full" | "fold"; size?: AutoCardSize; presses: AutoCardPresses }) {
  const words = useWordsIn(zone);
  const { t } = words;
  const state = autoState(automation);
  const name = automation.name;
  const menuLabel = t("autoCard.menu", { name });
  const items: MenuEntry<"edit" | "remove">[] = [
    { id: "edit", label: t("automationScreen.edit"), unavailable: null },
    { id: "remove", label: t("automationScreen.remove"), unavailable: null, separated: true, destructive: true },
  ];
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
    <section className={cardFrame(size)} aria-label={name} data-auto-card={automation.id} data-auto-card-state={state} data-auto-card-look={look}>
      {head}
      {look === "fold" ? <span className="mt-xxs min-w-0 text-body text-subtle-foreground" data-auto-card-sum="true">{whenLine(automation, words)}</span> : (
        <AutoLines
          size={size}
          dimmed={state !== "made"}
          when={<span data-auto-card-when="true">{whenLine(automation, words)}</span>}
          task={automation.task ?? null}
          method={automation.method ?? null}
          notify={autoNotify(automation)}
          end={endText(automation, t)}
          until={automation.until ?? null}
          words={words}
          onTask={state === "ended" ? null : () => presses.onCompose(t("autoCard.prompt.task", { name, task: automation.task ?? "" }))}
          onNotify={state === "ended" ? null : (notify) => presses.onChange(automation.id, { notify })}
          onUntil={state === "ended" ? null : (until) => presses.onChange(automation.id, { until })}
          onUntilDone={() => presses.onCompose(t("autoCard.prompt.done", { name }))}
        />
      )}
      <p className={cn("min-w-0 text-caption text-muted-foreground", look === "fold" ? "mt-xxs" : "mt-sm")} data-auto-card-last="true">
        <span className="mr-xs">{t("autoCard.lastLabel")}</span>
        {lastText(automation, words)}
      </p>
      {state === "made" ? (
        <span className="mt-md flex min-w-0 items-center gap-sm">
          <Button variant="secondary" size="sm" disabled={automation.running} onClick={() => presses.onAction(automation.id, "run")} data-auto-card-try={automation.id}>{t("autoCard.tryNow")}</Button>
          <span className="min-w-0 flex-1" />
          <EntryDropdown
            label={menuLabel}
            items={items}
            onSelect={(action) => presses.onAction(automation.id, action)}
            trigger={<Button variant="ghost" size="icon-sm" className="shrink-0 text-subtle-foreground" aria-label={menuLabel} data-auto-card-more={automation.id}><EllipsisIcon /></Button>}
          />
        </span>
      ) : null}
    </section>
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
export function AutoLines({ size, dimmed, when, whenGap = false, task, method, notify, end, until, words, onTask, onNotify, onUntil, onUntilDone }: {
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
  onUntilDone: () => void;
}) {
  const { t } = words;
  const [open, setOpen] = useState(false);
  const [dating, setDating] = useState(false);
  const steps = method?.steps ?? [];
  return (
    <div className={cn("mt-sm grid min-w-0 grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-sm gap-y-xs text-body", size === "phone" && "gap-x-xs", dimmed && "opacity-(--opacity-dimmed)")} data-auto-card-lines="true">
      <Label>{t("autoCard.field.when")}</Label>
      <div className={cn("col-span-2 flex min-w-0 flex-wrap items-center gap-xs", whenGap && "rounded-md bg-warning/10 px-xs py-xxs")} data-auto-card-gap={whenGap ? "when" : undefined}>{when}</div>
      <Label>{t("autoCard.field.todo")}</Label>
      <span className="min-w-0 text-foreground" data-auto-card-task="true">{task}</span>
      {onTask ? <LineAction onClick={onTask} data-auto-card-edit-task="true">{t("autoCard.editTask")}</LineAction> : <span />}
      <Label>{t("autoCard.field.check")}</Label>
      <div className="flex min-w-0 flex-col gap-xs">
        <span className="min-w-0 text-foreground" data-auto-card-check="true">{method?.line ?? ""}</span>
        {open ? (
          <div className="flex min-w-0 flex-col gap-xxs rounded-md bg-card px-sm py-xs text-caption text-subtle-foreground" data-auto-card-steps="true">
            <span className="font-semibold text-foreground">{t("autoCard.method")}</span>
            <ol className="flex min-w-0 list-decimal flex-col gap-xxs pl-lg">
              {steps.map((step, index) => <li key={index} className="min-w-0 whitespace-pre-wrap">{step}</li>)}
            </ol>
          </div>
        ) : null}
      </div>
      {steps.length > 0 ? <LineAction aria-expanded={open} onClick={() => setOpen((now) => !now)} data-auto-card-detail={open ? "open" : "closed"}>{t(open ? "autoCard.detailFold" : "autoCard.detail")}</LineAction> : <span />}
      <Label>{t("autoCard.field.notify")}</Label>
      <span className="min-w-0 text-foreground" data-auto-card-notify={notify}>{notifyText(notify, t)}</span>
      {onNotify ? <NotifyMenu notify={notify} words={words} onPick={onNotify} /> : <span />}
      <Label>{t("autoCard.field.end")}</Label>
      {dating && onUntil ? <EndDay until={until} words={words} onSave={(day) => { onUntil({ date: day }); setDating(false); }} onClose={() => setDating(false)} /> : <span className="min-w-0 text-foreground" data-auto-card-end="true">{end}</span>}
      {onUntil ? <EndMenu until={until} words={words} onPick={(next) => { setDating(false); onUntil(next); }} onDate={() => setDating(true)} onDone={() => { setDating(false); onUntilDone(); }} /> : <span />}
    </div>
  );
}

function Label({ children }: { children: ReactNode }) {
  return <span className="whitespace-nowrap text-muted-foreground">{children}</span>;
}

/** A line's action at its right: words in the caption size, as a row's own word action is. */
function LineAction({ children, className, ...props }: ComponentProps<typeof Button>) {
  return <Button variant="text" size="inline" className={cn("shrink-0 gap-xxs justify-self-end text-caption font-medium text-subtle-foreground", className)} {...props}>{children}</Button>;
}

/** `바꾸기 ▾` on 알림 (S3 1): the three values only, the one it has checked, each with what it does. */
function NotifyMenu({ notify, words, onPick }: { notify: AutomationNotify; words: Words; onPick: (notify: AutomationNotify) => void }) {
  const { t } = words;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <LineAction data-auto-card-notify-menu="true">{t("autoCard.change")}<ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /></LineAction>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" data-auto-card-notify-items="true">
        <DropdownMenuRadioGroup value={notify} onValueChange={(value) => onPick(value as AutomationNotify)}>
          {NOTIFY_VALUES.map((value) => (
            <DropdownMenuRadioItem key={value} value={value} indicator="check" data-auto-card-notify-item={value}>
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
 * `바꾸기 ▾` on 끝 (S3 2): 계속, 날짜까지…, which asks for the last day in the 끝 line itself (`onDate`), and 될 때까지…, which
 * puts `~되면 끝` into the bot's box, since only words say when it is done.
 */
function EndMenu({ until, words, onPick, onDate, onDone }: { until: AutomationUntil | null; words: Words; onPick: (until: AutomationUntil | null) => void; onDate: () => void; onDone: () => void }) {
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
          <DropdownMenuRadioItem value="keep" indicator="check" data-auto-card-end-item="keep">
            <span className="shrink-0">{t("autoCard.endMenu.keep")}</span>
            <span className="min-w-0 truncate text-caption text-muted-foreground">{t("autoCard.endMenu.keepHint")}</span>
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="date" indicator="check" data-auto-card-end-item="date">
            <span className="shrink-0">{t("autoCard.endMenu.date")}</span>
            {until && "date" in until ? <span className="min-w-0 truncate text-caption text-muted-foreground">{until.date.slice(5)}</span> : null}
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="done" indicator="check" data-auto-card-end-item="done">
            <span className="shrink-0">{t("autoCard.endMenu.done")}</span>
            <span className="min-w-0 truncate text-caption text-muted-foreground">{t("autoCard.endMenu.doneHint")}</span>
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** The last day `날짜까지…` asks for, in the 끝 line: a day and `저장`, which sets it; Escape or another pick leaves it. */
function EndDay({ until, words, onSave, onClose }: { until: AutomationUntil | null; words: Words; onSave: (day: string) => void; onClose: () => void }) {
  const { t } = words;
  const [day, setDay] = useState(until && "date" in until ? until.date : "");
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-xs" data-auto-card-end-date="true">
      <Input type="date" className="w-auto" value={day} autoFocus aria-label={t("autoCard.endDate")} onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }} onChange={(event) => setDay(event.target.value)} data-auto-card-end-day="true" />
      <Button variant="secondary" size="sm" disabled={day === ""} onClick={() => onSave(day)} data-auto-card-end-save="true">{t("autoCard.endDateSave")}</Button>
    </span>
  );
}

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
 * The 자동화 tab's row (Doop part AutoRow; 정한 것 10, 34): the card folded to one line, its dot, ↻ or ◷, its name, the one
 * line the core's values give, and at the right how often or when; a press opens the card in its place (`open`).
 */
export function AutoRow({ automation, zone, open, size = "desk", onToggle }: { automation: AutoFacts; zone: string | undefined; open: boolean; size?: AutoCardSize; onToggle: () => void }) {
  const words = useWordsIn(zone);
  const mark = autoMark(automation);
  const line = rowLine(automation, words);
  const dim = mark === "off" || mark === "end";
  return (
    <RowButton
      className={cn("gap-sm rounded-md px-sm", size === "phone" ? "min-h-(--size-touch-target) text-body" : "min-h-(--size-control) text-body")}
      aria-expanded={open}
      onClick={onToggle}
      data-auto-row={automation.id}
      data-auto-row-mark={mark}
    >
      <AutoDot mark={mark} />
      <AutoKindIcon kind={autoKind(automation)} className={cn("text-subtle-foreground", mark === "off" && "opacity-(--opacity-dimmed)")} />
      <span className={cn("shrink-0 truncate", dim ? "font-medium text-muted-foreground" : "font-semibold text-foreground")}>{automation.name}</span>
      {line.text ? <span className={cn("min-w-0 truncate text-caption", line.turn ? "text-warning" : "text-muted-foreground", mark === "off" && "opacity-(--opacity-dimmed)")} data-auto-row-line="true">· {line.text}</span> : null}
      <span className="min-w-0 flex-1" />
      <span className="shrink-0 text-caption tabular-nums text-muted-foreground">{rowWhen(automation, words)}</span>
    </RowButton>
  );
}
