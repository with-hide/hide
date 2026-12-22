// Where each list screen was left, so an agent, a mission or a pull request opened from it comes back to the rows that were read. The
// screens share the page's one scroller, which a short page opened over a long list sends to its top. The page's memory alone: the app
// opened again starts at the top.

import { useLayoutEffect, useRef, type RefObject } from "react";

/** One entry per list screen of each paired computer, which the phone caps (`MAX_HOSTS`). */
const tops = new Map<string, number>();

/** The scroller a phone screen stands in: the page's, or the sample's under its bar (`App`). */
const scrollerOf = (screen: HTMLElement): Element | null => screen.closest("[data-phone-scroller]") ?? document.scrollingElement;

/**
 * Starts the list screen `key` where it was left, the top the first time. Another computer's rows come and go a moment apart from the
 * screen (`usePresences`), as when the page turns to the computer whose row was pressed, so a list that is too short for its place, or
 * got shorter under the reader, keeps the place and is followed as it grows, until it reaches it or the person moves the list.
 */
export function useKeptTop(key: string): RefObject<HTMLElement | null> {
  const ref = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const screen = ref.current;
    const scroller = screen && scrollerOf(screen);
    if (!scroller) return;
    let top = tops.get(key) ?? 0;
    let height = 0;
    let short = true;
    const follow = () => {
      const now = screen.offsetHeight;
      if (now < height && scroller.scrollTop < top) short = true;
      height = now;
      if (short) {
        scroller.scrollTop = top;
        short = scroller.scrollTop < top - 1;
      } else top = scroller.scrollTop;
    };
    const moved = () => { short = false; };
    follow();
    const growth = new ResizeObserver(follow);
    growth.observe(screen);
    const moves = ["touchmove", "wheel", "keydown"] as const;
    for (const move of moves) window.addEventListener(move, moved, { passive: true });
    window.addEventListener("scroll", follow, { capture: true, passive: true });
    return () => {
      growth.disconnect();
      for (const move of moves) window.removeEventListener(move, moved);
      window.removeEventListener("scroll", follow, { capture: true });
      follow();
      tops.set(key, top);
    };
  }, [key]);
  return ref;
}
