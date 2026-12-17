// The answer a conversation draws as being written, from the turn's last word to the reply the core stored with its end.
// The core ends a turn under one lock: it stores the reply, moves the thread's `rev` and drops the turn from `desk_live`,
// so one frame says all three. A window holds the stored reply only once it read the thread's page again, a call away,
// and until then the page it draws is the one from before the end: it draws the turn's last words in the meantime, so
// the answer stays on its line instead of going off the screen until the read lands (operator report 2026-12-17).

import { useRef } from "react";
import type { DeskLiveTurn } from "./snapshot";

/** The last turn a conversation drew while it ran, and the thread `rev` it was drawn against. */
type Drawn = { thread: number; turn: DeskLiveTurn; rev: number };

/**
 * What a conversation draws as its answer being written: the running turn, else the one that just ended while the page
 * drawn is older than the row the core listed at that end (its `rev` past the one the turn last ran under, the page's
 * behind it). A turn that ended without changing its thread stores nothing to wait for, and is gone at once.
 */
export function answerTurn(drawn: Drawn | null, thread: number | null, live: DeskLiveTurn | null, listed: number | null, page: number | null): { turn: DeskLiveTurn | null; drawn: Drawn | null } {
  if (thread === null) return { turn: null, drawn: null };
  if (live) return { turn: live, drawn: { thread, turn: live, rev: listed ?? page ?? 0 } };
  if (drawn === null || drawn.thread !== thread || listed === null || listed <= drawn.rev || (page !== null && page >= listed)) return { turn: null, drawn: null };
  return { turn: drawn.turn, drawn };
}

/** [`answerTurn`] kept across a conversation's draws: `listed` is its row's `rev` as the snapshot lists it, `page` the `rev` of the page it draws. */
export function useAnswerTurn(thread: number | null, live: DeskLiveTurn | null, listed: number | null, page: number | null): DeskLiveTurn | null {
  const drawn = useRef<Drawn | null>(null);
  const next = answerTurn(drawn.current, thread, live, listed, page);
  drawn.current = next.drawn;
  return next.turn;
}
