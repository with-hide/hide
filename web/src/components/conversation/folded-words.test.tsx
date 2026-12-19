// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { FoldedWords } from "./folded-words";

const LINE = 20;

/** Draws `lines` lines of words as the browser would lay them out, at 20 px a line. */
async function mount(lines: number, props: { found?: boolean; lines?: { past: number; shown: number } } = {}) {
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
  const draw = (next: { found?: boolean; lines?: { past: number; shown: number } }) => root.render(<TooltipProvider><FoldedWords {...next}><p>words</p></FoldedWords></TooltipProvider>);
  await act(async () => draw(props));
  const fold = () => container.querySelector<HTMLElement>("[data-folded-words]");
  const toggle = () => container.querySelector<HTMLElement>("[data-folded-words-toggle]");
  const shown = () => fold()?.firstElementChild instanceof HTMLElement ? (fold()!.firstElementChild as HTMLElement).style.maxHeight : "";
  return { fold, toggle, shown, redraw: (next: { found?: boolean }) => act(async () => draw(next)) };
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

it("unfolds a message a find lit until the find ends", async () => {
  const found = await mount(12, { found: true });
  expect(found.fold()?.dataset.foldedWords).toBe("open");
  expect(found.toggle()).toBeNull();
  await found.redraw({ found: false });
  expect(found.fold()?.dataset.foldedWords).toBe("folded");
});

// Decision 26: an automation card's 할 일 shows two lines with 더 보기 past them.
it("folds a card line past two lines to two when asked", async () => {
  const task = await mount(3, { lines: { past: 2, shown: 2 } });
  expect(task.fold()?.dataset.foldedWords).toBe("folded");
  expect(task.shown()).toBe(`${LINE * 2}px`);
  const two = await mount(2, { lines: { past: 2, shown: 2 } });
  expect(two.toggle()).toBeNull();
});
