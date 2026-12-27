// Where each list of the phone was left, so what is opened from it, or another screen, comes back to the rows that were read. A list
// screen scrolls the box its screen stands in (`PageStack.tsx`), which goes with a screen no longer kept; a list in a box
// of its own is that box's scroller (`data-phone-scroller`). A bot's conversation and its thread list keep their place by the item instead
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

/** The scroller a screen stands in: a list's own box, the box its screen stands in (`PageStack`), or the page's where there is none (the gallery). */
export const scrollerOf = (list: HTMLElement): Element | null => list.closest("[data-phone-scroller]") ?? document.scrollingElement;

/** Takes the list on view to its top: a second press on its tab, or the iPhone's own tap on the status bar. */
export function scrollToTop(): void {
  const page = document.querySelector('[data-phone-page="top"]');
  // A list in a box of its own is what scrolls, not the box its screen stands in.
  const list = [...(page?.querySelectorAll("[data-phone-scroller]") ?? [])].findLast((box) => box.scrollTop > 0);
  list?.scrollTo({ top: 0, behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
}

/** Whether the scroller stands elsewhere than where it was `placed`, and not because its rows went and left it at its new end. */
function movedFrom(scroller: Element, placed: number): boolean {
  const cut = scroller.scrollTop < placed && scroller.scrollTop >= scroller.scrollHeight - scroller.clientHeight - 1;
  return !cut && Math.abs(scroller.scrollTop - placed) > 1;
}

/**
 * Starts the list `key` where it was left, the top the first time, and starts it so again when `turn` changes, as when 모든 기기 turns
 * to the computer whose row was pressed. Until the list is `whole` another computer's rows may still come, under the place or over it,
 * so each drawing is put there again, reached or not. From then on, or once it scrolled any other way, its place is the person's.
 */
export function useKeptTop<T extends HTMLElement = HTMLElement>(key: string, { turn = null, whole = true }: { turn?: string | null; whole?: boolean } = {}): RefObject<T | null> {
  const ref = useRef<T>(null);
  /** `top` is where the list stands for the person; while it is being put `back`, `placed` is where it was last put, if it was yet. */
  const at = useRef<{ top: number; back: boolean; placed: number | null }>({ top: 0, back: false, placed: null });
  useLayoutEffect(() => {
    const list = ref.current;
    const scroller = list && scrollerOf(list);
    if (!scroller) return;
    const here = at.current;
    here.top = tops.get(key) ?? 0;
    here.back = true;
    here.placed = null;
    // While the list is put back, the browser holds no row of it in place itself: rows arriving over that one would move it twice.
    list.style.overflowAnchor = "none";
    const scrolled = () => {
      if (here.back) {
        if (here.placed === null || !movedFrom(scroller, here.placed)) return;
        here.back = false;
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
    if (!scroller || !here.back) return;
    // A drawing can come between the person's scroll and its event: where they went stands, and is not put back.
    const moved = here.placed !== null && movedFrom(scroller, here.placed);
    if (!moved) {
      scroller.scrollTop = here.top;
      here.placed = scroller.scrollTop;
      if (!whole) return;
    }
    here.top = scroller.scrollTop;
    here.back = false;
    list.style.overflowAnchor = "";
  });
  return ref;
}
