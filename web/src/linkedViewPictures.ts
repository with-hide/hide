// How a done node's `문서` splits its Views between pictures and name rows
// (mission-136, Doop page `미션 노드 결과물 미리보기 (12-06)`): the newest page
// whose kept picture can be read stands large, the pictured pages before it
// stand small, newest first, and every other View keeps its name row in the
// order the node opened them. A page counts as pictured while it names a kept
// picture that has not failed to read (`useStillDrawable`).

import type { LinkedView } from "./snapshot";

/** A View drawn as its picture: the kept picture's name and, when names repeat among the pictures, its place in the order they were opened (`2차`). */
export type PicturedView = { view: LinkedView; still: string; attempt: number | null };

export type ViewPictures = {
  /** The newest pictured View, drawn large; none when no View has a picture to read. */
  latest: PicturedView | null;
  /** The pictured Views before it, newest first. */
  earlier: PicturedView[];
  /** Every View with no picture to read, oldest first as the node opened them. */
  rows: LinkedView[];
};

/** How many earlier pictures the strip shows before its `외 N`. */
export const STRIP_PICTURES = 2;

/** Splits a node's Views, oldest first as the core sends them, by whether each one's picture can be drawn. */
export function viewPictures(views: readonly LinkedView[], drawable: (still: string | undefined) => boolean): ViewPictures {
  const pictured: { view: LinkedView; still: string }[] = [];
  const rows: LinkedView[] = [];
  for (const view of views) {
    if (view.kind === "browser" && view.still !== undefined && drawable(view.still)) pictured.push({ view, still: view.still });
    else rows.push(view);
  }
  // A place in the order is said only where a name alone cannot tell the pictures apart.
  const labels = new Set(pictured.map((one) => one.view.label));
  const repeats = labels.size < pictured.length;
  const numbered = pictured.map((one, at) => ({ ...one, attempt: repeats ? at + 1 : null }));
  const latest = numbered.at(-1) ?? null;
  return { latest, earlier: numbered.slice(0, -1).reverse(), rows };
}
