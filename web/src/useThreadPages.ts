// A bot's threads as `모든 스레드` and `외부 대화` list them (contract B17, B20): the one that moved last first, 50 at a
// time, of one project or with some words in them. What the snapshot holds is read from it and never asked again: a bot
// whose every thread is among the section's rows makes no call, and a row a page brought is drawn as the section has it
// now. The core does the finding (`desk_thread_call` `threads`), since a window holds no thread's words.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { botThreads, passesFilter, rowBot } from "./deskBots";
import { fromOutside } from "./deskNow";
import { callDeskThreads, type CallAnswer } from "./deskThreadCall";
import type { DeskBotFilter, DeskThreadHit, DeskThreadRow, DeskThreadSpot, DeskThreadsPage } from "./snapshot";
import { useShellStore } from "./store";

/** The threads one page adds at least while there are more (`DESK_THREAD_ROWS` in hide-core). */
const PAGE = 50;
/** How long the words stand before they are looked for, so a word typed is one search. */
const TYPING_MS = 200;

const NO_ROWS: readonly DeskThreadRow[] = [];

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

type Pages = {
  of: string;
  rows: DeskThreadRow[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  next: DeskThreadSpot | null;
  /** How far the threads had changed when the list was first read: what changed after is read by itself (`since`). */
  rev: number | null;
  /** Threads a find could not read whole and has found nothing in. */
  unreadable: ReadonlySet<number>;
  state: "reading" | "ready" | "failed";
};

export type ThreadPages = {
  rows: readonly DeskThreadRow[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  /** More can be read by `onMore`. */
  more: boolean;
  /** How many threads may still hold the words, their record not read whole. */
  unreadable: number;
  state: Pages["state"];
  onMore: () => void;
  onRetry: () => void;
};

const NO_HITS: ReadonlyMap<number, DeskThreadHit> = new Map();
const NONE: ReadonlySet<number> = new Set();

/** `pages` with what `answer` brought: each thread once, in its newer copy. */
function joined(pages: Pages, { rows, hits, unreadable }: DeskThreadsPage): Pages {
  const brought = new Set(rows.map((row) => row.number));
  const all = [...pages.rows.filter((row) => !brought.has(row.number)), ...rows];
  const found = new Set(all.map((row) => row.number));
  return { ...pages, rows: all, hits: new Map([...pages.hits, ...hits.map((hit) => [hit.thread, hit] as const)]), unreadable: new Set([...pages.unreadable, ...unreadable].filter((thread) => !found.has(thread))) };
}

/** The threads in 읽을 것, as the core lists them now. */
const toRead = (): ReadonlySet<number> => new Set(useShellStore.getState().deskThreads?.reads);

/** The next older rows of `bot` on a core that pages them by number, those `keep` takes; where it goes on says the number alone. */
async function olderRows(bot: string, from: DeskThreadSpot | null, keep: (row: DeskThreadRow) => boolean): Promise<CallAnswer<DeskThreadsPage>> {
  const before = from?.thread ?? useShellStore.getState().deskThreads?.rows[0]?.number ?? Number.MAX_SAFE_INTEGER;
  const answer = await callDeskThreads({ list: { bot, before } });
  if (!answer.ok) return answer;
  const { rows, more } = answer.value;
  const oldest = rows[0];
  return { ok: true, value: { rows: rows.filter(keep), hits: [], next: more && oldest ? { at_unix_ms: 0, thread: oldest.number } : null, rev: 0, unreadable: [] } };
}

/**
 * The list `bot`, `outside`, `filter`, `find` and `unread` (only what is in 읽을 것) name, read while `on`. A thread that
 * moves stands ahead of every page read later, so a list that changed is caught up from its top: a find reads only what
 * changed since, and any other list is read again as far as it stood. A list that comes back after its socket closed is
 * another to the core, which may be another core, and is read from its top.
 */
export function useThreadPages({ bot, outside = false, filter = null, find = "", unread = false, on = true }: { bot: string; outside?: boolean; filter?: DeskBotFilter | null; find?: string; unread?: boolean; on?: boolean }): ThreadPages {
  const section = useShellStore((s) => s.deskThreads);
  const words = find.trim();
  const own = botThreads(section, bot);
  // A core before `threads` pages its threads by number alone (`list`), so its older rows are read on that way.
  const legacy = own !== null && own.listed === undefined;
  const asks = on && own !== null && (legacy ? own.more : words !== "" || unread || own.more);

  const want = JSON.stringify([bot, outside, filter, words, unread]);
  const fresh = useMemo((): Pages => ({ of: want, rows: [], hits: NO_HITS, next: null, rev: null, unreadable: NONE, state: "reading" }), [want]);
  const [pages, setPages] = useState<Pages>({ ...fresh, of: "" });
  // The reading under way: another want, or this list gone, lets it go, and its answer changes nothing.
  const reading = useRef<object | null>(null);
  // This list to the core, and the turn of it that reads (`deskThreadsSearch`).
  const list = useRef("");
  if (list.current === "") list.current = crypto.randomUUID();
  const turn = useRef(0);
  // What the snapshot said when the list was last read or caught up.
  const readAt = useRef({ want: "", rev: 0, sweep: 0 });

  /** Asks until `enough`, from `cursor` on, and gives each answer to `take`; whether it came to its end, neither refused nor let go. */
  const ask = useCallback(async (cursor: DeskThreadSpot | null, since: number | null, take: (page: DeskThreadsPage) => { enough: boolean }): Promise<"done" | "failed" | "gone"> => {
    const mine = {};
    reading.current = mine;
    for (let from = cursor; ; ) {
      const answer = legacy
        ? await olderRows(bot, from, (row) => fromOutside(row) === outside && passesFilter(row, filter) && (words === "" || says(row, words)) && (!unread || toRead().has(row.number)))
        : await callDeskThreads({ threads: { bot, place: outside ? "outside" : "room", filter, find: words, from, ...(since === null ? {} : { since }), ...(unread ? { unread } : {}), search: { list: list.current, turn: turn.current } } });
      if (reading.current !== mine) return "gone";
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk threads: ${answer.code}`);
        reading.current = null;
        return "failed";
      }
      from = answer.value.next;
      if (take(answer.value).enough || !from) {
        reading.current = null;
        return "done";
      }
    }
  }, [want, legacy]);

  /** Reads on from `base` until `least` more threads came or none is left; each answer is drawn as it comes unless it replaces what stands (`quiet`). */
  const read = useCallback(async (base: Pages, least: number, quiet: boolean) => {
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
  const catchUp = useCallback(async (base: Pages, since: number) => {
    let now = base;
    let rev: number | null = null;
    const came = await ask(null, since, (page) => {
      now = joined(now, page);
      rev ??= page.rev;
      return { enough: false };
    });
    if (came === "failed") {
      readAt.current = { ...readAt.current, rev: -1 };
      setPages({ ...base, state: "failed" });
    } else if (came === "done") setPages({ ...now, rev: rev ?? since, state: "ready" });
  }, [ask]);

  useEffect(() => {
    if (!asks) return;
    turn.current += 1;
    const first = (): void => void read(fresh, PAGE, false);
    const typing = words === "" ? null : window.setTimeout(first, TYPING_MS);
    if (typing === null) first();
    return () => {
      if (typing !== null) window.clearTimeout(typing);
      // The core stops a find nobody waits for before its next file; any other read is over by then.
      if (words !== "" && !legacy && reading.current !== null) void callDeskThreads({ threads_stop: { list: list.current, turn: turn.current } });
      reading.current = null;
    };
  }, [fresh, asks, legacy, read]);

  const reads = section?.reads;
  const held = useMemo(() => {
    const waits = unread ? new Set(reads) : null;
    return [...(section?.rows ?? NO_ROWS), ...(section?.live_rows ?? NO_ROWS)].filter((row) => rowBot(row) === bot && fromOutside(row) === outside && passesFilter(row, filter) && (waits === null || waits.has(row.number)));
  }, [section, want]);
  const mine = pages.of === want;

  // Once a thread of the bot moved, or some were deleted, what was read is brought up to it in the background, one
  // reading at a time: rows only a page holds go stale, and a thread that moved was passed over by every later page.
  const rev = own?.rows_rev ?? 0;
  const sweep = section?.sweep_rev ?? 0;
  if (readAt.current.want !== want) readAt.current = { want, rev, sweep };
  const partial = useMemo(() => { const numbers = new Set(held.map((row) => row.number)); return mine && (pages.next !== null || pages.rows.some((row) => !numbers.has(row.number))); }, [held, mine, pages]);
  useEffect(() => {
    const at = readAt.current;
    if (!asks || !mine || pages.state !== "ready" || reading.current !== null || (at.rev === rev && at.sweep === sweep)) return;
    readAt.current = { want, rev, sweep };
    // A find is read again whole only for a deleted thread, or by a core that counts its changes anew: every word again
    // would follow each turn of a thread.
    if (words !== "" && !legacy && at.sweep === sweep && at.rev <= rev && pages.rev !== null) void catchUp(pages, pages.rev);
    else if (words !== "" || partial) void read(fresh, Math.max(pages.rows.length, 1), true);
  }, [asks, legacy, mine, partial, rev, sweep, fresh, pages, read, catchUp]);

  // The core that answers, none while the socket or a screen's link to its core is down. One ends a socket's lists with it
  // and takes none of their names again, and another one, behind the same socket too, counts changes from its own start.
  const core = useShellStore((s) => (s.connection === "live" && s.coreLink === null ? (s.daemon?.core_instance ?? "") : null));
  const asked = useRef(core);
  useEffect(() => {
    if (asked.current === core) return;
    asked.current = core;
    list.current = crypto.randomUUID();
    if (core === null || !asks || !mine) return;
    readAt.current = { want, rev, sweep };
    setPages((shown) => ({ ...shown, state: "reading" }));
    void read(fresh, Math.max(pages.rows.length, PAGE), true);
  }, [core]);

  const rows = useMemo(() => {
    if (!asks) return (words === "" ? [...held] : held.filter((row) => says(row, words))).sort(later);
    if (words === "") {
      const waits = unread ? new Set(reads) : null;
      return mine ? pagedRows(held, pages.rows, pages.next).filter((row) => waits === null || waits.has(row.number)) : unread ? [...held].sort(later) : NO_ROWS;
    }
    // What the window can tell itself stands at once, then everything the core finds, each as the section has it now.
    const nowHeld = new Map(held.map((row) => [row.number, row]));
    const found = mine ? pages.rows.map((row) => { const now = nowHeld.get(row.number); return now && now.rev >= row.rev ? now : row; }) : [];
    const numbers = new Set(found.map((row) => row.number));
    return [...found, ...held.filter((row) => !numbers.has(row.number) && says(row, words))].sort(later);
  }, [asks, words, held, mine, pages, reads]);
  const onMore = useCallback(() => { if (mine && pages.next && pages.state === "ready" && reading.current === null) void read(pages, PAGE, false); }, [mine, pages, read]);
  const onRetry = useCallback(() => {
    if (!mine) return;
    list.current = crypto.randomUUID();
    // What failed behind a list that stands is tried again as it was started, by what moved since.
    if (pages.state === "failed" && readAt.current.rev === -1) setPages({ ...pages, state: "ready" });
    else if (pages.state === "failed") void read(pages, PAGE, false);
    else void read(fresh, Math.max(pages.rows.length, PAGE), false);
  }, [mine, pages, read, fresh]);
  if (!asks) return { rows, hits: NO_HITS, more: false, unreadable: 0, state: "ready", onMore, onRetry };
  return { rows, hits: mine ? pages.hits : NO_HITS, more: mine && pages.next !== null, unreadable: mine ? pages.unreadable.size : 0, state: mine ? pages.state : "reading", onMore, onRetry };
}
