// A window that follows the pointer while the operator holds it by its handle
// (the small window's top, the desk Hide): its page says only when the press began
// and ended, and the host reads the pointer itself, in screen DIPs, as
// `CardPointer` does, so no page coordinate or scale ever moves a window.

import type { Point, Rectangle } from "electron";

/** How often the pointer is read while a window is held: a display's frame. */
export const FOLLOW_MS = 16;
/** A press that moved less than this many DIPs is a click, which moves nothing. */
export const CLICK_SLOP = 4;

export type Held = {
  /** The press ended: the window stops where it is, and whether it moved at all (else it was a click). */
  end(): { moved: boolean; bounds: Rectangle };
  /** The window went, or the feature: the pointer is no longer followed, and nothing more is moved. */
  cancel(): void;
};

export function follow(input: {
  /** The window's bounds when the press began. */
  from: Rectangle;
  cursor: () => Point;
  /** Where the window may stand: the bounds asked for, kept on the screen. */
  keep: (bounds: Rectangle) => Rectangle;
  place: (bounds: Rectangle) => void;
}): Held {
  const start = input.cursor();
  let moved = false;
  let bounds = input.from;
  const look = () => {
    const at = input.cursor();
    const [dx, dy] = [at.x - start.x, at.y - start.y];
    if (!moved && Math.abs(dx) < CLICK_SLOP && Math.abs(dy) < CLICK_SLOP) return;
    moved = true;
    const next = input.keep({ ...input.from, x: input.from.x + dx, y: input.from.y + dy });
    if (next.x === bounds.x && next.y === bounds.y) return;
    bounds = next;
    input.place(bounds);
  };
  const timer = setInterval(look, FOLLOW_MS);
  return {
    end() {
      clearInterval(timer);
      look();
      return { moved, bounds };
    },
    cancel() {
      clearInterval(timer);
    },
  };
}
