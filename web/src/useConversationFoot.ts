// A conversation's foot (Hide Bot's room and thread, on the desktop and the phone alike): it opens at its newest line,
// follows what arrives while the operator reads there, and comes back where they left it (`conversationScroll.ts`).

import { useLayoutEffect, useRef, type RefObject } from "react";
import { holdsFoot } from "./desk";
import { keepScroll, keptScroll, placeAt, scrollPlace, stillAt } from "./conversationScroll";

/** A conversation this close to its end follows what arrives. */
const STICK_PX = 48;

/**
 * Keeps a conversation's foot in view while the operator reads there, and
 * where they scrolled otherwise (`holdsFoot`): it follows sizes, not events,
 * since a reply's text fills its editor after this pass, a card grows and the
 * box under it gains a line. Left above its foot, it comes back to the item
 * the operator was reading (`keptScroll`) until they scroll.
 */
export function useConversationFoot(scroller: RefObject<HTMLDivElement | null>, scrollKey: string, drawn: unknown): RefObject<boolean> {
  const stick = useRef(true);
  // The conversation the effect last followed: one that changed while the room stayed open never comes back, so its
  // place is let go, never read from the new conversation's lines.
  const followed = useRef<string | null>(null);
  useLayoutEffect(() => {
    const box = scroller.current;
    if (!box) return;
    if (followed.current !== null && followed.current !== scrollKey) keepScroll(followed.current, null);
    followed.current = scrollKey;
    let anchor = keptScroll(scrollKey);
    stick.current = anchor === null;
    const pin = () => {
      if (stick.current) box.scrollTop = box.scrollHeight;
      else if (anchor) placeAt(box, anchor);
    };
    let last = box.scrollTop;
    const follow = () => {
      if (anchor && stillAt(box, anchor)) {
        last = box.scrollTop;
        return;
      }
      anchor = null;
      stick.current = holdsFoot(stick.current, last, box.scrollTop, box.scrollHeight - box.scrollTop - box.clientHeight, STICK_PX);
      last = box.scrollTop;
    };
    pin();
    box.addEventListener("scroll", follow, { passive: true });
    const resized = new ResizeObserver(pin);
    resized.observe(box);
    for (const child of box.children) resized.observe(child);
    return () => {
      keepScroll(scrollKey, stick.current ? null : (anchor ?? scrollPlace(box)));
      box.removeEventListener("scroll", follow);
      resized.disconnect();
    };
  }, [scroller, scrollKey, drawn]);
  return stick;
}
