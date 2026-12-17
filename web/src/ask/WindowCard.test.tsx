// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CardBox } from "../hostAsk";
import { WindowCard } from "./WindowCard";

// Mission-156 round 2, review round 1, S1: the system window is larger than its card by the room the shadow takes, and
// the host gives every click there to the window below by where this page says the card stands.

let root: ReturnType<typeof createRoot> | null = null;
let resized: () => void = () => undefined;
let height = 100;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { constructor(run: () => void) { resized = run; } observe() {} unobserve() {} disconnect() {} });
  height = 100;
  // The card is told by its layout: while it unfolds from a smaller size its drawn box is smaller, and that would stay.
  const laid = (name: "offsetLeft" | "offsetTop" | "offsetWidth" | "offsetHeight", read: () => number) => vi.spyOn(HTMLElement.prototype, name, "get").mockImplementation(read);
  laid("offsetLeft", () => 20);
  laid("offsetTop", () => 12);
  laid("offsetWidth", () => 382);
  laid("offsetHeight", () => height);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => ({ left: 20, top: 12, width: 382 * 0.35, height: height * 0.35 }) as DOMRect);
});
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("tells the host where its card stands as it grows, and while a press on it is held wherever it is let go", async () => {
  const told: CardBox[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<WindowCard platform="darwin" cardClass="" onCard={(box) => void told.push(box)}><button>x</button></WindowCard>));
  const box = { x: 20, y: 12, width: 382, height: 100, held: false };
  expect(told.splice(0)).toEqual([box]);
  height = 300;
  resized();
  expect(told.splice(0)).toEqual([{ ...box, height: 300 }]);
  const press = (type: string, on: EventTarget) => on.dispatchEvent(new Event(type, { bubbles: true }));
  press("pointerup", window);
  press("pointerdown", document.querySelector("button")!);
  press("pointerup", window);
  press("pointerdown", document.querySelector("button")!);
  press("pointercancel", window);
  press("pointerdown", document.querySelector("button")!);
  press("visibilitychange", document);
  // A press beside the card is not the card's.
  press("pointerdown", document.body);
  expect(told.map((one) => one.held)).toEqual([true, false, true, false, true, false]);
});
