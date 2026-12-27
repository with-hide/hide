// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Sheet, SheetContent, SheetHeader, SheetTitle } from "./sheet";

// mission-184, P2 and P3 (operator decision 2026-12-24): every sheet from the phone's bottom is pulled down to close, keeps a list's own
// scroll, shows what it held while it goes, and has one head and one way out for a screen reader.

const HEIGHT = 400;
let container: HTMLElement;
let unmount: () => Promise<void>;

/** A sheet as a phone screen has it: what it shows is its owner's, who lets go of it to close. */
function Picked({ onClose }: { onClose: () => void }) {
  const [picked, setPicked] = useState<string | null>("main");
  return (
    <Sheet open={picked !== null} onOpenChange={(open) => { if (!open) { onClose(); setPicked(null); } }}>
      <SheetContent side="bottom" aria-describedby={undefined} className="gap-md px-lg pt-xl" onCloseAutoFocus={(event) => event.preventDefault()}>
        <SheetHeader><SheetTitle className="text-subhead">브랜치 {picked}</SheetTitle></SheetHeader>
        <div data-list="" className="overflow-y-auto"><button type="button">{picked}</button></div>
        <textarea aria-label="할 일" />
      </SheetContent>
    </Sheet>
  );
}

const sheet = () => document.querySelector<HTMLElement>("[data-slot=sheet-content]");
const at = () => Number.parseFloat(sheet()!.style.getPropertyValue("--sheet-pull"));

/** One finger's way down the sheet: each step is where it is and when; `end` is how it leaves. */
function finger(on: Element, steps: readonly { x?: number; y: number; at: number }[], end: "pointerup" | "pointercancel" = "pointerup") {
  const send = (type: string, step: { x?: number; y: number; at: number }) => {
    const event = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: 100 + (step.x ?? 0), clientY: 300 + step.y, button: 0 });
    Object.defineProperties(event, { pointerId: { value: 7 }, isPrimary: { value: true }, timeStamp: { value: step.at } });
    on.dispatchEvent(event);
  };
  send("pointerdown", { y: 0, at: 0 });
  for (const step of steps) send("pointermove", step);
  const last = steps.at(-1)!;
  return act(async () => send(end, last));
}

let closed: ReturnType<typeof vi.fn<() => void>>;
beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // What jsdom has no layout or animation for.
  vi.stubGlobal("DOMMatrixReadOnly", class { m42 = 0; });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(HEIGHT);
  Object.assign(HTMLElement.prototype, { hasPointerCapture: () => false, setPointerCapture: () => undefined });
  vi.stubGlobal("CSS", { escape: (name: string) => name });
  const computed = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((element, pseudo) => Object.defineProperty(computed(element, pseudo), "animationName", {
    configurable: true,
    get: () => (element.matches('[data-slot="sheet-content"][data-state="closed"]') ? "sheet-drop" : "none"),
  }));
  container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  unmount = async () => { await act(async () => root.unmount()); container.remove(); };
  closed = vi.fn();
  await act(async () => root.render(<Picked onClose={closed} />));
});
afterEach(async () => {
  await unmount();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("a sheet from the phone's bottom", () => {
  it("follows a finger down and closes let go past a third of its height", async () => {
    const on = document.querySelector("[data-list]")!;
    await finger(on, [{ y: 60, at: 300 }, { y: 130, at: 900 }, { y: 130, at: 1200 }]);
    expect(closed).toHaveBeenCalledOnce();
    expect(at()).toBe(130);
  });

  it("settles back when it is let go early, and when the browser takes the finger", async () => {
    const on = document.querySelector("[data-list]")!;
    await finger(on, [{ y: 40, at: 300 }, { y: 90, at: 900 }, { y: 90, at: 1200 }]);
    expect([closed.mock.calls.length, at(), sheet()!.dataset.pulled]).toEqual([0, 0, "rest"]);
    await finger(on, [{ y: 300, at: 900 }], "pointercancel");
    expect([closed.mock.calls.length, at()]).toEqual([0, 0]);
  });

  it("closes on a fling however short, and not on a tap whose finger slips", async () => {
    const on = document.querySelector("[data-list]")!;
    await finger(on, [{ y: 4, at: 8 }, { y: 12, at: 16 }]);
    expect(closed).not.toHaveBeenCalled();
    await finger(on, [{ y: 10, at: 16 }, { y: 30, at: 32 }, { y: 60, at: 48 }]);
    expect(closed).toHaveBeenCalledOnce();
  });

  it("leaves a scrolled list, a sideways or upward move and a field their own drag", async () => {
    const list = document.querySelector<HTMLElement>("[data-list]")!;
    const long = [{ y: 100, at: 300 }, { y: 300, at: 900 }];
    list.scrollTop = 40;
    await finger(list.firstElementChild!, long);
    list.scrollTop = 0;
    await finger(list, [{ x: 30, y: 10, at: 100 }, ...long]);
    await finger(list, [{ y: -30, at: 100 }, ...long]);
    await finger(document.querySelector("textarea")!, long);
    expect(closed).not.toHaveBeenCalled();
    expect(sheet()!.dataset.pulled).toBeUndefined();
    // At the list's top the same pull is the sheet's.
    await finger(list.firstElementChild!, long);
    expect(closed).toHaveBeenCalledOnce();
  });

  it("goes with what it held, which its owner let go of", async () => {
    await act(async () => document.querySelector<HTMLElement>("[data-slot=sheet-close]")!.click());
    expect(closed).toHaveBeenCalledOnce();
    expect(sheet()!.dataset.state).toBe("closed");
    expect(sheet()!.querySelector("[data-slot=sheet-title]")!.textContent).toBe("브랜치 main");
    const end = new Event("animationend", { bubbles: true });
    Object.assign(end, { animationName: "sheet-drop" });
    await act(async () => sheet()!.dispatchEvent(end));
    expect(sheet()).toBeNull();
  });

  it("lets the phone's keyboard go as it starts to, not once it is gone", async () => {
    sheet()!.querySelector("textarea")!.focus();
    await act(async () => document.querySelector<HTMLElement>("[data-slot=sheet-close]")!.click());
    expect(sheet()!.dataset.state).toBe("closed");
    expect(sheet()!.contains(document.activeElement)).toBe(false);
  });

  it("draws one head and one room whatever its caller's class says, and one close, read alone", () => {
    const body = sheet()!.querySelector<HTMLElement>("[data-slot=sheet-body]")!;
    expect([...body.classList]).toEqual(expect.arrayContaining(["gap-md", "px-xl", "pt-none"]));
    expect([...body.classList]).not.toContain("px-lg");
    const title = sheet()!.querySelector<HTMLElement>("[data-slot=sheet-title]")!;
    expect([...title.classList]).toContain("text-headline");
    expect([...title.classList]).not.toContain("text-subhead");
    expect(sheet()!.querySelectorAll("[data-slot=sheet-close]")).toHaveLength(1);
    expect(sheet()!.querySelector("[data-slot=sheet-close]")!.className).toBe("sr-only");
  });
});
