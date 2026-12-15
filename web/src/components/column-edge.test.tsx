// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { shellDragging } from "../shellDrag";
import { ColumnEdge } from "./column-edge";

// A column's edge holds the shell's drag mark from press to release, so a browser View shows its still and a terminal
// keeps its grid while the box moves, and lets it go on every way a drag ends; the owner's box takes each move live and
// the width lands once (operator decision 2026-12-12, mission-148, Hide Bot thread 105).

let root: Root | null = null;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // jsdom has no pointer capture; the edge's drag needs only that it can be asked for and given back.
  const captured = new Set<number>();
  HTMLElement.prototype.setPointerCapture = function (id: number) { captured.add(id); };
  HTMLElement.prototype.releasePointerCapture = function (id: number) { captured.delete(id); };
  HTMLElement.prototype.hasPointerCapture = function (id: number) { return captured.has(id); };
});
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  document.documentElement.removeAttribute("data-view-drag");
  vi.unstubAllGlobals();
});

function pointer(type: string, clientX: number) {
  const event = new MouseEvent(type, { bubbles: true, button: 0, clientX });
  Object.defineProperty(event, "pointerId", { value: 1 });
  return event;
}

async function mount() {
  const calls: string[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(
    <div style={{ position: "relative" }}>
      <ColumnEdge label="Width" data-test-edge="true" onBegin={() => ({ move: (travel) => calls.push(`move ${travel}`), land: (travel) => calls.push(`land ${travel}`), cancel: () => calls.push("cancel") })} onReset={() => {}} />
    </div>,
  ));
  const edge = host.querySelector<HTMLElement>("[data-test-edge]")!;
  const fire = (type: string, x = 0) => act(async () => { edge.dispatchEvent(pointer(type, x)); });
  return { edge, fire, calls, unmount: () => act(async () => { root!.unmount(); root = null; }) };
}

it("holds the shell drag mark from press to release, hands each move to the owner at once and lands once", async () => {
  const drag = await mount();
  expect(shellDragging()).toBe(false);
  await drag.fire("pointerdown", 100);
  expect(document.documentElement.getAttribute("data-view-drag"), "a browser View gives way to its still").toBe("col-resize");
  await drag.fire("pointermove", 160);
  await drag.fire("pointermove", 140);
  expect(drag.calls, "the box follows each move").toEqual(["move 60", "move 40"]);
  await drag.fire("pointerup", 140);
  expect(shellDragging()).toBe(false);
  expect(drag.calls).toEqual(["move 60", "move 40", "land 40"]);
  expect(drag.edge.hasAttribute("data-column-edge-dragging")).toBe(false);
});

it("lets the mark go and puts the box back on a pointer cancel, a lost capture or an unmount mid-drag", async () => {
  for (const end of ["pointercancel", "lostpointercapture"]) {
    const drag = await mount();
    await drag.fire("pointerdown", 100);
    await drag.fire("pointermove", 130);
    expect(shellDragging()).toBe(true);
    await drag.fire(end);
    expect(shellDragging(), end).toBe(false);
    // A release after the drag ended lands nothing.
    await drag.fire("pointerup", 130);
    expect(drag.calls, end).toEqual(["move 30", "cancel"]);
    await drag.unmount();
  }
  const drag = await mount();
  await drag.fire("pointerdown", 100);
  expect(shellDragging()).toBe(true);
  await drag.unmount();
  expect(shellDragging(), "unmount").toBe(false);
  expect(drag.calls).toEqual(["cancel"]);
});
