// Where each list of the phone was left, so what is opened from it, or another screen, comes back to the rows that were read. A list
// screen scrolls the page's one scroller, which a short page opened over a long list sends to its top; a list in a box of its own is
// that box's scroller (`data-phone-scroller`). A bot's conversation and its thread list keep their place by the item instead
// (`conversationScroll.ts`), since theirs grow at the top while they are read. The page's memory alone: the app opened again starts at
// the top.

import { useLayoutEffect, useRef, type RefObject } from "react";

/** How many lists keep their place; the one left longest ago goes first. */
const KEPT_TOPS = 32;
const tops = new Map<string, number>();

function keep(key: string, top: number): void {
  tops.delete(key);
  if (top > 0) tops.set(key, top);
  while (tops.size > KEPT_TOPS) tops.delete(tops.keys().next().value!);
}

/** The scroller a list stands in: its own box, the sample's under its bar (`App`), or the page's. */
const scrollerOf = (list: HTMLElement): Element | null => list.closest("[data-phone-scroller]") ?? document.scrollingElement;

/**
 * Starts the list `key` where it was left, the top the first time, and starts it so again when `turn` changes, as when 모든 기기 turns
 * to the computer whose row was pressed. Until the list is `whole` another computer's rows may still come, under the place or over it,
 * so each drawing is put there again, reached or not. From then on, or once it scrolled any other way, its place is the person's.
 */
export function useKeptTop<T extends HTMLElement = HTMLElement>(key: string, { turn = null, whole = true }: { turn?: string | null; whole?: boolean } = {}): RefObject<T | null> {
  const ref = useRef<T>(null);
  /** `top` is where the list stands for the person; `placed`, only until it is whole there, where it was last put. */
  const at = useRef<{ top: number; placed: number | null }>({ top: 0, placed: null });
  useLayoutEffect(() => {
    const list = ref.current;
    const scroller = list && scrollerOf(list);
    if (!scroller) return;
    const here = at.current;
    here.top = tops.get(key) ?? 0;
    here.placed = here.top;
    // While the list is put back, the browser holds no row of it in place itself: rows arriving over that one would move it twice.
    list.style.overflowAnchor = "none";
    const scrolled = () => {
      if (here.placed !== null) {
        // Too short for its place, the list stands at its end, which moves as rows come and go.
        const cut = here.placed < here.top - 1 && scroller.scrollTop >= scroller.scrollHeight - scroller.clientHeight - 1;
        if (cut || Math.abs(scroller.scrollTop - here.placed) <= 1) return;
        here.placed = null;
        list.style.overflowAnchor = "";
      }
      here.top = scroller.scrollTop;
    };
    window.addEventListener("scroll", scrolled, { capture: true, passive: true });
    return () => {
      window.removeEventListener("scroll", scrolled, { capture: true });
      // Not what the scroller says now: the rows that held it there may have just left.
      keep(key, here.top);
    };
  }, [key, turn]);
  useLayoutEffect(() => {
    const here = at.current;
    const list = ref.current;
    const scroller = list && scrollerOf(list);
    if (!scroller || here.placed === null) return;
    scroller.scrollTop = here.top;
    here.placed = scroller.scrollTop;
    if (!whole) return;
    here.top = here.placed;
    here.placed = null;
    list.style.overflowAnchor = "";
  });
  return ref;
}
