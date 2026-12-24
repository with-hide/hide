// The room, thread panel and phone share these presentation rules.
// The core decides each thread's state, counts and unread marks.

import type { TFunction } from "i18next";
import { mentionWords, type DeskJob, type DeskOutput } from "./desk";
import { rowBot } from "./deskBots";
import { markdownPlainText } from "./markdownPlain";
import type { MessageKey } from "./i18n/catalogs";
import type { DeskThreadMade, DeskThreadRow, DeskThreadsSection, DeskThreadSource, DeskThreadState } from "./snapshot";

/** How a thread's state reads in words (D-11): its colour and its word; its mark is the core's (`DeskThreadRow.mark`). */
export const THREAD_STATE: Record<DeskThreadState, { tone: string; word: MessageKey }> = {
  asking: { tone: "text-warning", word: "desk.threadState.asking" },
  thinking: { tone: "text-status-working", word: "desk.threadState.thinking" },
  waiting: { tone: "text-muted-foreground", word: "desk.threadState.waiting" },
  stopped: { tone: "text-destructive", word: "desk.threadState.stopped" },
  working: { tone: "text-status-working", word: "desk.threadState.working" },
  done: { tone: "text-muted-foreground", word: "desk.threadState.done" },
};

/** A state's word: a waiting thread names its place in line only when the core sent one. */
export function threadStateWord(state: DeskThreadState, wait: number | null, t: (key: MessageKey, values?: Record<string, unknown>) => string): string {
  if (state === "waiting" && wait === null) return t("desk.threadState.waitingUnplaced");
  return t(THREAD_STATE[state].word, { place: wait });
}

/** A thread's row as a list names it, `#n` and its title; a bot's lasting conversation has no number for people, so its row is the bot's name alone. */
export function threadRowName(row: Pick<DeskThreadRow, "number" | "title" | "source">): string {
  return row.source === "conversation" ? row.title : `#${row.number} ${row.title}`;
}

/** A thread's row wherever this window holds it: the section's newest, its live rows, its bots' lasting and source conversations, or a page it loaded. */
export function threadRow(number: number, section: Pick<DeskThreadsSection, "rows" | "live_rows" | "sources" | "bots"> | null, older: readonly DeskThreadRow[] = []): DeskThreadRow | null {
  if (!section) return older.find((row) => row.number === number) ?? null;
  const has = (row: DeskThreadRow) => row.number === number;
  return section.rows.find(has) ?? section.live_rows.find(has) ?? section.sources?.find(has) ?? section.bots?.find((one) => one.conversation?.number === number)?.conversation ?? older.find(has) ?? null;
}

/** Bot `bot`'s source conversation from `source` (mission-156), of Hide & Peek's many the one that moved last; null before the first. */
export function sourceRow(section: Pick<DeskThreadsSection, "sources"> | null, bot: string, source: DeskThreadSource): DeskThreadRow | null {
  return sourceRows(section, bot, source)[0] ?? null;
}

/** Bot `bot`'s source conversations from `source`, the one that moved last first: Hide & Peek's many, every other place's one. */
export function sourceRows(section: Pick<DeskThreadsSection, "sources"> | null, bot: string, source: DeskThreadSource): DeskThreadRow[] {
  return (section?.sources ?? []).filter((row) => rowBot(row) === bot && row.source === source).sort((a, b) => b.last_at_unix_ms - a.last_at_unix_ms);
}

/**
 * What a thread at work does now, which its row in 작업 중 draws no line for and its hover says (operator decision
 * 2026-12-11): its agent thinks, or the sessions it started work (`running`), the state's own word from a core before it.
 */
export function threadWorkWords(row: Pick<DeskThreadRow, "state"> & Partial<Pick<DeskThreadRow, "running">>, t: TFunction<"translation">): string {
  if (row.state === "thinking") return t("desk.threadState.thinking");
  return row.running ? t("deskBots.row.sessionsWorking", { count: row.running }) : t("desk.threadState.working");
}

/** Two posts on the same calendar day of this window's clock share one day caption (frame ①'s `오늘`). */
export function sameDay(a: number, b: number): boolean {
  const one = new Date(a);
  const two = new Date(b);
  return one.getFullYear() === two.getFullYear() && one.getMonth() === two.getMonth() && one.getDate() === two.getDate();
}

/** How close two posts by one writer stand to read as one group (Doop page `가독성 (Slack처럼) 12-03`, RoomPost and ThreadMsg `cont`). */
export const GROUP_MS = 5 * 60 * 1000;

/**
 * A post at `at` joins the group of the one before it at `before` by the same writer: the same day, under five minutes
 * apart either way, since a card an answer raised carries the moment it was raised, before the answer's own time; it
 * then drops its face and its head.
 */
export function groupsWith(before: number, at: number): boolean {
  return Math.abs(at - before) < GROUP_MS && sameDay(before, at);
}

/** One View wherever it is listed: its id on its machine and checkout. */
export const outputKey = (output: Pick<DeskOutput, "device_id" | "checkout" | "id">) => `${output.device_id}:${output.checkout}:${output.id}`;

/**
 * What a View shows, whoever opened it: the file on its machine, the page, or with neither the View itself. A
 * session's View of a file in its checkout and the bot's View of it on Desk's desk are two Views of one file, which a
 * list names once (operator 2026-12-03).
 */
export const shownKey = (output: Pick<DeskOutput, "id" | "device_id" | "checkout" | "path" | "url">) => `${output.device_id}:${output.path ?? output.url ?? `${output.checkout}:${output.id}`}`;

/** `items` with each file or page once (`shownKey`), where it was first listed, not looked at while any of its Views is not. */
export function oneRowPerShown<T extends DeskOutput>(items: readonly T[]): T[] {
  const rows = new Map<string, T>();
  for (const item of items) {
    const key = shownKey(item);
    const listed = rows.get(key);
    if (!listed) rows.set(key, item);
    else if (listed.seen && !item.seen) rows.set(key, { ...listed, seen: false });
  }
  return [...rows.values()];
}

/**
 * The Views of what thread's sessions made (`DeskThreadRow.made`, the core's one decision) that the operator has not
 * looked at, as a session's 볼 것 chip names its own (mission-132 bot-reads): the first of them, the newest a session's
 * card or 개요 lists, the project it opens in, and how many there are; none while every View was looked at.
 */
export function threadToLook(made: DeskThreadMade | undefined): { output: DeskOutput; project: string | null; count: number } | null {
  const toLook = (made?.outputs ?? []).filter((output) => !output.seen);
  const first = toLook[0];
  if (!first) return null;
  const { output, project } = madeView(first);
  return { output, project, count: toLook.length };
}

/**
 * One View of a thread's made as a View opens: the View alone, the project of the session that opened it (none for the
 * bot's), and that the core lists it, so it opens by its id though the cards the window holds no longer list it.
 */
export function madeView(listed: MadeView): { output: DeskOutput; project: string | null; listed: true } {
  const { project, ...output } = listed;
  return { output, project: project ?? null, listed: true };
}

/** One View of what a thread's sessions made (`DeskThreadMade.outputs`). */
export type MadeView = NonNullable<DeskThreadMade["outputs"]>[number];

/**
 * A reply's first line with words once its Markdown marks are dropped (`markdownPlainText`) and its mentions read as
 * their names (`mentionWords`), read over the preview's
 * first 200 characters so a line of marks alone (a code fence's opening) gives way to the words after it; a reply of
 * marks alone and no words shows its first line as written, the only thing it has to show.
 */
function firstWords(reply: string): string {
  const text = mentionWords(reply);
  return markdownPlainText(text).split("\n")[0] || text.split("\n").find((line) => line.trim())?.trim() || text;
}

/**
 * A thread's last reply as one line (B7, D-30): Hide AI's summary of it, else its first line without Markdown marks,
 * else the session its reply started, else the letter it handed.
 */
export function previewText(row: Pick<DeskThreadRow, "preview" | "summary">, jobs: Readonly<Record<string, DeskJob>>, t: (key: MessageKey, options?: Record<string, unknown>) => string): { text: string; summary: boolean } | null {
  const preview = row.preview;
  if (!preview) return null;
  switch (preview.kind) {
    case "text":
      return row.summary !== null ? { text: row.summary, summary: true } : { text: firstWords(preview.text), summary: false };
    case "job": {
      const title = jobs[preview.job_id]?.title;
      return title ? { text: title, summary: false } : null;
    }
    case "handed":
      return { text: t("desk.list.handed", { name: preview.name, line: preview.line }), summary: false };
  }
}
