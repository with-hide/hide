import { describe, expect, it } from "vitest";
import type { PickWindow } from "./pick";
import { frontToBack, parseStack, stackWindows } from "./stack";

const win = (id: string): PickWindow => ({ id, title: "", app_name: id, pid: 1, is_focused: false, bounds: { x: 0, y: 0, width: 500, height: 400 } });

describe("the macOS window stack", () => {
  // On 2026-12-14 agent-desktop listed the frontmost window last; the screen's own order decides.
  it("orders the windows as they stand, front first, and leaves out those not on the screen", () => {
    const listed = [win("w-41"), win("w-7"), win("w-300"), win("w-12")];
    expect(stackWindows(listed, [12, 300, 41]).map((window) => window.id)).toEqual(["w-12", "w-300", "w-41"]);
    expect(stackWindows(listed, null).map((window) => window.id)).toEqual(["w-41", "w-7", "w-300", "w-12"]);
    // A screen step still finds a window that is not on the screen (another space), behind all that are.
    expect(frontToBack(listed, [12, 300, 41]).map((window) => window.id)).toEqual(["w-12", "w-300", "w-41", "w-7"]);
  });

  it("reads osascript's answer as window numbers, or nothing", () => {
    expect(parseStack("[12,300,41]\n")).toEqual([12, 300, 41]);
    expect(parseStack("execution error")).toBeNull();
    expect(parseStack('["12"]')).toBeNull();
  });
});
