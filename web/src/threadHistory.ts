// Desktop and phone keep one contiguous window, dropping the opposite edge
// as the reader moves. Cache weights only while the items themselves live.
import { useLayoutEffect, useRef, type RefObject } from "react";
import { placeAt, scrollPlace } from "./conversationScroll";

const weights = new WeakMap<object, number>();
// Keep two full pages. Both edges retain a page to anchor the reader
// while the other is replaced, even on a slower renderer.
const KEEP_ITEMS = 200;
const KEEP_BYTES = 4 * 1024 * 1024;

/** How many bytes `item` is encoded, counted once while it lives. */
export function encodedBytes(item: object): number {
  const known = weights.get(item);
  if (known !== undefined) return known;
  const weight = new TextEncoder().encode(JSON.stringify(item)).length;
  weights.set(item, weight);
  return weight;
}

export function keepThreadWindow<T extends object>(items: T[], forward: boolean): T[] {
  let bytes = 0;
  let count = 0;
  while (count < items.length && count < KEEP_ITEMS) {
    const item = items[forward ? items.length - count - 1 : count]!;
    const weight = encodedBytes(item);
    if (count && bytes + weight > KEEP_BYTES) break;
    bytes += weight;
    count++;
  }
  return forward ? items.slice(items.length - count) : items.slice(0, count);
}

/** Preserve the reader's place across a page change, including when the
 * opposite edge was trimmed. A temporary end is not the live foot. */
export function useThreadEdges(
  scroller: RefObject<HTMLDivElement | null>, stick: RefObject<boolean>, items: readonly { id: number }[],
  more: boolean | undefined, newer: boolean | undefined, earlier: () => void, later: () => void,
): void {
  const place = useRef<ReturnType<typeof scrollPlace>>(null);
  const edges = useRef({ first: items[0]?.id, last: items.at(-1)?.id });
  useLayoutEffect(() => {
    const box = scroller.current;
    if (!box) return;
    const first = items[0]?.id;
    const last = items.at(-1)?.id;
    if (first !== edges.current.first || last !== edges.current.last) {
      if (place.current && !stick.current) placeAt(box, place.current);
      place.current = null;
      edges.current = { first, last };
    }
    const read = () => {
      if (box.clientHeight === 0) return;
      if (newer && box.scrollHeight - box.scrollTop - box.clientHeight < 80) {
        stick.current = false;
        place.current = scrollPlace(box);
        later();
      } else if (more && box.scrollTop <= 0 && !stick.current) {
        // The post stays at the top on every page. Anchor the first reply
        // instead so a second upward gesture can reach the next page.
        const row = box.querySelector<HTMLElement>("[data-scroll-anchor]:not([data-desk-thread-first])");
        place.current = row ? { anchor: row.dataset.scrollAnchor!, offset: row.getBoundingClientRect().top - box.getBoundingClientRect().top } : null;
        earlier();
      } else {
        place.current = null;
      }
    };
    box.addEventListener("scroll", read, { passive: true });
    if (newer && box.scrollHeight <= box.clientHeight) read();
    return () => box.removeEventListener("scroll", read);
  }, [scroller, stick, items, more, newer, earlier, later]);
}
