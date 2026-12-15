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

  /** The card inside the system window, which is larger by the room its page draws the shadow in. */
  const card = (window: { x: number; y: number; width: number; height: number } | null) => window && { x: window.x + 20, y: window.y + 12, width: window.width - 40, height: window.height - 40 };

  it("opens its card right of the target, else left of it, else inside its right edge, always on the screen", () => {
    // Room on the right: 12 past the target's right edge, at its top.
    expect(card(askWindowBounds({ x: 100, y: 200, width: 400, height: 300 }, SCREEN))).toEqual({ x: 512, y: 200, width: 382, height: 128 });
    // A target at the right edge: 12 before its left edge.
    expect(card(askWindowBounds({ x: 1300, y: 200, width: 400, height: 300 }, SCREEN))).toEqual({ x: 906, y: 200, width: 382, height: 128 });
    // A full-screen target: inside its right edge, the card's top right under the menu bar and only its shadow's room past it.
    expect(askWindowBounds({ x: 0, y: 0, width: 1728, height: 1117 }, SCREEN)).toEqual({ x: 1314, y: 13, width: 422, height: 168 });
    // A target near the bottom: lifted so the card's bottom stays on the screen.
    expect(card(askWindowBounds({ x: 100, y: 1050, width: 200, height: 40 }, SCREEN))).toEqual({ x: 312, y: 989, width: 382, height: 128 });
  });

  it("gives its card the height its page asks for within its bounds, lifting it off the screen's bottom", () => {
    const at = (y: number) => ({ x: 492, y: y - 12, width: 422, height: 168 });
    expect(card(askWindowResized(at(200), 400, SCREEN))).toEqual({ x: 512, y: 200, width: 382, height: 400 });
    expect(card(askWindowResized(at(900), 400, SCREEN))).toEqual({ x: 512, y: 717, width: 382, height: 400 });
    expect(card(askWindowResized(at(200), 5000, SCREEN))?.height).toBe(640);
    expect(card(askWindowResized(at(200), 10, SCREEN))?.height).toBe(60);
    expect(askWindowResized(at(200), "tall", SCREEN)).toBeNull();
    // A 150% display answers a rounded width; resizing again and again never carries it on.
    let bounds = { x: 492, y: 188, width: 423, height: 169 };
    for (const height of [200, 260, 320, 260]) bounds = { ...askWindowResized(bounds, height, SCREEN)!, width: bounds.width + 1 };
    expect(card(askWindowResized(bounds, 300, SCREEN))).toEqual({ x: 512, y: 200, width: 382, height: 300 });
  });
});
