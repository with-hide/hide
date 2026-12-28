// Which rows of a phone's conversation are drawn: the ones its end shows first, and more over them as the reader nears their top. A row
// over what is read moves nothing (`EndScroller`), so rows join there without a height being guessed, and one drawn stays.

import { useCallback, useState } from "react";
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
  const [top, setTop] = useState<string | null>(null);
  const reached = [top, kept, ...keep.map(([first]) => first)].flatMap((key) => (key === null ? [] : (rowIndex(key) ?? [])));
  const from = Math.max(0, Math.min(rows.length - FIRST_ROWS, ...reached));
  // Kept by its row, so an older page that joins and words that come leave the same rows drawn.
  const first = rows[from]?.key ?? null;
  if (first !== top) setTop(first);
  const more = useCallback(() => {
    if (from === 0) return false;
    setTop(rows[Math.max(0, from - MORE_ROWS)]!.key);
    return true;
  }, [rows, from]);
  return { from, more };
}
