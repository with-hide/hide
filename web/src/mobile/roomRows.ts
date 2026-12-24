// The open bot's threads as the phone holds them: the frame's rows with the ones it read past the frame (`botRoomOlder`), read
// again whenever any of the bot's rows moved (`rows_rev`). The conversation's lines (`BotRoom`) and the bot's threads
// (`BotThreadList`) read them alike.

import { useEffect, useMemo, useRef } from "react";
import { readOlderRows, refreshRoomRows } from "./botThreads";
import type { PhoneBot, PhoneThreadRow } from "./protocol";
import { usePhone } from "./store";

const ROOM_REFRESH_RETRY_MS = 350;

/** A bot's threads, oldest first, each once, the frame's copy of one before a held one; its lasting conversation is none of them. */
function roomRows(bot: string, rows: readonly PhoneThreadRow[], older: readonly PhoneThreadRow[]): PhoneThreadRow[] {
  const live = rows.filter((row) => row.bot === bot && row.source !== "conversation");
  const shown = new Set(live.map((row) => row.number));
  return [...older.filter((row) => !shown.has(row.number)), ...live].sort((a, b) => a.number - b.number);
}

export type RoomRows = {
  rows: readonly PhoneThreadRow[];
  /** Older threads the phone has not read. */
  more: boolean;
  reading: boolean;
  /** The last read of older ones failed. */
  failed: boolean;
  /** The held ones could not be read again after a change; `retry` asks once more. */
  retry: (() => void) | null;
};

export function useRoomRows(bot: PhoneBot): RoomRows {
  const frameRows = usePhone((s) => s.bots?.rows);
  const older = usePhone((s) => (s.botRoomOlder?.bot === bot.id ? s.botRoomOlder : null));
  const connected = usePhone((s) => s.connected);
  const rows = useMemo(() => roomRows(bot.id, frameRows ?? [], older?.rows ?? []), [bot.id, frameRows, older?.rows]);
  const cachedRev = older?.rowsRev;
  const reading = older?.reading === true;
  const refreshFailed = older?.refreshFailed === true;
  const retried = useRef<{ bot: string; rev: number } | null>(null);
  const rev = bot.rows_rev;
  useEffect(() => {
    if (!connected || cachedRev === rev) {
      retried.current = null;
      return;
    }
    if (rev === undefined || cachedRev === undefined || reading) return;
    if (!refreshFailed) return refreshRoomRows(bot.id, rev);
    if (retried.current?.bot === bot.id && retried.current.rev === rev) return;
    const timer = window.setTimeout(() => {
      retried.current = { bot: bot.id, rev };
      refreshRoomRows(bot.id, rev);
    }, ROOM_REFRESH_RETRY_MS);
    return () => window.clearTimeout(timer);
  }, [connected, bot.id, rev, cachedRev, reading, refreshFailed]);
  // `cursor` is null until a `list` was read: the rows a conversation's page carried say nothing of what is older.
  const listed = older !== null && older.cursor !== null;
  return { rows, more: listed ? older.more : bot.more, reading, failed: older?.failed === true, retry: refreshFailed && rev !== undefined ? () => refreshRoomRows(bot.id, rev) : null };
}

/** Reads the bot's next older threads. */
export const readMoreRows = (bot: PhoneBot): void => void readOlderRows(bot.id);
