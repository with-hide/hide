// An image drawn whole in a scroller and zoomed the way a browser zooms a page
// (`viewerZoom.ts`). The View's image viewer and a conversation's picture
// opened large both draw theirs through `useZoomableImage`, so the fit, the
// zoom, the drag and the decode rule are written once.

import { useMemo, useRef, useState, type CSSProperties, type PointerEvent, type SyntheticEvent } from "react";
import { cn } from "../lib/utils";
import { useViewerZoom, type LayoutAt } from "./useViewerZoom";
import { imageLayout, type Box, type Size } from "./viewerZoom";

export type ZoomableImage = {
  /** The image's own size once it decoded, null before. */
  natural: Size | null;
  /** The image did not decode, or decoded to nothing. */
  failed: boolean;
  /** Where the image is drawn inside the sizer, null until it and the scroller are measured. */
  box: Box | null;
  /** The image is larger than the scroller, so a press drags it. */
  pannable: boolean;
  /** Spread on the element that scrolls: its ref, its classes, its zoom and the drag. */
  scroller: {
    ref: (element: HTMLDivElement | null) => void;
    className: string;
    "data-viewer-zoom": number;
    onPointerDown: (event: PointerEvent<HTMLElement>) => void;
    onPointerMove: (event: PointerEvent<HTMLElement>) => void;
    onPointerUp: (event: PointerEvent<HTMLElement>) => void;
    onPointerCancel: (event: PointerEvent<HTMLElement>) => void;
  };
  /** Spread on the element inside the scroller that holds the image at its drawn size. */
  sizer: { className: string; style: CSSProperties | undefined };
  /** Spread on the `img`, beside its own `src`, `alt` and `ref`. */
  image: {
    draggable: false;
    className: string;
    style: CSSProperties;
    onLoad: (event: SyntheticEvent<HTMLImageElement>) => void;
    onError: () => void;
  };
};

/**
 * One image's fit and zoom. `displayId` names the View display whose
 * text-size commands also zoom it; a picture outside every display passes null.
 */
export function useZoomableImage(displayId: string | null): ZoomableImage {
  const [natural, setNatural] = useState<Size | null>(null);
  const [failed, setFailed] = useState(false);
  const layoutAt = useMemo<LayoutAt>(() => (natural ? (zoom, viewport) => imageLayout(natural, zoom, viewport) : null), [natural]);
  const { zoom, layout, viewport, scroller, scrollerRef } = useViewerZoom(displayId, layoutAt);
  const box = layout?.boxes[0] ?? null;
  const pannable = !!layout && !!viewport && (layout.width > viewport.width || layout.height > viewport.height);
  const pan = usePan(scroller, pannable);
  return {
    natural,
    failed,
    box,
    pannable,
    scroller: {
      ref: scrollerRef,
      className: cn("relative min-h-0 min-w-0 flex-1 overflow-auto [overflow-anchor:none] [scrollbar-gutter:stable]", pannable && (pan.dragging ? "cursor-grabbing" : "cursor-grab")),
      "data-viewer-zoom": zoom,
      ...pan.handlers,
    },
    sizer: { className: "relative", style: layout ? { width: layout.width, height: layout.height } : undefined },
    image: {
      draggable: false,
      className: "absolute select-none",
      // Preflight caps an image at its container's width, and the class for no
      // cap is the zero spacing token here, so the drawn size is lifted inline.
      style: box ? { left: box.left, top: box.top, width: box.width, height: box.height, maxWidth: "none" } : { visibility: "hidden" },
      onLoad: (event) => {
        const drawn = event.currentTarget;
        if (drawn.naturalWidth > 0 && drawn.naturalHeight > 0) setNatural({ width: drawn.naturalWidth, height: drawn.naturalHeight });
        else setFailed(true);
      },
      onError: () => setFailed(true),
    },
  };
}

/** Dragging a zoomed image moves it under the pointer, as a hand tool does. */
function usePan(scroller: HTMLElement | null, pannable: boolean) {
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
