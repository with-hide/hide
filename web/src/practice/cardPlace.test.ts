import { expect, it } from "vitest";
import { placeCard, type Box } from "./cardPlace";

const VIEW = { w: 1280, h: 732 };
const CARD = { w: 300, h: 160 };
const covered = (at: { x: number; y: number }, box: Box) => at.x < box.x + box.w && at.x + CARD.w > box.x && at.y < box.y + box.h && at.y + CARD.h > box.y;
const onScreen = (at: { x: number; y: number }) => at.x >= 0 && at.y >= 40 && at.x + CARD.w <= VIEW.w && at.y + CARD.h <= VIEW.h;

// Where these stood on the practice window at 1280 x 732 when the card was drawn over them (2026-12-24).
it.each<[string, Box]>([
  ["a bot's box at the foot of the window", { x: 306, y: 637, w: 448, h: 49 }],
  ["a bot's report above that box", { x: 277, y: 498, w: 506, h: 124 }],
  ["a small button beside the sidebar", { x: 348, y: 571, w: 46, h: 30 }],
  ["a sidebar row", { x: 5, y: 312, w: 269, h: 71 }],
  ["a rail icon at the right edge", { x: 1234, y: 128, w: 46, h: 46 }],
  ["a tall lane at the right edge", { x: 936, y: 99, w: 293, h: 630 }],
  ["a row across the window's width", { x: 16, y: 200, w: 1248, h: 48 }],
])("stands clear of %s", (_, target) => {
  const at = placeCard(CARD, target, [], VIEW);
  expect(covered(at, target)).toBe(false);
  expect(onScreen(at)).toBe(true);
});

it("stands clear of the step's target and of the menu open over it", () => {
  const row = { x: 5, y: 312, w: 269, h: 71 };
  const menu = { x: 120, y: 350, w: 220, h: 260 };
  const at = placeCard(CARD, row, [menu], VIEW);
  expect(covered(at, row)).toBe(false);
  expect(covered(at, menu)).toBe(false);
  expect(onScreen(at)).toBe(true);
});

it("stands in the lower right of a terminal that fills the window, away from its first words", () => {
  const terminal = { x: 283, y: 67, w: 946, h: 662 };
  const at = placeCard(CARD, terminal, [], VIEW);
  expect(onScreen(at)).toBe(true);
  expect(at.x).toBeGreaterThan(terminal.x + terminal.w / 2);
  expect(at.y).toBeGreaterThan(terminal.y + terminal.h / 2);
});

it("leaves an open palette clear when the target fills the window", () => {
  const terminal = { x: 283, y: 67, w: 946, h: 662 };
  const palette = { x: 340, y: 90, w: 600, h: 400 };
  expect(covered(placeCard(CARD, terminal, [palette], VIEW), palette)).toBe(false);
});
