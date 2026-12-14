import { describe, expect, it } from "vitest";
import { askWindowBounds, askWindowResized, askWindowUrl } from "./askWindow";

const SCREEN = { x: 0, y: 25, width: 1728, height: 1092 };

describe("the small window", () => {
  it("opens the shell's page with ask=1 and keeps the main window's token", () => {
    const url = new URL(askWindowUrl("http://127.0.0.1:4100/#token=abc", "ko", "darwin")!);
    expect(url.origin).toBe("http://127.0.0.1:4100");
    expect(Object.fromEntries(url.searchParams)).toEqual({ ask: "1", lang: "ko", host: "electron", platform: "darwin" });
    expect(url.hash).toBe("#token=abc");
    expect(askWindowUrl("http://127.0.0.1:4100/#token=abc", "fr", "darwin")).toBeNull();
  });

  it("opens right of the target, else left of it, else inside its right edge, always on the screen", () => {
    // Room on the right: 12 past the target's right edge, at its top.
    expect(askWindowBounds({ x: 100, y: 200, width: 400, height: 300 }, SCREEN)).toEqual({ x: 512, y: 200, width: 380, height: 176 });
    // A target at the right edge: 12 before its left edge.
    expect(askWindowBounds({ x: 1300, y: 200, width: 400, height: 300 }, SCREEN)).toEqual({ x: 908, y: 200, width: 380, height: 176 });
    // A full-screen target: inside its right edge, its top kept under the menu bar.
    expect(askWindowBounds({ x: 0, y: 0, width: 1728, height: 1117 }, SCREEN)).toEqual({ x: 1336, y: 25, width: 380, height: 176 });
    // A target near the bottom: lifted so the window's bottom stays on the screen.
    expect(askWindowBounds({ x: 100, y: 1050, width: 200, height: 40 }, SCREEN)).toEqual({ x: 312, y: 941, width: 380, height: 176 });
  });

  it("takes the height its page asks for within its bounds, lifting itself off the screen's bottom", () => {
    expect(askWindowResized({ x: 512, y: 200, width: 380, height: 176 }, 400, SCREEN)).toEqual({ x: 512, y: 200, width: 380, height: 400 });
    expect(askWindowResized({ x: 512, y: 900, width: 380, height: 176 }, 400, SCREEN)).toEqual({ x: 512, y: 717, width: 380, height: 400 });
    expect(askWindowResized({ x: 512, y: 200, width: 380, height: 176 }, 5000, SCREEN)?.height).toBe(640);
    expect(askWindowResized({ x: 512, y: 200, width: 380, height: 176 }, 10, SCREEN)?.height).toBe(120);
    expect(askWindowResized({ x: 512, y: 200, width: 380, height: 176 }, "tall", SCREEN)).toBeNull();
    // A 150% display answers a rounded width; resizing again and again never carries it on.
    let bounds = { x: 512, y: 200, width: 381, height: 177 };
    for (const height of [200, 260, 320, 260]) bounds = { ...askWindowResized(bounds, height, SCREEN)!, width: bounds.width + 1 };
    expect(askWindowResized(bounds, 300, SCREEN)).toEqual({ x: 512, y: 200, width: 380, height: 300 });
  });
});
