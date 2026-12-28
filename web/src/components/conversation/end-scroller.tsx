// The box a phone's conversation scrolls in, an agent's and a bot's alike. It is laid out from its end up, as a phone's own chat lists
// are: the end is where the browser counts from, so words that come, grow or are measured, a page read in above and the keyboard leave
// the end, and whatever is read over what changed, where it stands, with nothing moving the scroll (docs/ui-behavior/phone-app/
// conversation.md, Scrolling a conversation).
//
// One thing is left to do here: what comes under older words being read. The scroll is moved by as much once it rests, and never before:
// iOS drops the throw or the bounce it is drawing when a page writes the scroll, and shows a frame of nothing. Until then what came is
// tucked under the end, out of the layout the reader sees.

import { useLayoutEffect, useRef, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { CONVERSATION_NAVIGATE, CONVERSATION_TO_END, END_FIRST, fromEnd, fromTop, keepScroll, keptScroll, placeAt, scrollAnchor, scrollPlace } from "../../conversationScroll";
import { cn } from "../../lib/utils";

/** How near the end still counts as at it, in pixels. */
const AT_END = 24;
/** A scroll that has not moved for this long rests; a finger that is down never does. */
const RESTS_MS = 150;
/** Where what is held ends before the conversation does, the page after is asked for this near its end. */
const NEXT_PX = 80;
/** The page before is asked for this many views of the conversation ahead of its top, so a throw goes on into it. */
const AHEAD_VIEWS = 2;

/**
 * `box` is the scroller itself, which stands at its end at once when asked to (`goToEnd`). `scrollKey` names the conversation, whose place is kept as it is left (`keepScroll`) and come back to. `follows` is false where what
 * is held ends before the conversation does, so its end is no end to stay at. `rowNow` says which row holds one's words now, for a row
 * drawn under another name since. `low`: a conversation shorter than the box stands at its foot, not its top.
 */
export function EndScroller({ box, scrollKey, follows = true, rowNow, low = false, onNearTop, onNearEnd, className, children, ...rest }: {
  box: RefObject<HTMLDivElement | null>;
  scrollKey: string | null;
  follows?: boolean;
  rowNow?: (row: string) => string | undefined;
  low?: boolean;
  onNearTop?: () => void;
  onNearEnd?: () => void;
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "onScroll">) {
  const words = useRef<HTMLDivElement>(null);
  const latest = useRef({ follows, rowNow, onNearTop, onNearEnd });
  latest.current = { follows, rowNow, onNearTop, onNearEnd };

  useLayoutEffect(() => {
    const scroller = box.current!;
    const content = words.current!;
    /** The place come back to, until the conversation holds its row. */
    let back = scrollKey === null ? null : keptScroll(scrollKey);
    let atEnd = back === null;
    /** Its end was asked for, which is stayed at though what is held ends there only until the newest is read. */
    let asked = false;
    /** The row read at the top while the end is away, and how far over the end it stood in a box of that height: only what comes under it changes that. */
    let read: { row: string; over: number; tall: number } | null = null;
    let tucked = 0;
    let touching = false;
    let moving = false;
    let last = 0;
    let rests: ReturnType<typeof setTimeout> | undefined;

    const over = (row: HTMLElement) => content.getBoundingClientRect().bottom - row.getBoundingClientRect().top;
    const tuck = (by: number) => {
      tucked = by;
      content.style.marginBottom = by === 0 ? "" : `${-by}px`;
    };
    /** Reads where the reader stands, off the scroll as it is. */
    const note = () => {
      const near = fromEnd(scroller) + tucked < AT_END;
      asked &&= near;
      atEnd = near && (latest.current.follows || asked);
      const place = atEnd ? null : scrollPlace(scroller);
      const row = place && scrollAnchor(scroller, place.anchor);
      read = place && row ? { row: place.anchor, over: over(row), tall: scroller.clientHeight } : null;
    };
    const comeBack = () => {
      if (!back) return;
      const row = scrollAnchor(scroller, back.anchor) ? back.anchor : latest.current.rowNow?.(back.anchor);
      const found = row !== undefined && placeAt(scroller, { ...back, anchor: row });
      // Read anew and still empty, it may yet hold the row; with rows and not that one, it opens at its end.
      if (!found && scroller.querySelector("[data-scroll-anchor]") === null) return;
      back = null;
      note();
    };
    /** Keeps the row being read where it stands over what changed under it. */
    const hold = () => {
      if (scroller.clientHeight === 0) return;
      // Too short to scroll, it is read on by itself.
      if (scroller.scrollHeight <= scroller.clientHeight) latest.current.onNearEnd?.();
      if (back) return comeBack();
      if (!read) return;
      const row = scrollAnchor(scroller, read.row);
      if (!row) return note();
      const under = over(row) - read.over - (scroller.clientHeight - read.tall);
      if (Math.abs(under) < 1) return;
      read = { row: read.row, over: over(row), tall: scroller.clientHeight };
      if (moving) tuck(tucked + under);
      else scroller.scrollTop -= under;
    };
    const rest = () => {
      if (touching) return;
      // A page busy for a while hears its scrolls late, so where it stands says whether it rests.
      if (scroller.scrollTop !== last) return wait();
      moving = false;
      if (tucked !== 0) {
        const by = tucked;
        const reached = latest.current.follows && fromEnd(scroller) < AT_END;
        tuck(0);
        if (!reached) scroller.scrollTop -= by;
      }
      note();
    };
    const wait = () => {
      last = scroller.scrollTop;
      clearTimeout(rests);
      rests = setTimeout(rest, RESTS_MS);
    };
    const scrolled = () => {
      moving = true;
      wait();
      hold();
      if (back) return;
      note();
      if (fromTop(scroller) < AHEAD_VIEWS * scroller.clientHeight) latest.current.onNearTop?.();
      if (fromEnd(scroller) < NEXT_PX) latest.current.onNearEnd?.();
    };
    const touch = () => {
      back = null;
      touching = moving = true;
      clearTimeout(rests);
    };
    const lift = () => {
      touching = false;
      wait();
    };
    // A find's hit or a pressed question is brought into view: the end is left, wherever that lands.
    const navigate = () => {
      back = null;
      note();
    };
    const toEnd = () => {
      back = null;
      tuck(0);
      if (scroller.scrollTop < 0) scroller.scrollTop = 0;
      asked = true;
      note();
    };

    if (back) comeBack();
    else if (scroller.scrollTop !== 0) scroller.scrollTop = 0;
    const laidOut = new ResizeObserver(hold);
    laidOut.observe(scroller);
    laidOut.observe(content);
    scroller.addEventListener("scroll", scrolled, { passive: true });
    scroller.addEventListener("touchstart", touch, { passive: true });
    scroller.addEventListener("touchend", lift, { passive: true });
    scroller.addEventListener("touchcancel", lift, { passive: true });
    scroller.addEventListener(CONVERSATION_NAVIGATE, navigate);
    scroller.addEventListener(CONVERSATION_TO_END, toEnd);
    return () => {
      clearTimeout(rests);
      laidOut.disconnect();
      scroller.removeEventListener("scroll", scrolled);
      scroller.removeEventListener("touchstart", touch);
      scroller.removeEventListener("touchend", lift);
      scroller.removeEventListener("touchcancel", lift);
      scroller.removeEventListener(CONVERSATION_NAVIGATE, navigate);
      scroller.removeEventListener(CONVERSATION_TO_END, toEnd);
      if (scrollKey !== null) keepScroll(scrollKey, back ?? (atEnd ? null : scrollPlace(scroller)));
      tuck(0);
    };
  }, [box, scrollKey]);

  return (
    <div ref={box} {...END_FIRST} {...rest} className={cn("flex min-w-0 flex-col-reverse overflow-auto overscroll-contain [overflow-anchor:none]", className)}>
      <div ref={words} className={cn("flex min-h-full w-full min-w-0 shrink-0 flex-col", low && "justify-end")}>{children}</div>
    </div>
  );
}
