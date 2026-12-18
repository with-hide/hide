import { describe, expect, it } from "vitest";
import { askWindowBounds, askWindowResized, askWindowUrl, cardAbove } from "./askWindow";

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

  const region = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });

  it("opens its card clear of the region or element picked, on the side nearest the pointer that has room", () => {
    const beside = region(500, 300, 500, 200);
    // Let go at the bottom right corner: under it, within its width.
    expect(card(askWindowBounds({ pointer: { x: 1000, y: 500 }, beside }, SCREEN))).toEqual({ x: 618, y: 512, width: 382, height: 128 });
    // Let go at its top: over it, its foot 12 above, at whatever height.
    expect(card(askWindowBounds({ pointer: { x: 700, y: 302 }, beside: region(500, 400, 500, 200) }, SCREEN, 200))).toEqual({ x: 618, y: 188, width: 382, height: 200 });
    // Near its left edge, where the side has the room; a region that fills the height leaves only its sides.
    expect(card(askWindowBounds({ pointer: { x: 510, y: 600 }, beside: region(500, 30, 900, 1080) }, SCREEN))).toEqual({ x: 106, y: 600, width: 382, height: 128 });
    // At the screen's bottom there is no room under it: beside it, at its top.
    expect(card(askWindowBounds({ pointer: { x: 400, y: 1100 }, beside: region(100, 900, 300, 200) }, SCREEN))).toEqual({ x: 412, y: 900, width: 382, height: 128 });
  });

  it("never changes sides as its picture makes it taller", () => {
    for (const pointer of [{ x: 1000, y: 830 }, { x: 560, y: 610 }]) {
      const place = { pointer, beside: region(500, 600, 500, 230) };
      const side = (height: number) => {
        const { x, y, height: tall } = card(askWindowBounds(place, SCREEN, height))!;
        return y >= 830 ? "under" : y + tall <= 600 ? "over" : x >= 1000 ? "right" : "left";
      };
      expect(side(250)).toBe(side(128));
    }
  });

  it("says whether it stands above what was picked, whose name then goes below", () => {
    const beside = region(500, 600, 500, 230);
    const above = (pointer: { x: number; y: number }) => cardAbove(askWindowBounds({ pointer, beside }, SCREEN), beside);
    expect([above({ x: 700, y: 610 }), above({ x: 700, y: 820 }), above({ x: 990, y: 700 })]).toEqual([true, false, false]);
    expect(cardAbove(askWindowBounds({ pointer: { x: 600, y: 400 }, beside: null }, SCREEN), null)).toBe(false);
  });

  it("opens over a window from where the face stood beside the pointer, on the side of it with room", () => {
    expect(card(askWindowBounds({ pointer: { x: 600, y: 400 }, beside: null }, SCREEN))).toEqual({ x: 616, y: 418, width: 382, height: 128 });
    expect(card(askWindowBounds({ pointer: { x: 1700, y: 1100 }, beside: null }, SCREEN))).toEqual({ x: 1302, y: 954, width: 382, height: 128 });
    // A full-screen region has no side with room: the card opens over it the same way.
    expect(card(askWindowBounds({ pointer: { x: 600, y: 400 }, beside: region(0, 0, 1728, 1117) }, SCREEN))).toEqual({ x: 616, y: 418, width: 382, height: 128 });
  });

  it("gives its card the height its page asks for within its bounds, lifting it off the screen's bottom", () => {
    const at = (y: number) => ({ x: 492, y: y - 12, width: 422, height: 168 });
    expect(card(askWindowResized(at(200), 400, SCREEN))).toEqual({ x: 512, y: 200, width: 382, height: 400 });
    expect(card(askWindowResized(at(900), 400, SCREEN))).toEqual({ x: 512, y: 717, width: 382, height: 400 });
    expect(card(askWindowResized(at(200), 5000, SCREEN))?.height).toBe(640);
    expect(card(askWindowResized(at(200), 10, SCREEN))?.height).toBe(60);
    // A size the operator chose: its width always, its height only while a conversation stands (`height` not null).
    expect(card(askWindowResized(at(200), 150, SCREEN, { width: 500, height: 700 }))).toMatchObject({ width: 500, height: 700 });
    expect(card(askWindowResized(at(200), 150, SCREEN, { width: 500, height: null }))).toMatchObject({ width: 500, height: 150 });
    expect(askWindowResized(at(200), "tall", SCREEN)).toBeNull();
    // A 150% display answers a rounded width; resizing again and again never carries it on.
    let bounds = { x: 492, y: 188, width: 423, height: 169 };
    for (const height of [200, 260, 320, 260]) bounds = { ...askWindowResized(bounds, height, SCREEN)!, width: bounds.width + 1 };
    expect(card(askWindowResized(bounds, 300, SCREEN))).toEqual({ x: 512, y: 200, width: 382, height: 300 });
  });
});
