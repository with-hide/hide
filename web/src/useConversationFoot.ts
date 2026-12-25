// A conversation's foot (Hide Bot's room and thread, on the desktop and the phone alike): it opens at its newest line,
// follows what arrives while the operator reads there, and comes back where they left it (`conversationScroll.ts`).

import { useLayoutEffect, useRef, type RefObject } from "react";
import { composingKey } from "./keys";
import { CONVERSATION_NAVIGATE, CONVERSATION_RESIZED, keepScroll, keptScroll, placeAt, scrollPlace } from "./conversationScroll";

/** A conversation this close to its end follows what arrives. */
const STICK_PX = 48;

/**
 * Keeps the end or a remembered item through layout changes; only the reader's scrolling releases it. It lives while the
 * conversation `scrollKey` names stands in `scroller` and `drawn` says that box is in the page (a screen that draws
 * nothing until its data comes, or that another page covers, says so): lines read again, replaced or added while it
 * stays are followed by their size and never taken for leaving it and coming back, which would hold the place the
 * reader scrolled through and pull a flick's coast, which no touch or wheel event marks, back to it. On the `phone` a place come back to
 * that shows the end as well is the end once the box alone changes: its keyboard takes the lower part of the box.
 */
export function useConversationFoot(scroller: RefObject<HTMLDivElement | null>, scrollKey: string, drawn: boolean, phone = false): RefObject<boolean> {
  const stick = useRef(true);
  // A conversation replaced while its room stays open never comes back to its old place.
  const followed = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (!drawn) return;
    const box = scroller.current;
    if (!box) throw new Error(`conversation ${scrollKey} is said to be drawn but has no scroll box`);
    if (followed.current !== null && followed.current !== scrollKey) keepScroll(followed.current, null);
    followed.current = scrollKey;
    let anchor = keptScroll(scrollKey);
    stick.current = anchor === null;
    let last = box.scrollTop;
    const left = () => box.scrollHeight - box.scrollTop - box.clientHeight;
    let lastLeft = left();
    /** Whether the box showed its end as it was last laid out; what the browser scrolls as the box changes says nothing of that. */
    let endShown = false;
    let pressed = false;
    let pointer: { x: number; y: number } | null = null;
    let touchY: number | null = null;
    // The end is moved to only while it is out of sight: a box at its end, or past it in iOS's elastic bounce, which
    // reports a scrollTop beyond the end while the finger pulls and as it springs back, is left to the reader and the platform.
    const pin = () => {
      if (stick.current) {
        anchor = null;
        if (left() > 0) box.scrollTop = box.scrollHeight;
      }
      else if (anchor) placeAt(box, anchor);
      last = box.scrollTop;
      lastLeft = left();
    };
    const laidOut = () => {
      pin();
      endShown = left() < STICK_PX;
    };
    // One quick gesture can reach the top before its event is told, so what stood above is read from where the box last
    // stood too, not only from where the gesture left it.
    const steer = (up: boolean) => {
      anchor = null;
      if (up && Math.max(box.scrollTop, last) > 0) stick.current = false;
    };
    // A code block or other nested scroll box keeps its own wheel/touch input while it can move that way.
    const nested = (target: EventTarget | null, up: boolean) => {
      for (let node = target instanceof Element ? target : null; node && node !== box; node = node.parentElement) {
        if (node.scrollHeight > node.clientHeight && /auto|scroll/.test(getComputedStyle(node).overflowY)
          && (up ? node.scrollTop > 0 : node.scrollTop + node.clientHeight < node.scrollHeight)) return true;
      }
      return false;
    };
    const wheel = (event: WheelEvent) => {
      if (!event.defaultPrevented && !event.ctrlKey && event.deltaY !== 0 && !nested(event.target, event.deltaY < 0)) steer(event.deltaY < 0);
    };
    const key = (event: KeyboardEvent) => {
      if (event.defaultPrevented || composingKey(event) || event.target instanceof Element
        && event.target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"]')) return;
      if (event.key === " " && event.target instanceof Element && event.target.closest('button, a[href], [role="button"]')) return;
      if (["ArrowUp", "PageUp", "Home"].includes(event.key) || event.key === " " && event.shiftKey) steer(true);
      else if (["ArrowDown", "PageDown", "End", " "].includes(event.key)) steer(false);
    };
    const navigate = () => { anchor = null; stick.current = false; };
    // Tab/focus can reveal an offscreen control before focusin and the queued scroll event.
    // Keep that deliberate move, including entry from the composer, without releasing for focus that stays in view.
    const focus = () => { if (box.scrollTop !== last) navigate(); };
    const pointerDown = (event: PointerEvent) => {
      pointer = event.button === 0 ? { x: event.clientX, y: event.clientY } : null;
      // Scrollbar track clicks act immediately; a press on content must actually become a drag first.
      pressed = pointer !== null && event.target === box;
    };
    const pointerMove = (event: PointerEvent) => {
      if (pointer && (event.clientX !== pointer.x || event.clientY !== pointer.y)) pressed = true;
    };
    const pointerUp = () => { pressed = false; pointer = null; };
    const touchStart = (event: TouchEvent) => { touchY = event.touches[0]?.clientY ?? null; };
    const touchMove = (event: TouchEvent) => {
      const y = event.touches[0]?.clientY ?? null;
      if (!event.defaultPrevented && y !== null && touchY !== null && y !== touchY && !nested(event.target, y > touchY)) steer(y > touchY);
      touchY = y;
    };
    const touchEnd = () => { touchY = null; };
    const follow = () => {
      const distance = left();
      if (pressed && box.scrollTop !== last) steer(box.scrollTop < last);
      // A small upward gesture must be able to leave the end, even before it has crossed the near-end band.
      // A scroll that brings the end no nearer is the list's own, holding what is read in place as a row above it grew.
      if (!anchor && box.scrollTop > last && distance < lastLeft && distance < STICK_PX) stick.current = true;
      pin();
    };
    box.addEventListener("scroll", follow, { passive: true });
    box.addEventListener("wheel", wheel, { passive: true });
    box.addEventListener("keydown", key);
    box.addEventListener(CONVERSATION_NAVIGATE, navigate);
    box.addEventListener(CONVERSATION_RESIZED, laidOut);
    box.addEventListener("focusin", focus);
    box.addEventListener("pointerdown", pointerDown);
    window.addEventListener("pointermove", pointerMove);
    window.addEventListener("pointerup", pointerUp);
    window.addEventListener("pointercancel", pointerUp);
    box.addEventListener("touchstart", touchStart, { passive: true });
    box.addEventListener("touchmove", touchMove, { passive: true });
    box.addEventListener("touchend", touchEnd);
    box.addEventListener("touchcancel", touchEnd);
    const resized = new ResizeObserver((changes) => {
      // Words that joined or were measured in the same layout are not what was seen there, so the place is held.
      if (phone && anchor && endShown && changes.every((change) => change.target === box)) stick.current = true;
      laidOut();
    });
    resized.observe(box);
    for (const child of box.children) resized.observe(child);
    // A waiting list can join after the effect starts, without resizing the original list or its scroll box.
    const changed = new MutationObserver((records) => {
      for (const record of records) {
        for (const child of record.removedNodes) if (child instanceof Element) resized.unobserve(child);
        for (const child of record.addedNodes) if (child instanceof Element) resized.observe(child);
      }
      laidOut();
    });
    changed.observe(box, { childList: true });
    laidOut();
    return () => {
      keepScroll(scrollKey, stick.current ? null : (anchor ?? scrollPlace(box)));
      box.removeEventListener("scroll", follow);
      box.removeEventListener("wheel", wheel);
      box.removeEventListener("keydown", key);
      box.removeEventListener(CONVERSATION_NAVIGATE, navigate);
      box.removeEventListener(CONVERSATION_RESIZED, laidOut);
      box.removeEventListener("focusin", focus);
      box.removeEventListener("pointerdown", pointerDown);
      window.removeEventListener("pointermove", pointerMove);
      window.removeEventListener("pointerup", pointerUp);
      window.removeEventListener("pointercancel", pointerUp);
      box.removeEventListener("touchstart", touchStart);
      box.removeEventListener("touchmove", touchMove);
      box.removeEventListener("touchend", touchEnd);
      box.removeEventListener("touchcancel", touchEnd);
      changed.disconnect();
      resized.disconnect();
    };
  }, [scroller, scrollKey, drawn, phone]);
  return stick;
}
