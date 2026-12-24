// Bringing a conversation's lit place into view, the one way a session's conversation and a Hide Bot conversation do
// it: a find's hit, a pressed question's sentence.

import { scrollToItem } from "../../conversationScroll";

/** A lit message stands where it was brought once it has not moved for this many frames. */
const LIT_STILL_FRAMES = 3;
/** The most frames a lit message is brought to the middle again while the rows on its way are measured, about a second. */
const LIT_SEEK_FRAMES = 60;

/**
 * Brings what `target` finds to the middle of its scroller, a session's message or a Hide Bot conversation's post: the
 * rows on the way are measured as they are drawn and move it, so it is brought there again until it stays, for at most
 * a second. Returns the stop.
 */
export function bringToMiddle(target: () => HTMLElement | null): () => void {
  let frame = 0;
  let frames = 0;
  let still = 0;
  let last: number | null = null;
  const center = () => {
    const found = target();
    if (found) {
      const top = found.getBoundingClientRect().top;
      if (top === last) still += 1;
      else {
        scrollToItem(found, { block: "center" });
        last = found.getBoundingClientRect().top;
        still = 0;
      }
    }
    frames += 1;
    if (still < LIT_STILL_FRAMES && frames < LIT_SEEK_FRAMES) frame = window.requestAnimationFrame(center);
  };
  center();
  return () => window.cancelAnimationFrame(frame);
}
