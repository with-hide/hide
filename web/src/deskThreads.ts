// Hide Bot's threads on screen (PRD hide-bot-threads D-11, D-15, D-16, B8,
// B9, B13, B46, B52): the rules the room, the center list and the thread
// panel share, each over values the core sent. The core decides a thread's
// state, its counts and what is unread; these only say how a state reads,
// which thread a count press opens next, which rows the center list draws
// and how many session tabs fit before `+n`.

import type { MessageKey } from "./i18n/catalogs";
import type { DeskThreadRow, DeskThreadsSection, DeskThreadState, RowMark } from "./snapshot";

/** How a thread's state reads (D-11): its mark, its colour and its word; only `done` dims the row (B8). */
export const THREAD_STATE: Record<DeskThreadState, { mark: RowMark; tone: string; word: MessageKey }> = {
  asking: { mark: "turn", tone: "text-warning", word: "desk.threadState.asking" },
  thinking: { mark: "going", tone: "text-agent-working", word: "desk.threadState.thinking" },
  waiting: { mark: "quiet", tone: "text-muted-foreground", word: "desk.threadState.waiting" },
  stopped: { mark: "quiet", tone: "text-destructive", word: "desk.threadState.stopped" },
  working: { mark: "going", tone: "text-agent-working", word: "desk.threadState.working" },
  done: { mark: "quiet", tone: "text-muted-foreground", word: "desk.threadState.done" },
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

/**
 * Which session tabs stand in the strip and which fold into `+n` (D-15,
 * B13, B52): tabs in their order while they fit `room` with the `+n`
 * button's width kept for the rest; the chosen tab always stands, taking the
 * place of the last one that would have, so a tab picked from `+n` comes
 * into the strip. Widths are the tabs' own drawn widths.
 */
export function fitTabs(widths: readonly number[], room: number, more: number, chosen: number | null): { shown: number[]; folded: number[] } {
  const all = widths.map((_, index) => index);
  const total = widths.reduce((sum, width) => sum + width, 0);
  if (total <= room) return { shown: all, folded: [] };
  const shown: number[] = [];
  let used = more;
  for (const index of all) {
    if (used + widths[index]! > room) break;
    shown.push(index);
    used += widths[index]!;
  }
  if (chosen !== null && chosen < widths.length && !shown.includes(chosen)) {
    while (shown.length > 0 && used + widths[chosen]! > room) used -= widths[shown.pop()!]!;
    shown.push(chosen);
    shown.sort((a, b) => a - b);
  }
  return { shown, folded: all.filter((index) => !shown.includes(index)) };
}

/** Two posts on the same calendar day of this window's clock share one day caption (frame ①'s `오늘`). */
export function sameDay(a: number, b: number): boolean {
  const one = new Date(a);
  const two = new Date(b);
  return one.getFullYear() === two.getFullYear() && one.getMonth() === two.getMonth() && one.getDate() === two.getDate();
}
