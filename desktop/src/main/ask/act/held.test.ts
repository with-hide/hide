import { describe, expect, it } from "vitest";
import { CELL, fingerprintOf, heldPart, pixelsOf, sameCells } from "./held";

describe("holding a press at a place to what the picture showed there", () => {
  it("compares the cells wholly inside the part pressed, and no pixel beside it", () => {
    const width = 64, height = 64;
    const bitmap = () => new Uint8Array(width * height * 4);
    const then = fingerprintOf(bitmap(), width, height);
    const changedAt = (x: number, y: number) => {
      const changed = bitmap();
      changed.fill(9, (y * width + x) * 4, (y * width + x + 1) * 4);
      return fingerprintOf(changed, width, height);
    };
    // A button of rows 10 to 29: a pixel of the row below it, in the same cell as its last rows, is beside it.
    const button = { x: 8, y: 10, width: 24, height: 20 };
    expect(sameCells(then, changedAt(20, 30), button)).toBe(true);
    expect(sameCells(then, changedAt(20, 9), button)).toBe(true);
    expect(sameCells(then, changedAt(20, 20), button)).toBe(false);
    // A part too small to hold a whole cell is held by every cell it touches.
    expect(sameCells(then, changedAt(41, 41), { x: 41, y: 41, width: CELL - 2, height: CELL - 2 })).toBe(false);
    expect(sameCells(then, fingerprintOf(bitmap(), width, height), { x: 0, y: 0, width, height })).toBe(true);
  });

  it("holds a control's part whole and a place with no control to about one control around the point, inside the picture", () => {
    const shown = { x: 0, y: 0, width: 400, height: 300 };
    expect(heldPart({ x: 5, y: 100, unit: "point" }, shown, { x: 0, y: 90, width: 200, height: 28 })).toEqual({ x: 0, y: 90, width: 200, height: 28 });
    expect(heldPart({ x: 5, y: 100, unit: "point" }, shown)).toEqual({ x: 0, y: 78, width: 27, height: 44 });
    expect(pixelsOf({ x: 10, y: 20, width: 5, height: 5 }, { width: 800, height: 600, area: shown })).toEqual({ x: 20, y: 40, width: 10, height: 10 });
  });
});
