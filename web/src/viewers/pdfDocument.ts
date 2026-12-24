// A PDF read and drawn by pdf.js, as every viewer of one does: the desktop's file viewer (`FileViewer.tsx`) and the phone's
// (`mobile/LookPdf.tsx`), each laying its pages out its own way.

import type { PDFPageProxy } from "pdfjs-dist";
import { useEffect, useState } from "react";
import { loadPdfjs } from "./pdfjs";
import { PdfPages, type PageLimits } from "./pdfPages";
import type { Layout, Size } from "./viewerZoom";

export type PdfDocument = { pages: PDFPageProxy[]; sizes: Size[] };

/** The PDF in `bytes`, null until it is read; `failed` once pdf.js cannot read it. */
export function usePdfDocument(bytes: Uint8Array | null): { pdf: PdfDocument | null; failed: boolean } {
  const [pdf, setPdf] = useState<PdfDocument | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!bytes) return undefined;
    let cancelled = false;
    let destroy: (() => void) | null = null;
    const load = async () => {
      try {
        const pdfjs = await loadPdfjs();
        // pdf.js detaches the buffer it is handed, so it gets a copy.
        const task = pdfjs.getDocument({ data: bytes.slice() });
        destroy = () => {
          void task.destroy();
        };
        if (cancelled) return destroy();
        const loaded = await task.promise;
        const pages = await Promise.all(Array.from({ length: loaded.numPages }, (_, index) => loaded.getPage(index + 1)));
        if (cancelled) return undefined;
        const sizes = pages.map((page) => {
          const viewport = page.getViewport({ scale: 1 });
          return { width: viewport.width, height: viewport.height };
        });
        setPdf({ pages, sizes });
      } catch {
        if (!cancelled) setFailed(true);
      }
      return undefined;
    };
    void load();
    return () => {
      cancelled = true;
      destroy?.();
      setPdf(null);
      setFailed(false);
    };
  }, [bytes]);
  return { pdf, failed };
}

/** Draws the PDF's pages into the boxes `scroller` lays out (`PdfPages`); true once a page could not be drawn. */
export function usePdfPages(pdf: PdfDocument | null, scroller: HTMLElement | null, layout: Layout | null, note: (message: string) => void, limits?: PageLimits): boolean {
  const [drawer, setDrawer] = useState<PdfPages | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!pdf || !scroller) return undefined;
    const pages = new PdfPages(pdf.pages, pdf.sizes, scroller, () => setFailed(true), note, limits);
    setDrawer(pages);
    return () => {
      pages.close();
      setDrawer(null);
      setFailed(false);
    };
  }, [pdf, scroller, note, limits]);
  useEffect(() => {
    if (drawer && layout) drawer.show(layout);
  }, [drawer, layout]);
  return failed;
}
