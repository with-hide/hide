// A finger from the phone's left edge, in the apps: it takes the screen on view with it and lets the one under it be seen, and let go
// past the middle, or flung, goes back as a press on the page's own back does. A browser keeps its own swipe there.

import { Trail } from "../components/ui/fling";
import { backShown, layerOpen, pressBack } from "./appBack";

/** How far in from the left edge the finger may come down. */
const EDGE_PX = 28;
/** Past this share of the width, let go goes back. */
const BACK_SHARE = 0.5;

/** How far a finger goes before it is taken for a swipe or left to the page: less than any browser waits before it scrolls. */
const DECIDED_PX = 10;

/** What a finger moves: `move` in px from its place, `end` with what goes back, which says whether it did, or null where the finger went too short. `stands` is false once another screen took its place under the finger. */
export type Dragged = { move(by: number): void; stands(): boolean; end(goes: (() => boolean) | null): void };

type Swipe = { id: number; x: number; y: number; dragged: Dragged | null; held: boolean; trail: Trail };

/**
 * Follows a finger from the edge until the returned stop. `take` hands over what the finger moves, or null where going back moves
 * nothing under a finger: an open sheet closes, and a View or a start page goes back, as the finger is let go. A finger that goes up or
 * down, or where there is nothing to go back from, is the page's: it scrolls as from anywhere else.
 */
export function followEdge(take: () => Dragged | null = () => null): () => void {
  let swipe: Swipe | null = null;
  const down = (event: PointerEvent) => {
    if (!event.isPrimary || event.button !== 0 || event.clientX > EDGE_PX) return;
    swipe = { id: event.pointerId, x: event.clientX, y: event.clientY, dragged: null, held: false, trail: new Trail() };
  };
  const move = (event: PointerEvent) => {
    if (!swipe || event.pointerId !== swipe.id) return;
    if (!swipe.held) {
      const across = event.clientX - swipe.x;
      const along = Math.abs(event.clientY - swipe.y);
      if (Math.hypot(across, along) < DECIDED_PX) return;
      if (across <= along || !(layerOpen() || backShown())) {
        swipe = null;
        return;
      }
      // Counted from where it could first be taken, so the screen does not jump to the finger.
      swipe.held = true;
      swipe.x += DECIDED_PX;
      swipe.dragged = take();
    }
    const at = Math.max(0, event.clientX - swipe.x);
    // The press under the finger is no press any more.
    if (!document.documentElement.hasPointerCapture(event.pointerId)) document.documentElement.setPointerCapture(event.pointerId);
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
    if (dragged) dragged.end(back && dragged.stands() ? pressBack : null);
    else if (back) pressBack();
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
