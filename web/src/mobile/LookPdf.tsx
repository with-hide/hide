// A PDF on the phone (mission-177, frame ③): the desktop's reader (`viewers/pdfDocument.ts`) with each page as wide as the screen, zoomed
// by two fingers, a double tap or `+` and `-`, and fewer pages held drawn than on a desktop. Loaded with the first PDF opened.

import { useEffect, useLayoutEffect, useMemo, useRef, type KeyboardEvent, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { usePdfDocument, usePdfPages } from "../viewers/pdfDocument";
import type { PageLimits } from "../viewers/pdfPages";
import { useViewerZoom, type LayoutAt } from "../viewers/useViewerZoom";
import { boxesNear, columnLayout, GUTTER, stepZoom, type Point } from "../viewers/viewerZoom";
import type { PdfPage } from "./Looks";

/** The page in view and one or two beside it, each within what iOS lets one canvas hold (16 million pixels) and half of that, so a long file stays small. */
const PHONE_LIMITS: PageLimits = { pages: 4, pixels: 2 ** 23 };
/** How far a double tap zooms, as an image's does. */
const DOUBLE_TAP = 2.5;

const note = (message: string) => console.warn("phone.pdf", { message });

export function PdfBody({ name, bytes, loading, failed, onPage }: { name: string; bytes: Uint8Array; loading: ReactNode; failed: ReactNode; /** Told which page is in the middle of the screen, and null once none is drawn: another View opened, or a page that could not be. */ onPage?: (page: PdfPage | null) => void }) {
  const { t } = useInterfaceTranslation();
  const { pdf, failed: unreadable } = usePdfDocument(bytes);
  // Never smaller than the width it opens at. Each page at the screen's width, whatever its own size: the desktop's fit stops at half a page's size, which a slide is wider than.
  const layoutAt = useMemo<LayoutAt>(
    () => (pdf ? (zoom, viewport) => columnLayout(pdf.sizes.map((size) => {
      const scale = (Math.max(1, viewport.width - 2 * GUTTER) / size.width) * zoom;
      return { width: size.width * scale, height: size.height * scale };
    }), viewport, "top") : null),
    [pdf],
  );
  const { zoom, layout, viewport, scroller, scrollerRef, zoomTo } = useViewerZoom(null, layoutAt, 1);
  const undrawn = usePdfPages(pdf, scroller, layout, note, PHONE_LIMITS);
  usePinch(scroller, zoom, zoomTo);
  const total = pdf?.pages.length ?? 0;
  useEffect(() => {
    if (!scroller || !layout || !viewport || !onPage || total === 0) return undefined;
    let told = 0;
    const tell = () => {
      // The page at the middle of the screen, the nearest first.
      const at = (boxesNear(layout, scroller.scrollTop, viewport.height, 0)[0] ?? 0) + 1;
      if (at !== told) onPage({ at: (told = at), total });
    };
    tell();
    scroller.addEventListener("scroll", tell, { passive: true });
    return () => {
      scroller.removeEventListener("scroll", tell);
      onPage(null);
    };
  }, [scroller, layout, viewport, onPage, total]);
  if (unreadable || undrawn) return failed;
  const onKeyDown = (event: KeyboardEvent) => {
    const step = event.key === "+" || event.key === "=" ? "in" : event.key === "-" ? "out" : event.key === "0" ? "reset" : null;
    if (!step) return;
    event.preventDefault();
    zoomTo(stepZoom(zoom, step), null);
  };
  return (
    // Measured at the size it will be drawn in from the start: the wait stands over it, never in its place.
    <div className="relative flex min-h-0 flex-1 flex-col">
      {pdf ? null : <div className="absolute inset-0 z-10 flex">{loading}</div>}
      <div
        ref={scrollerRef}
        tabIndex={0}
        role="group"
        aria-label={name}
        className="relative min-h-0 flex-1 overflow-auto overscroll-contain bg-pane-canvas outline-none [overflow-anchor:none] focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
        style={{ touchAction: "pan-x pan-y" }}
        data-phone-look-state={pdf ? "pdf" : undefined}
        data-phone-look-zoom={zoom}
        onKeyDown={onKeyDown}
        onDoubleClick={(event) => {
          const box = event.currentTarget.getBoundingClientRect();
          zoomTo(zoom > 1 ? 1 : DOUBLE_TAP, { x: event.clientX - box.left, y: event.clientY - box.top });
        }}
      >
        {layout ? (
          <div className="relative" style={{ width: layout.width, height: layout.height }}>
            {layout.boxes.map((box, index) => (
              <div key={index} role="img" aria-label={t("mobile.look.pdfPage", { page: index + 1, total })} className="absolute border border-border bg-(--page-canvas)" style={{ left: box.left, top: box.top, width: box.width, height: box.height }} data-pdf-page={index + 1} />
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** Two fingers zoom around the point between them; one finger scrolls as the browser scrolls. */
function usePinch(scroller: HTMLElement | null, zoom: number, zoomTo: (next: number, pointer: Point | null) => void): void {
  const latest = useRef(zoom);
  useLayoutEffect(() => {
    latest.current = zoom;
  });
  useEffect(() => {
    if (!scroller) return undefined;
    let from: { spread: number; zoom: number } | null = null;
    const spread = (touches: TouchList) => Math.hypot(touches[0]!.clientX - touches[1]!.clientX, touches[0]!.clientY - touches[1]!.clientY);
    const start = (event: TouchEvent) => {
      from = event.touches.length === 2 ? { spread: spread(event.touches), zoom: latest.current } : null;
    };
    const move = (event: TouchEvent) => {
      if (!from || event.touches.length !== 2 || from.spread === 0) return;
      event.preventDefault();
      const box = scroller.getBoundingClientRect();
      const [a, b] = [event.touches[0]!, event.touches[1]!];
      zoomTo(from.zoom * (spread(event.touches) / from.spread), { x: (a.clientX + b.clientX) / 2 - box.left, y: (a.clientY + b.clientY) / 2 - box.top });
    };
    const end = () => { from = null; };
    scroller.addEventListener("touchstart", start, { passive: true });
    scroller.addEventListener("touchmove", move, { passive: false });
    scroller.addEventListener("touchend", end);
    scroller.addEventListener("touchcancel", end);
    return () => {
      scroller.removeEventListener("touchstart", start);
      scroller.removeEventListener("touchmove", move);
      scroller.removeEventListener("touchend", end);
      scroller.removeEventListener("touchcancel", end);
    };
  }, [scroller, zoomTo]);
}
