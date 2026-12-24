import { expect, it } from "vitest";
import { MINI_WINDOW } from "../../../../../web/src/ask/hostMini";
import { CardPointer } from "../cardPointer";
import { miniAbove, miniBounds, miniUnder, miniUrl } from "./placement";

const area = { x: 0, y: 25, width: 1512, height: 920 };

/** The card inside the system window, which is larger by the room its page draws the shadow in. */
const card = (window: { x: number; y: number; width: number; height: number }) => ({ x: window.x + 20, y: window.y + 12, width: window.width - 40, height: window.height - 40 });

it("stands near the top right on macOS and just above the taskbar on Windows, its card 12 in from the work area", () => {
  expect(card(miniBounds("darwin", area))).toEqual({ x: 1512 - MINI_WINDOW.width - 12, y: 37, width: MINI_WINDOW.width, height: MINI_WINDOW.height });
  expect(card(miniBounds("win32", { x: 0, y: 0, width: 1920, height: 1032 }))).toEqual({ x: 1920 - MINI_WINDOW.width - 12, y: 1032 - MINI_WINDOW.height - 12, width: MINI_WINDOW.width, height: MINI_WINDOW.height });
});

it("keeps its card on a display narrower than the mini and on one left of the main display", () => {
  expect(card(miniBounds("darwin", { x: -1000, y: 0, width: 300, height: 800 }))).toEqual({ x: -1000, y: 12, width: 300, height: MINI_WINDOW.height });
});

it("counts the room for its shadow as under it, so a step's point there moves it away", () => {
  const window = miniBounds("darwin", area);
  expect([miniUnder(window, { x: window.x + 2, y: window.y + 2 }), miniUnder(window, { x: window.x - 1, y: window.y + 2 })]).toEqual([true, false]);
});

it("takes the first click when it shows under a pointer that already stands there, and lets one beside its card through", () => {
  const ignoring = (x: number) => {
    const calls: unknown[][] = [];
    const bounds = miniBounds("darwin", area);
    const pointer = new CardPointer({ getBounds: () => bounds, isDestroyed: () => false, setIgnoreMouseEvents: (...args: unknown[]) => void calls.push(args) }, () => ({ x: bounds.x + x, y: bounds.y + 40 }));
    // The mini's card is as wide as its words and stands at the window's right.
    pointer.card({ x: 60, y: 12, width: 400, height: 55, held: false });
    pointer.follow();
    const shown = calls.slice();
    pointer.rest();
    return shown;
  };
  expect(ignoring(300)).toEqual([]);
  expect(ignoring(40)).toEqual([[true, { forward: true }]]);
});

it("loads the shell's page with mini=1, keeping the token in the hash, for one of the four languages only", () => {
  const url = new URL(miniUrl("http://127.0.0.1:4000/?x=1#token=abc", "ko", "darwin")!);
  expect(Object.fromEntries(url.searchParams)).toEqual({ mini: "1", lang: "ko", host: "electron", platform: "darwin" });
  expect(url.hash).toBe("#token=abc");
  expect(miniUrl("http://127.0.0.1:4000/", "tlh", "darwin")).toBeNull();
});

it("pops out over the desk Hide, its card's bottom right over Hide's top right, or under it with no room above", () => {
  const body = { x: 1420, y: 840, width: 56, height: 56 };
  expect(card(miniAbove(body, area))).toEqual({ x: 1476 - MINI_WINDOW.width, y: 830 - MINI_WINDOW.height, width: MINI_WINDOW.width, height: MINI_WINDOW.height });
  expect(card(miniAbove(body, area, true))).toEqual({ x: 1476 - MINI_WINDOW.width, y: 830 - MINI_WINDOW.confirmHeight, width: MINI_WINDOW.width, height: MINI_WINDOW.confirmHeight });
  // Hide put at the top left: the card goes under it, kept on the screen.
  expect(card(miniAbove({ x: 0, y: 25, width: 56, height: 56 }, area))).toMatchObject({ x: 0, y: 25 + 56 + 10 });
});
