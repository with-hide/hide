// A bot called with `@` in another bot's room answers in that room's conversation (ADR 0071, Called from the room): which
// items there are its answers, where the thread's one line stands, and when an answer says again what it answers. The
// core puts each answer in the conversation as a copy of the thread's reply (`automation_threads` names the thread,
// `bot` the writer) and names them on the thread's row (`in_room`); until the first comes the called bot stands after
// the operator's message from the row alone.

import { splitQuote } from "./deskQuote";
import type { DeskItem, DeskThreadRow } from "./snapshot";
import { bringsResult, type StartedThreads } from "./talkLines";

/** The thread whose bot wrote `item` of a room's conversation; null for any other item, the room's own replies among them: `DeskItem::called_answer` (hide-core/src/model/desk.rs) read from the wire. */
export function calledThread(item: { kind: string; bot?: string; automation_threads?: readonly number[] } | null | undefined): number | null {
  return item?.kind === "reply" && item.bot !== undefined ? (item.automation_threads?.[0] ?? null) : null;
}

/** Whether `item` is a reply of the conversation's own turns, which alone ends one and answers what was said before it: a called bot's answer comes while another turn runs. */
export function ownReply<T extends { kind: string }>(item: T): item is Extract<T, { kind: "reply" }> {
  return item.kind === "reply" && calledThread(item) === null;
}

/** Where the threads started from a room's messages stand: under a message, after it as the called bot's message, or under an answer. */
export type RoomThreads = {
  /** The lines under a message: the room's bot's threads, and those from before a called bot answered here. */
  under: StartedThreads;
  /** The called bots that have not answered yet, after the message that called them. */
  waiting: StartedThreads;
  /** Each called bot's thread by the item of its newest answer, which its one line stands under. */
  answered: ReadonlyMap<number, DeskThreadRow>;
};

/** `started` by where each thread stands among `items`; `newer` says the conversation goes on past them. */
export function roomThreads(started: StartedThreads, items: readonly DeskItem[], newer: boolean): RoomThreads {
  const under = new Map<number, readonly DeskThreadRow[]>();
  const waiting = new Map<number, readonly DeskThreadRow[]>();
  const answered = new Map<number, DeskThreadRow>();
  const held = new Set(items.map((item) => item.id));
  const newest = Math.max(0, ...held);
  for (const [item, rows] of started) {
    const plain = rows.filter((row) => !row.in_room);
    if (plain.length > 0) under.set(item, plain);
    const waits = rows.filter((row) => {
      if (!row.in_room) return false;
      const answer = row.in_room.answers?.at(-1)?.item;
      if (answer === undefined) return true;
      answered.set(answer, row);
      // The row moved before the page that holds its answer was read: the message stands until the answer does.
      return !newer && answer > newest && !held.has(answer);
    });
    if (waits.length > 0) waiting.set(item, waits);
  }
  return { under, waiting, answered };
}

/**
 * The operator's words that answer `item` heads itself with (`나 · <words>`), since something stands between the two:
 * the message `row` started from, without the `@name`s it began with, `names` those of the thread's bots. Null while the
 * answer stands right after that message, `head` being the conversation's first. An answer whose message the window does
 * not hold says it too.
 */
export function askBefore(items: readonly DeskItem[], item: number, row: Pick<DeskThreadRow, "origin" | "text">, head: number | null, names: readonly string[]): string | null {
  const asked = row.origin?.item;
  const at = items.findIndex((one) => one.id === item);
  if (asked === undefined || at < 0) return null;
  const before = items.slice(0, at).filter((one) => !bringsResult(one)).at(-1)?.id ?? head;
  if (before === asked) return null;
  const words = splitQuote(row.text).words.replace(/\s+/gu, " ").trim();
  let rest = words;
  for (let call; (call = names.find((name) => rest.startsWith(`@${name}`))) !== undefined;) rest = rest.slice(call.length + 1).trim();
  return rest || words;
}
