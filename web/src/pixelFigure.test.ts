import { describe, expect, it } from "vitest";

import { FIGURE_FRAMES, FIGURE_GRID } from "./pixelFigure";

/** A frame's path back to its lit cells, one `M x y h n v1 h-n z` run at a time. */
function cellsOf(path: string): string[] {
  const cells: string[] = [];
  for (const [, x, y, length] of path.matchAll(/M(\d+) (\d+)h(\d+)v1h-\d+z/g)) {
    for (let step = 0; step < Number(length); step += 1) cells.push(`${Number(x) + step},${y}`);
  }
  return cells;
}

describe("a bot's pixel figure", () => {
  it("breathes in two frames, runs in four and waves in two", () => {
    expect(FIGURE_FRAMES.idle).toHaveLength(2);
    expect(FIGURE_FRAMES.working).toHaveLength(4);
    expect(FIGURE_FRAMES.asking).toHaveLength(2);
  });

  it("keeps every frame on its grid, each cell lit once, and moves between frames", () => {
    for (const frames of Object.values(FIGURE_FRAMES)) {
      const drawn = frames.map(cellsOf);
      for (const cells of drawn) {
        expect(cells.length).toBeGreaterThan(20);
        expect(new Set(cells).size).toBe(cells.length);
        for (const cell of cells) {
          const [x, y] = cell.split(",").map(Number);
          expect(x).toBeGreaterThanOrEqual(0);
          expect(y).toBeGreaterThanOrEqual(0);
          expect(x).toBeLessThan(FIGURE_GRID);
          expect(y).toBeLessThan(FIGURE_GRID);
        }
      }
      expect(new Set(drawn.map((cells) => cells.join(" "))).size).toBe(frames.length);
    }
  });
});
