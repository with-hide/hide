// Dragging a zoomed picture: the image viewer's and a conversation's picture
// opened large both move their scroller under the pointer while the content
// is larger than it.

import { useRef, useState, type PointerEvent } from "react";

/** Dragging a zoomed image moves it under the pointer, as a hand tool does. */
export function usePan(scroller: HTMLElement | null, pannable: boolean) {
  const [dragging, setDragging] = useState(false);
  const from = useRef<{ pointer: number; x: number; y: number; left: number; top: number } | null>(null);
  const end = (event: PointerEvent<HTMLElement>) => {
    if (from.current?.pointer !== event.pointerId) return;
    from.current = null;
    setDragging(false);
  };
  return {
    dragging,
    handlers: {
      onPointerDown: (event: PointerEvent<HTMLElement>) => {
        // A press on the scroller itself is on its scroll bar.
        if (!pannable || !scroller || event.button !== 0 || event.target === event.currentTarget) return;
        from.current = { pointer: event.pointerId, x: event.clientX, y: event.clientY, left: scroller.scrollLeft, top: scroller.scrollTop };
        event.currentTarget.setPointerCapture(event.pointerId);
        setDragging(true);
      },
      onPointerMove: (event: PointerEvent<HTMLElement>) => {
        const start = from.current;
        if (!start || start.pointer !== event.pointerId || !scroller) return;
        scroller.scrollLeft = start.left - (event.clientX - start.x);
        scroller.scrollTop = start.top - (event.clientY - start.y);
      },
      onPointerUp: end,
      onPointerCancel: end,
    },
  };
}
