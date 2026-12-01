import { describe, expect, it } from "vitest";
import { buttonsCover, frameOptions, windowChrome } from "./windowChrome";

describe("the main window's frame", () => {
  it("hides the title bar only on macOS, with the traffic lights centered in the 32-point top row", () => {
    expect(frameOptions("darwin")).toEqual({ titleBarStyle: "hidden", trafficLightPosition: { x: 12, y: 9 } });
    expect(frameOptions("win32")).toEqual({});
    expect(frameOptions("linux")).toEqual({});
  });

  it("tells the shell about traffic lights only on macOS, and whether the window fills the screen", () => {
    expect(windowChrome("darwin", false)).toEqual({ trafficLights: true, fullscreen: false });
    expect(windowChrome("darwin", true)).toEqual({ trafficLights: true, fullscreen: true });
    expect(windowChrome("linux", true)).toEqual({ trafficLights: false, fullscreen: true });
  });

  // Another computer's screen is a view placed after this window's rail:
  // the window says how much of that view's left end its buttons cover,
  // `--size-traffic-light-inset` (69) less the view's own left edge.
  it("says how much of a view's left end the buttons cover: on macOS out of full screen, past the view's own left edge; nothing elsewhere", () => {
    const mac = windowChrome("darwin", false);
    expect([0, 48, 68, 69, 120].map((left) => buttonsCover(mac, left))).toEqual([69, 21, 1, 0, 0]);
    expect(buttonsCover(windowChrome("darwin", true), 48)).toBe(0);
    for (const platform of ["win32", "linux"] as const) {
      for (const fullscreen of [false, true]) expect(buttonsCover(windowChrome(platform, fullscreen), 0)).toBe(0);
    }
  });
});
