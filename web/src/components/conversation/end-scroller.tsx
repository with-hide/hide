// The box a phone's conversation scrolls in, an agent's and a bot's alike. It is laid out from its end up, as a phone's own chat lists
// are: the end is where the browser counts from, so words that come, grow or are measured, a page read in above and the keyboard leave
// the end, and whatever is read over what changed, where it stands, with nothing moving the scroll (docs/ui-behavior/phone-app/
// conversation.md, Scrolling a conversation).
//
// One thing is left to do here: what comes under older words being read. The scroll is moved by as much once it rests, and never before:
// iOS drops the throw or the bounce it is drawing when a page writes the scroll, and shows a frame of nothing. Until then what came is
// tucked under the end, out of the layout the reader sees.

import { useEffect, useLayoutEffect, useRef, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { CONVERSATION_NAVIGATE, CONVERSATION_TO_END, END_FIRST, fromEnd, fromTop, keepScroll, keptScroll, placeAt, scrollAnchor, scrollPlace, stillAt } from "../../conversationScroll";
import { cn } from "../../lib/utils";

/** How near the end still counts as at it, in pixels. */
const AT_END = 24;
/** A scroll that has not moved for this long rests; a finger that is down never does. */
const RESTS_MS = 150;
/** Where what is held ends before the conversation does, the page after is asked for this near its end. */
const NEXT_PX = 80;
/** Where a line being read is looked for, in pixels under the top edge: past a gap between messages, a picture's top, a card's edge. */
const LINES_AT = [1, 24, 56, 104, 168];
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
  /** The reader nears the top of what is drawn. `reading`: a scroll of theirs took them there, not a conversation too short to have one. */
  onNearTop?: (reading: boolean) => void;
  onNearEnd?: () => void;
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "onScroll">) {
  const words = useRef<HTMLDivElement>(null);
  const latest = useRef({ follows, rowNow, onNearTop, onNearEnd });
  latest.current = { follows, rowNow, onNearTop, onNearEnd };
  const readOn = useRef<() => void>(() => undefined);

  useLayoutEffect(() => {
    const scroller = box.current!;
    const content = words.current!;
    /**
     * The place come back to, until its row stands there with the end away: its words can come late, too few at first to scroll that
     * far, and what stands over the box later still. A place that shows the end as well is the end once the box alone changes, as the
     * keyboard takes room from it.
     */
    let back = scrollKey === null ? null : keptScroll(scrollKey);
    /** Where the last try to come back put the scroll. */
    let put = 0;
    /** How tall the box was as that place was last seen, and how much it held; null until a frame of it was drawn. */
    let shown: { tall: number; held: number } | null = null;
    let atEnd = back === null;
    /** Its end was asked for, which is stayed at though what is held ends there only until the newest is read. */
    let asked = false;
    /**
     * What is read at the top while the end is away, and how far over the end it stood in a box of that height, which only what comes
     * under it changes: the very line, since a message grows under it as it is written and over it as a file's chip or a diagram comes in, and the foot of its
     * row for where that line is drawn anew.
     */
    let read: { line: Element | null; lineOver: number; row: string; rowOver: number; tall: number } | null = null;
    let tucked = 0;
    /** The fingers that came down on the conversation and did not leave yet. */
    const fingers = new Set<number>();
    const heard = new AbortController();
    let moving = false;
    /** The reader's last scroll ended near the top, so what joins there and leaves them near it is read on from. */
    let reading = false;
    let last = 0;
    let rests: ReturnType<typeof setTimeout> | undefined;

    const over = (one: Element, edge: "top" | "bottom") => content.getBoundingClientRect().bottom - one.getBoundingClientRect()[edge];
    const lineRead = (): Element | null => {
      const { left, top, width, height } = scroller.getBoundingClientRect();
      for (const under of LINES_AT) {
        const line = document.elementFromPoint(left + width / 2, top + under);
        if (line && content.contains(line) && line.getBoundingClientRect().height < height / 2) return line;
      }
      return null;
    };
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
      if (!row) {
        read = null;
        return;
      }
      const line = lineRead();
      read = { line, lineOver: line ? over(line, "top") : 0, row: place.anchor, rowOver: over(row, "bottom"), tall: scroller.clientHeight };
    };
    const comeBack = (): { tall: number; held: number } | void => {
      if (!back) return;
      const tall = scroller.clientHeight;
      const held = (content.lastElementChild?.getBoundingClientRect().bottom ?? 0) - (content.firstElementChild?.getBoundingClientRect().top ?? 0);
      if (shown !== null && shown.tall !== tall && Math.abs(shown.held - held) < 1) return toEnd();
      const anchor = scrollAnchor(scroller, back.anchor) ? back.anchor : latest.current.rowNow?.(back.anchor);
      const place = anchor === undefined ? null : { ...back, anchor };
      const found = place !== null && placeAt(scroller, place);
      // Read anew and still empty, it may yet hold the row; with rows and not that one, it opens at its end.
      const waits = found ? !stillAt(scroller, place) || fromEnd(scroller) < AT_END : scroller.querySelector("[data-scroll-anchor]") === null;
      put = scroller.scrollTop;
      if (waits) return { tall, held };
      back = null;
      note();
    };
    /** Keeps the line being read where it stands over what changed under it. */
    const hold = () => {
      if (scroller.clientHeight === 0) return;
      // Too short to scroll, it is read on by itself.
      if (scroller.scrollHeight <= scroller.clientHeight && latest.current.onNearEnd) {
        if (!back && !read) note();
        latest.current.onNearEnd();
      }
      if (back) {
        shown = comeBack() ?? null;
        return;
      }
      if (!read) return;
      const { line, lineOver, rowOver, tall } = read;
      const row = scrollAnchor(scroller, read.row);
      if (!line?.isConnected && !row) return note();
      const came = line?.isConnected ? over(line, "top") - lineOver : over(row!, "bottom") - rowOver;
      const under = came - (scroller.clientHeight - tall);
      if (Math.abs(under) < 1) return;
      // A line that left may come back for other words.
      read = { line: line?.isConnected ? line : null, lineOver: lineOver + came, row: read.row, rowOver: rowOver + came, tall: scroller.clientHeight };
      if (moving) tuck(tucked + under);
      else scroller.scrollTop -= under;
    };
    const rest = () => {
      if (fingers.size > 0) return;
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
    const nearTop = () => fromTop(scroller) < AHEAD_VIEWS * scroller.clientHeight;
    const scrolled = () => {
      // The scroll its own try to come back made is not the reader's.
      if (back && scroller.scrollTop === put) return;
      back = null;
      moving = true;
      wait();
      hold();
      note();
      reading = nearTop();
      if (reading) latest.current.onNearTop?.(true);
      if (fromEnd(scroller) < NEXT_PX) latest.current.onNearEnd?.();
    };
    const lift = ({ changedTouches }: TouchEvent) => {
      for (const { identifier } of Array.from(changedTouches)) fingers.delete(identifier);
      if (fingers.size === 0) wait();
    };
    // A finger's end is told where it came down, which may have left the page by then: words drawn again, a line that went.
    const touch = ({ target, changedTouches }: TouchEvent) => {
      back = null;
      moving = true;
      clearTimeout(rests);
      for (const { identifier } of Array.from(changedTouches)) fingers.add(identifier);
      for (const end of ["touchend", "touchcancel"] as const) (target as HTMLElement).addEventListener(end, lift, { passive: true, signal: heard.signal });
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

    readOn.current = () => { if (reading && nearTop()) latest.current.onNearTop?.(true); };

    if (back) comeBack();
    else if (scroller.scrollTop !== 0) scroller.scrollTop = 0;
    const laidOut = new ResizeObserver(() => {
      hold();
      if (scroller.clientHeight > 0 && nearTop()) latest.current.onNearTop?.(reading);
    });
    laidOut.observe(scroller);
    laidOut.observe(content);
    scroller.addEventListener("scroll", scrolled, { passive: true });
    scroller.addEventListener("touchstart", touch, { passive: true });
    scroller.addEventListener(CONVERSATION_NAVIGATE, navigate);
    scroller.addEventListener(CONVERSATION_TO_END, toEnd);
    return () => {
      clearTimeout(rests);
      laidOut.disconnect();
      scroller.removeEventListener("scroll", scrolled);
      scroller.removeEventListener("touchstart", touch);
      heard.abort();
      scroller.removeEventListener(CONVERSATION_NAVIGATE, navigate);
      scroller.removeEventListener(CONVERSATION_TO_END, toEnd);
      if (scrollKey !== null) keepScroll(scrollKey, back ?? (atEnd ? null : scrollPlace(scroller)));
      tuck(0);
    };
  }, [box, scrollKey]);
  // A page can join that is not drawn yet, over a reader who stands at the very top and has nowhere to scroll.
  useEffect(() => readOn.current());

  return (
    <div ref={box} {...END_FIRST} {...rest} className={cn("flex min-w-0 flex-col-reverse overflow-auto overscroll-contain [overflow-anchor:none]", className)}>
      <div ref={words} className={cn("flex min-h-full w-full min-w-0 shrink-0 flex-col", low && "justify-end")}>{children}</div>
    </div>
  );
}
