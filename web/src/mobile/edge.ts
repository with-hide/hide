// A finger from the phone's left edge, in the apps: it takes the screen on view with it and lets the one under it be seen, and let go
// past the middle, or flung, goes back as a press on the page's own back does. A browser keeps its own swipe there.

import { SLOP, Trail } from "../components/ui/fling";
import { pressBack } from "./appBack";

/** How far in from the left edge the finger may come down. */
const EDGE_PX = 28;
/** Past this share of the width, let go goes back. */
const BACK_SHARE = 0.5;

/** What a finger moves: `move` in px from its place, `end` with whether it went back. */
export type Dragged = { move(by: number): void; end(back: boolean): void };

type Swipe = { id: number; x: number; y: number; dragged: Dragged | null; held: boolean; trail: Trail };

/**
 * Follows a finger from the edge until the returned stop. `take` hands over what the finger moves, or null where going back moves
 * nothing under a finger: an open sheet closes, and a View or a start page goes back, as the finger is let go.
 */
export function followEdge(take: () => Dragged | null = () => null): () => void {
  let swipe: Swipe | null = null;
  const down = (event: PointerEvent) => {
    if (!event.isPrimary || event.button !== 0 || event.clientX > EDGE_PX) return;
    swipe = { id: event.pointerId, x: event.clientX, y: event.clientY, dragged: null, held: false, trail: new Trail() };
  };
  const move = (event: PointerEvent) => {
    if (!swipe || event.pointerId !== swipe.id) return;
    const by = event.clientX - swipe.x;
    const along = Math.abs(event.clientY - swipe.y);
    if (!swipe.held) {
      // Taken on the first step across: the browser begins a scroll of its own on a first move it was not refused.
      if (by <= 0 || by <= along) {
        if (Math.max(along, -by) >= SLOP) swipe = null;
        return;
      }
      swipe.held = true;
      swipe.dragged = take();
    }
    const at = Math.max(0, by);
    // Past a tap's own slip the press under the finger is no press any more.
    if (at >= SLOP && !document.documentElement.hasPointerCapture(event.pointerId)) document.documentElement.setPointerCapture(event.pointerId);
    swipe.trail.add(at, event.timeStamp);
    swipe.dragged?.move(at);
  };
  const end = (event: PointerEvent) => {
    if (!swipe || event.pointerId !== swipe.id) return;
    const { x, held, dragged, trail } = swipe;
    swipe = null;
    if (!held) return;
    const at = Math.max(0, event.clientX - x);
    const back = event.type === "pointerup" && (at > window.innerWidth * BACK_SHARE || trail.flung(at, event.timeStamp));
    dragged?.end(back && pressBack());
    if (!dragged && back) pressBack();
  };
  // The browser scrolls from touch moves, so the swipe's are refused it.
  const touch = (event: TouchEvent) => {
    if (swipe?.held && event.cancelable) event.preventDefault();
  };
  document.addEventListener("pointerdown", down);
  document.addEventListener("pointermove", move);
  document.addEventListener("pointerup", end);
  document.addEventListener("pointercancel", end);
  document.addEventListener("touchmove", touch, { passive: false });
  return () => {
    document.removeEventListener("pointerdown", down);
    document.removeEventListener("pointermove", move);
    document.removeEventListener("pointerup", end);
    document.removeEventListener("pointercancel", end);
    document.removeEventListener("touchmove", touch);
  };
}
