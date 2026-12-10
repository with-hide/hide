// How a done node's `문서` splits its Views between pictures and name rows
// (mission-136): the pages whose kept picture can be read stand as a gallery
// of same-sized thumbnails, newest first, and every other View keeps its name
// row in the order the node opened them. A page counts as pictured while it
// names a kept picture that has not failed to read (`useStillDrawable`).

import type { LinkedView } from "./snapshot";

/** A View drawn as its picture: the kept picture's name and, when names repeat among the pictures, its place in the order they were opened (`2차`). */
export type PicturedView = { view: LinkedView; still: string; attempt: number | null };

export type ViewPictures = {
  /** The pictured Views, newest first; empty when no View has a picture to read. */
  pictures: PicturedView[];
  /** Every View with no picture to read, oldest first as the node opened them. */
  rows: LinkedView[];
};

/** The most cells the gallery shows before the rest wait behind `외 N`: about two rows of a panel's three or four. */
export const GALLERY_CELLS = 8;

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
  return { pictures: numbered.reverse(), rows };
}

/** The pictures the gallery shows: all of them while they fit its cells, else one cell fewer so `외 N` takes the last. */
export function galleryShown(pictures: readonly PicturedView[], all: boolean): { shown: readonly PicturedView[]; more: number } {
  if (all || pictures.length <= GALLERY_CELLS) return { shown: pictures, more: 0 };
  const shown = pictures.slice(0, GALLERY_CELLS - 1);
  return { shown, more: pictures.length - shown.length };
}
