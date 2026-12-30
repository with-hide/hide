// Where the operator left each conversation (Desk's and a session's beside it), so leaving it for another
// screen and coming back shows the lines they were reading (mission-106 answer, picture section 5). The web's
// memory alone, while the app runs: the core keeps no scroll, and the app opened again starts at the foot.

/** A conversation left above its foot: the item at its top edge, by its `data-scroll-anchor`, and how far below that edge its top stood. */
export type ScrollPlace = { anchor: string; offset: number };

/** How many conversations keep their place; the one left longest ago goes first. */
export const KEPT_SCROLLS = 32;

const kept = new Map<string, ScrollPlace>();

/** An explicit jump (find, quote or question), distinct from a browser's layout-driven scrolling. */
export const CONVERSATION_NAVIGATE = "conversation-navigate";

/** The conversation laid its messages out at a new height, before it is painted: the end or the held place is kept in that same frame. */
export const CONVERSATION_RESIZED = "conversation-resized";

/** Asks a phone's conversation to stand at its end (`EndScroller`). */
export const CONVERSATION_TO_END = "conversation-to-end";
export const goToEnd = (box: HTMLElement | null): boolean | undefined => box?.dispatchEvent(new Event(CONVERSATION_TO_END));

export function scrollToItem(item: HTMLElement, options: ScrollIntoViewOptions): void {
  item.dispatchEvent(new Event(CONVERSATION_NAVIGATE, { bubbles: true }));
  item.scrollIntoView(options);
}

/** Remembers where `key`'s conversation was left: `null` at its foot, which is where one never left starts too. */
export function keepScroll(key: string, place: ScrollPlace | null): void {
  kept.delete(key);
  if (place === null) return;
  kept.set(key, place);
  while (kept.size > KEPT_SCROLLS) kept.delete(kept.keys().next().value!);
}

/** Where `key`'s conversation was left, `null` at its foot or never left. */
export function keptScroll(key: string): ScrollPlace | null {
  return kept.get(key) ?? null;
}

/** Forgets every place, for tests. */
export function forgetScrolls(): void {
  kept.clear();
}

/** Marks a box that lays its conversation out from the end up, whose `scrollTop` is 0 at the end and below it above (`EndScroller`). */
export const END_FIRST = { "data-end-first": "" };
const endFirst = (box: HTMLElement): boolean => box.dataset.endFirst !== undefined;

/** How far `box` stands from its conversation's end; below 0 while iOS lets a finger pull it past that. */
export const fromEnd = (box: HTMLElement): number => (endFirst(box) ? -box.scrollTop : box.scrollHeight - box.clientHeight - box.scrollTop);

/** How far `box` stands from the top of what it holds. */
export const fromTop = (box: HTMLElement): number => (endFirst(box) ? box.scrollHeight - box.clientHeight + box.scrollTop : box.scrollTop);

/** Takes `box` to the top of what it holds, from where the page before is read. */
export function goToTop(box: HTMLElement): void {
  box.scrollTop = endFirst(box) ? box.clientHeight - box.scrollHeight : 0;
}

function anchors(box: HTMLElement): HTMLElement[] {
  return [...box.querySelectorAll<HTMLElement>("[data-scroll-anchor]")];
}

/** The item at `box`'s top edge, the first whose bottom is below it, and where its top stands from the edge. */
export function scrollPlace(box: HTMLElement): ScrollPlace | null {
  const top = box.getBoundingClientRect().top;
  for (const item of anchors(box)) {
    const rect = item.getBoundingClientRect();
    if (rect.bottom > top) return { anchor: item.dataset.scrollAnchor!, offset: rect.top - top };
  }
  return null;
}

/** The item of `box` whose `data-scroll-anchor` is `anchor`, compared as words, so a key needs no escaping. */
export function scrollAnchor(box: HTMLElement, anchor: string): HTMLElement | null {
  return anchors(box).find((item) => item.dataset.scrollAnchor === anchor) ?? null;
}

function anchorOf(box: HTMLElement, place: ScrollPlace): HTMLElement | null {
  return scrollAnchor(box, place.anchor);
}

/** How far `place`'s item stands from where it was left, `null` while the conversation does not hold it. */
function drift(box: HTMLElement, place: ScrollPlace): number | null {
  const item = anchorOf(box, place);
  if (!item) return null;
  return item.getBoundingClientRect().top - box.getBoundingClientRect().top - place.offset;
}

/** Scrolls `box` so `place`'s item stands where it was left; false while the conversation does not hold it. */
export function placeAt(box: HTMLElement, place: ScrollPlace): boolean {
  const off = drift(box, place);
  if (off === null) return false;
  if (Math.abs(off) >= 1) box.scrollTop += off;
  return true;
}

/**
 * Whether `place`'s item still stands where it was left: a scroll that moved it was the operator's. While the
 * conversation draws no item at all, as when its lines are read again, the scroll the emptied box makes is no one's,
 * so the place is still held.
 */
export function stillAt(box: HTMLElement, place: ScrollPlace): boolean {
  const off = drift(box, place);
  if (off === null) return anchors(box).length === 0;
  return Math.abs(off) < 2;
}
