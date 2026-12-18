import { describe, expect, it } from "vitest";
import type { AdWindow } from "./agentDesktop";
import { dragRegion, inFrontOf, NO_WINDOW, pickable, regionWindow, windowAt } from "./pick";

const win = (id: string, x: number, y: number, width: number, height: number, extra: Partial<AdWindow> = {}): AdWindow => ({ id, title: id, app_name: id, pid: 1, is_focused: false, bounds: { x, y, width, height }, ...extra });

// Front to back: a chat window over a browser, a status sliver, a minimized editor, and Hide's own small window and main window (pid 7).
const HIDE = 7;
const LIST = [win("chat", 100, 100, 400, 300), win("sliver", 0, 0, 20, 1117), win("browser", 300, 200, 800, 600, { is_focused: true }), win("editor", 0, 0, 900, 700, { minimized: true }), win("ask", 900, 100, 380, 176, { pid: HIDE }), win("hide", 1250, 0, 400, 400, { pid: HIDE }), win("mail", 1200, 0, 600, 600)];
/** Hide's main window is the one of its own a person sees as Hide; the small window is not. */
const SHOWN = new Set(["hide"]);

describe("a pick", () => {
  it("offers the windows a person can pick, leaving out slivers and minimized windows, and keeps Hide's main window as one that covers", () => {
    expect(pickable(LIST, HIDE, SHOWN).map((window) => [window.id, window.own === true])).toEqual([["chat", false], ["browser", false], ["hide", true], ["mail", false]]);
  });

  // 2026-12-17: over Hide's full-screen window the label named Mail, the window behind it, and a click would have picked it.
  it("names and picks nothing over Hide's own window, never the window behind it", () => {
    const windows = pickable(LIST, HIDE, SHOWN);
    expect(windowAt(windows, { x: 1300, y: 50 })).toBeNull();
    expect(windowAt(windows, { x: 1700, y: 500 })?.id).toBe("mail");
    expect(regionWindow(windows, dragRegion({ x: 1300, y: 50 }, { x: 1400, y: 100 }))).toBe(NO_WINDOW);
  });

  // Operator, 2026-12-17: a region named the app under the drag's start, which showed little of it.
  it("gives a region the window that shows most inside it, what stands in front taken away, and none where nothing shows", () => {
    const windows = pickable(LIST, HIDE, SHOWN);
    const drag = (from: { x: number; y: number }, to: { x: number; y: number }) => regionWindow(windows, dragRegion(from, to)).id;
    // Begun on the chat, but the browser shows most: 650 x 450 less the chat's corner over it, against the chat's 150 x 150.
    expect(drag({ x: 350, y: 250 }, { x: 1000, y: 700 })).toBe("browser");
    // Begun on the browser, all of whose part there the chat covers.
    expect(drag({ x: 450, y: 350 }, { x: 200, y: 150 })).toBe("chat");
    // Hide's own window covers the mail behind it: over it alone, nothing; past it, the mail by what shows of it.
    expect(drag({ x: 1260, y: 10 }, { x: 1640, y: 390 })).toBe("");
    expect(drag({ x: 1260, y: 10 }, { x: 1790, y: 590 })).toBe("mail");
    expect(regionWindow(windows, dragRegion({ x: 1200, y: 900 }, { x: 1300, y: 1000 }))).toBe(NO_WINDOW);
  });

  it("weighs a window behind by what of it shows, the front one winning a tie", () => {
    const stack = pickable([win("front", 0, 0, 100, 100), win("back", 0, 0, 150, 150)], HIDE);
    const over = (side: number, x = 0) => regionWindow(stack, { x, y: 0, width: side, height: side }).id;
    // 150 x 150 less the front's 100 x 100 is 12,500 against the front's 10,000.
    expect(over(150)).toBe("back");
    // 120 x 120 less 100 x 100 is 4,400.
    expect(over(120)).toBe("front");
    const twins = pickable([win("left", 0, 0, 100, 100), win("right", 100, 0, 100, 100)], HIDE);
    expect(regionWindow(twins, { x: 50, y: 0, width: 100, height: 100 }).id).toBe("left");
  });

  it("lands a click on the frontmost window under it, and knows what stood in front", () => {
    const windows = pickable(LIST, HIDE, SHOWN);
    expect(windowAt(windows, { x: 350, y: 250 })?.id).toBe("chat");
    expect(windowAt(windows, { x: 1000, y: 700 })?.id).toBe("browser");
    expect(windowAt(windows, { x: 1500, y: 1000 })).toBeNull();
    expect(inFrontOf(windows, "browser")).toEqual([{ x: 100, y: 100, width: 400, height: 300 }]);
    expect(inFrontOf(windows, "chat")).toEqual([]);
  });

  it("makes a region from a drag in any direction, never an empty one", () => {
    expect(dragRegion({ x: 500, y: 400 }, { x: 300, y: 250 })).toEqual({ x: 300, y: 250, width: 200, height: 150 });
    expect(dragRegion({ x: 500, y: 400 }, { x: 500, y: 403 })).toEqual({ x: 500, y: 400, width: 1, height: 3 });
  });
});
