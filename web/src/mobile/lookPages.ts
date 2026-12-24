// Paging through one agent's or thread's Views in the viewer's head, `‹ 2/4 ›` (mission-177): the order the rows stood in where a View
// was pressed, the 볼 것 list's or the conversation's, so a View that turns seen under the reader never moves the pages, less those closed
// since. Pure.

import { splitLooks, type LookRow } from "./protocol";

/** The order the 볼 것 list draws its rows in, by id: not seen first, then seen. `opened` stands where it did when it was pressed. */
export function listOrder(rows: readonly LookRow[], opened?: Pick<LookRow, "id" | "unseen">): string[] {
  const asPressed = opened ? rows.map((row) => (row.id === opened.id ? { ...row, unseen: opened.unseen } : row)) : rows;
  const { unseen, seen } = splitLooks(asPressed);
  return [...unseen, ...seen].map((row) => row.id);
}

/** The order a conversation draws its rows in, by id (`drawn`, top to bottom, a View drawn twice at its first), then the Views it draws none of as the list has them. */
export function talkOrder(drawn: readonly string[], rows: readonly LookRow[]): string[] {
  return [...new Set([...drawn, ...listOrder(rows)])];
}

/** Where a View stands among the ones still listed, and the rows before and after it; null when it is the only one. */
export type LookPlace = { at: number; total: number; previous: LookRow | null; next: LookRow | null };

export function lookPlace(id: string, order: readonly string[], rows: readonly LookRow[]): LookPlace | null {
  const byId = new Map(rows.map((row) => [row.id, row]));
  const pages = order.filter((one) => one === id || byId.has(one));
  const at = pages.indexOf(id);
  if (at < 0 || pages.length < 2) return null;
  const row = (index: number) => byId.get(pages[index] ?? "") ?? null;
  return { at: at + 1, total: pages.length, previous: row(at - 1), next: row(at + 1) };
}
