// A bot's threads as a list reads them, on the desktop and on the phone (contract B17, B20): the one that moved last first, 50 at
// a time, or with some words in them. What the screen holds already (`held`) is read from it and never asked again, and a row a page
// brought is drawn as the screen has it now. The core does the finding (`threads`), since a screen holds no thread's words.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { DeskThreadHit, DeskThreadRow, DeskThreadSpot } from "./snapshot";

/** The threads one page adds at least while there are more (`DESK_THREAD_ROWS` in hide-core). */
const PAGE = 50;
/** How long the words stand before they are looked for, so a word typed is one search. */
const TYPING_MS = 200;

type PagedRow = Pick<DeskThreadRow, "number" | "last_at_unix_ms" | "rev">;

/** Newest activity first, as the core orders them: by when each last moved, then by number. */
export const laterFirst = (a: Pick<PagedRow, "last_at_unix_ms" | "number">, b: Pick<PagedRow, "last_at_unix_ms" | "number">) => b.last_at_unix_ms - a.last_at_unix_ms || b.number - a.number;

/** `held` and what pages brought, each thread once in its newer copy, newest activity first; past `next` only what a page brought, since what lies between is not read yet. */
function pagedRows<R extends PagedRow>(held: readonly R[], paged: readonly R[], next: DeskThreadSpot | null): R[] {
  const byNumber = new Map(paged.map((row) => [row.number, row]));
  const edge = next && { last_at_unix_ms: next.at_unix_ms, number: next.thread };
  for (const row of held) {
    const brought = byNumber.get(row.number);
    if (brought ? row.rev >= brought.rev : edge === null || laterFirst(row, edge) <= 0) byNumber.set(row.number, row);
  }
  return [...byNumber.values()].sort(laterFirst);
}

/** Whether a row has `words` in one of `lines`, what it says itself, or as its number, as the core judges a thread's line. */
export function rowSays(number: number, lines: readonly (string | null | undefined)[], words: string): boolean {
  const needle = words.toLowerCase();
  const digits = needle.replace(/^#/, "");
  return lines.some((text) => text?.toLowerCase().includes(needle)) || (digits !== "" && String(number).startsWith(digits));
}

type Pages<R> = { of: string; rows: R[]; hits: ReadonlyMap<number, DeskThreadHit>; next: DeskThreadSpot | null; state: "reading" | "ready" | "failed" };

export type ThreadPages<R = DeskThreadRow> = {
  rows: readonly R[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  /** More can be read by `onMore`. */
  more: boolean;
  state: Pages<R>["state"];
  onMore: () => void;
  onRetry: () => void;
};

/** One read's answer; null when it failed. */
export type PageRead<R> = { rows: readonly R[]; hits: readonly DeskThreadHit[]; next: DeskThreadSpot | null } | null;

/** What a list had read when it left the screen, for one that comes back to stand as it was: its pages, and the revision they were read at. */
export type KeptPages<R> = { current: { pages: Pages<R>; rev: string } | null };

const NO_HITS: ReadonlyMap<number, DeskThreadHit> = new Map();
const none = <R>(of: string): Pages<R> => ({ of, rows: [], hits: NO_HITS, next: null, state: "reading" });

/**
 * The pages of one list. `want` names what is listed, and another one starts over; `words` is what is found in it, none for the whole
 * list; `asks` says whether the core is asked at all, `held` being everything there is while it is not; `rev` moves when what was
 * read may be old; `read` asks the core for the page after `from`, and `says` is how a held row is found.
 */
export function useActivityPages<R extends PagedRow>({ want, words, held, asks, rev, read: ask, says, kept }: {
  want: string;
  words: string;
  held: readonly R[];
  asks: boolean;
  rev: string;
  read: (from: DeskThreadSpot | null) => Promise<PageRead<R>>;
  says: (row: R, words: string) => boolean;
  kept?: KeptPages<R>;
}): ThreadPages<R> {
  const [pages, setPages] = useState<Pages<R>>(() => kept?.current?.pages ?? none(""));
  // The reading under way: another want, or this list gone, lets it go, and its answer changes nothing.
  const reading = useRef<object | null>(null);
  const readAt = useRef({ want: kept?.current?.pages.of ?? "", rev: kept?.current?.rev ?? "" });

  /** Reads on from `from` until `least` more threads came or none is left, each answer drawn as it comes unless it replaces what stands (`whole`). */
  const read = useCallback(async (from: Pages<R>, least: number, whole: boolean) => {
    const mine = {};
    reading.current = mine;
    let now = from;
    const end = from.rows.length + least;
    if (!whole) setPages({ ...now, state: "reading" });
    do {
      const answer = await ask(now.next);
      if (reading.current !== mine) return;
      if (!answer) {
        reading.current = null;
        return setPages((shown) => ({ ...(whole ? shown : now), state: "failed" }));
      }
      const { rows, hits, next } = answer;
      const brought = new Set(rows.map((row) => row.number));
      now = { ...now, rows: [...now.rows.filter((row) => !brought.has(row.number)), ...rows], hits: new Map([...now.hits, ...hits.map((hit) => [hit.thread, hit] as const)]), next, state: next && now.rows.length + rows.length < end ? "reading" : "ready" };
      if (!whole) setPages(now);
    } while (now.next && now.rows.length < end);
    reading.current = null;
    setPages({ ...now, state: "ready" });
  }, [want]);

  useEffect(() => {
    // What a list that came back had read stands; a thread moved since reads it again below.
    if (!asks || (kept?.current?.pages.of === want && pages === kept.current.pages)) return;
    const first = (): void => void read(none(want), PAGE, false);
    const typing = words === "" ? null : window.setTimeout(first, TYPING_MS);
    if (typing === null) first();
    return () => {
      if (typing !== null) window.clearTimeout(typing);
      reading.current = null;
    };
  }, [want, asks, read]);

  const mine = pages.of === want;

  // A thread only a page holds goes stale when it moves out of the screen's own rows, so once `rev` moved what was read is read
  // again in the background, one reading at a time.
  if (readAt.current.want !== want) readAt.current = { want, rev };
  const alone = useMemo(() => { const numbers = new Set(held.map((row) => row.number)); return mine && pages.rows.some((row) => !numbers.has(row.number)); }, [held, mine, pages.rows]);
  useEffect(() => {
    if (!asks || !alone || pages.state !== "ready" || reading.current !== null || readAt.current.rev === rev) return;
    readAt.current = { want, rev };
    void read(none(want), pages.rows.length, true);
  }, [asks, alone, rev, want, pages, read]);
  useEffect(() => {
    if (kept && mine && pages.state === "ready") kept.current = { pages, rev: readAt.current.rev };
  }, [kept, mine, pages]);

  const rows = useMemo(() => {
    if (!asks) return (words === "" ? [...held] : held.filter((row) => says(row, words))).sort(laterFirst);
    if (words === "") return mine ? pagedRows(held, pages.rows, pages.next) : [];
    // What the screen can tell itself stands at once, then everything the core finds, each as the screen has it now.
    const fresh = new Map(held.map((row) => [row.number, row]));
    const found = mine ? pages.rows.map((row) => { const now = fresh.get(row.number); return now && now.rev >= row.rev ? now : row; }) : [];
    const numbers = new Set(found.map((row) => row.number));
    return [...found, ...held.filter((row) => !numbers.has(row.number) && says(row, words))].sort(laterFirst);
  }, [asks, words, held, mine, pages]);
  const onMore = useCallback(() => { if (mine && pages.next && pages.state === "ready" && reading.current === null) void read(pages, PAGE, false); }, [mine, pages, read]);
  const onRetry = useCallback(() => void read(mine ? pages : none(want), PAGE, false), [mine, pages, read, want]);
  if (!asks) return { rows, hits: NO_HITS, more: false, state: "ready", onMore, onRetry };
  return { rows, hits: mine ? pages.hits : NO_HITS, more: mine && pages.next !== null, state: mine ? pages.state : "reading", onMore, onRetry };
}
