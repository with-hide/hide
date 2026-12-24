import { describe, expect, it } from "vitest";
import { heldParts, packPixels, pixelsOf, samePixels } from "./held";

describe("holding a press at a place to what the picture showed there", () => {
  it("compares every pixel of the part pressed, at its very edge, and none beside it", () => {
    const width = 64, height = 64;
    const bitmap = () => Buffer.alloc(width * height * 4);
    const kept = { width, height, packed: packPixels(bitmap()) };
    const changedAt = (x: number, y: number) => {
      const changed = bitmap();
      changed.fill(9, (y * width + x) * 4, (y * width + x + 1) * 4);
      return { width, height, bitmap: changed };
    };
    // A button of rows 10 to 29 and columns 8 to 31.
    const button = { x: 8, y: 10, width: 24, height: 20 };
    for (const [x, y] of [[20, 29], [20, 10], [8, 20], [31, 20]]) expect(samePixels(kept, changedAt(x!, y!), button)).toBe(false);
    for (const [x, y] of [[20, 30], [20, 9], [7, 20], [32, 20]]) expect(samePixels(kept, changedAt(x!, y!), button)).toBe(true);
    // A part of one pixel.
    expect(samePixels(kept, changedAt(41, 41), { x: 41, y: 41, width: 1, height: 1 })).toBe(false);
    // A picture of another size is another.
    expect(samePixels(kept, { width: 32, height: 64, bitmap: Buffer.alloc(32 * 64 * 4) }, button)).toBe(false);
  });

  it("holds a control's part whole and a place with no control to about one control around the point, inside the picture", () => {
    const shown = { x: 0, y: 0, width: 400, height: 300 };
    const row = { x: 0, y: 90, width: 200, height: 28 };
    // A button inside its row is held with the row; one reaching past it, by itself too; a place with no control, around the point.
    expect(heldParts({ x: 5, y: 100, unit: "point" }, shown, { x: 160, y: 94, width: 20, height: 20 }, row)).toEqual([row]);
    expect(heldParts({ x: 5, y: 100, unit: "point" }, shown, { x: 190, y: 94, width: 20, height: 20 }, row)).toEqual([row, { x: 190, y: 94, width: 20, height: 20 }]);
    expect(heldParts({ x: 5, y: 100, unit: "point" }, shown, row, row)).toEqual([row]);
    expect(heldParts({ x: 5, y: 100, unit: "point" }, shown)).toEqual([{ x: 0, y: 78, width: 27, height: 44 }]);
    // At twice the window's size a part's edge falls on a pixel's edge.
    expect(pixelsOf({ x: 10, y: 20, width: 5, height: 5 }, { width: 800, height: 600, area: shown })).toEqual({ x: 20, y: 40, width: 10, height: 10 });
  });
});
