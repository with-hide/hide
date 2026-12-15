import { describe, expect, it } from "vitest";
import type { PickWindow } from "./pick";
import { frontToBack, parseStack, parseStanding, stackWindows } from "./stack";

const win = (id: string): PickWindow => ({ id, title: "", app_name: id, pid: 1, is_focused: false, bounds: { x: 0, y: 0, width: 500, height: 400 } });

describe("the macOS window stack", () => {
  // On 2026-12-14 agent-desktop listed the frontmost window last; the screen's own order decides.
  it("orders the windows as they stand, front first, and leaves out those not on the screen", () => {
    const listed = [win("w-41"), win("w-7"), win("w-300"), win("w-12")];
    expect(stackWindows(listed, [12, 300, 41]).map((window) => window.id)).toEqual(["w-12", "w-300", "w-41"]);
    expect(stackWindows(listed, null).map((window) => window.id)).toEqual(["w-41", "w-7", "w-300", "w-12"]);
  });

  // What CoreGraphics said on macOS 15.1 and 26.4: the pointer, Notification Center's clear window over the whole
  // display, a menu, a panel an app floats, the apps' windows, a 10 by 18 one of the Window Server's, and the widgets.
  it("stands what is drawn over the apps' windows in front of them, but not the pointer, a clear window or one as large as a display", () => {
    const rows = [
      [4, 2147483630, 378, 1, 845, 840, 17, 23],
      [9, 2147483629, 70, 1, 0, 0, 1728, 1117],
      [8, 1000, 1, 0, 100, 100, 300, 300],
      [77, 101, 500, 1, 40, 60, 200, 300],
      [11, 23, 638, 1, 0, 0, 1728, 1117],
      [41, 3, 600, 1, 900, 10, 80, 80],
      [22726, 0, 378, 1, 1707, 7, 10, 18],
      [12, 0, 501, 1, 0, 0, 500, 400],
      [300, 0, 502, 1, 0, 0, 1728, 1117],
      [50, -2147483601, 638, 1, 8, 218, 360, 180],
    ];
    const standing = parseStanding(JSON.stringify(rows))!;
    const windows = frontToBack([win("w-41"), win("w-7"), win("w-300"), win("w-12")], standing, [{ x: 0, y: 0, width: 1728, height: 1117 }]);
    // One that is not on the screen (another space) is still found, behind all that are, and said not to be.
    expect(windows.map((window) => window.id)).toEqual(["w-77", "w-41", "w-22726", "w-12", "w-300", "w-7"]);
    expect(windows.filter((window) => window.visible === false).map((window) => window.id)).toEqual(["w-7"]);
    expect(windows[0]).toMatchObject({ pid: 500, is_focused: false, bounds: { x: 40, y: 60, width: 200, height: 300 } });
    expect(parseStanding("execution error")).toBeNull();
    expect(parseStanding("[12,300]")).toBeNull();
  });

  it("reads osascript's answer as window numbers, or nothing", () => {
    expect(parseStack("[12,300,41]\n")).toEqual([12, 300, 41]);
    expect(parseStack("execution error")).toBeNull();
    expect(parseStack('["12"]')).toBeNull();
  });
});
