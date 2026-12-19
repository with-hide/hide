import { autoKind, quietPause } from "./autoCard";
import { StatusMark } from "./components/status-mark";
import { ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, ChevronUpIcon, ChartColumnIcon, CircleAlertIcon, ClockIcon, FolderOpenIcon, PauseIcon, PencilIcon, PlayIcon, PlusIcon, RepeatIcon, SquareIcon, SunriseIcon, Trash2Icon, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Actions } from "./actions";
import { AgentMark } from "./AgentMark";
import { agentProductName } from "./agentAdapters";
import { callAutomations } from "./automationCall";
import { AUTOMATION_EXAMPLE_KEYS, AUTOMATION_EXAMPLES, shownOwnFolder, type AutomationExample } from "./automationDraft";
import { AutomationForm, EXAMPLE_WORDS } from "./AutomationForm";
import { type Words, RecordWords, ToneMark, useWords } from "./automationMarks";
import { RunSummary } from "./AutomationRunSummary";
import { settledPlace } from "./automationPlace";
import { sayViewing } from "./terminalViewing";
import { automationGroups } from "./automationGroups";
import { isOnce, lastResult, onceTaken, onceText, untilText, pauseReasonText, recentSpendText, lineTime, recordText, scheduleText, scheduleWithDate, spendText, whenText } from "./automationWords";
import { AgentLogo } from "./components/agent-logo";
import { BotFace } from "./components/bot-mark";
import { deskAgentText } from "./AutomationBotFields";
import { deskOn } from "./desk";
import { LookChip } from "./components/linked-view";
import { EmptyWelcome } from "./components/empty-welcome";
import { AutomationRemoveDialog } from "./components/automation-remove-dialog";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { RowButton, RowOverlayButton } from "./components/ui/row-button";
import { Hint } from "./components/ui/tooltip";
import { hostBridge } from "./host";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { AutomationThreadLine } from "./components/desk/auto-card";
import { agentProps } from "./PaneGrid";
import { PaneView } from "./PaneView";
import { ViewAreas } from "./ViewAreas";
import { workspaceViewOf } from "./workspace";
import { catalogWorkspaces, type Automation, type AutomationMethod, type AutomationRecord, type AutomationRun, type AutomationSpend, type AutomationsSection, type PaneRow, type SnapshotRest } from "./snapshot";
import { focusedPaneOf, useShellStore } from "./store";
import { useUiStore } from "./ui";

// The automation screen (PRD automations D-02, B1-B8, B11, B15-B18,
// B25-B27, B30, B38): this core's automations as a table and
// [+ 새 자동화]; a row opens its detail, whose run list opens a run's
// terminal in place. It is the page's own navigation, like the mission
// screen whose table and head it follows (design principle 5): where it
// stands is `AutomationPlace`. Every value is the core's `automations`
// section; a press is one window event, and the form's calls wait for the
// core's answer (`automationCall.ts`).

export function AutomationScreen({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const section = useShellStore((s) => s.automations);
  const place = useUiStore((s) => s.automations);
  const selected = section?.items.find((item) => item.id === place.selected) ?? null;
  const editing = place.form === "edit" ? selected : null;

  // An automation or run removed while it shows steps back without a word; one just answered waits for its section (B8).
  useEffect(() => {
    const settled = settledPlace(place, section);
    if (settled) useUiStore.getState().setAutomations(settled);
  }, [place, section]);

  const waiting = section === null || (place.arriving && !selected);
  const state = waiting ? "loading" : place.form ? "form" : selected ? (place.run !== null ? "run" : "detail") : "table";
  return (
    // The table follows the mission screen's, so it takes that screen's container and its one breakpoint (`missions-split`).
    <section className="@container/missions flex min-h-0 min-w-0 flex-1 flex-col bg-background text-foreground" aria-label={t("automationScreen.title")} data-automation-screen={state}>
      {waiting ? (
        <>
          <Head count={null} any={false} />
          <Skeleton />
        </>
      ) : place.form === "new" || (place.form === "edit" && editing) ? (
        <AutomationForm key={editing?.id ?? `new-${place.example ?? ""}`} section={section} automation={editing} example={place.example} actions={actions} />
      ) : selected ? (
        <AutomationDetail key={selected.id} automation={selected} run={place.run} actions={actions} />
      ) : (
        <>
          <Head count={section.items.filter((item) => !item.done).length} any={section.items.length > 0} />
          {section.unreadable ? <UnreadableLine file={section.unreadable.file} /> : null}
          <Table section={section} actions={actions} />
        </>
      )}
    </section>
  );
}

/** `자동화` with the count of those still to run, what the screen holds in one quiet line, and [+ 새 자동화] (B2, B4); with none at all, the empty screen says it instead. */
function Head({ count, any }: { count: number | null; any: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <header className="flex shrink-0 items-center gap-md px-lg pt-lg pb-md" data-automation-screen-head="true">
      <div className="flex min-w-0 flex-1 flex-col gap-xxs">
        <h1 className="flex min-w-0 items-center gap-xs">
          <span className="truncate text-headline font-semibold text-foreground">{t("automationScreen.title")}</span>
          {count !== null && count > 0 ? <Badge className="tabular-nums" data-automation-count={count}>{count}</Badge> : null}
        </h1>
        <p className="truncate text-caption text-muted-foreground">{t("automationScreen.subtitle")}</p>
      </div>
      {any ? <NewButton /> : null}
    </header>
  );
}

function NewButton({ primary = false }: { primary?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant={primary ? "default" : "secondary"} size={primary ? "default" : "sm"} onClick={() => useUiStore.getState().setAutomations({ selected: null, run: null, form: "new" })} data-automation-new="true">
      <PlusIcon aria-hidden="true" />
      {t("automationScreen.new")}
    </Button>
  );
}

/** The saved book the core could not read and set aside, one line above the table until an automation is made. */
function UnreadableLine({ file }: { file: string }) {
  const { t } = useInterfaceTranslation();
  return <p className="shrink-0 px-lg pt-sm text-caption text-warning" title={file} data-automation-unreadable="true">{t("automationScreen.unreadable", { file: lastName(file) })}</p>;
}

/** Quiet cards before the core's automations first arrive: no count, no words. */
function Skeleton() {
  return (
    <div className={cn(LIST_GRID, "px-lg py-md")} aria-hidden="true" data-automation-screen-state="loading">
      {[0, 1, 2].map((card) => (
        <div key={card} className="flex flex-col gap-sm rounded-lg border border-border p-md">
          <span className="h-(--size-badge-height) w-(--size-mission-table-project) rounded-xs bg-secondary" />
          <span className="h-(--size-badge-height) w-(--size-mission-table-steps) rounded-xs bg-secondary" />
          <span className="h-(--size-badge-height) rounded-xs bg-secondary" />
          <span className="h-(--size-badge-height) rounded-xs bg-secondary" />
        </div>
      ))}
    </div>
  );
}

/** The list's cards, as many to a line as the screen holds at their least width. */
const LIST_GRID = "grid grid-cols-[repeat(auto-fill,minmax(var(--size-automation-card),1fr))] gap-md";

/** Each starting point's mark on the empty screen. */
const EXAMPLE_ICONS = { report: ChartColumnIcon, briefing: SunriseIcon, ci: CircleAlertIcon } as const satisfies Record<AutomationExample, LucideIcon>;

/**
 * The list (B2, B3, B38, mission-104 S-1): `↻ 반복 N`, the repeating
 * automations in the core's order as cards of the agent's logo, its name with
 * the unseen dot and ▶ to run it now, its next run over its schedule, its task
 * in two lines, and its last results beside its folder; then `◷ 한 번 N`, the
 * once automations still waiting, nearest first, each card's largest line its
 * date; then `▸ 끝난 한 번짜리 N개`, folded, the done ones one row each. A
 * group with nothing in it is not drawn; a paused card is dimmed. With none,
 * Hide AI's owl says what an automation does, with [+ 새 자동화] and three
 * starting points. The arrows move between the cards and rows in the drawn
 * order, Enter opens one.
 */
/** Where the arrows stop, in the drawn order: each card, the fold of the done ones, and each done row while it is open (B38, S-1). */
const STOPS = "[data-automation-open], [data-automation-done-toggle]";

function Table({ section, actions }: { section: AutomationsSection; actions: Actions }) {
  const box = useRef<HTMLDivElement>(null);
  // Back from a detail or the form, whose button is gone, the keys land on the first card, the fold of the done ones when only
  // those are left, or [+ 새 자동화] (B38).
  useEffect(() => {
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    box.current?.querySelector<HTMLElement>(STOPS + ", [data-automation-new]")?.focus();
  }, []);
  if (section.items.length === 0) {
    return (
      <div ref={box} className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        <Empty />
      </div>
    );
  }
  const step = (event: KeyboardEvent<HTMLDivElement>) => {
    const forward = event.key === "ArrowDown" || event.key === "ArrowRight";
    if (!forward && event.key !== "ArrowUp" && event.key !== "ArrowLeft") return;
    const cards = Array.from(box.current?.querySelectorAll<HTMLElement>(STOPS) ?? []);
    const index = cards.findIndex((card) => card === document.activeElement);
    const next = cards[index < 0 ? 0 : index + (forward ? 1 : -1)];
    if (!next) return;
    event.preventDefault();
    next.focus();
  };
  const groups = automationGroups(section.items);
  return (
    <div ref={box} className="flex min-h-0 flex-1 flex-col gap-lg overflow-y-auto px-lg pb-lg" onKeyDown={step} data-automation-screen-state="table">
      {groups.repeating.length > 0 ? (
        <Group kind="repeating" count={groups.repeating.length}>
          {groups.repeating.map((automation) => <AutomationCard key={automation.id} automation={automation} actions={actions} />)}
        </Group>
      ) : null}
      {groups.waiting.length > 0 ? (
        <Group kind="once" count={groups.waiting.length}>
          {groups.waiting.map((automation) => <AutomationCard key={automation.id} automation={automation} actions={actions} />)}
        </Group>
      ) : null}
      {groups.done.length > 0 ? <DoneOnce automations={groups.done} actions={actions} /> : null}
    </div>
  );
}

/** One group of the list under its mark, name and count: `↻ 반복 3`, `◷ 한 번 2` in the once colour (S-1). */
function Group({ kind, count, children }: { kind: "repeating" | "once"; count: number; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const Icon = kind === "once" ? ClockIcon : RepeatIcon;
  const name = t(kind === "once" ? "automationScreen.group.once" : "automationScreen.group.repeating");
  return (
    <section className="flex min-w-0 flex-col gap-sm" aria-label={name} data-automation-group={kind} data-automation-group-count={count}>
      <h2 className={cn("flex items-center gap-xs text-caption font-semibold", kind === "once" ? "text-automation-once" : "text-muted-foreground")}>
        <Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        <span>{name}</span>
        <span className="tabular-nums">{count}</span>
      </h2>
      <div className={LIST_GRID}>{children}</div>
    </section>
  );
}

/**
 * `▸ 끝난 한 번짜리 N개` (S-1): folded until pressed, then each done once
 * automation one row, its last result's mark, its name, and its time with how
 * long it took or why it failed; a row opens its detail.
 */
function DoneOnce({ automations, actions }: { automations: readonly Automation[]; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const open = useUiStore((s) => s.automations.doneOpen);
  return (
    <section className="flex min-w-0 flex-col gap-xs border-t border-dashed border-border pt-sm" data-automation-done={automations.length} data-automation-done-open={open ? "true" : "false"}>
      <Button variant="text" size="inline" className="self-start text-caption text-muted-foreground" aria-expanded={open} onClick={() => useUiStore.getState().setAutomations({ doneOpen: !open })} data-automation-done-toggle="true">
        <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) transition-transform", open && "rotate-90")} />
        {t("automationScreen.group.done", { count: automations.length })}
      </Button>
      {open ? (
        <ul className="flex min-w-0 flex-col gap-xxs">
          {automations.map((automation) => <li key={automation.id}><DoneRow automation={automation} actions={actions} /></li>)}
        </ul>
      ) : null}
    </section>
  );
}

/** A done once automation: `✓ DB 마이그레이션 확인 … 11-24 09:00 · 6분`; a run by hand going after it reads `● 도는 중`. */
function DoneRow({ automation, actions }: { automation: Automation; actions: Actions }) {
  const words = useWords();
  const { t } = words;
  const last = automation.records.find((record) => record.kind !== "missed") ?? null;
  const shown = last ? recordText(last, words.now, words.zone, words.language, t) : null;
  const at = automation.schedule.kind === "once" ? `${automation.schedule.date.slice(5)} ${automation.schedule.time}` : null;
  return (
    <RowButton className="gap-sm rounded-md bg-secondary px-sm py-xs" aria-label={t("automationScreen.open", { name: automation.name })} onClick={() => actions.openAutomation(automation.id)} data-automation-open={automation.id} data-automation-done-row={automation.id} data-automation-done-tone={shown?.tone}>
      {shown ? <ToneMark tone={shown.tone} /> : null}
      <span className="min-w-0 flex-1 truncate text-caption text-foreground" title={automation.name}>{automation.name}</span>
      {automation.unseen > 0 ? <span role="img" aria-label={t("automationScreen.unseen")} className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-primary" data-automation-unseen={automation.unseen} /> : null}
      <span className={cn("min-w-0 shrink-0 truncate text-micro tabular-nums", shown?.tone === "failed" ? "text-destructive" : "text-muted-foreground")}>
        {[at, shown?.text].filter(Boolean).join(" · ")}
      </span>
    </RowButton>
  );
}

/** The empty screen (B2): the owl and what an automation does, [+ 새 자동화], three starting points the form opens on, and that an agent can make one when asked. */
function Empty() {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return (
    <EmptyWelcome pose="ai" title={t("automationScreen.empty")} detail={t("automationScreen.emptyDetail")} data-automation-screen-state="empty">
      <NewButton primary />
      <div className="flex w-full max-w-(--size-task-table-wide) flex-col gap-xs pt-md text-left">
        <span className="px-xs text-caption text-muted-foreground">{t("automationScreen.examples")}</span>
        <div className="flex flex-col divide-y divide-border overflow-hidden rounded-lg border border-border">
          {AUTOMATION_EXAMPLE_KEYS.map((key) => {
            const Icon = EXAMPLE_ICONS[key];
            const name = t(EXAMPLE_WORDS[key].name);
            return (
              <RowButton key={key} className="gap-md rounded-none px-md py-sm" aria-label={t("automationScreen.exampleOpen", { name })}
                onClick={() => useUiStore.getState().setAutomations({ selected: null, run: null, form: "new", example: key })} data-automation-example={key}>
                <span aria-hidden="true" className="flex size-(--size-control-lg) shrink-0 items-center justify-center rounded-md bg-secondary text-subtle-foreground"><Icon className="size-(--size-icon)" /></span>
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate text-body font-medium text-foreground">{name}</span>
                  <span className="line-clamp-2 break-keep text-caption text-muted-foreground">{t(EXAMPLE_WORDS[key].task)}</span>
                </span>
                <span className="flex shrink-0 items-center gap-xxs text-caption text-subtle-foreground"><RepeatIcon aria-hidden="true" className="size-(--size-icon-sm)" />{scheduleText(AUTOMATION_EXAMPLES[key], language, t)}</span>
              </RowButton>
            );
          })}
        </div>
      </div>
      <p className="max-w-(--size-task-table-wide) break-keep text-caption text-muted-foreground">{t("automationScreen.emptyTalk")}</p>
    </EmptyWelcome>
  );
}

/**
 * One automation's card (B3): the logo, the name with ▶, the next run as its largest line over the schedule, then the task; a
 * repeating one ends with its newest results and its folder. A once one still waiting (S-1) reads its own date over `◷ 한 번` in
 * the once colour, and has no results yet to show.
 */
function AutomationCard({ automation, actions }: { automation: Automation; actions: Actions }) {
  const words = useWords();
  const { t } = words;
  const agent = agentProductName(automation.agent.kind);
  const once = isOnce(automation);
  const runner = useRunner(automation);
  // A bot automation rests while Hide Bot is off, dimmed with that one word (PRD bot-automation D-17).
  const resting = (automation.paused !== undefined && automation.paused !== null && quietPause(automation.paused.reason)) || runner?.off === true;
  return (
    <div className={cn("relative flex min-w-0 flex-col gap-sm rounded-lg border border-border bg-card p-md", resting && "opacity-(--opacity-dimmed)")} data-automation-runner={runner ? "bot" : "agent"} data-automation-row={automation.id} data-automation-row-once={once ? "true" : undefined} data-automation-row-paused={automation.paused ? automation.paused.reason : undefined}>
      <RowOverlayButton className="rounded-lg" aria-label={t("automationScreen.open", { name: automation.name })} onClick={() => actions.openAutomation(automation.id)} data-automation-open={automation.id} />
      <span className="pointer-events-none relative flex min-w-0 items-center gap-xs">
        {runner ? <RunnerFace runner={runner} /> : <AgentLogo agent={automation.agent.kind} />}
        <span className="min-w-0 truncate text-body font-semibold text-foreground" title={automation.name}>{automation.name}</span>
        {runner?.off ? <Badge data-automation-state="bot-off">{t("automationScreen.botOff")}</Badge> : null}
        {automation.unseen > 0 ? <span role="img" aria-label={t("automationScreen.unseen")} className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-primary" data-automation-unseen={automation.unseen} /> : null}
        <StateBadge automation={automation} />
        <span className="pointer-events-auto ml-auto flex shrink-0"><RunNowButton automation={automation} actions={actions} icon /></span>
      </span>
      <span className="pointer-events-none relative flex min-w-0 flex-col gap-xxs">
        <span className="sr-only">{t("automationScreen.col.next")}</span>
        <NextTime automation={automation} words={words} large />
        <span className={cn("flex min-w-0 items-center gap-xs text-caption", once ? "text-automation-once" : "text-subtle-foreground")}>
          {once ? <ClockIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" /> : <RepeatIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />}
          <span className="min-w-0 truncate">{scheduleText(automation.reads_as, words.language, t)}</span>
        </span>
      </span>
      <span className="pointer-events-none relative line-clamp-2 break-words text-caption text-muted-foreground" title={automation.task}>{automation.task}</span>
      {once ? null : <span className="pointer-events-none relative mt-auto flex min-w-0 items-center gap-sm border-t border-border pt-sm text-caption text-subtle-foreground">
        <span className="sr-only">{t("automationScreen.recent")}</span>
        <span className="flex min-w-0 flex-1"><RecentRuns automation={automation} words={words} actions={runner ? actions : null} /></span>
        {runner ? (
          <span className="flex min-w-0 shrink items-center gap-xs text-muted-foreground" data-automation-bot={runner.id}><RunnerFace runner={runner} /><span className="shrink-0 truncate font-medium text-subtle-foreground">{runner.name}</span>{runner.agent ? <span className="min-w-0 truncate">· {runner.agent}</span> : null}</span>
        ) : (
          <span className="flex min-w-0 shrink items-center gap-xs text-muted-foreground"><Where automation={automation} /><span className="sr-only">, {agent}</span></span>
        )}
      </span>}
    </div>
  );
}

/** What the automation is doing, by its name: a run going, paused by the operator, or stopped for a person with why (B3, B23, B25); one that waits for its time says nothing. */
function StateBadge({ automation }: { automation: Automation }) {
  const { t } = useInterfaceTranslation();
  if (automation.running) {
    return (
      <Badge variant="outline" className="text-status-working" data-automation-state="running">
        <StatusMark mark="going" />
        {t("automation.next.running")}
      </Badge>
    );
  }
  if (!automation.paused) return null;
  // Stopped by the operator, or because its thread was deleted: quiet, nothing for anyone to fix (`quietPause`).
  if (quietPause(automation.paused.reason)) return <Badge data-automation-state="paused"><PauseIcon aria-hidden="true" />{automation.paused.reason === "operator" ? t("automation.next.paused") : pauseReasonText(automation.paused.reason, t)}</Badge>;
  return <Badge variant="outline" className="text-destructive" data-automation-state="stopped">{pauseReasonText(automation.paused.reason, t)}</Badge>;
}

/**
 * `내일 09:00 · 15시간 뒤`, the time `large` on a card; a once automation says its own date, `12-02(수) 09:00 · 7일 뒤` (S-1).
 * A paused automation, a done once one (`끝남`) or a schedule that never runs again has no next time (B3, B25, S-3).
 */
function NextTime({ automation, words, large = false }: { automation: Automation; words: Words; large?: boolean }) {
  const at = automation.paused ? null : automation.next_run_at_unix_ms;
  const once = automation.schedule.kind === "once" ? automation.schedule : null;
  // A once automation keeps its date while paused, with no count, as nothing is due; a done one reads `끝남` (S-1, S-3).
  if (at == null && once && !(automation.done && !automation.paused)) {
    return (
      <span className="flex min-w-0 items-baseline gap-xs text-caption" data-automation-next="none" data-automation-once-at={`${once.date} ${once.time}`}>
        <span className={cn("shrink-0 tabular-nums text-foreground", large && "text-subhead font-semibold")}>{onceText(once, words.language, words.t)}</span>
      </span>
    );
  }
  if (at == null) {
    const none = automation.paused ? "—" : automation.done ? words.t("automation.next.done") : words.t("automation.next.none");
    return <span className={cn("text-muted-foreground", large ? "text-subhead" : "text-caption")} data-automation-next={automation.done && !automation.paused ? "done" : "none"}>{none}</span>;
  }
  return (
    <span className="flex min-w-0 items-baseline gap-xs text-caption" data-automation-next="at" data-automation-once-at={once ? `${once.date} ${once.time}` : undefined}>
      <span className={cn("shrink-0 tabular-nums text-foreground", large && "text-subhead font-semibold")}>{once ? onceText(once, words.language, words.t) : whenText(at, words.now, words.zone, words.language, words.t)}</span>
      <span className="min-w-0 truncate text-muted-foreground">{untilText(automation.schedule, at, words.now, words.zone, words.language, words.t)}</span>
    </span>
  );
}

/** How many of the newest results the list draws as marks. */
const RECENT_MARKS = 5;

/**
 * The newest results as marks, oldest first (✓ ✗ – ■, ● while one goes), then the newest one's words (B3). A bot automation's
 * mark is its thread's state and opens that thread in its bot's room (`actions`); a thread no longer kept dims and opens nothing
 * (PRD bot-automation B13).
 */
function RecentRuns({ automation, words, actions = null }: { automation: Automation; words: Words; actions?: Actions | null }) {
  const recent = automation.records.filter((record) => record.kind !== "missed").slice(0, RECENT_MARKS);
  if (recent.length === 0) return <span className="text-caption text-muted-foreground">{words.t("automationScreen.noRunYet")}</span>;
  const last = lastResult(automation);
  const lastWords = last ? recordText(last, words.now, words.zone, words.language, words.t) : null;
  return (
    <span className="flex min-w-0 items-center gap-xs" data-automation-recent={recent.length}>
      <span aria-hidden={actions ? undefined : true} className={cn("flex shrink-0 items-center", actions && "pointer-events-auto")}>
        {[...recent].reverse().map((record, index) => {
          const shown = recordText(record, words.now, words.zone, words.language, words.t);
          if (!actions || shown.thread === undefined) return shown.gone ? <span key={index} className="flex opacity-(--opacity-dimmed)" data-automation-thread-gone="true"><ToneMark tone={shown.tone} quiet /></span> : <ToneMark key={index} tone={shown.tone} />;
          const thread = shown.thread;
          return (
            <Hint key={index} label={shown.text}>
              <Button variant="text" size="inline" aria-label={words.t("automationScreen.run.openThread", { thread })} onClick={(event) => { event.stopPropagation(); actions.openDeskThread(thread, shown.bot); }} data-automation-thread={thread}>
                <ToneMark tone={shown.tone} />
              </Button>
            </Hint>
          );
        })}
      </span>
      {lastWords ? <span className={cn("min-w-0 truncate text-caption", lastWords.tone === "failed" ? "text-destructive" : "text-subtle-foreground")} title={lastWords.text}>{lastWords.text}</span> : null}
    </span>
  );
}


/** A bot automation's bot as its card draws it: its face, name, the agent its posts take, and whether Hide Bot is off. */
type RunnerView = { id: string; name: string; face: import("./snapshot").DeskBot | null; agent: string | null; off: boolean };

/** The bot a bot automation writes to, read from Hide Bot's section; none for an agent automation (PRD bot-automation B2, B5). */
function useRunner(automation: Automation): RunnerView | null {
  const desk = useShellStore((s) => s.desk);
  const { t } = useInterfaceTranslation();
  return useMemo(() => {
    const bot = automation.bot;
    if (!bot) return null;
    const face = desk?.bots?.find((one) => one.id === bot.id) ?? null;
    // What its next post takes, as the core reads it for the post itself (`automation.agent`).
    const next = automation.agent.kind ? automation.agent : null;
    const agent = desk && next ? deskAgentText(desk.agents, next.kind, next.model ?? null) : null;
    return { id: bot.id, name: face?.name ?? t("automationScreen.botGone"), face, agent, off: !deskOn(desk) };
  }, [automation.bot, automation.agent, desk, t]);
}

function RunnerFace({ runner }: { runner: RunnerView }) {
  return runner.face ? <BotFace bot={runner.face} size="line" /> : <BotFace name={runner.name} size="line" />;
}

/** `기본 폴더`, `hide · 새 워크트리`: where a run works; the row's logo names the agent. */
function Where({ automation }: { automation: Automation }) {
  const { t } = useInterfaceTranslation();
  if (!automation.folder) return null;
  const folder = automation.folder.default ? t("automationScreen.ownFolder") : lastName(automation.folder.path);
  return (
    <>
      <span className="max-w-(--size-mission-table-project) shrink-0 truncate" title={automation.folder.path}>{folder}</span>
      {automation.folder.worktree ? <span className="shrink-0">· {t("automationScreen.worktree")}</span> : null}
    </>
  );
}

function lastName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** ▶ 지금 실행 (B19): refused while a run goes, which the button says on hover. */
function RunNowButton({ automation, actions, icon = false }: { automation: Automation; actions: Actions; icon?: boolean }) {
  const { t } = useInterfaceTranslation();
  const label = icon ? t("automationScreen.runNowNamed", { name: automation.name }) : t("automationScreen.runNow");
  const button = (
    <Button
      variant={icon ? "row-action" : "secondary"}
      size={icon ? "icon-xs" : "sm"}
      aria-label={label}
      disabled={automation.running}
      onClick={() => actions.automation("run", automation.id)}
      data-automation-run-now={automation.id}
    >
      <PlayIcon aria-hidden="true" />
      {icon ? null : t("automationScreen.runNow")}
    </Button>
  );
  // A disabled button takes no pointer, so its hint hangs on the box around it.
  return <Hint label={automation.running ? t("automationScreen.runGoing") : label}><span className="flex">{button}</span></Hint>;
}

/**
 * An automation's detail (B11, B25-B27, B30): back to the table, its name
 * and actions; its task, schedule, next run, folder and agent; its runs. A
 * run opened from the list shows its terminal in place of the facts (B16,
 * B17). Opening it marks its runs seen (B11).
 */
/**
 * Where an automation's detail stands, which decides only where its way back and its `편집` lead: the automation screen
 * (its `‹ 자동화` back to the table, `편집` its form in place), or a bot's room, whose right side draws the way back
 * (`‹ 개요`) and whose `편집` stands the form in a dialog over the bot (mission-135 bot-side-automation).
 */
export type AutomationDetailPlace = { onBack: (() => void) | null; onEdit: () => void; /** The automation's delete was confirmed: where the detail stood moves on. */ onRemoved: () => void };

const ON_SCREEN: AutomationDetailPlace = {
  onBack: () => useUiStore.getState().setAutomations({ selected: null, run: null }),
  onEdit: () => useUiStore.getState().setAutomations({ form: "edit" }),
  onRemoved: () => useUiStore.getState().setAutomations({ selected: null, run: null, form: null }),
};

/** One automation's detail: its facts, its task and its runs, or the run `run` (B11, B14-B17); the screen's and a bot room's right side's. */
export function AutomationDetail({ automation, run, actions, place = ON_SCREEN }: { automation: Automation; run: number | null; actions: Actions; place?: AutomationDetailPlace }) {
  const live = useShellStore((s) => s.connection === "live");
  const unseen = automation.unseen > 0;
  // Seen once the detail shows its runs, and again when a run ends while it shows (B11, B14).
  useEffect(() => {
    if (live && unseen) actions.automation("seen", automation.id);
  }, [actions, automation.id, unseen, live]);
  const shown = run === null ? null : automation.records.find((record): record is Extract<AutomationRecord, { kind: "run" }> => record.kind === "run" && record.number === run) ?? null;
  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col" aria-label={automation.name} data-automation-detail={automation.id}>
      {shown ? <RunView key={shown.number} automation={automation} run={shown} actions={actions} /> : run !== null ? <Skeleton /> : <Facts automation={automation} actions={actions} place={place} />}
    </section>
  );
}

function BackButton({ label, onBack }: { label: string; onBack: () => void }) {
  return (
    <Button variant="text" size="sm" className="-ml-xs gap-xxs px-xs" onClick={onBack} data-automation-back="true">
      <ChevronLeftIcon aria-hidden="true" />
      <span className="max-w-(--size-mission-table-project) truncate">{label}</span>
    </Button>
  );
}

function Facts({ automation, actions, place }: { automation: Automation; actions: Actions; place: AutomationDetailPlace }) {
  const words = useWords();
  const { t } = words;
  const folder = automation.folder;
  const runner = useRunner(automation);
  const canOpenFolder = folder !== undefined && hostBridge() !== null && actions.onCoreMachine();
  const agent = [agentProductName(automation.agent.kind), automation.agent.model ?? t("desk.bar.default"), automation.agent.effort].filter(Boolean).join(" · ");
  const runCount = automation.records.filter((record) => record.kind === "run").length;
  // Its own folder reads `~/hide/automations/<이름>-<id>` as the form named it, so the name at its end is not cut (B5).
  const ownRoot = useShellStore((s) => s.automations?.own_folder_root);
  const back = useRef<HTMLDivElement>(null);
  // Opened from the table, the keys land in the detail, so Escape-less keyboard use goes on from its first action (B38).
  // In a bot's room the way back is the right side's own (`‹ 개요`), which takes the keys there.
  const onBack = place.onBack;
  useEffect(() => {
    if (!onBack) return;
    const active = document.activeElement;
    if (!active || active === document.body || !active.isConnected) back.current?.querySelector<HTMLElement>("button")?.focus();
  }, [onBack]);
  return (
    <>
      {/* Only the actions stay put; a task of any length scrolls with the facts and runs under it. */}
      <div ref={back} className="flex shrink-0 flex-wrap items-center gap-x-sm gap-y-xs px-lg pt-sm pb-md" data-automation-detail-bar="true">
        {onBack ? <BackButton label={t("automationScreen.back")} onBack={onBack} /> : null}
        <span className={cn("flex min-w-0 flex-1 flex-wrap items-center gap-xs", onBack && "justify-end")}>
          <RunNowButton automation={automation} actions={actions} />
          {/* A once automation whose time was taken has none left to pause for; [편집] with a new date turns it on again (S-3). */}
          {onceTaken(automation) ? null : automation.paused ? (
            <Button variant="secondary" size="sm" onClick={() => actions.automation("resume", automation.id)} data-automation-resume={automation.id}>
              <PlayIcon aria-hidden="true" />
              {t("automationScreen.resume")}
            </Button>
          ) : (
            <Button variant="secondary" size="sm" onClick={() => actions.automation("pause", automation.id)} data-automation-pause={automation.id}>
              <PauseIcon aria-hidden="true" />
              {t("automationScreen.pause")}
            </Button>
          )}
          <Button variant="secondary" size="sm" onClick={place.onEdit} data-automation-edit={automation.id}>
            <PencilIcon aria-hidden="true" />
            {t("automationScreen.edit")}
          </Button>
          {canOpenFolder ? (
            <Button variant="secondary" size="sm" onClick={() => folder && actions.openOwnedFile(folder.path)} data-automation-open-folder={automation.id}>
              <FolderOpenIcon aria-hidden="true" />
              {t("automationScreen.openFolder")}
            </Button>
          ) : null}
          <RemoveButton automation={automation} actions={actions} onRemoved={place.onRemoved} />
        </span>
      </div>
      {/* Narrow: one column that scrolls as a whole (name, facts, the task cut short, runs). Wide: the runs in the left column and the facts with the task in the fixed right one, each scrolling on its own (operator choice 2026-12-02). */}
      <div className="flex min-h-0 flex-1 flex-col gap-lg overflow-y-auto px-lg pb-lg missions-split:grid missions-split:grid-cols-[minmax(0,1fr)_var(--size-mission-list)] missions-split:grid-rows-[auto_minmax(0,1fr)] missions-split:gap-x-lg missions-split:overflow-hidden" data-automation-detail-body="true">
        <div className="flex min-w-0 shrink-0 items-start gap-md missions-split:col-start-1 missions-split:row-start-1" data-automation-detail-head="true">
          <span className="flex pt-xxs">{runner ? <RunnerFace runner={runner} /> : <AgentLogo agent={automation.agent.kind} />}</span>
          <div className="flex min-w-0 flex-1 flex-col gap-xs">
            <h1 className="flex min-w-0 items-center gap-xs">
              <span className="min-w-0 truncate text-headline font-semibold text-foreground" title={automation.name}>{automation.name}</span>
              <StateBadge automation={automation} />
            </h1>
            {automation.recent_spend ? <p className="text-caption tabular-nums text-muted-foreground" data-automation-recent-spend={automation.recent_spend.runs}>{recentSpendText(automation.recent_spend, words.language, t)}</p> : null}
            {automation.bot && automation.thread ? <ThreadLineOf automation={automation} thread={automation.thread} actions={actions} /> : null}
          </div>
        </div>
        <div className="flex min-w-0 shrink-0 flex-col gap-lg missions-split:col-start-2 missions-split:row-span-2 missions-split:row-start-1 missions-split:min-h-0 missions-split:shrink missions-split:overflow-hidden" data-automation-detail-side="true">
          <dl className="grid shrink-0 grid-cols-2 gap-px overflow-hidden rounded-lg border border-border bg-border missions-split:grid-cols-1" data-automation-facts="true">
            <Fact label={t("automationScreen.detail.schedule")}>
              <span className="flex min-w-0 items-center gap-xs">
                {isOnce(automation) ? <ClockIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-automation-once" /> : <RepeatIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />}
                <span className="truncate">{scheduleWithDate(automation.reads_as, words.language, t)}</span>
              </span>
            </Fact>
            <Fact label={t("automationScreen.detail.next")}><NextTime automation={automation} words={words} /></Fact>
            {runner ? (
              <>
                <Fact label={t("automationScreen.detail.bot")}>
                  <span className="flex min-w-0 items-center gap-xs" data-automation-bot={runner.id}><RunnerFace runner={runner} /><span className="truncate">{runner.name}</span>{runner.off ? <Badge>{t("automationScreen.botOff")}</Badge> : null}</span>
                </Fact>
                <Fact label={t("automationScreen.detail.agent")}>
                  <span className="truncate">{automation.bot?.agent ? runner.agent : `${t("automationScreen.detail.botOwn")}${runner.agent ? ` · ${runner.agent}` : ""}`}</span>
                </Fact>
              </>
            ) : folder ? (
              <>
                <Fact label={t("automationScreen.detail.folder")}>
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate">{folder.default ? t("automationScreen.ownFolder") : lastName(folder.path)}{folder.worktree ? ` · ${t("automationScreen.worktree")}` : ""}</span>
                    <span className="truncate font-mono text-micro text-muted-foreground" title={folder.path} data-automation-folder-path="true">{shownOwnFolder(ownRoot, folder.path)}</span>
                  </span>
                </Fact>
                <Fact label={t("automationScreen.detail.agent")}>
                  <span className="flex min-w-0 items-center gap-xs"><AgentMark kind={automation.agent.kind} /><span className="truncate">{agent}</span></span>
                </Fact>
              </>
            ) : null}
          </dl>
          <TaskBox task={automation.task} />
          {automation.bot && automation.method ? <MethodBox method={automation.method} /> : null}
        </div>
        <section className="flex min-w-0 flex-col gap-xs missions-split:col-start-1 missions-split:row-start-2 missions-split:min-h-0" aria-label={t("automationScreen.detail.runs")}>
          <h2 className="flex shrink-0 items-center gap-xs text-subhead font-semibold text-foreground">
            {t("automationScreen.detail.runs")}
            {runCount > 0 ? <Badge className="tabular-nums">{runCount}</Badge> : null}
          </h2>
          <Runs automation={automation} actions={actions} words={words} />
        </section>
      </div>
    </>
  );
}

/**
 * The task as the operator wrote it, in a box of its own. Wide, the box takes
 * what the side column has left and scrolls inside it. Narrow, the task is cut
 * to four lines with a fade at the cut, and `더 보기` unfolds it in place
 * and `접기` folds it back, so the runs below stay in the first screen.
 */
function TaskBox({ task }: { task: string }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const [cut, setCut] = useState(false);
  const text = useRef<HTMLParagraphElement>(null);
  // Cut only while folded: a clamped paragraph holds more than it shows, and an unfolded one is the whole.
  useLayoutEffect(() => {
    const box = text.current;
    if (!box || open) return undefined;
    const measure = () => setCut(box.scrollHeight > box.clientHeight + 1);
    measure();
    const sized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    sized?.observe(box);
    return () => sized?.disconnect();
  }, [task, open]);
  return (
    <section className="flex min-w-0 flex-col gap-xs missions-split:min-h-0 missions-split:flex-1" aria-label={t("automationScreen.detail.task")}>
      <h2 className="text-micro text-muted-foreground">{t("automationScreen.detail.task")}</h2>
      <div className="min-w-0 rounded-lg border border-border px-md py-sm missions-split:min-h-0 missions-split:flex-1 missions-split:overflow-y-auto" data-automation-task-box="true">
        <p ref={text} className={cn("whitespace-pre-wrap break-words text-body text-subtle-foreground missions-split:line-clamp-none missions-split:mask-none", !open && "line-clamp-4", !open && cut && "mask-b-from-60%")} data-automation-task="true" data-automation-task-cut={!open && cut ? "true" : undefined}>{task}</p>
      </div>
      {cut || open ? (
        <Button variant="text" size="inline" className="gap-xxs self-start text-caption text-muted-foreground missions-split:hidden" aria-expanded={open} onClick={() => setOpen(!open)} data-automation-task-toggle={open ? "open" : "folded"}>
          {open ? t("automationScreen.detail.taskLess") : t("automationScreen.detail.taskMore")}
          {open ? <ChevronUpIcon aria-hidden="true" /> : <ChevronDownIcon aria-hidden="true" />}
        </Button>
      ) : null}
    </section>
  );
}

/**
 * A bot automation's check method under its 지침 (round-3 decision 26): the line its card's 확인 shows, its steps, and when a
 * run counts as 못 봄, as the card's 자세히 opens them.
 */
function MethodBox({ method }: { method: AutomationMethod }) {
  const { t } = useInterfaceTranslation();
  return (
    <section className="flex min-w-0 shrink-0 flex-col gap-xs" aria-label={t("automationScreen.form.method")} data-automation-method="true">
      <h2 className="text-micro text-muted-foreground">{t("automationScreen.form.method")}</h2>
      <div className="flex min-w-0 flex-col gap-xxs rounded-lg border border-border px-md py-sm text-body text-subtle-foreground">
        <p className="min-w-0 break-keep text-foreground">{method.line}</p>
        {method.steps && method.steps.length > 0 ? (
          <ol className="flex min-w-0 list-decimal flex-col gap-xxs pl-lg text-caption">
            {method.steps.map((step, index) => <li key={index} className="min-w-0 whitespace-pre-wrap">{step}</li>)}
          </ol>
        ) : null}
        {method.miss ? <p className="min-w-0 text-caption" data-automation-method-miss="true"><span className="font-semibold text-foreground">{t("autoCard.miss")}</span> · {method.miss}</p> : null}
      </div>
    </section>
  );
}

/** One fact of the detail's card: its quiet name over its value. */
function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-xxs bg-background px-md py-sm">
      <dt className="text-micro text-muted-foreground">{label}</dt>
      <dd className="min-w-0 text-body text-foreground">{children}</dd>
    </div>
  );
}

/**
 * The run list (B16-B18, B20-B22): newest first, each record's time, mark
 * and words, a manual or missed run tagged, a run talked to again or whose
 * conversation is gone said so. A run opens its terminal; a finished one
 * asks the core to open its conversation again (B17).
 */
function Runs({ automation, actions, words }: { automation: Automation; actions: Actions; words: Words }) {
  const { t } = words;
  const box = useRef<HTMLDivElement>(null);
  if (automation.records.length === 0) return <p className="rounded-lg border border-dashed border-border px-md py-md text-caption text-muted-foreground" data-automation-runs="empty">{t("automationScreen.detail.noRuns")}</p>;
  const step = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const rows = Array.from(box.current?.querySelectorAll<HTMLElement>("[data-automation-run-open]") ?? []);
    const index = rows.findIndex((row) => row === document.activeElement);
    const next = rows[index < 0 ? 0 : index + (event.key === "ArrowDown" ? 1 : -1)];
    if (!next) return;
    event.preventDefault();
    next.focus();
  };
  return (
    <div ref={box} className="flex flex-col divide-y divide-border overflow-hidden rounded-lg border border-border missions-split:min-h-0 missions-split:overflow-y-auto" onKeyDown={step} data-automation-runs={automation.records.length}>
      {automation.records.map((record, index) => <RunRow key={record.kind === "run" ? `run-${record.number}` : `${record.kind}-${index}`} automation={automation} record={record} actions={actions} words={words} />)}
    </div>
  );
}

/** A bot automation's line to its one thread (round-3, automation and thread both ways), its replies and time from the row the window holds. */
function ThreadLineOf({ automation, thread, actions }: { automation: Automation; thread: NonNullable<Automation["thread"]>; actions: Actions }) {
  const zone = useShellStore((s) => s.automations?.zone);
  const row = useShellStore((s) => s.deskThreads?.rows.find((one) => one.number === thread.number) ?? s.deskThreads?.live_rows.find((one) => one.number === thread.number) ?? null);
  return (
    <div className="min-w-0 pt-xs" data-automation-thread-line={automation.id}>
      <AutomationThreadLine kind={autoKind(automation)} thread={thread.number} row={row} zone={zone} onOpen={() => actions.openDeskThread(thread.number, thread.bot)} />
    </div>
  );
}

function recordWhen(record: AutomationRecord): number | null {
  if (record.kind === "run") return record.due_unix_ms ?? record.started_at_unix_ms;
  return lineTime(record);
}

function RunRow({ automation, record, actions, words }: { automation: Automation; record: AutomationRecord; actions: Actions; words: Words }) {
  const { t } = words;
  const when = recordWhen(record);
  const whenWords = when === null ? null : whenText(when, words.now, words.zone, words.language, t);
  const shown = recordText(record, words.now, words.zone, words.language, t);
  // What the run's agent opened that the operator has not looked at (operator decision 2026-11-21).
  const paneId = record.kind === "run" ? record.pane_id : undefined;
  const look = useShellStore((s) => (paneId ? s.agents.find((row) => row.pane_id === paneId)?.look : undefined));
  const body = (
    <>
      {whenWords ? <span className="w-(--size-mission-table-project) shrink-0 truncate text-caption tabular-nums text-subtle-foreground">{whenWords}</span> : null}
      <span className="flex min-w-0 flex-1 items-center gap-xs">
        <RecordWords tone={shown.tone} text={shown.text} />
        {record.kind === "run" ? <RunTags run={record} /> : null}
        {look && paneId ? <LookChip look={look} onOpen={() => actions.openLook(paneId, look)} /> : null}
      </span>
      {record.kind === "run" && record.spend ? <RunSpend spend={record.spend} words={words} /> : null}
    </>
  );
  const data = { "data-automation-record": record.kind, "data-automation-record-number": record.kind === "run" ? record.number : undefined, "data-automation-run-state": record.kind === "run" ? record.state : undefined, "data-automation-run-reason": record.kind === "run" ? record.reason : undefined };
  // A bot automation's run is its post: it opens its thread in the bot's room, and one whose thread is gone opens nothing (PRD bot-automation B13).
  const thread = automation.bot ? shown.thread : undefined;
  if (record.kind !== "run" || (automation.bot && thread === undefined)) return <div className={cn("flex min-w-0 items-center gap-md px-md py-sm", shown.gone && "opacity-(--opacity-dimmed)")} {...data}>{body}</div>;
  // The run's view opens a finished run's conversation again as it arrives (B17).
  // A run opens its thread at its own message (round-3, automation and thread both ways).
  const open = () => (thread !== undefined ? actions.openDeskThread(thread, shown.bot, shown.item !== undefined ? { item: shown.item, exact: true } : {}) : actions.openAutomation(automation.id, record.number));
  const label = thread !== undefined ? t("automationScreen.run.openThread", { thread }) : t("automationScreen.run.open", { when: whenWords ?? "" });
  return (
    <div className="relative flex min-w-0" {...data}>
      <RowOverlayButton className="rounded-none" aria-label={label} onClick={open} data-automation-run-open={record.number} data-automation-thread={thread} />
      <div className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-md px-md py-sm">
        {body}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
      </div>
    </div>
  );
}

/** What a run's conversation spent, `토큰 12.3K`, once the ledger read it (B39). */
function RunSpend({ spend, words }: { spend: AutomationSpend; words: Words }) {
  return <span className="shrink-0 text-caption tabular-nums text-muted-foreground" data-automation-run-spend={spend.tokens}>{spendText(spend, words.language, words.t)}</span>;
}

/** `수동`, `놓친 회차`, `이어서 대화 중`, `대화를 찾을 수 없음` (B17-B20). */
function RunTags({ run }: { run: AutomationRun }) {
  const { t } = useInterfaceTranslation();
  const tags: [string, string][] = [];
  if (run.trigger === "manual") tags.push(["manual", t("automationScreen.run.manual")]);
  if (run.trigger === "missed") tags.push(["missed", t("automationScreen.run.missed")]);
  if (run.opened) tags.push(["opened", t("automationScreen.run.opened")]);
  if (run.conversation_missing) tags.push(["missing", t("automationScreen.run.conversationMissing")]);
  return (
    <>
      {tags.map(([kind, text]) => (
        <Badge key={kind} variant="outline" className={kind === "opened" ? "text-agent-working" : undefined} data-automation-run-tag={kind}>{text}</Badge>
      ))}
    </>
  );
}

/** The pane a run's terminal is, wherever its tab is; none until the core has it. */
function paneRowOf(rest: SnapshotRest | null, paneId: string | undefined): PaneRow | null {
  return placeOf(rest, paneId)?.pane ?? null;
}

/** The pane a run's terminal is and the tab that holds it, whose desk keeps what the run's agent opened. */
function placeOf(rest: SnapshotRest | null, paneId: string | undefined): { pane: PaneRow; tabId: string | null } | null {
  if (!paneId) return null;
  for (const workspace of catalogWorkspaces(rest)) {
    for (const checkout of workspace.checkouts) {
      for (const tab of checkout.tabs) {
        const pane = tab.panes.find((row) => row.id === paneId);
        if (pane) return { pane, tabId: tab.id ?? null };
      }
    }
  }
  return null;
}

/**
 * Whether the desk in front is the run's tab's and holds something (the
 * core places the run's summary card on it, so any desk of a run's tab does):
 * the window moved the core's focus to the run's pane (`showAutomationRunPane`),
 * so the front Workspace's desk is the one its agent opened Views on.
 */
function useRunDesk(tabId: string | null): boolean {
  return useShellStore((s) => {
    const view = workspaceViewOf(s.rest);
    return tabId !== null && view?.tray.tab_id === tabId && (view.layout?.display_count ?? 0) > 0;
  });
}

/**
 * A run's terminal in the automation screen (B16-B18): the run going, live
 * and typed into, with [■ 멈추기]; a finished one's conversation opened
 * again, until it sleeps by Hide's sleep rules, when a press opens it again.
 * While it shows, the core keeps it open (`automation_run_viewing`, B15).
 */
function RunView({ automation, run, actions }: { automation: Automation; run: Extract<AutomationRecord, { kind: "run" }>; actions: Actions }) {
  const words = useWords();
  const { t } = words;
  const live = useShellStore((s) => s.connection === "live");
  const going = run.state === "running" || run.state === "starting";
  const pane = useShellStore((s) => paneRowOf(s.rest, run.pane_id));
  const tabId = useShellStore((s) => placeOf(s.rest, run.pane_id)?.tabId ?? null);
  const desk = useRunDesk(tabId);
  const opening = useRunOpening(automation.id, run.number);
  // The run's pane takes the core's focus as it arrives, so its desk is the one in front; however the screen is
  // left, the leaving names the pane the operator was on, which the core gives the focus back to unless a press
  // since moved it elsewhere (operator decision 2026-11-21).
  const paneId = pane?.id ?? null;
  const before = useRef<string | null>(null);
  useEffect(() => {
    if (!live || !paneId) return;
    const rest = useShellStore.getState().rest;
    const focused = rest ? focusedPaneOf(rest) : null;
    if (before.current === null && focused !== paneId) before.current = focused;
    actions.showAutomationRunPane(paneId);
  }, [actions, live, paneId]);
  // Arriving at a finished run whose terminal is closed is a press on it, which opens its conversation again (B17);
  // once here, a terminal that slept waits for [다시 열기] (B18).
  const openable = !going && !pane && !run.pane_id && !run.opened && run.resumable && !run.conversation_missing;
  const arrived = useRef(false);
  useEffect(() => {
    if (arrived.current || !live) return;
    arrived.current = true;
    if (openable) opening.open();
  }, [live, openable, opening]);
  // Said again well inside the core's hold, so a terminal watched longer than it stays open (B15).
  useEffect(() => (live ? sayViewing((on) => actions.automationRunViewing(automation.id, run.number, on, on ? null : before.current)) : undefined), [actions, automation.id, run.number, live]);
  const shown = recordText(run, words.now, words.zone, words.language, t);
  const when = whenText(run.due_unix_ms ?? run.started_at_unix_ms, words.now, words.zone, words.language, t);
  let body: ReactNode;
  if (pane) body = <RunTerminal pane={pane} actions={actions} />;
  else if (run.conversation_missing || (!going && !run.resumable)) body = <Line data="unavailable">{run.conversation_missing ? t("automationScreen.run.conversationMissing") : t("automationScreen.run.noConversation")}</Line>;
  else if (going || run.opened || opening.state.kind === "asking") body = <Line data="opening">{t("automationScreen.run.opening")}</Line>;
  else {
    const refused = opening.state.kind === "refused" ? opening.state.code : null;
    body = (
      <div className="flex flex-col items-start gap-sm px-lg py-md" data-automation-run-terminal="closed" data-automation-run-refusal={refused ?? undefined}>
        <p className={cn("text-caption", refused ? "text-destructive" : "text-muted-foreground")} role={refused ? "alert" : undefined}>
          {refused === null ? t("automationScreen.run.closed") : refused === "automation_opening" ? t("automationScreen.run.openingAnother") : t("automationScreen.run.openRefused")}
        </p>
        <Button variant="secondary" size="sm" onClick={opening.open} data-automation-run-reopen={run.number}>{t("automationScreen.run.reopen")}</Button>
      </div>
    );
  }
  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-x-sm gap-y-xs border-b border-border px-lg py-sm" data-automation-run-head={run.number} data-automation-run-state={run.state}>
        <BackButton label={automation.name} onBack={() => useUiStore.getState().setAutomations({ run: null })} />
        <h1 className="shrink-0 text-subhead font-semibold">{t("automationScreen.run.title", { when })}</h1>
        <span className="flex min-w-0 flex-1 items-center gap-xs">
          <RecordWords tone={shown.tone} text={shown.text} />
          <RunTags run={run} />
        </span>
        {run.spend ? <RunSpend spend={run.spend} words={words} /> : null}
        {going ? (
          <Button variant="secondary" size="sm" onClick={() => actions.automationRunStop(automation.id, run.number)} data-automation-run-stop={run.number}>
            <SquareIcon aria-hidden="true" className="fill-current" />
            {t("automationScreen.run.stop")}
          </Button>
        ) : null}
      </div>
      {/* Pair view's shape from the start: the terminal on the left, on the right what the run's agent opened, else the run's summary (operator decision 2026-11-21). */}
      <div className="flex min-h-0 min-w-0 flex-1" data-automation-run-body={run.number}>
        <div className="flex min-h-0 min-w-0 flex-1 basis-0 flex-col" data-automation-run-side="terminal">{body}</div>
        <div className="flex min-h-0 min-w-0 flex-1 basis-0 flex-col border-l border-border bg-card" role="region" aria-label={desk ? t("panes.lane.documents") : t("automationScreen.run.summary")} data-automation-run-side={desk ? "desk" : "summary"} data-view-area={desk ? "true" : undefined}>
          {desk ? <ViewAreas actions={actions} /> : <RunSummary automation={automation} run={run} going={going} actions={actions} pressable={false} />}
        </div>
      </div>
    </>
  );
}

/**
 * Asks the core to open a finished run's conversation again (B17, B18) and
 * waits for its answer: one opening of an automation starts at a time, so a
 * second is refused `automation_opening`, which the run view says. While the
 * call waits the view reads as opening; the section then says what opened.
 */
function useRunOpening(id: string, run: number): { state: RunOpeningState; open: () => void } {
  const [state, setState] = useState<RunOpeningState>({ kind: "idle" });
  const open = useCallback(() => {
    setState({ kind: "asking" });
    void callAutomations({ call: "run_open", id, run }).then((answer) => {
      // A dropped socket says nothing about the run; the next press asks again.
      setState(answer.ok || answer.code === "socket_closed" ? { kind: "idle" } : { kind: "refused", code: answer.code });
    });
  }, [id, run]);
  return useMemo(() => ({ state, open }), [state, open]);
}

type RunOpeningState = { kind: "idle" } | { kind: "asking" } | { kind: "refused"; code: string };

function Line({ data, children }: { data: string; children: ReactNode }) {
  return <p className="px-lg py-md text-caption text-muted-foreground" data-automation-run-terminal={data}>{children}</p>;
}

/** The run's pane as the canvas draws one, its header, marks and sleep included; the run owns its life, so the head has no menu and no ✕. */
function RunTerminal({ pane, actions }: { pane: PaneRow; actions: Actions }) {
  const transport = useShellStore((s) => s.rest?.terminal?.panes?.find((row) => row.pane_id === pane.id));
  const scale = useShellStore((s) => s.rest?.ui_state?.pane_text_scales?.[pane.id] ?? 1);
  const agent = useShellStore((s) => s.agents.find((row) => row.pane_id === pane.id));
  const focused = useShellStore((s) => (s.rest ? focusedPaneOf(s.rest) === pane.id : false));
  const props = useMemo(() => agentProps(agent), [agent]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-automation-run-terminal="pane" data-automation-run-pane={pane.id}>
      <PaneView pane={pane} transport={transport} focused={focused} scale={scale} actions={actions} {...props} paneCount={1} zoomed={false} owned />
    </div>
  );
}

/**
 * Delete (B27, design principle 6): a confirm naming what goes and what
 * stays, with the run going said; no button is the default.
 */
function RemoveButton({ automation, actions, onRemoved }: { automation: Automation; actions: Actions; onRemoved: () => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="ghost" size="sm" onClick={() => setOpen(true)} data-automation-remove={automation.id}>
        <Trash2Icon aria-hidden="true" />
        {t("automationScreen.remove")}
      </Button>
      <AutomationRemoveDialog
        automation={automation}
        open={open}
        onOpenChange={setOpen}
        onConfirm={() => {
          actions.automation("remove", automation.id);
          onRemoved();
        }}
      />
    </>
  );
}
