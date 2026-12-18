// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { FoldedWords } from "./folded-words";

const LINE = 20;

/** Draws `lines` lines of words as the browser would lay them out, at 20 px a line. */
async function mount(lines: number, props: { open?: boolean; found?: boolean } = {}) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const style = vi.spyOn(window, "getComputedStyle").mockReturnValue({ lineHeight: `${LINE}px`, fontSize: `${LINE}px` } as CSSStyleDeclaration);
  const height = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(lines * LINE);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    style.mockRestore();
    height.mockRestore();
    vi.unstubAllGlobals();
  });
  const draw = (next: { open?: boolean; found?: boolean }) => root.render(<TooltipProvider><FoldedWords {...next}><p>words</p></FoldedWords></TooltipProvider>);
  await act(async () => draw(props));
  const fold = () => container.querySelector<HTMLElement>("[data-folded-words]");
  const toggle = () => container.querySelector<HTMLElement>("[data-folded-words-toggle]");
  const shown = () => fold()?.firstElementChild instanceof HTMLElement ? (fold()!.firstElementChild as HTMLElement).style.maxHeight : "";
  return { fold, toggle, shown, redraw: (next: { open?: boolean; found?: boolean }) => act(async () => draw(next)) };
}

it("folds words past seven lines to six with 더 보기, unfolds them ending with 접기, and leaves seven lines whole", async () => {
  const long = await mount(12);
  expect(long.fold()?.dataset.foldedWords).toBe("folded");
  expect(long.shown()).toBe(`${LINE * 6}px`);
  expect(long.toggle()?.textContent).toBe("Show more");
  await act(async () => long.toggle()!.click());
  expect(long.fold()?.dataset.foldedWords).toBe("open");
  expect(long.shown()).toBe("");
  expect(long.toggle()?.textContent).toBe("Show less");
  await act(async () => long.toggle()!.click());
  expect(long.fold()?.dataset.foldedWords).toBe("folded");

  const seven = await mount(7);
  expect(seven.fold()?.dataset.foldedWords).toBeUndefined();
  expect(seven.toggle()).toBeNull();
});

it("keeps an answer whole that was being written when drawn, and unfolds one a find lit until the find ends", async () => {
  const written = await mount(12, { open: true });
  expect(written.fold()?.dataset.foldedWords).toBe("open");
  expect(written.toggle()?.textContent).toBe("Show less");

  const found = await mount(12, { found: true });
  expect(found.fold()?.dataset.foldedWords).toBe("open");
  expect(found.toggle()).toBeNull();
  await found.redraw({ found: false });
  expect(found.fold()?.dataset.foldedWords).toBe("folded");
});
