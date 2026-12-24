// A sheet from the phone's bottom under a finger: a pull down moves it with the finger, and let go past `CLOSE_SHARE` of its
// height, or flung down, it closes; any other way it settles back. A list inside keeps its own scroll: a pull is the sheet's
// only when nothing under the finger is scrolled down, so it starts from the list's top.
//
// The page draws it from two values: `--sheet-pull`, how far down the sheet stands, and `--sheet-dim`, how much of the dim behind
// it is left; `data-pulled` says a finger has it (`held`) or let it go (`rest`) (`web/src/index.css`, `.sheet-rise`).

import { SLOP, Trail } from "./fling";

const CLOSE_SHARE = 0.3;
/** Told on the sheet, and up from it, as a finger's pull closes it: the phone app answers with a tap of its own (`main.tsx`). */
export const SHEET_PULLED = "sheet-pulled";

/** What a finger moves for itself. */
const OWN_DRAG = "input, textarea, select, [contenteditable='true'], [role='slider']";

type Pull = { id: number; target: Element; x: number; y: number; /** Set once the sheet is the finger's. */ held: { from: number; height: number; at: number } | null; trail: Trail };

const scrolledDown = (target: Element, surface: Element): boolean => {
  for (let one: Element | null = target; one; one = one === surface ? null : one.parentElement) if (one.scrollTop > 0) return true;
  return false;
};

/** How far down from its place the sheet stands now, in px, whatever moves it. */
export function standsAt(surface: Element): number {
  const { transform } = getComputedStyle(surface);
  return transform && transform !== "none" ? new DOMMatrixReadOnly(transform).m42 : 0;
}

/** Follows a finger on `surface` until the returned stop; `close` is what letting go past the mark does. */
export function followPull(surface: HTMLElement, dim: HTMLElement | null, close: () => void): () => void {
  let pull: Pull | null = null;
  const place = (at: number, height: number, state: "held" | "rest") => {
    surface.style.setProperty("--sheet-pull", `${at}px`);
    dim?.style.setProperty("--sheet-dim", String(1 - Math.min(1, at / height)));
    surface.dataset.pulled = state;
    if (dim) dim.dataset.pulled = state;
  };
  const down = (event: PointerEvent) => {
    if (!event.isPrimary || event.button !== 0 || !(event.target instanceof Element) || event.target.closest(OWN_DRAG)) return;
    pull = { id: event.pointerId, target: event.target, x: event.clientX, y: event.clientY, held: null, trail: new Trail() };
  };
  const move = (event: PointerEvent) => {
    if (!pull || event.pointerId !== pull.id) return;
    const across = Math.abs(event.clientX - pull.x);
    const by = event.clientY - pull.y;
    if (!pull.held) {
      // Taken on the first step down: the browser begins the list's own scroll on a first move it was not refused.
      if (by <= 0 || by < across) {
        if (Math.max(across, -by) >= SLOP) pull = null;
        return;
      }
      if (scrolledDown(pull.target, surface)) {
        pull = null;
        return;
      }
      // Caught while it still moves, it goes on from where it is.
      const from = standsAt(surface);
      pull.held = { from, height: surface.offsetHeight, at: from };
    }
    // Past a tap's own slip the press under the finger is no press any more.
    if (by >= SLOP && !surface.hasPointerCapture(event.pointerId)) surface.setPointerCapture(event.pointerId);
    pull.held.at = Math.max(0, pull.held.from + by);
    pull.trail.add(pull.held.at, event.timeStamp);
    place(pull.held.at, pull.held.height, "held");
  };
  const end = (event: PointerEvent) => {
    if (!pull || event.pointerId !== pull.id) return;
    const { held, trail } = pull;
    pull = null;
    if (!held) return;
    const closes = event.type === "pointerup" && (held.at > held.height * CLOSE_SHARE || trail.flung(held.at, event.timeStamp));
    place(closes ? held.at : 0, held.height, "rest");
    if (!closes) return;
    surface.dispatchEvent(new CustomEvent(SHEET_PULLED, { bubbles: true }));
    close();
  };
  // The browser scrolls from touch moves, so the sheet's are refused it.
  const touch = (event: TouchEvent) => {
    if (pull?.held && event.cancelable) event.preventDefault();
  };
  surface.addEventListener("pointerdown", down);
  surface.addEventListener("pointermove", move);
  surface.addEventListener("pointerup", end);
  surface.addEventListener("pointercancel", end);
  surface.addEventListener("touchmove", touch, { passive: false });
  return () => {
    surface.removeEventListener("pointerdown", down);
    surface.removeEventListener("pointermove", move);
    surface.removeEventListener("pointerup", end);
    surface.removeEventListener("pointercancel", end);
    surface.removeEventListener("touchmove", touch);
  };
}
