// A bot's threads as `모든 스레드` and `외부 대화` list them on the desktop (contract B17, B20; `activityPages.ts`), of one project or
// with some words in them: the window's section is what it holds, so a bot whose every thread is among its rows makes no call.

import { useMemo } from "react";
import { rowSays, useActivityPages, type PageRead, type ThreadPages } from "./activityPages";
import { botThreads, passesFilter, rowBot } from "./deskBots";
import { fromOutside } from "./deskNow";
import { callDeskThreads, type CallAnswer } from "./deskThreadCall";
import type { DeskBotFilter, DeskThreadRow, DeskThreadSpot } from "./snapshot";
import { useShellStore } from "./store";

export type { ThreadPages } from "./activityPages";

const NO_ROWS: readonly DeskThreadRow[] = [];

/** The threads in 읽을 것, as the core lists them now. */
const toRead = (): ReadonlySet<number> => new Set(useShellStore.getState().deskThreads?.reads);

/** Whether a row the window holds has `words` in what it says itself: the whole of a find on an older core. */
const says = (row: DeskThreadRow, words: string): boolean => rowSays(row.number, [row.title, row.text, row.summary], words);

/** The next older rows of `bot` on a core that pages them by number, those `keep` takes; where it goes on says the number alone. */
async function olderRows(bot: string, from: DeskThreadSpot | null, keep: (row: DeskThreadRow) => boolean): Promise<CallAnswer<PageRead<DeskThreadRow>>> {
  const before = from?.thread ?? useShellStore.getState().deskThreads?.rows[0]?.number ?? Number.MAX_SAFE_INTEGER;
  const answer = await callDeskThreads({ list: { bot, before } });
  if (!answer.ok) return answer;
  const { rows, more } = answer.value;
  const oldest = rows[0];
  return { ok: true, value: { rows: rows.filter(keep), hits: [], next: more && oldest ? { at_unix_ms: 0, thread: oldest.number } : null, rev: null, unreadable: [] } };
}

/** The list `bot`, `outside`, `filter`, `find` and `unread` (only what is in 읽을 것) name, read while `on`. */
export function useThreadPages({ bot, outside = false, filter = null, find = "", unread = false, on = true }: { bot: string; outside?: boolean; filter?: DeskBotFilter | null; find?: string; unread?: boolean; on?: boolean }): ThreadPages {
  const section = useShellStore((s) => s.deskThreads);
  const words = find.trim();
  const own = botThreads(section, bot);
  // A core before `threads` pages its threads by number alone (`list`), so its older rows are read on that way.
  const legacy = own !== null && own.listed === undefined;
  const want = JSON.stringify([bot, outside, filter, words, unread, legacy]);
  const reads = section?.reads;
  const waits = useMemo(() => (unread ? new Set(reads) : null), [unread, reads]);
  const held = useMemo(
    () => [...(section?.rows ?? NO_ROWS), ...(section?.live_rows ?? NO_ROWS)].filter((row) => rowBot(row) === bot && fromOutside(row) === outside && passesFilter(row, filter) && (waits === null || waits.has(row.number))),
    [section, want],
  );
  return useActivityPages({
    want, words, held, waits, says,
    asks: on && own !== null && (legacy ? own.more : words !== "" || unread || own.more),
    rev: own?.rows_rev ?? 0,
    sweep: section?.sweep_rev ?? 0,
    // None while the socket or a screen's link to its core is down; another core can stand behind the same socket too.
    core: useShellStore((s) => (s.connection === "live" && s.coreLink === null ? (s.daemon?.core_instance ?? "") : null)),
    read: async (from, since, search) => {
      const answer = legacy
        ? await olderRows(bot, from, (row) => fromOutside(row) === outside && passesFilter(row, filter) && (words === "" || says(row, words)) && (!unread || toRead().has(row.number)))
        : await callDeskThreads({ threads: { bot, place: outside ? "outside" : "room", filter, find: words, from, ...(since === null ? {} : { since }), ...(unread ? { unread } : {}), search } });
      if (answer.ok) return answer.value;
      useShellStore.getState().noteDiagnostic(`desk threads: ${answer.code}`);
      return null;
    },
    stop: legacy ? null : (search) => void callDeskThreads({ threads_stop: search }),
  });
}
