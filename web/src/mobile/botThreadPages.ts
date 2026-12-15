// A bot's threads as its list on the phone reads them (`BotThreadList`): the one that moved last first, or those some words find,
// from the bot's frame and the pages the computer answers past it (`activityPages.ts`, the desktop list's own reader). What was read
// and searched is kept for the bot whose list was open last, so a thread opened from it returns to the list as it was left.

import { useEffect, useMemo } from "react";
import { rowSays, useActivityPages, type KeptPages, type ThreadPages } from "../activityPages";
import { readThreads } from "./botThreads";
import type { PhoneBot, PhoneThreadRow } from "./protocol";
import { usePhone } from "./store";

export type BotThreadPages = ThreadPages<PhoneThreadRow>;

const NO_ROWS: readonly PhoneThreadRow[] = [];

/** Whether a thread came from outside Hide: the bot's hotkey, a connection, a program or a terminal. */
const fromOutside = (row: PhoneThreadRow): boolean => row.source === "hotkey" || row.outside !== undefined;

/**
 * Whether a thread answers what is searched by what its row says: its number (`#12`), its title, its first words or its last reply's
 * line. The whole of a search on a computer that does not take `threads`.
 */
export function matches(row: PhoneThreadRow, words: string): boolean {
  return rowSays(row.number, [row.title, row.text, row.line?.kind === "text" ? row.line.text : row.line?.line], words);
}

type KeptList = { search: string; room: KeptPages<PhoneThreadRow>; outside: KeptPages<PhoneThreadRow> };

let kept: { of: string; list: KeptList } | null = null;

/** What the list of `bot` on computer `host` held when it was last open; another bot's replaces it. */
export function keptList(host: string | null, bot: string): KeptList {
  const of = JSON.stringify([host, bot]);
  if (kept?.of !== of) kept = { of, list: { search: "", room: { current: null }, outside: { current: null } } };
  return kept.list;
}

/** One part of a bot's threads on a computer that takes `threads`: those started in Hide, or those from outside. */
export function useBotThreadPages(bot: PhoneBot, outside: boolean, words: string, held: KeptPages<PhoneThreadRow>): BotThreadPages {
  const frameRows = usePhone((s) => s.bots?.rows ?? NO_ROWS);
  const connected = usePhone((s) => s.connected);
  const rows = useMemo(() => frameRows.filter((row) => row.bot === bot.id && row.source !== "conversation" && fromOutside(row) === outside), [frameRows, bot.id, outside]);
  const pages = useActivityPages({
    want: JSON.stringify([bot.id, outside, words]), words, held: rows, says: matches, kept: held,
    asks: words !== "" || bot.more,
    rev: bot.rows_rev ?? 0,
    read: (from, until) => readThreads({ bot: bot.id, outside, find: words, from, ...(until ? { until } : {}) }),
  });
  // A connection that came back asks again for what it lost.
  const { state, onRetry } = pages;
  useEffect(() => {
    if (connected && state === "failed") onRetry();
  }, [connected]);
  return pages;
}
