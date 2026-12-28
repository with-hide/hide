// Which rows of a phone's conversation are drawn: the ones its end shows first, and more over them as the reader nears their top. A row
// over what is read moves nothing (`EndScroller`), so rows join there without a height being guessed, and one drawn stays.

import { useCallback, useLayoutEffect, useReducer, useRef } from "react";
import type { RowSpan } from "./drawn-rows";

/** What a phone's screen shows of a conversation's end and two screens over it, in rows. */
const FIRST_ROWS = 24;
/** The rows that join each time: each piece of words is an editor of its own, a few milliseconds to make. */
const MORE_ROWS = 12;

/**
 * The index the drawn rows start at, and `more`, which draws rows over them and says whether there were any. The rows of `keep` (a
 * message brought into view, a find's hit) and the row `kept` (the place come back to) are drawn, with all under them.
 */
export function useRowsFromEnd(rows: readonly { key: string }[], rowIndex: (key: string) => number | undefined, keep: readonly RowSpan[], kept: string | null): { from: number; more: () => boolean } {
  /** The rows drawn last, by key, which say where they start among rows that joined over and under them. */
  const drawn = useRef<readonly string[]>([]);
  const redraw = useReducer((times: number) => times + 1, 0)[1];
  // A page that joins can name the first of them anew (a turn's one line, by the step it begins with now), and one can move down past
  // words that come (a turn's Views): the others say where they started.
  const start = Math.min(rows.length, ...drawn.current.flatMap((key, at) => { const now = rowIndex(key); return now === undefined ? [] : now - at; }));
  const reached = [kept, ...keep.map(([first]) => first)].flatMap((key) => (key === null ? [] : (rowIndex(key) ?? [])));
  const from = Math.max(0, Math.min(rows.length - FIRST_ROWS, start, ...reached));
  useLayoutEffect(() => {
    drawn.current = rows.slice(from).map((row) => row.key);
  }, [rows, from]);
  const more = useCallback(() => {
    if (from === 0) return false;
    drawn.current = rows.slice(Math.max(0, from - MORE_ROWS)).map((row) => row.key);
    redraw();
    return true;
  }, [rows, from]);
  return { from, more };
}
