// A turn's line from its first word to the reply the core stored with its end. While it runs the turn's rows are keyed by
// the turn (`live<n>`), and once it ended they are its reply's (`r<id>`, the first one the reply's id), which a scroll
// place and a quote find it by. The reply that came as the drawn turn went keeps the turn's keys for React, so the line
// the operator was reading is never drawn again: no chip root, selection or hover starts over (operator report 2026-12-17).

import { ownReply } from "../../calledAnswers";
import { useRef } from "react";
import type { DeskItem } from "../../desk";
import type { DeskRow } from "./desk-turns";

type Seen = { serial: number; live: boolean; ids: ReadonlySet<number>; handed: ReadonlyMap<number, string> };

/** The turn key a row stands in: its reply's or the running turn's; none for an item outside any turn. */
function turnOf(row: DeskRow): string | null {
  if (row.kind === "item") return row.turn ?? null;
  if (row.kind === "segment") return row.segment.source.key;
  return row.source.key;
}

/** The React key a row is drawn under: its own, or for a reply a drawn turn ended as, the key the turn's row had. */
export function drawnKey(row: DeskRow, handed: ReadonlyMap<number, string>): string {
  const turn = turnOf(row);
  if (turn === null || !turn.startsWith("r")) return row.key;
  const reply = Number(turn.slice(1));
  const key = handed.get(reply);
  if (key === undefined) return row.key;
  return row.key === String(reply) ? key : `${key}${row.key.slice(turn.length)}`;
}

/**
 * What one conversation's draws know of its turns: the key of the turn being written, new for each turn, and the
 * replies drawn turns ended as, each with its turn's key. The newest reply that came in the draw the turn went in is the
 * one it ended as; a turn that left no reply hands nothing. Kept only for replies the conversation still holds.
 */
export function handTurns(seen: Seen | null, items: readonly DeskItem[], live: boolean): Seen {
  const before = seen ?? { serial: 0, live: false, ids: new Set<number>(), handed: new Map<number, string>() };
  const serial = live && !before.live ? before.serial + 1 : before.serial;
  const ids = new Set(items.map((item) => item.id));
  const handed = new Map<number, string>([...before.handed.entries()].filter(([reply]) => ids.has(reply)));
  if (!live && before.live) {
    const came = [...items].reverse().find((item) => ownReply(item) && !before.ids.has(item.id));
    if (came) handed.set(came.id, `live${before.serial}`);
  }
  return { serial, live, ids, handed };
}

/** [`handTurns`] kept across a conversation's draws: the running turn's key and the replies turns ended as. */
export function useHandedTurns(items: readonly DeskItem[], live: boolean): { liveKey: string; handed: ReadonlyMap<number, string> } {
  const seen = useRef<Seen | null>(null);
  const now = handTurns(seen.current, items, live);
  seen.current = now;
  return { liveKey: `live${now.serial}`, handed: now.handed };
}
