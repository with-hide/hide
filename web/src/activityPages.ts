// A bot's threads as a list reads them, on the desktop and on the phone (contract B17, B20): the one that moved last first, 50 at
// a time, or with some words in them. What the screen holds already (`held`) is read from it and never asked again, and a row a page
// brought is drawn as the screen has it now. The core does the finding (`threads`), since a screen holds no thread's words.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { DeskThreadHit, DeskThreadRow, DeskThreadSpot, DeskThreadsSearch } from "./snapshot";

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

type Pages<R> = {
  of: string;
  rows: R[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  next: DeskThreadSpot | null;
  /** How far the threads had changed when the list was first read: what changed after is read by itself (`since`); null from a core that counts none. */
  rev: number | null;
  /** Threads a find could not read whole and has found nothing in. */
  unreadable: ReadonlySet<number>;
  state: "reading" | "ready" | "failed";
};

export type ThreadPages<R = DeskThreadRow> = {
  rows: readonly R[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  /** More can be read by `onMore`. */
  more: boolean;
  /** How many threads may still hold the words, their record not read whole. */
  unreadable: number;
  state: Pages<R>["state"];
  onMore: () => void;
  onRetry: () => void;
};

/** What one read answers, as the core's page (`DeskThreadsPage`). */
export type PageRead<R> = { rows: readonly R[]; hits: readonly DeskThreadHit[]; next: DeskThreadSpot | null; rev: number | null; unreadable: readonly number[] };

/** What the screen said when the list was last read or caught up. */
type ReadAt = { want: string; rev: number; sweep: number };

/** What a list had read when it left the screen, for one that comes back to stand as it was. */
export type KeptPages<R> = { current: { pages: Pages<R>; at: ReadAt; core: string | null } | null };

const NO_HITS: ReadonlyMap<number, DeskThreadHit> = new Map();
const NONE: ReadonlySet<number> = new Set();

/** `pages` with what `answer` brought: each thread once, in its newer copy. */
function joined<R extends PagedRow>(pages: Pages<R>, { rows, hits, unreadable }: PageRead<R>): Pages<R> {
  const brought = new Set(rows.map((row) => row.number));
  const all = [...pages.rows.filter((row) => !brought.has(row.number)), ...rows];
  const found = new Set(all.map((row) => row.number));
  return { ...pages, rows: all, hits: new Map([...pages.hits, ...hits.map((hit) => [hit.thread, hit] as const)]), unreadable: new Set([...pages.unreadable, ...unreadable].filter((thread) => !found.has(thread))) };
}

/**
 * The pages of one list. `want` names what is listed, and another one starts over; `words` is what is found in it, none for the whole
 * list; `asks` says whether the core is asked at all, `held` being everything there is while it is not. A thread that moves (`rev`)
 * stands ahead of every page read later, so a list that changed is caught up from its top: a find reads only what changed since, and
 * any other list is read again as far as it stood; a deleted one (`sweep`) has every list read again. A list whose connection closed
 * is another to the core, which may be another core (`core`), and is read from its top once one answers.
 */
export function useActivityPages<R extends PagedRow>({ want, words, held, waits = null, asks, rev, sweep = 0, core, read: answer, stop = null, says, kept }: {
  want: string;
  words: string;
  held: readonly R[];
  /** The threads the list keeps to, each dropped as it leaves them; null for a list that keeps every one. */
  waits?: ReadonlySet<number> | null;
  asks: boolean;
  rev: number;
  sweep?: number;
  /** The core that answers; null while none does. */
  core: string | null;
  /** Asks the core for the page after `from`, of what changed after `since`; null when it could not be read. `search` names this list to the core, and which of its turns reads. */
  read: (from: DeskThreadSpot | null, since: number | null, search: DeskThreadsSearch) => Promise<PageRead<R> | null>;
  /** Tells the core nobody waits for `search` any more. */
  stop?: ((search: DeskThreadsSearch) => void) | null;
  /** How a held row is found. */
  says: (row: R, words: string) => boolean;
  kept?: KeptPages<R>;
}): ThreadPages<R> {
  const fresh = useMemo((): Pages<R> => ({ of: want, rows: [], hits: NO_HITS, next: null, rev: null, unreadable: NONE, state: "reading" }), [want]);
  const [pages, setPages] = useState<Pages<R>>(() => kept?.current?.pages ?? { ...fresh, of: "" });
  // The reading under way: another want, or this list gone, lets it go, and its answer changes nothing.
  const reading = useRef<object | null>(null);
  // This list to the core, and the turn of it that reads.
  const search = useRef<DeskThreadsSearch | null>(null);
  search.current ??= { list: crypto.randomUUID(), turn: 0 };
  const renamed = () => { search.current = { list: crypto.randomUUID(), turn: search.current!.turn }; };
  const readAt = useRef<ReadAt>(kept?.current?.at ?? { want: "", rev: 0, sweep: 0 });

  /** Asks until `enough`, from `cursor` on, and gives each answer to `take`; whether it came to its end, neither refused nor let go. */
  const ask = useCallback(async (cursor: DeskThreadSpot | null, since: number | null, take: (page: PageRead<R>) => { enough: boolean }): Promise<"done" | "failed" | "gone"> => {
    const mine = {};
    reading.current = mine;
    for (let from = cursor; ; ) {
      const page = await answer(from, since, search.current!);
      if (reading.current !== mine) return "gone";
      if (!page) {
        reading.current = null;
        return "failed";
      }
      from = page.next;
      if (take(page).enough || !from) {
        reading.current = null;
        return "done";
      }
    }
  }, [want]);

  /** Reads on from `base` until `least` more threads came or none is left; each answer is drawn as it comes unless it replaces what stands (`quiet`). */
  const read = useCallback(async (base: Pages<R>, least: number, quiet: boolean) => {
    const end = base.rows.length + least;
    let now = base;
    if (!quiet) setPages({ ...now, state: "reading" });
    const came = await ask(base.next, null, (page) => {
      // The first page alone says how far the threads had changed before anything was read.
      now = { ...joined(now, page), next: page.next, rev: now.rev ?? page.rev };
      const enough = now.rows.length >= end;
      if (!quiet) setPages({ ...now, state: enough || !page.next ? "ready" : "reading" });
      return { enough };
    });
    if (came === "failed") {
      if (quiet) readAt.current = { ...readAt.current, rev: -1 };
      setPages((shown) => ({ ...(quiet ? shown : now), state: "failed" }));
    } else if (came === "done" && quiet) setPages({ ...now, state: "ready" });
  }, [ask, fresh]);

  /** Reads what changed since `base` was read, whatever is still left of it to read on. */
  const catchUp = useCallback(async (base: Pages<R>, since: number) => {
    let now = base;
    let changed: number | null = null;
    const came = await ask(null, since, (page) => {
      now = joined(now, page);
      changed ??= page.rev;
      return { enough: false };
    });
    if (came === "failed") {
      readAt.current = { ...readAt.current, rev: -1 };
      setPages({ ...base, state: "failed" });
    } else if (came === "done") setPages({ ...now, rev: changed ?? since, state: "ready" });
  }, [ask]);

  useEffect(() => {
    // What a list that came back had read stands; a thread moved since reads it again below.
    if (!asks || (kept?.current?.pages.of === want && pages === kept.current.pages)) return;
    search.current = { ...search.current!, turn: search.current!.turn + 1 };
    const first = (): void => void read(fresh, PAGE, false);
    const typing = words === "" ? null : window.setTimeout(first, TYPING_MS);
    if (typing === null) first();
    return () => {
      if (typing !== null) window.clearTimeout(typing);
      // The core stops a find nobody waits for before its next file; any other read is over by then.
      if (words !== "" && reading.current !== null) stop?.(search.current!);
      reading.current = null;
    };
  }, [fresh, asks, read]);

  const mine = pages.of === want;

  // Once a thread moved, or some were deleted, what was read is brought up to it in the background, one reading at a time: rows only
  // a page holds go stale, and a thread that moved was passed over by every later page.
  if (readAt.current.want !== want) readAt.current = { want, rev, sweep };
  const partial = useMemo(() => { const numbers = new Set(held.map((row) => row.number)); return mine && (pages.next !== null || pages.rows.some((row) => !numbers.has(row.number))); }, [held, mine, pages]);
  useEffect(() => {
    const at = readAt.current;
    if (!asks || !mine || pages.state !== "ready" || reading.current !== null || (at.rev === rev && at.sweep === sweep)) return;
    readAt.current = { want, rev, sweep };
    // A find is read again whole only for a deleted thread, or by a core that counts its changes anew or not at all: every word
    // again would follow each turn of a thread.
    if (words !== "" && at.sweep === sweep && at.rev <= rev && pages.rev !== null) void catchUp(pages, pages.rev);
    else if (words !== "" || partial) void read(fresh, Math.max(pages.rows.length, 1), true);
  }, [asks, mine, partial, rev, sweep, fresh, pages, read, catchUp]);

  // One core ends a closed connection's lists with it and takes none of their names again, and another counts changes from its own start.
  const asked = useRef(kept?.current ? kept.current.core : core);
  useEffect(() => {
    if (asked.current === core) return;
    asked.current = core;
    renamed();
    if (core === null || !asks || !mine) return;
    readAt.current = { want, rev, sweep };
    setPages((shown) => ({ ...shown, state: "reading" }));
    void read(fresh, Math.max(pages.rows.length, PAGE), true);
  }, [core]);
  useEffect(() => {
    if (kept && mine && pages.state === "ready") kept.current = { pages, at: readAt.current, core: asked.current };
  }, [kept, mine, pages]);

  const rows = useMemo(() => {
    if (!asks) return (words === "" ? [...held] : held.filter((row) => says(row, words))).sort(laterFirst);
    if (words === "") return mine ? pagedRows(held, pages.rows, pages.next).filter((row) => waits === null || waits.has(row.number)) : waits ? [...held].sort(laterFirst) : [];
    // What the screen can tell itself stands at once, then everything the core finds, each as the screen has it now.
    const nowHeld = new Map(held.map((row) => [row.number, row]));
    const found = mine ? pages.rows.map((row) => { const now = nowHeld.get(row.number); return now && now.rev >= row.rev ? now : row; }) : [];
    const numbers = new Set(found.map((row) => row.number));
    return [...found, ...held.filter((row) => !numbers.has(row.number) && says(row, words))].sort(laterFirst);
  }, [asks, words, held, waits, mine, pages]);
  const onMore = useCallback(() => { if (mine && pages.next && pages.state === "ready" && reading.current === null) void read(pages, PAGE, false); }, [mine, pages, read]);
  const onRetry = useCallback(() => {
    if (!mine) return;
    renamed();
    // What failed behind a list that stands is tried again as it was started, by what changed since.
    if (pages.state === "failed" && readAt.current.rev === -1) setPages({ ...pages, state: "ready" });
    else if (pages.state === "failed") void read(pages, PAGE, false);
    else void read(fresh, Math.max(pages.rows.length, PAGE), false);
  }, [mine, pages, read, fresh]);
  if (!asks) return { rows, hits: NO_HITS, more: false, unreadable: 0, state: "ready", onMore, onRetry };
  return { rows, hits: mine ? pages.hits : NO_HITS, more: mine && pages.next !== null, unreadable: mine ? pages.unreadable.size : 0, state: mine ? pages.state : "reading", onMore, onRetry };
}
