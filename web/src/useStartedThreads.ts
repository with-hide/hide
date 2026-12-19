import { useEffect, useMemo, useRef, useState } from "react";
import { startedByItem, toldThreads, withStarted, type StartedThreads } from "./talkLines";
import { callDeskThreads } from "./deskThreadCall";
import { useShellStore } from "./store";
import { botThreads, rowBot } from "./deskBots";
import type { DeskThreadPage, DeskThreadRow } from "./snapshot";

const NO_ROWS: readonly DeskThreadRow[] = [];
const NONE: ReadonlyMap<number, DeskThreadRow> = new Map();

/**
 * The threads started from the messages of bot `bot`'s conversation that this window holds, by message (contract B5). A
 * page carries the ones of its own items, and the section the newest fifty and every live one, so the newer copy of each
 * is drawn, and the automation threads its replies tell (`toldThreads`), whose lines stand under those replies too. One only a page carries goes stale when it changes out of the section's reach, so whenever a row of the bot
 * changes (`rows_rev`), or threads were swept, those are read again, and one no longer kept loses its line.
 */
export function useStartedThreads(bot: string, conversation: number | null, page: DeskThreadPage | null): StartedThreads {
  const rows = useShellStore((s) => s.deskThreads?.rows ?? NO_ROWS);
  const live = useShellStore((s) => s.deskThreads?.live_rows ?? NO_ROWS);
  const rev = useShellStore((s) => `${botThreads(s.deskThreads, bot)?.rows_rev ?? 0}:${s.deskThreads?.sweep_rev ?? 0}`);
  // What pages brought, for conversation `of`; another bot's room starts from nothing.
  const [paged, setPaged] = useState<{ of: number | null; rows: ReadonlyMap<number, DeskThreadRow>; gone: ReadonlySet<number> }>({ of: conversation, rows: NONE, gone: new Set() });
  const own = paged.of === conversation ? paged : null;
  const carried = page?.threads;
  const told = useMemo(() => toldThreads(page?.items ?? []), [page?.items]);
  useEffect(() => {
    if (conversation === null || !carried) return;
    setPaged((now) => {
      const same = now.of === conversation;
      const held = same ? now.rows : NONE;
      const next = withStarted(held, carried, conversation, told);
      return same && next === held ? now : { of: conversation, rows: next, gone: same ? now.gone : new Set() };
    });
  }, [conversation, carried, told]);
  const listed = useMemo(() => new Set([...rows, ...live].map((row) => row.number)), [rows, live]);
  // The rows only pages brought, read again in one call from the newest back to the oldest of them.
  const alone = useMemo(() => [...(own?.rows.keys() ?? [])].filter((number) => !listed.has(number) && !own!.gone.has(number)).sort((a, b) => a - b), [own, listed]);
  // The change the window last read them at: what it opened the conversation with is as new as that moment.
  const asked = useRef({ of: conversation, rev });
  if (asked.current.of !== conversation) asked.current = { of: conversation, rev };
  useEffect(() => {
    if (conversation === null || alone.length === 0 || asked.current.rev === rev) return;
    asked.current = { of: conversation, rev };
    const numbers = alone;
    void callDeskThreads({ list: { bot, before: numbers.at(-1)! + 1, through: numbers[0]! } }).then((answer) => {
      if (!answer.ok) return useShellStore.getState().noteDiagnostic(`desk thread lines: ${answer.code}`);
      const found = new Set(answer.value.rows.map((row) => row.number));
      setPaged((now) => (now.of !== conversation ? now : { of: conversation, rows: withStarted(now.rows, answer.value.rows, conversation, told), gone: new Set([...now.gone, ...numbers.filter((number) => !found.has(number))]) }));
    });
  }, [bot, conversation, alone, rev, told]);
  return useMemo(() => {
    if (conversation === null) return startedByItem([]);
    const held = withStarted(withStarted(own?.rows ?? NONE, rows, conversation, told), live, conversation, told);
    return startedByItem([...held.values()].filter((row) => rowBot(row) === bot && !(own?.gone.has(row.number) ?? false)), told, conversation);
  }, [bot, conversation, own, rows, live, told]);
}
