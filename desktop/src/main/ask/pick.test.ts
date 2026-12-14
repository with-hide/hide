import { describe, expect, it } from "vitest";
import type { AdWindow } from "./agentDesktop";
import { dragRegion, frontWindow, inFrontOf, pickable, windowAt } from "./pick";

const win = (id: string, x: number, y: number, width: number, height: number, extra: Partial<AdWindow> = {}): AdWindow => ({ id, title: id, app_name: id, pid: 1, is_focused: false, bounds: { x, y, width, height }, ...extra });

// Front to back: a chat window over a browser, a status sliver, a minimized editor and the small window itself.
const LIST = [win("chat", 100, 100, 400, 300), win("sliver", 0, 0, 20, 1117), win("browser", 300, 200, 800, 600, { is_focused: true }), win("editor", 0, 0, 900, 700, { minimized: true }), win("ask", 900, 100, 380, 176)];

describe("a pick", () => {
  it("offers the windows a person can pick, leaving out slivers, minimized windows and the small window", () => {
    expect(pickable(LIST, [{ x: 900, y: 100, width: 380, height: 176 }]).map((window) => window.id)).toEqual(["chat", "browser"]);
  });

  it("starts on the window with the keyboard, else the frontmost", () => {
    const windows = pickable(LIST);
    expect(frontWindow(windows)?.id).toBe("browser");
    expect(frontWindow(windows.map((window) => ({ ...window, is_focused: false })))?.id).toBe("chat");
    expect(frontWindow([])).toBeNull();
  });

  it("lands a click on the frontmost window under it, and knows what stood in front", () => {
    const windows = pickable(LIST);
    expect(windowAt(windows, { x: 350, y: 250 })?.id).toBe("chat");
    expect(windowAt(windows, { x: 1000, y: 700 })?.id).toBe("browser");
    expect(windowAt(windows, { x: 1500, y: 1000 })).toBeNull();
    expect(inFrontOf(windows, "browser")).toEqual([{ x: 100, y: 100, width: 400, height: 300 }]);
    expect(inFrontOf(windows, "chat")).toEqual([]);
  });

  it("makes a region from a drag in any direction, and a press that barely moved is a click", () => {
    expect(dragRegion({ x: 500, y: 400 }, { x: 300, y: 250 })).toEqual({ x: 300, y: 250, width: 200, height: 150 });
    expect(dragRegion({ x: 500, y: 400 }, { x: 502, y: 403 })).toBeNull();
  });
});
