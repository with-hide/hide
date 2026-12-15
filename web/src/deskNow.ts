// What goes on now in a bot's room (contract B19; operator decision 2026-12-10, thread #85): the bot's threads in the
// groups a session's row stands in, 내 차례, 읽을 것 and 작업 중, in the sidebar's order (`AGENT_GROUPS`). The core puts each
// thread in one group and counts them (`desk_thread_counts`, `hide-core/src/runtime/desk/threads.rs`); this only lays out
// what it sent: the counts as the room head shows them, and the threads of each group for 개요's top.

import { rowBot } from "./deskBots";
import { threadRow } from "./deskThreads";
import { AGENT_GROUPS, type AgentGroup } from "./navigation";
import type { DeskThreadAsk, DeskThreadCounts, DeskThreadRow, DeskThreadsSection, RowMark } from "./snapshot";

/** The groups 개요's top shows; a thread at rest stands in none. */
export type NowGroup = Extract<AgentGroup, "needs_you" | "done" | "working">;

/**
 * Each group as the core names it (its count and its list in `desk_threads`) and the dot a session's row in that group
 * wears: the turn, the green dot to read, the working dot that breathes.
 */
const GROUP: Record<NowGroup, { list: keyof DeskThreadCounts; mark: RowMark }> = {
  needs_you: { list: "asking", mark: "turn" },
  done: { list: "reads", mark: "done" },
  working: { list: "active", mark: "going" },
};

/** The groups in the sidebar's order. */
const NOW_GROUPS = AGENT_GROUPS.flatMap(({ group }) => (group in GROUP ? [group as NowGroup] : []));

/** One group as a count: its dot and how many of the bot's threads the core put there. */
export type NowPart = { group: NowGroup; mark: RowMark; count: number };

/** The groups that hold a thread, in the sidebar's order, as the core counted them; none while every count is 0. */
export function nowParts(counts: Partial<DeskThreadCounts> | null | undefined): NowPart[] {
  if (!counts) return [];
  return NOW_GROUPS.map((group) => ({ group, mark: GROUP[group].mark, count: counts[GROUP[group].list] ?? 0 })).filter((part) => part.count > 0);
}

/**
 * One thread of a group: its 내 차례 line (`ask`) while it asks, else its row; a thread whose row the window does not hold
 * (past the section's live rows) is its number alone.
 */
export type NowLine = { thread: number; ask: DeskThreadAsk | null; row: DeskThreadRow | null };

/** A group of 개요's top: its dot, the core's count, and the bot's threads in it, newest first, as the sidebar lists. */
export type NowSection = NowPart & { lines: NowLine[] };

const movedAt = (row: DeskThreadRow | null): number => row?.moved_at_unix_ms ?? row?.last_at_unix_ms ?? 0;

/** Whether a row is in a group of its bot's only while it asks: something outside Hide wrote it, so its place is `외부 대화` (contract B17). */
export const fromOutside = (row: Pick<DeskThreadRow, "source">): boolean => row.source !== undefined && row.source !== null;

/**
 * What goes on now with bot `bot` (null on a core before many bots, whose one room takes every thread): each group the core counts a
 * thread of it in, with that group's threads from the section's list of the same name, newest first. A thread is the
 * bot's by its 내 차례 line or its row, and one from outside is in no group but 내 차례, as the core counts it. A thread the
 * window holds neither of (a finished one left out past the section's live rows) is counted and listed once `older`
 * brings its row.
 */
export function nowSections(section: DeskThreadsSection | null, counts: DeskThreadCounts | null | undefined, bot: string | null, older: readonly DeskThreadRow[] = []): NowSection[] {
  if (!section) return [];
  const asks = new Map(section.asks.map((ask) => [ask.thread, ask]));
  return nowParts(counts).map((part) => {
    const lines = (section[GROUP[part.group].list] ?? []).flatMap((thread): NowLine[] => {
      const ask = part.group === "needs_you" ? (asks.get(thread) ?? null) : null;
      const row = threadRow(thread, section, older);
      const of = ask ? rowBot(ask) : row ? rowBot(row) : null;
      return bot === null || (of === bot && (ask !== null || !row || !fromOutside(row))) ? [{ thread, ask, row }] : [];
    });
    lines.reverse();
    // The core keeps the threads at work in the order they were opened; the one that moved last leads, as its row's time says.
    if (part.group === "working") lines.sort((a, b) => movedAt(b.row) - movedAt(a.row));
    return { ...part, lines };
  });
}
