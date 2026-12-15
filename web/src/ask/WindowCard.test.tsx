// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WindowCard } from "./WindowCard";

// Mission-156 round 2, review round 1, S1: the system window is larger than its card by the room the shadow takes, and
// the host gives every click there to the window below by what this card tells it. The card here is 100 to 200 both ways.

let root: ReturnType<typeof createRoot> | null = null;
let resized: () => void = () => undefined;
let box = { left: 100, right: 200, top: 100, bottom: 200 };

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { constructor(run: () => void) { resized = run; } observe() {} unobserve() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => box as DOMRect);
  box = { left: 100, right: 200, top: 100, bottom: 200 };
});
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function card() {
  const told: boolean[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<WindowCard platform="darwin" cardClass="" onPointer={(over) => void told.push(over)}>x</WindowCard>));
  return told;
}
const mouse = (type: string, x: number, y: number, buttons = 0) => window.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, buttons }));

it("tells when the pointer comes over the card and when it leaves it, or the window, once each", async () => {
  const told = await card();
  mouse("mousemove", 90, 150);
  mouse("mousemove", 95, 150);
  mouse("mousemove", 150, 150);
  mouse("mousemove", 160, 150);
  document.documentElement.dispatchEvent(new MouseEvent("mouseleave"));
  expect(told).toEqual([false, true, false]);
});

it("changes nothing while a button is held, and decides again where it is let go", async () => {
  const told = await card();
  mouse("mousemove", 150, 150);
  mouse("mousemove", 90, 150, 1);
  expect(told).toEqual([true]);
  mouse("mouseup", 90, 150);
  expect(told).toEqual([true, false]);
  // A press the system took away ends as one let go.
  mouse("mousemove", 150, 150, 1);
  window.dispatchEvent(new Event("pointercancel"));
  expect(told).toEqual([true, false, true]);
});

it("decides again when the card grows under a pointer that stands still, and after the window hid", async () => {
  const told = await card();
  resized();
  expect(told).toEqual([]);
  mouse("mousemove", 150, 250);
  box = { ...box, bottom: 300 };
  resized();
  expect(told).toEqual([false, true]);
  // The host starts over each time it shows the window.
  document.dispatchEvent(new Event("visibilitychange"));
  mouse("mousemove", 150, 150);
  expect(told).toEqual([false, true, true]);
});
