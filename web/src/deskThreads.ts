// Hide Bot's threads on screen (PRD hide-bot-threads D-11, D-15, D-16, B8,
// B9, B13, B46, B52): the rules the room, the center list and the thread
// panel share, each over values the core sent. The core decides a thread's
// state, its counts and what is unread; these only say how a state reads,
// which thread a count press opens next, which rows the center list draws
// and what the replies tab's chip line gathers.

import type { DeskJob, DeskOutput } from "./desk";
import type { MessageKey } from "./i18n/catalogs";
import { rowPulls } from "./prMark";
import type { AgentRow, DeskGlanceFile, DeskMission, DeskThreadRow, DeskThreadsSection, DeskThreadState, SessionPull } from "./snapshot";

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

/**
 * The thread a press on a head count opens (B9): the oldest of `list` after
 * the one open now, and the oldest again past the newest, so each press walks
 * them one by one; none when the list is empty.
 */
export function nextThread(list: readonly number[], open: number | null): number | null {
  if (list.length === 0) return null;
  const after = open === null ? undefined : list.find((number) => number > open);
  return after ?? list[0]!;
}

/**
 * The loaded older rows that left the section's live rows since `before`
 * (structure 4.2): their page copy is stale from then on, so the window reads
 * each once more.
 */
export function leftLive(before: readonly number[], now: readonly DeskThreadRow[], older: readonly DeskThreadRow[]): number[] {
  const live = new Set(now.map((row) => row.number));
  const loaded = new Set(older.map((row) => row.number));
  return before.filter((number) => !live.has(number) && loaded.has(number));
}

/** `older` with each row `fresh` carries replaced by it. */
export function freshRows(older: readonly DeskThreadRow[], fresh: readonly DeskThreadRow[]): DeskThreadRow[] {
  const byNumber = new Map(fresh.map((row) => [row.number, row]));
  return older.map((row) => byNumber.get(row.number) ?? row);
}

/**
 * The rows the center list draws, oldest first (D-16, B46): the older pages
 * this window loaded, then the section's newest. A loaded row the section
 * also carries as live is drawn as the section has it now; one it no longer
 * carries keeps the page's copy until the window reads that page again.
 */
export function listRows(older: readonly DeskThreadRow[], section: Pick<DeskThreadsSection, "rows" | "live_rows">): DeskThreadRow[] {
  if (older.length === 0) return section.rows;
  const live = new Map(section.live_rows.map((row) => [row.number, row]));
  const first = section.rows[0]?.number ?? Infinity;
  const kept = older.filter((row) => row.number < first).map((row) => live.get(row.number) ?? row);
  return [...kept, ...section.rows];
}

/** A thread's row wherever this window holds it: the section's newest, its live rows, or a page it loaded. */
export function threadRow(number: number, section: Pick<DeskThreadsSection, "rows" | "live_rows"> | null, older: readonly DeskThreadRow[] = []): DeskThreadRow | null {
  if (!section) return older.find((row) => row.number === number) ?? null;
  return section.rows.find((row) => row.number === number) ?? section.live_rows.find((row) => row.number === number) ?? older.find((row) => row.number === number) ?? null;
}

/** Two posts on the same calendar day of this window's clock share one day caption (frame ①'s `오늘`). */
export function sameDay(a: number, b: number): boolean {
  const one = new Date(a);
  const two = new Date(b);
  return one.getFullYear() === two.getFullYear() && one.getMonth() === two.getMonth() && one.getDate() === two.getDate();
}

/** How close two posts by one writer stand to read as one group (Doop page `가독성 (Slack처럼) 12-03`, RoomPost and ThreadMsg `cont`). */
export const GROUP_MS = 5 * 60 * 1000;

/** Who wrote a post, as the room groups posts: the operator, or one automation by its id (PRD bot-automation B9). */
export function writerOf(row: Pick<DeskThreadRow, "opener">): string {
  return row.opener?.kind === "automation" ? `automation:${row.opener.id}` : "operator";
}

/**
 * A post at `at` joins the group of the one before it at `before` by the same writer: the same day, under five minutes
 * apart either way, since a card an answer raised carries the moment it was raised, before the answer's own time; it
 * then drops its face and its head.
 */
export function groupsWith(before: number, at: number): boolean {
  return Math.abs(at - before) < GROUP_MS && sameDay(before, at);
}

/** What a thread's replies tab gathers under its head (PRD Hide Bot 2 D-43, B47), and whose each one is. */
export type ThreadShelf = {
  missions: DeskMission[];
  outputs: DeskOutput[];
  pulls: SessionPull[];
  /** The pane whose pull request each is, by its address: a press opens it as that session's tab would. */
  pullPane: ReadonlyMap<string, string>;
  /** The project each View's session works in, by `outputKey`; a View the bot opened has none. */
  outputProject: ReadonlyMap<string, string>;
};

/** One View wherever it is listed: its id on its machine and checkout. */
export const outputKey = (output: DeskOutput) => `${output.device_id}:${output.checkout}:${output.id}`;

/**
 * What a View shows, whoever opened it: the file on its machine, the page, or with neither the View itself. A
 * session's View of a file in its checkout and the bot's View of it on Desk's desk are two Views of one file, which a
 * list names once (operator 2026-12-03).
 */
export const shownKey = (output: DeskOutput) => `${output.device_id}:${output.path ?? output.url ?? `${output.checkout}:${output.id}`}`;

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
 * The replies tab's chips (D-43, B47): every mission the thread's sessions lead, each once; the Views each session
 * opened and the ones the bot opened in this thread (`glance.files` naming it), each once; and each session's pull
 * requests with its descendants', a mission's workers' among them (`rowPulls`), each once.
 */
export function threadShelf(thread: number, cards: readonly DeskJob[], rows: ReadonlyMap<string, AgentRow>, files: readonly DeskGlanceFile[]): ThreadShelf {
  const missions: DeskMission[] = [];
  const outputs: DeskOutput[] = [];
  const pulls: SessionPull[] = [];
  const pullPane = new Map<string, string>();
  const outputProject = new Map<string, string>();
  const add = (output: DeskOutput, project: string | null) => {
    const shown = shownKey(output);
    const at = outputs.findIndex((one) => shownKey(one) === shown);
    // Listed already by another opener: one row, not looked at while either View is not.
    if (at >= 0) {
      if (outputs[at]!.seen && !output.seen) outputs[at] = { ...outputs[at]!, seen: false };
      return;
    }
    outputs.push(output);
    if (project) outputProject.set(outputKey(output), project);
  };
  for (const card of cards) {
    if (card.mission && !missions.some((one) => one.id === card.mission?.id)) missions.push(card.mission);
    for (const output of card.outputs) add(output, card.project.workspace_id);
    const row = card.pane_id ? rows.get(card.pane_id) : undefined;
    for (const pull of row ? rowPulls(row) : []) {
      if (pullPane.has(pull.url)) continue;
      pullPane.set(pull.url, card.pane_id!);
      pulls.push(pull);
    }
  }
  for (const file of files) if (file.thread === thread) add(file, null);
  return { missions, outputs, pulls, pullPane, outputProject };
}

