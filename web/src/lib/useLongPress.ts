import { useCallback, useEffect, useMemo, useRef, type MouseEvent, type PointerEvent } from "react";

/** How long a finger rests before it is a hold, the platforms' own. */
export const LONG_PRESS_MS = 500;
/** A finger that moved this far scrolls; it holds nothing. */
const MOVED_PX = 10;

/** The finger that held is lifted with no click of its own, which would press whatever `onHold` has put under it by then. */
function liftSilently(): void {
  const lift = (event: TouchEvent) => {
    event.preventDefault();
    done();
  };
  const done = () => {
    window.removeEventListener("touchend", lift, true);
    window.removeEventListener("touchcancel", done, true);
  };
  window.addEventListener("touchend", lift, { capture: true, passive: false });
  window.addEventListener("touchcancel", done, true);
}

/**
 * A finger held still on an element, or a right click where there is a mouse: `onHold` runs once, and lifting the finger that
 * held presses nothing. A scroll, a second finger or leaving ends the hold; with no `onHold` nothing is listened to. A
 * link and a field keep their own long press.
 */
export function useLongPress(onHold: (() => void) | null) {
  const latest = useRef(onHold);
  latest.current = onHold;
  const timer = useRef<number | null>(null);
  const from = useRef({ x: 0, y: 0 });
  /** This press is a hold already: the platform's own menu event, which some send for it too, adds nothing. */
  const held = useRef(false);
  const touching = useRef(false);
  const stop = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);
  useEffect(() => stop, [stop]);
  const listens = onHold !== null;
  return useMemo(() => {
    if (!listens) return {};
    const fire = () => {
      stop();
      held.current = true;
      if (touching.current) liftSilently();
      latest.current?.();
    };
    const end = () => {
      stop();
      touching.current = false;
    };
    const own = (target: EventTarget | null) => target instanceof Element && target.closest("a[href], input, textarea") !== null;
    return {
      onPointerDown: (event: PointerEvent) => {
        stop();
        held.current = false;
        touching.current = event.pointerType !== "mouse";
        if (!touching.current || !event.isPrimary || own(event.target)) return;
        from.current = { x: event.clientX, y: event.clientY };
        timer.current = window.setTimeout(fire, LONG_PRESS_MS);
      },
      onPointerMove: (event: PointerEvent) => {
        if (Math.hypot(event.clientX - from.current.x, event.clientY - from.current.y) > MOVED_PX) stop();
      },
      onPointerUp: end,
      onPointerCancel: end,
      onPointerLeave: end,
      onContextMenu: (event: MouseEvent) => {
        if (own(event.target)) return;
        event.preventDefault();
        if (!held.current) fire();
      },
    };
  }, [listens, stop]);
}
