// A bot's threads as `모든 스레드` and `외부 대화` list them on the desktop (contract B17, B20; `activityPages.ts`), of one
// project or with some words in them: the window's section is what it holds, so a bot whose every thread is among its rows makes
// no call.

import { useMemo } from "react";
import { rowSays, useActivityPages, type ThreadPages } from "./activityPages";
import { botThreads, passesFilter, rowBot } from "./deskBots";
import { callDeskThreads } from "./deskThreadCall";
import type { DeskBotFilter, DeskThreadRow } from "./snapshot";
import { useShellStore } from "./store";

const NO_ROWS: readonly DeskThreadRow[] = [];

/** Whether a row stands in `외부 대화` rather than `모든 스레드`: something outside Hide wrote it. */
export const fromOutside = (row: Pick<DeskThreadRow, "source">): boolean => row.source !== undefined && row.source !== null;

/** Whether a row the window holds has `words` in what it says itself: the whole of a find on an older core. */
const says = (row: DeskThreadRow, words: string): boolean => rowSays(row.number, [row.title, row.text, row.summary], words);

export function useThreadPages({ bot, outside = false, filter = null, find = "" }: { bot: string; outside?: boolean; filter?: DeskBotFilter | null; find?: string }): ThreadPages {
  const section = useShellStore((s) => s.deskThreads);
  const words = find.trim();
  const own = botThreads(section, bot);
  const want = JSON.stringify([bot, outside, filter, words]);
  const held = useMemo(
    () => [...(section?.rows ?? NO_ROWS), ...(section?.live_rows ?? NO_ROWS)].filter((row) => rowBot(row) === bot && fromOutside(row) === outside && passesFilter(row, filter)),
    [section, want],
  );
  return useActivityPages({
    want, words, held, says,
    asks: own?.listed !== undefined && (words !== "" || own.more),
    // A find is read again only for a deleted thread: reading every word again would follow each turn of a thread.
    rev: `${words === "" ? (own?.rows_rev ?? 0) : ""}:${section?.sweep_rev ?? 0}`,
    read: async (from) => {
      const answer = await callDeskThreads({ threads: { bot, place: outside ? "outside" : "room", filter, find: words, from } });
      if (answer.ok) return answer.value;
      useShellStore.getState().noteDiagnostic(`desk threads: ${answer.code}`);
      return null;
    },
  });
}
