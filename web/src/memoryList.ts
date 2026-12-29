import { formatRelativeTime } from "./i18n/format";
import type { InterfaceLanguage } from "./i18n/locale";
import type { MemoryRow, ProjectMemory } from "./snapshot";

/** How many cards the list shows before `그 외 N` (design v7). */
export const MEMORY_LIST_HEAD = 5;

/** A card's short name, as agents and the CLI write it. */
export function cardName(number: number): string {
  return `m${number}`;
}

/**
 * The tab's list: the search's answer in its order while one runs, else
 * every memory. One on its way into the documents stays in the list with its
 * line, and its row is in 제안.
 */
export function memoryCards(project: ProjectMemory): MemoryRow[] {
  if (project.search) {
    const byNumber = new Map(project.rows.map((row) => [row.number, row]));
    return project.search.numbers.flatMap((number) => byNumber.get(number) ?? []);
  }
  return project.rows;
}

/** The three things Memory holds, in the order the tab lists them. */
export type MemoryGroup = "asked" | "habit" | "decided";

/**
 * The cards by what they are to the operator: what they keep saying, what
 * agents here keep getting wrong, and the rest, decided together. The first
 * two come the most repeated first, the habits every session starts with
 * ahead of the ones past that few; a group with no card is left out.
 */
export function memoryGroups(cards: MemoryRow[]): { group: MemoryGroup; rows: MemoryRow[] }[] {
  const asked = cards.filter((row) => !row.habit && row.asked_sessions).sort((a, b) => b.asked_sessions! - a.asked_sessions!);
  const habit = cards.filter((row) => row.habit).sort((a, b) => Number(b.habit!.given) - Number(a.habit!.given) || b.habit!.sessions - a.habit!.sessions);
  const decided = cards.filter((row) => !row.habit && !row.asked_sessions);
  return ([{ group: "asked", rows: asked }, { group: "habit", rows: habit }, { group: "decided", rows: decided }] as const).filter(({ rows }) => rows.length > 0);
}

/**
 * The cards of one group on screen and how many are folded under `그 외 N`: the first
 * few, plus the card shown in full and every card on its way into the
 * repository wherever they sit, so neither a card opened from a
 * conversation nor one just promoted is hidden; a search shows every match.
 */
export function visibleCards(cards: MemoryRow[], expanded: number | null, all: boolean): { shown: MemoryRow[]; folded: number } {
  if (all || cards.length <= MEMORY_LIST_HEAD) return { shown: cards, folded: 0 };
  const moving = (row: MemoryRow) => row.promotion !== null && row.promotion.state !== "merged" && row.promotion.state !== "failed";
  const shown = cards.filter((row, index) => index < MEMORY_LIST_HEAD || row.number === expanded || moving(row));
  return { shown, folded: cards.length - shown.length };
}

/** A row's time: minutes or hours ago today, yesterday, then the date. */
export function memoryTime(unixMs: number, language: InterfaceLanguage, now = Date.now()): string {
  const elapsed = Math.max(0, now - unixMs);
  // Under a minute is "now": zero minutes would read "this minute" (`현재 분`).
  if (elapsed < 60_000) return formatRelativeTime(language, 0, "second");
  if (elapsed < 60 * 60_000) return formatRelativeTime(language, -Math.floor(elapsed / 60_000), "minute");
  const then = new Date(unixMs);
  const today = new Date(now);
  const days = Math.round((startOfDay(today) - startOfDay(then)) / 86_400_000);
  if (days === 0) return formatRelativeTime(language, -Math.floor(elapsed / 3_600_000), "hour");
  if (days === 1) return formatRelativeTime(language, -1, "day");
  const day = `${pad(then.getMonth() + 1)}-${pad(then.getDate())}`;
  return then.getFullYear() === today.getFullYear() ? day : `${then.getFullYear()}-${day}`;
}

/** A source's time: the clock today, yesterday with the clock, then the date with the clock. */
export function sourceTime(unixMs: number, language: InterfaceLanguage, now = Date.now()): string {
  const then = new Date(unixMs);
  const today = new Date(now);
  const clock = `${pad(then.getHours())}:${pad(then.getMinutes())}`;
  const days = Math.round((startOfDay(today) - startOfDay(then)) / 86_400_000);
  if (days === 0) return clock;
  if (days === 1) return `${formatRelativeTime(language, -1, "day")} ${clock}`;
  const day = `${pad(then.getMonth() + 1)}-${pad(then.getDate())}`;
  return `${then.getFullYear() === today.getFullYear() ? day : `${then.getFullYear()}-${day}`} ${clock}`;
}

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}
