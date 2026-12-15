// A bot's threads as `모든 스레드` and `외부 대화` list them (contract B17, B20): the one that moved last first, 50 at a
// time, of one project or with some words in them. What the snapshot holds is read from it and never asked again: a bot
// whose every thread is among the section's rows makes no call, and a row a page brought is drawn as the section has it
// now. The core does the finding (`desk_thread_call` `threads`), since a window holds no thread's words.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { botThreads, passesFilter, rowBot } from "./deskBots";
import { callDeskThreads } from "./deskThreadCall";
import type { DeskBotFilter, DeskThreadHit, DeskThreadRow, DeskThreadSpot } from "./snapshot";
import { useShellStore } from "./store";

/** The threads one page adds at least while there are more (`DESK_THREAD_ROWS` in hide-core). */
const PAGE = 50;
/** How long the words stand before they are looked for, so a word typed is one search. */
const TYPING_MS = 200;

const NO_ROWS: readonly DeskThreadRow[] = [];

/** Whether a row stands in `외부 대화` rather than `모든 스레드`: something outside Hide wrote it. */
export const fromOutside = (row: Pick<DeskThreadRow, "source">): boolean => row.source !== undefined && row.source !== null;

/** Newest activity first, as the core orders them: by when each last moved, then by number. */
const later = (a: Pick<DeskThreadRow, "last_at_unix_ms" | "number">, b: Pick<DeskThreadRow, "last_at_unix_ms" | "number">) => b.last_at_unix_ms - a.last_at_unix_ms || b.number - a.number;

/** `held` and what pages brought, each thread once in its newer copy, newest activity first; past `next` only what a page brought, since what lies between is not read yet. */
export function pagedRows(held: readonly DeskThreadRow[], paged: readonly DeskThreadRow[], next: DeskThreadSpot | null): DeskThreadRow[] {
  const byNumber = new Map(paged.map((row) => [row.number, row]));
  const edge = next && { last_at_unix_ms: next.at_unix_ms, number: next.thread };
  for (const row of held) {
    const brought = byNumber.get(row.number);
    if (brought ? row.rev >= brought.rev : edge === null || later(row, edge) <= 0) byNumber.set(row.number, row);
  }
  return [...byNumber.values()].sort(later);
}

/** Whether a row the window holds has `words` in what it says itself, as the core judges a thread's line: the whole of a find on an older core. */
function says(row: DeskThreadRow, words: string): boolean {
  const needle = words.toLowerCase();
  const digits = needle.replace(/^#/, "");
  return [row.title, row.text, row.summary ?? ""].some((text) => text.toLowerCase().includes(needle)) || (digits !== "" && String(row.number).startsWith(digits));
}

type Pages = { of: string; rows: DeskThreadRow[]; hits: ReadonlyMap<number, DeskThreadHit>; next: DeskThreadSpot | null; state: "reading" | "ready" | "failed" };

export type ThreadPages = {
  rows: readonly DeskThreadRow[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  /** More can be read by `onMore`. */
  more: boolean;
  state: Pages["state"];
  onMore: () => void;
  onRetry: () => void;
};

export function useThreadPages({ bot, outside = false, filter = null, find = "" }: { bot: string; outside?: boolean; filter?: DeskBotFilter | null; find?: string }): ThreadPages {
  const section = useShellStore((s) => s.deskThreads);
  const words = find.trim();
  const own = botThreads(section, bot);
  const asks = own?.listed !== undefined && (words !== "" || own.more);
  const want = JSON.stringify([bot, outside, filter, words]);
  const [pages, setPages] = useState<Pages>({ of: "", rows: [], hits: new Map(), next: null, state: "reading" });
  // The reading under way: another want, or this list gone, lets it go, and its answer changes nothing.
  const reading = useRef<object | null>(null);

  /** Reads on from `from` until `least` more threads came or none is left, each answer drawn as it comes unless it replaces what stands (`whole`). */
  const read = useCallback(async (from: Pages, least: number, whole: boolean) => {
    const mine = {};
    reading.current = mine;
    let now = from;
    const end = from.rows.length + least;
    if (!whole) setPages({ ...now, state: "reading" });
    do {
      const answer = await callDeskThreads({ threads: { bot, place: outside ? "outside" : "room", filter, find: words, from: now.next } });
      if (reading.current !== mine) return;
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk threads: ${answer.code}`);
        reading.current = null;
        return setPages((shown) => ({ ...(whole ? shown : now), state: "failed" }));
      }
      const { rows, hits, next } = answer.value;
      const brought = new Set(rows.map((row) => row.number));
      now = { ...now, rows: [...now.rows.filter((row) => !brought.has(row.number)), ...rows], hits: new Map([...now.hits, ...hits.map((hit) => [hit.thread, hit] as const)]), next, state: next && now.rows.length + rows.length < end ? "reading" : "ready" };
      if (!whole) setPages(now);
    } while (now.next && now.rows.length < end);
    reading.current = null;
    setPages({ ...now, state: "ready" });
  }, [want]);

  useEffect(() => {
    if (!asks) return;
    const first = (): void => void read({ of: want, rows: [], hits: new Map(), next: null, state: "reading" }, PAGE, false);
    const typing = words === "" ? null : window.setTimeout(first, TYPING_MS);
    if (typing === null) first();
    return () => {
      if (typing !== null) window.clearTimeout(typing);
      reading.current = null;
    };
  }, [want, asks, read]);

  const held = useMemo(
    () => [...(section?.rows ?? NO_ROWS), ...(section?.live_rows ?? NO_ROWS)].filter((row) => rowBot(row) === bot && fromOutside(row) === outside && passesFilter(row, filter)),
    [section, want],
  );
  const mine = pages.of === want;

  // A thread only a page holds goes stale when it moves out of the section's reach, so once a thread of the bot moved, or
  // some were deleted, what was read is read again in the background, one reading at a time. A find is read again only for
  // a deleted one: reading every word again would follow each turn of a thread.
  const rev = `${words === "" ? (own?.rows_rev ?? 0) : ""}:${section?.sweep_rev ?? 0}`;
  const readAt = useRef({ want: "", rev: "" });
  if (readAt.current.want !== want) readAt.current = { want, rev };
  const alone = useMemo(() => { const numbers = new Set(held.map((row) => row.number)); return mine && pages.rows.some((row) => !numbers.has(row.number)); }, [held, mine, pages.rows]);
  useEffect(() => {
    if (!asks || !alone || pages.state !== "ready" || reading.current !== null || readAt.current.rev === rev) return;
    readAt.current = { want, rev };
    void read({ of: want, rows: [], hits: new Map(), next: null, state: "reading" }, pages.rows.length, true);
  }, [asks, alone, rev, want, pages, read]);

  const rows = useMemo(() => {
    if (!asks) return (words === "" ? [...held] : held.filter((row) => says(row, words))).sort(later);
    if (words === "") return mine ? pagedRows(held, pages.rows, pages.next) : NO_ROWS;
    // What the window can tell itself stands at once, then everything the core finds, each as the section has it now.
    const fresh = new Map(held.map((row) => [row.number, row]));
    const found = mine ? pages.rows.map((row) => { const now = fresh.get(row.number); return now && now.rev >= row.rev ? now : row; }) : [];
    const numbers = new Set(found.map((row) => row.number));
    return [...found, ...held.filter((row) => !numbers.has(row.number) && says(row, words))].sort(later);
  }, [asks, words, held, mine, pages]);
  const onMore = useCallback(() => { if (mine && pages.next && pages.state === "ready" && reading.current === null) void read(pages, PAGE, false); }, [mine, pages, read]);
  const onRetry = useCallback(() => void read(mine ? pages : { of: want, rows: [], hits: new Map(), next: null, state: "reading" }, PAGE, false), [mine, pages, read, want]);
  if (!asks) return { rows, hits: NO_HITS, more: false, state: "ready", onMore, onRetry };
  return { rows, hits: mine ? pages.hits : NO_HITS, more: mine && pages.next !== null, state: mine ? pages.state : "reading", onMore, onRetry };
}

const NO_HITS: ReadonlyMap<number, DeskThreadHit> = new Map();
