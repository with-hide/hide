// A bot's threads as a list reads them on the desktop (contract B17, B20; mission-168 T1; `activityPages.ts`): the 스레드
// tab's, of one project, opened in one way, going on or over, or with some words in them, and 개요's 읽을 것 past the rows
// it was sent. The window's section is what it holds, so a bot whose every thread is among its rows makes no call.

import { useMemo, useState } from "react";
import { rowSays, useActivityPages, type KeptPages, type PageRead, type ThreadPages } from "./activityPages";
import { botThreads, openedIn, passesFilter, rowBot } from "./deskBots";
import { fromOutside } from "./deskNow";
import { callDeskThreads, type CallAnswer } from "./deskThreadCall";
import type { Automation, DeskBotFilter, DeskThreadRow, DeskThreadsOpened, DeskThreadSpot, DeskThreadsSection } from "./snapshot";
import { useShellStore } from "./store";

export type { ThreadPages } from "./activityPages";

const NO_ROWS: readonly DeskThreadRow[] = [];

/** Which of a bot's threads a list takes (`DeskThreadsRead.place`): those started in Hide, those from outside, or every one. */
export type ThreadsPlace = "room" | "outside" | "all";

/** The threads in 읽을 것, as the core lists them now. */
const toRead = (): ReadonlySet<number> => new Set(useShellStore.getState().deskThreads?.reads);

/** The threads that go on, in 내 차례, 읽을 것 or 작업 중, as the core lists them in `section`: the 스레드 tab's `진행 중`. */
export function goingOn(section: DeskThreadsSection | null): ReadonlySet<number> {
  return new Set([...(section?.asking ?? []), ...(section?.reads ?? []), ...(section?.active ?? [])]);
}

/** The threads an automation not yet done still wakes (the core's `automation_threads`). */
export function wokenThreads(automations: readonly Pick<Automation, "done" | "thread">[] | undefined): ReadonlySet<number> {
  return new Set((automations ?? []).flatMap((one) => (!one.done && one.thread ? [one.thread.number] : [])));
}

/**
 * Where a thread stands in the 스레드 tab, as the core's `threads` read puts it (round-3, 정한 것 28, 41): `going` when it
 * goes on (`goingOn`) or is a work thread a bot's follow-up wakes, `resting` when an automation opened it and still wakes
 * it, which leaves 끝남 to `자동화가`, else `over`.
 */
export function threadStands(row: DeskThreadRow, going: ReadonlySet<number>, woken: ReadonlySet<number>): "going" | "resting" | "over" {
  const byAutomation = row.opener.kind === "automation";
  if (going.has(row.number) || (woken.has(row.number) && !byAutomation)) return "going";
  return woken.has(row.number) && byAutomation ? "resting" : "over";
}

/** Whether a list that asks for threads going on (`ongoing`), or over, opened as `opened`, takes a thread standing as `stands`. */
export function takesThread(stands: "going" | "resting" | "over", ongoing: boolean, opened: DeskThreadsOpened | null): boolean {
  return ongoing ? stands === "going" : stands === "over" || (stands === "resting" && opened?.kind === "automation");
}

/** The threads a live automation wakes, the same set while the automations' list stands. */
export function useWokenThreads(): ReadonlySet<number> {
  const items = useShellStore((s) => s.automations?.items);
  return useMemo(() => wokenThreads(items), [items]);
}

/** Whether a row the window holds has `words` in what it says itself: the whole of a find on an older core. */
const says = (row: DeskThreadRow, words: string): boolean => rowSays(row.number, [row.title, row.text, row.summary], words);

/** Whether a row stands in `place`: the hotkey's conversations only in every one, the room's own conversation never. */
function inPlace(row: DeskThreadRow, place: ThreadsPlace): boolean {
  if (row.source === "conversation") return false;
  if (place === "all") return true;
  return row.source !== "hotkey" && fromOutside(row) === (place === "outside");
}

/** The next older rows of `bot` on a core that pages them by number, those `keep` takes; where it goes on says the number alone. */
async function olderRows(bot: string, from: DeskThreadSpot | null, keep: (row: DeskThreadRow) => boolean): Promise<CallAnswer<PageRead<DeskThreadRow>>> {
  const before = from?.thread ?? useShellStore.getState().deskThreads?.rows[0]?.number ?? Number.MAX_SAFE_INTEGER;
  const answer = await callDeskThreads({ list: { bot, before } });
  if (!answer.ok) return answer;
  const { rows, more } = answer.value;
  const oldest = rows[0];
  return { ok: true, value: { rows: rows.filter(keep), hits: [], next: more && oldest ? { at_unix_ms: 0, thread: oldest.number } : null, rev: null, unreadable: [] } };
}

/** What a list had read when it last left the screen (`useActivityPages`'s `kept`), with the core's count of it, which it stands on again. */
export type KeptThreads = KeptPages<DeskThreadRow> & { counted?: { want: string; total: number } | null };

/** What a list asks for: its bot and place, its project filter, where its threads were opened, whether they go on, its words, and 읽을 것 alone. */
export type ThreadsAsk = { bot: string; place?: ThreadsPlace; filter?: DeskBotFilter | null; opened?: DeskThreadsOpened | null; ongoing?: boolean | null; find?: string; unread?: boolean; on?: boolean; /** What the list had read when it last left the screen, which it stands on again. */ kept?: KeptThreads };

/**
 * The list `ask` names, read while `on`, and `total`, how many threads it takes before every page was read, its words
 * aside (the core's count; null for a find and from a core before it).
 */
export function useThreadPages({ bot, place = "room", filter = null, opened = null, ongoing = null, find = "", unread = false, on = true, kept }: ThreadsAsk): ThreadPages & { total: number | null } {
  const section = useShellStore((s) => s.deskThreads);
  const words = find.trim();
  const own = botThreads(section, bot);
  // A core before `threads` pages its threads by number alone (`list`), so its older rows are read on that way.
  const legacy = own !== null && own.listed === undefined;
  const want = JSON.stringify([bot, place, filter, opened, ongoing, words, unread, legacy]);
  const reads = section?.reads;
  const waits = useMemo(() => (unread ? new Set(reads) : null), [unread, reads]);
  const woken = useWokenThreads();
  const keep = useMemo(() => {
    const going = goingOn(section);
    return (row: DeskThreadRow) => rowBot(row) === bot && inPlace(row, place) && openedIn(row, opened) && passesFilter(row, filter) && (waits === null || waits.has(row.number)) && (ongoing === null || takesThread(threadStands(row, going, woken), ongoing, opened));
  }, [section, want, woken]);
  // The hotkey's conversations stand in the section's `sources`, never among its rows.
  const held = useMemo(() => [...(section?.rows ?? NO_ROWS), ...(section?.live_rows ?? NO_ROWS), ...(place === "all" ? (section?.sources ?? NO_ROWS) : NO_ROWS)].filter(keep), [section, keep, place]);
  const [counted, setCounted] = useState<{ want: string; total: number } | null>(() => kept?.counted ?? null);
  // The section holds the newest of the hotkey's conversations alone (`sources_more` counts the rest), so every one is the core's to list.
  const sourcesLeft = place === "all" && (section?.sources_more?.[bot] ?? 0) > 0;
  const asks = on && own !== null && (legacy ? own.more : words !== "" || unread || own.more || sourcesLeft);
  const pages = useActivityPages({
    want, words, held, waits, says, asks, kept,
    rev: own?.rows_rev ?? 0,
    sweep: section?.sweep_rev ?? 0,
    // None while the socket or a screen's link to its core is down; another core can stand behind the same socket too.
    core: useShellStore((s) => (s.connection === "live" && s.coreLink === null ? (s.daemon?.core_instance ?? "") : null)),
    read: async (from, since, search) => {
      const answer = legacy
        ? await olderRows(bot, from, (row) => keep(row) && (words === "" || says(row, words)) && (!unread || toRead().has(row.number)))
        : await callDeskThreads({ threads: { bot, place, filter, find: words, from, ...(opened === null ? {} : { opened }), ...(ongoing === null ? {} : { ongoing }), ...(since === null ? {} : { since }), ...(unread ? { unread } : {}), search } });
      if (!answer.ok) {
        useShellStore.getState().noteDiagnostic(`desk threads: ${answer.code}`);
        return null;
      }
      const total = (answer.value as { total?: number }).total;
      if (from === null && since === null && total !== undefined) {
        // Kept beside the pages, a list that comes back on them says the count it had.
        if (kept) kept.counted = { want, total };
        setCounted({ want, total });
      }
      return answer.value;
    },
    stop: legacy ? null : (search) => void callDeskThreads({ threads_stop: search }),
  });
  // A list the window holds whole counts what it holds.
  const total = !asks ? held.length : words === "" && counted?.want === want ? counted.total : null;
  return { ...pages, total };
}
