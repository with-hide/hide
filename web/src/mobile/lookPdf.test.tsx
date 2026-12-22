// @vitest-environment jsdom
// Which page of a PDF the viewer's head says (mission-177 review round 1): the PDF on screen's own, and none for one that is not drawn.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { LookContent } from "./lookContent";

const reader = vi.hoisted(() => ({ failed: new Set<number>() }));
vi.mock("../viewers/pdfDocument", async () => {
  const page = { width: 600, height: 800 };
  const pdf = { pages: [{}, {}, {}], sizes: [page, page, page] };
  return { usePdfDocument: (bytes: Uint8Array) => (reader.failed.has(bytes[0]!) ? { pdf: null, failed: true } : { pdf, failed: false }), usePdfPages: () => false };
});
import { LookScreen } from "./Looks";
import { patch, usePhone, type Viewing } from "./store";

const pdf = (id: string, byte: number): Viewing => ({ row: { id, kind: "pdf", name: `${id}.pdf`, unseen: false, at: 1 }, requestId: id, content: { state: "pdf", bytes: new Uint8Array([byte]), size: 1 } as LookContent, shown: true, refreshing: false, reading: null, order: ["a", "b"], copy: { kept: false, receivedAt: 1 } });

afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); reader.failed.clear(); });

it("says the page of the PDF on screen, and none for the next one until it is drawn, nor for one that cannot be", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(393);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(700);
  patch({ connected: true });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const show = (look: Viewing) => act(async () => root.render(<LookScreen look={look} rows={[pdf("a", 1).row, pdf("b", 2).row]} back={{ label: "back", tag: "looks" }} />));
  const said = () => container.querySelector("[data-phone-look-pdf-page]")?.getAttribute("data-phone-look-pdf-page") ?? null;
  await show(pdf("a", 1));
  await vi.waitFor(async () => { await act(async () => {}); expect(said()).toBe("1"); });
  const scroller = container.querySelector<HTMLElement>('[data-phone-look-state="pdf"]')!;
  await act(async () => { scroller.scrollTop = 900; scroller.dispatchEvent(new Event("scroll")); });
  expect(said()).toBe("3");
  reader.failed.add(2);
  await show(pdf("b", 2));
  expect(container.querySelector('[data-phone-look-state="pdf_failed"]')).not.toBeNull();
  expect(said()).toBeNull();
  await act(async () => root.unmount());
  expect(usePhone.getState().connected).toBe(true);
});
