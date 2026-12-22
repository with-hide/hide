import type { TFunction } from "i18next";
import { onceText, onceTaken, pauseReasonText, scheduleText, wallDay, wallTime, whenText } from "./automationWords";
import type { InterfaceLanguage } from "./i18n/locale";
import { withParticle } from "./i18n/particle";
import type { Automation, AutomationDraftCard, AutomationRunMark, DeskItem, AutomationNotify, AutomationOutcome, AutomationPauseReason } from "./snapshot";

// A bot automation as its room draws it (round-3, mission-169 scenarios S1-S18): the card that stands in the conversation,
// the 자동화 tab's row that is that card folded, the tab's four groups, and the question Hide places at the bottom of the
// bot's conversation. Every value is the core's `automations` section; this module only decides which group, mark and
// words those values read as, once, for the desktop and the phone alike.

type Translate = TFunction<"translation">;

/** What a card, a row and the room's lines read an automation from: the phone's projection carries these too. */
export type AutoFacts = Pick<Automation, "id" | "name" | "schedule" | "next_run_at_unix_ms" | "paused" | "running" | "thread" | "origin" | "notify" | "until" | "outcomes" | "ended_at_unix_ms" | "again_at_unix_ms" | "woke"> &
  Partial<Pick<Automation, "reads_as" | "done" | "task" | "method">> & { records?: readonly { kind: string; started_at_unix_ms?: number }[] };

/** The choice its schedule reads as: the core's `reads_as`, which the phone gets as `schedule` itself. */
const readsAs = (automation: AutoFacts) => automation.reads_as ?? automation.schedule;

/** Whether it repeats, or wakes at one time: a once time and a bot's follow-up (정한 것 16, 29). It decides words; its mark is the one bolt (operator 2026-12-23). */
export type AutoKind = "repeat" | "clock";

/** The tab's groups in the order they stand (정한 것 11, 33; operator 2026-12-20, option A): 할 말 있음, 켜짐, 꺼짐, 끝남 (folded). */
export type AutoGroup = "say" | "on" | "off" | "ended";
export const AUTO_GROUPS: readonly AutoGroup[] = ["say", "on", "off", "ended"];

/** A row's dot: the operator's turn (orange), a found last run (green), at rest, off or stopped quietly (dimmed), ended. */
export type AutoMark = "ask" | "read" | "rest" | "off" | "end";

/** A card's state: registered and on, off (its switch off or stopped), or ended by itself. */
export type AutoState = "made" | "off" | "ended";

export function autoKind(automation: Pick<Automation, "schedule">): AutoKind {
  // A wait that wakes once is a follow-up, as a once time is; one that wakes each time repeats.
  const schedule = automation.schedule;
  return schedule.kind === "once" || (schedule.kind === "wait" && !schedule.repeat) ? "clock" : "repeat";
}

/** It ended by itself (its day passed, a run reported done) or, once, its one time ran and is over. */
export function autoEnded(automation: Pick<AutoFacts, "ended_at_unix_ms" | "schedule" | "paused" | "next_run_at_unix_ms" | "running" | "thread" | "again_at_unix_ms">): boolean {
  if (automation.ended_at_unix_ms != null) return true;
  // A once time whose run still calls or asks, or that is called again later, has not ended.
  return onceTaken(automation) && !automation.running && !automation.thread?.ask && automation.again_at_unix_ms == null;
}

/** A stop the operator made, or the thread they deleted (round-3 decision 22), rings nothing; every other stop is their turn. */
export function quietPause(reason: AutomationPauseReason): boolean {
  return reason === "operator" || reason === "thread_deleted";
}

export function autoState(automation: AutoFacts): AutoState {
  if (autoEnded(automation)) return "ended";
  return automation.paused ? "off" : "made";
}

/** Where its finding goes; absent reads `found` (round-3 decision 6). */
export function autoNotify(automation: Pick<AutoFacts, "notify">): AutomationNotify {
  return automation.notify ?? "found";
}

/**
 * Its dot (정한 것 33): the operator's turn while its thread asks or it stopped for a person; green while its last run found
 * something the main bot says, which counts in no unread number; dimmed while it is off or stopped quietly.
 */
export function autoMark(automation: AutoFacts): AutoMark {
  if (autoEnded(automation)) return "end";
  if (automation.thread?.ask) return "ask";
  if (automation.paused) return quietPause(automation.paused.reason) ? "off" : "ask";
  if (automation.outcomes?.last?.outcome === "found" && autoNotify(automation) !== "collect") return "read";
  return "rest";
}

/** Whether a run of it ever went: a thread, a report, or (an older one) the runs its book keeps. */
function hasRun(automation: AutoFacts): boolean {
  return automation.thread != null || automation.outcomes?.last != null || ranBefore(automation);
}

/** Runs its book keeps from before reports (S20): one made before one thread per automation, which has no thread yet. */
function ranBefore(automation: AutoFacts): boolean {
  return automation.thread == null && (automation.records?.some((record) => record.kind === "run") ?? false);
}

/**
 * Its group (정한 것 11, 33; operator 2026-12-20, option A): 할 말 있음 while its mark asks or says, 끝남 once ended, 꺼짐 while
 * the operator turned it off or deleted its thread, 켜짐 for the rest, whether it ran yet or not.
 */
export function autoGroup(automation: AutoFacts): AutoGroup {
  const mark = autoMark(automation);
  if (mark === "end") return "ended";
  if (mark === "ask" || mark === "read") return "say";
  return mark === "off" ? "off" : "on";
}

/** When it runs on its own next: a call put off's new time, else its next time; none while off, ended or waiting on a condition. */
export function autoNext(automation: AutoFacts): number | null {
  if (autoEnded(automation) || automation.paused) return null;
  return automation.again_at_unix_ms ?? automation.next_run_at_unix_ms ?? null;
}

/** The soonest first; one with no next time (a wait) after them, in the core's order. */
export function bySoonest<A extends AutoFacts>(automations: readonly A[]): A[] {
  return automations
    .map((automation, at) => ({ automation, at, next: autoNext(automation) }))
    .sort((a, b) => (a.next ?? Infinity) - (b.next ?? Infinity) || a.at - b.at)
    .map((one) => one.automation);
}

/** The automations in their groups: 켜짐 the soonest first, the others in the core's order. */
export function autoGroups<A extends AutoFacts>(automations: readonly A[]): Record<AutoGroup, A[]> {
  const groups: Record<AutoGroup, A[]> = { say: [], on: [], off: [], ended: [] };
  for (const automation of automations) groups[autoGroup(automation)].push(automation);
  groups.on = bySoonest(groups.on);
  return groups;
}

/** 개요's 다가오는 자동화: up to `count` that will run on their own, the soonest first. */
export function upcomingAutomations<A extends AutoFacts>(automations: readonly A[], count: number): A[] {
  return bySoonest(automations.filter((automation) => autoNext(automation) !== null)).slice(0, count);
}

export type Words = { t: Translate; language: InterfaceLanguage; zone: string | undefined; now: number };

/** `MM-DD` of a `YYYY-MM-DD` day. */
const monthDay = (day: string): string => day.slice(5);

/** The card's 언제 line, and the folded card's one line: how often and its next time, a once time, or stopped. */
export function whenLine(automation: AutoFacts, words: Words): string {
  const { t, language, zone, now } = words;
  const schedule = automation.schedule;
  // A call put off (`30분 뒤에 다시`) says when it rings again, which its own time no longer is (S7).
  if (automation.again_at_unix_ms != null) return t("autoCard.last.again", { when: whenText(automation.again_at_unix_ms, now, zone, language, t) });
  if (schedule.kind === "once") {
    const at = automation.next_run_at_unix_ms != null ? whenText(automation.next_run_at_unix_ms, now, zone, language, t) : onceText(schedule, language, t);
    return t("autoCard.when.once", { when: at });
  }
  const often = scheduleText(readsAs(automation), language, t);
  if (autoEnded(automation)) return often;
  // A wait has no next time: its condition is its 언제 (`<PR> 머지되면 · 한 번`).
  if (schedule.kind === "wait") return automation.running ? t("autoCard.when.running", { schedule: often }) : automation.paused ? t("autoCard.when.paused", { schedule: often }) : often;
  if (automation.running) return t("autoCard.when.running", { schedule: often });
  if (automation.paused || automation.next_run_at_unix_ms == null) return t("autoCard.when.paused", { schedule: often });
  return t("autoCard.when.next", { schedule: often, next: whenText(automation.next_run_at_unix_ms, now, zone, language, t) });
}

/** The 알림 line (round-3 decision 6): the three values only. */
export function notifyText(notify: AutomationNotify, t: Translate): string {
  return t(NOTIFY_WORDS[notify]);
}

export const NOTIFY_VALUES: readonly AutomationNotify[] = ["found", "collect", "call"];
const NOTIFY_WORDS = { found: "autoCard.notify.found", collect: "autoCard.notify.collect", call: "autoCard.notify.call" } as const;
export const NOTIFY_NAMES = { found: "autoCard.notify.found", collect: "autoCard.notify.collect", call: "autoCard.notify.callName" } as const;
export const NOTIFY_HINTS = { found: "autoCard.notifyHint.found", collect: "autoCard.notifyHint.collect", call: "autoCard.notifyHint.call" } as const;

/** The 끝 line: on until turned off, through a day, until a run reports it done, or a once time's one run. */
export function endText(automation: Pick<AutoFacts, "until" | "schedule" | "notify">, t: Translate, language: InterfaceLanguage): string {
  const until = automation.until;
  if (until && "date" in until) return t("autoCard.end.date", { date: monthDay(until.date) });
  // `<조건>이면` (decision 25): the particle turns on the condition's last sound.
  if (until && "done" in until) return t("autoCard.end.done", { condition: withParticle(until.done, "if", language) });
  // A once time, and a wait that wakes once, end with that run.
  if (autoKind(automation) === "clock") return t(autoNotify(automation) === "call" ? "autoCard.end.onceCall" : "autoCard.end.once");
  return t("autoCard.end.keep");
}

/** What a run reported, in a word, for a report that left no line of its own. */
function outcomeText(outcome: AutomationOutcome, t: Translate): string {
  return t(`autoCard.outcome.${outcome}`);
}

/**
 * The `마지막 확인` line (round-3 카드): the call standing now, the time a call asked again comes back, the last report's line and
 * time, or that no run went yet: before its first time, or, for one made before reports, since the update (S20).
 */
export function lastText(automation: AutoFacts, words: Words): string {
  const { t, language, zone, now } = words;
  if (automation.thread?.ask?.call) return t("autoCard.last.calling");
  if (automation.again_at_unix_ms != null) return t("autoCard.last.again", { when: whenText(automation.again_at_unix_ms, now, zone, language, t) });
  if (automation.running && !automation.outcomes?.last) return t("automation.next.running");
  const last = automation.outcomes?.last;
  // `마지막으로 깨운 때`: a wait's wake newer than the last report the run made.
  const woke = automation.woke;
  if (woke && (!last || woke.at_unix_ms > last.at_unix_ms)) return t("autoCard.last.woke", { when: whenText(woke.at_unix_ms, now, zone, language, t) });
  if (last) return t("autoCard.last.at", { note: last.note || outcomeText(last.outcome, t), when: whenText(last.at_unix_ms, now, zone, language, t) });
  if (ranBefore(automation)) return t("autoCard.last.update");
  if (automation.next_run_at_unix_ms != null && !automation.paused) return t("autoCard.last.first", { when: whenText(automation.next_run_at_unix_ms, now, zone, language, t) });
  return t("autoCard.last.none");
}

/** `12-17`: a day as a row names it, today's by its time. */
function dayText(at: number, now: number, zone: string | undefined, language: InterfaceLanguage, t: Translate): string {
  return wallDay(at, zone) === wallDay(now, zone) ? whenText(at, now, zone, language, t) : wallDay(at, zone).slice(5);
}

/** A row's second line (정한 것 34) and whether it asks for the eye: only values the core keeps. */
export function rowLine(automation: AutoFacts, words: Words): { text: string; turn: boolean } {
  const { t, language, zone, now } = words;
  const ask = automation.thread?.ask;
  if (ask) return { text: ask.question, turn: true };
  // One the operator turned off stands in 꺼짐 under its own lines; any other stop says why.
  if (automation.paused && automation.paused.reason !== "operator") return { text: pauseReasonText(automation.paused.reason, t), turn: !quietPause(automation.paused.reason) };
  const outcomes = automation.outcomes;
  const last = outcomes?.last;
  // What one that collects found stays in its thread: its line says it kept it there, not that it was told (S8).
  const collects = autoNotify(automation) === "collect";
  if (last && last.outcome === "found") return { text: t(collects ? "autoCard.line.collected" : "autoCard.last.at", { note: last.note || outcomeText(last.outcome, t), when: whenText(last.at_unix_ms, now, zone, language, t) }), turn: false };
  if ((outcomes?.unchecked ?? 0) > 0) return { text: t("autoCard.line.unchecked", { count: outcomes!.unchecked }), turn: false };
  if ((outcomes?.quiet ?? 0) > 0) {
    const found = outcomes!.found_at_unix_ms;
    return { text: found != null ? t(collects ? "autoCard.line.collectQuiet" : "autoCard.line.quiet", { count: outcomes!.quiet, when: dayText(found, now, zone, language, t) }) : t("autoCard.line.quietNever", { count: outcomes!.quiet }), turn: false };
  }
  if (last?.note) return { text: last.note, turn: false };
  if (autoNotify(automation) === "call") return { text: t(autoKind(automation) === "clock" ? "autoCard.line.call" : "autoCard.notify.callName"), turn: false };
  if (autoNotify(automation) === "collect") return { text: t("autoCard.notify.collect"), turn: false };
  if (!hasRun(automation)) return { text: t("autoCard.last.none"), turn: false };
  return { text: "", turn: false };
}

/** A row's second line before `rowLine`: how often it runs, `한 번`, or a wait's condition. */
export function rowOften(automation: AutoFacts, words: Words): string {
  return scheduleText(readsAs(automation), words.language, words.t);
}

/**
 * A row's right end (operator 2026-12-20, option A): `도는 중`, its next time, `23분 뒤 · 00:00` within the hour; none while
 * it is off, ended or waits on a condition.
 */
export function rowNext(automation: AutoFacts, words: Words): string | null {
  const { t, language, zone, now } = words;
  if (automation.running && !autoEnded(automation)) return t("automation.next.running");
  const next = autoNext(automation);
  if (next === null) return null;
  const minutes = Math.ceil((next - now) / 60_000);
  if (minutes > 0 && minutes <= 60) return t("autoCard.next.in", { count: minutes, time: wallTime(next, zone) });
  return whenText(next, now, zone, language, t);
}

/** How often it repeats, or a once time's date and time: what a thread's band says of when. */
export function rowWhen(automation: AutoFacts, words: Words): string {
  const { t, language, zone, now } = words;
  if (automation.schedule.kind !== "once") return scheduleText(readsAs(automation), language, t);
  // A call put off (`30분 뒤에 다시`) next rings at its new time, which the once time no longer names.
  const next = automation.again_at_unix_ms ?? automation.next_run_at_unix_ms;
  return next != null ? whenText(next, now, zone, language, t) : onceText(automation.schedule, language, t);
}

/**
 * A question Hide places at the bottom of a bot's conversation, word for word (round-3 놓치지 않기, 정한 것 9, 35, 37): a run's
 * thread asking, the automation's own call, or an automation stopped for a person, with no words of an AI's.
 */
export type BottomAsk =
  | { kind: "ask"; id: string | null; automation: AutoFacts; thread: number; item: number | null; question: string; choices: readonly string[]; at: number }
  | { kind: "call"; id: string | null; automation: AutoFacts; thread: number; item: number | null; question: string; choices: readonly string[]; at: number }
  | { kind: "stop"; automation: AutoFacts; thread: number | null; question: string; at: number };

/** When its newest run started, 0 for one that never ran. */
const lastStarted = (automation: AutoFacts) => automation.records?.find((record) => record.kind === "run")?.started_at_unix_ms ?? 0;

/**
 * The questions at the bottom of bot `bot`'s conversation, the oldest first. A thread holds one question however many
 * automations wake it, so it stands once, under the automation whose run started last.
 */
export function bottomAsks(automations: readonly AutoFacts[], bot: string, t: Translate): BottomAsk[] {
  const asks: BottomAsk[] = [];
  const asker = new Map<number, AutoFacts>();
  for (const automation of automations) {
    if (!automation.thread?.ask || automation.thread.bot !== bot) continue;
    const held = asker.get(automation.thread.number);
    if (!held || lastStarted(automation) > lastStarted(held)) asker.set(automation.thread.number, automation);
  }
  for (const automation of automations) {
    const thread = automation.thread;
    if (thread && thread.bot === bot && thread.ask) {
      if (asker.get(thread.number) !== automation) continue;
      const ask = thread.ask;
      asks.push({ kind: ask.call ? "call" : "ask", id: ask.id ?? null, automation, thread: thread.number, item: ask.item ?? null, question: ask.question, choices: ask.choices ?? [], at: ask.at_ms });
    } else if (automation.paused && !quietPause(automation.paused.reason) && automation.paused.reason === "unchecked" && (thread?.bot ?? bot) === bot) {
      const note = automation.outcomes?.last?.note;
      asks.push({ kind: "stop", automation, thread: thread?.number ?? null, question: note ? t("autoCard.stop.because", { note }) : t("autoCard.stop.plain"), at: automation.paused.at_unix_ms });
    }
  }
  return asks.sort((a, b) => a.at - b.at);
}

/** A bottom question's head: `<name> #n이 물어요 · 09:01`, `울림 · 09:00`, `<name>이 멈췄어요 · 09:01`. */
export function bottomAskHead(ask: BottomAsk, words: Words): string {
  const { t, language, zone, now } = words;
  const time = whenText(ask.at, now, zone, language, t);
  if (ask.kind === "call") return t("autoCard.bottom.call", { time });
  if (ask.kind === "stop") return t("autoCard.bottom.stop", { name: withParticle(ask.automation.name, "subject", language), time });
  return t("autoCard.bottom.ask", { name: ask.automation.name, thread: withParticle(`#${ask.thread}`, "subject", language), time });
}

/**
 * The cards a bot's reply holds (decision 13, 정한 것 1, 3, 19): each draft the bot put on it, drawn as the automation registered
 * from it once one is (its `origin` names this reply and that draft), then the automations made outright from this reply,
 * then those the bot changed in the turn that wrote it (`changed_automations`, a change the operator asked for in words, S3).
 * A card whose automation a newer reply holds too is `changed`: it folds to its head, `바뀜 · 새 카드 아래`, the newer card
 * standing whole. Only naming one (`@automation(<id> <name>)`) draws its chip and no card, so a reply that points at an
 * automation changes nothing.
 */
export type ReplyCard<A extends AutoFacts> = { draft: number; card: AutomationDraftCard; automation: A | null; changed: boolean } | { draft: null; card: null; automation: A; changed: boolean };

/** The automations a reply holds the card of, by `replyCards`' rule, in its order. */
function heldAutomations<A extends AutoFacts>(reply: ReplyItem, automations: readonly A[], thread: number): { drafts: { draft: number; card: AutomationDraftCard; automation: A | null }[]; rest: A[] } {
  const here = automations.filter((automation) => automation.origin?.thread === thread && automation.origin.item === reply.id);
  const drafts = (reply.automation_drafts ?? []).map((card, draft) => ({ draft, card, automation: here.find((automation) => automation.origin?.draft === draft) ?? null }));
  const rest = here.filter((automation) => automation.origin?.draft === undefined);
  for (const id of reply.changed_automations ?? []) {
    const changed = automations.find((automation) => automation.id === id);
    if (changed && !drafts.some((one) => one.automation === changed) && !rest.includes(changed)) rest.push(changed);
  }
  return { drafts, rest };
}

type ReplyItem = Pick<Extract<DeskItem, { kind: "reply" }>, "id" | "automation_drafts" | "changed_automations">;

/** The newest reply among `items` that holds each automation's card: its card stands whole there, folded under every older one. */
export function newestCards(items: readonly DeskItem[], automations: readonly AutoFacts[], thread: number): ReadonlyMap<string, number> {
  const newest = new Map<string, number>();
  for (const item of items) {
    if (item.kind !== "reply") continue;
    const { drafts, rest } = heldAutomations(item, automations, thread);
    for (const automation of [...drafts.flatMap((one) => (one.automation ? [one.automation] : [])), ...rest]) newest.set(automation.id, Math.max(newest.get(automation.id) ?? 0, item.id));
  }
  return newest;
}

export function replyCards<A extends AutoFacts>(reply: ReplyItem, automations: readonly A[], thread: number, newest: ReadonlyMap<string, number>): ReplyCard<A>[] {
  const { drafts, rest } = heldAutomations(reply, automations, thread);
  const changed = (automation: A | null) => automation !== null && (newest.get(automation.id) ?? reply.id) > reply.id;
  return [
    ...drafts.map((one) => ({ ...one, changed: changed(one.automation) })),
    ...rest.map((automation) => ({ draft: null, card: null, automation, changed: changed(automation) })),
  ];
}

/** The 언제 picks a draft offers while its schedule is the blank (S2, 정한 것 2); other times are said in words (`직접`). */
export const WHEN_PICKS = [
  { kind: "daily", time: "09:00" },
  { kind: "daily", time: "18:00" },
  { kind: "weekdays", time: "09:00" },
] as const satisfies readonly Automation["schedule"][];

/**
 * What a thread's lines show of the automations that wake it (정한 것 16, 28, 31, 41): the bolt before its title, whether
 * one repeats or it is a once time or a bot's follow-up, and the soonest time one wakes it next; none for a thread no
 * automation wakes. A thread an ended automation woke keeps its bolt and has no next time.
 */
export type ThreadAuto = { kind: AutoKind; next: number | null };

export function threadAuto(thread: number, automations: readonly AutoFacts[]): ThreadAuto | null {
  let found: ThreadAuto | null = null;
  for (const automation of automations) {
    if (automation.thread?.number !== thread) continue;
    const kind = autoKind(automation);
    const next = autoNext(automation);
    if (found === null) found = { kind, next };
    else found = { kind: found.kind === "repeat" || kind === "repeat" ? "repeat" : "clock", next: found.next === null ? next : next === null ? found.next : Math.min(found.next, next) };
  }
  return found;
}

/**
 * The automation whose one thread `thread` is (round-3 decision 2; the operator's 자동화 ⇄ 스레드 mockup): its thread's head
 * shows a band to it and its `⋯` a `자동화 보기`, and its screen a line back to the thread. None for a thread no automation
 * wakes; the newest of several (an older one's runs before one thread per automation) wins.
 */
export function automationOfThread<A extends AutoFacts>(thread: number, automations: readonly A[]): A | null {
  let found: A | null = null;
  for (const automation of automations) if (automation.thread?.number === thread) found = automation;
  return found;
}

/**
 * How an automation's one thread shows its runs (S5, S13, 정한 것 6, 14, 30): each run's message, the task as Hide sent it,
 * stands as the day it ran (`head` `day`, only where the day changes, and the first run's time); a run that reported
 * nothing folds with the quiet runs next to it into one line (`quiet`), its messages hidden; under a run that could not check,
 * that is done, or that ended without reporting, one line says so (`foot`). A thread with no run marks shows as it is.
 */
export type RunHead = { kind: "day"; at: number; first: boolean } | { kind: "quiet"; runs: readonly { at: number; note: string | null }[] };
export type RunFoot = { kind: "miss" | "done" | "unreported"; note: string | null };
export type RunShow = { hidden: ReadonlySet<number>; heads: ReadonlyMap<number, RunHead>; foots: ReadonlyMap<number, RunFoot> };

const NO_RUNS: RunShow = { hidden: new Set(), heads: new Map(), foots: new Map() };

/** The run mark on an automation's message in its thread, none on any other item. */
export function runMark(item: DeskItem): AutomationRunMark | null {
  return item.kind === "user" && item.author?.kind === "automation" ? (item.author.run ?? null) : null;
}

export function runShow(items: readonly DeskItem[], sameDay: (a: number, b: number) => boolean): RunShow {
  type Span = { head: Extract<DeskItem, { kind: "user" }>; run: AutomationRunMark; rest: DeskItem[] };
  const spans: Span[] = [];
  let open: Span | null = null;
  for (const item of items) {
    const run = runMark(item);
    if (run && item.kind === "user") spans.push((open = { head: item, run, rest: [] }));
    else if (item.kind === "user") open = null;
    else if (open) open.rest.push(item);
  }
  if (spans.length === 0) return NO_RUNS;
  const hidden = new Set<number>();
  const heads = new Map<number, RunHead>();
  const foots = new Map<number, RunFoot>();
  let fold: { head: number; runs: { at: number; note: string | null }[] } | null = null;
  let lastDay: number | null = null;
  for (const span of spans) {
    const at = span.head.at_ms;
    if (span.run.outcome === "nothing") {
      for (const item of span.rest) hidden.add(item.id);
      if (fold && heads.get(fold.head)?.kind === "quiet" && isNext(items, spans, span, fold.head)) {
        hidden.add(span.head.id);
        fold.runs.push({ at, note: span.run.note ?? null });
      } else {
        fold = { head: span.head.id, runs: [{ at, note: span.run.note ?? null }] };
        heads.set(span.head.id, { kind: "quiet", runs: fold.runs });
      }
      lastDay = at;
      continue;
    }
    fold = null;
    if (lastDay !== null && sameDay(lastDay, at)) hidden.add(span.head.id);
    else heads.set(span.head.id, { kind: "day", at, first: span.run.number === 1 });
    lastDay = at;
    const end = span.rest.at(-1);
    // A run whose thread still asks the operator has not ended, whatever it said before the question.
    const asking = span.rest.some((item) => item.kind === "ask" && item.answer === null && !item.replaced);
    const answered = !asking && span.rest.some((item) => item.kind === "reply");
    const foot: RunFoot | null = span.run.outcome === "unchecked" ? { kind: "miss", note: span.run.note ?? null }
      : span.run.outcome === "done" ? { kind: "done", note: span.run.note ?? null }
        : span.run.outcome === undefined && answered ? { kind: "unreported", note: null } : null;
    if (foot && end) foots.set(end.id, foot);
  }
  return { hidden, heads, foots };
}

/**
 * The item a thread draws for `item` among `items` (round-3, automation and thread both ways): itself, or, for a run's
 * message `runShow` hides (a same-day run, a quiet run in a fold), the first drawn item after it, its run's reply, else the
 * drawn item before it, the fold's line; so a run pressed elsewhere opens where the thread shows it.
 */
export function drawnItem(items: readonly DeskItem[], hidden: ReadonlySet<number>, item: number): number {
  if (!hidden.has(item)) return item;
  const at = items.findIndex((one) => one.id === item);
  if (at < 0) return item;
  const after = items.slice(at + 1).find((one) => !hidden.has(one.id));
  if (after) return after.id;
  const before = items.slice(0, at).reverse().find((one) => !hidden.has(one.id));
  return before ? before.id : item;
}

/** Whether `span` follows the quiet fold headed by `head` with nothing shown between: the spans in between are all quiet. */
function isNext(items: readonly DeskItem[], spans: readonly { head: DeskItem; run: AutomationRunMark }[], span: { head: DeskItem }, head: number): boolean {
  const from = spans.findIndex((one) => one.head.id === head);
  const to = spans.indexOf(span as never);
  if (spans.slice(from, to).some((one) => one.run.outcome !== "nothing")) return false;
  // Nothing the operator wrote stands between them.
  const start = items.findIndex((item) => item.id === head);
  const end = items.findIndex((item) => item.id === span.head.id);
  return !items.slice(start + 1, end).some((item) => item.kind === "user" && runMark(item) === null);
}
