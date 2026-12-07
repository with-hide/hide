// A bot's face and the terminal's pet: a pixel stick figure on a 16 by 16
// grid that glows on a black ground (operator 2026-12-08). Each pose is
// joints joined by lines, laid on the grid with Bresenham's line, under a
// round head of twelve cells; `components/pixel-figure.tsx` draws them.

/** The grid's side, in cells. */
export const FIGURE_GRID = 16;

/** What a figure is doing: `idle` breathes, `working` runs, `asking` waves for the operator. */
export type FigureMotion = "idle" | "working" | "asking";

type Point = readonly [number, number];
type Pose = { head: Point; lines: readonly (readonly Point[])[] };

const POSES: Record<FigureMotion, readonly Pose[]> = {
  idle: [
    { head: [5, 1], lines: [[[7, 6], [7, 10]], [[7, 7], [5, 8], [3, 9]], [[7, 7], [9, 8], [11, 9]], [[7, 10], [6, 13], [5, 15]], [[7, 10], [8, 13], [9, 15]]] },
    { head: [5, 2], lines: [[[7, 7], [7, 11]], [[7, 8], [5, 9], [3, 11]], [[7, 8], [9, 9], [11, 11]], [[7, 11], [6, 13], [5, 15]], [[7, 11], [8, 13], [9, 15]]] },
  ],
  working: [
    { head: [6, 0], lines: [[[8, 5], [7, 10]], [[8, 6], [10, 8], [12, 7]], [[8, 6], [6, 8], [4, 8]], [[7, 10], [9, 12], [11, 14]], [[7, 10], [5, 12], [3, 12]]] },
    { head: [6, 1], lines: [[[8, 6], [7, 11]], [[8, 7], [9, 9], [10, 11]], [[8, 7], [7, 9], [6, 11]], [[7, 11], [8, 13], [8, 15]], [[7, 11], [6, 13], [4, 14]]] },
    { head: [6, 0], lines: [[[8, 5], [7, 10]], [[8, 6], [6, 8], [5, 10]], [[8, 6], [10, 8], [11, 6]], [[7, 10], [5, 12], [4, 15]], [[7, 10], [9, 12], [10, 15]]] },
    { head: [6, 1], lines: [[[8, 6], [7, 11]], [[8, 7], [7, 9], [6, 11]], [[8, 7], [9, 9], [10, 11]], [[7, 11], [6, 13], [6, 15]], [[7, 11], [8, 12], [10, 13]]] },
  ],
  asking: [
    { head: [5, 1], lines: [[[7, 6], [7, 10]], [[7, 7], [5, 9], [4, 11]], [[7, 7], [10, 6], [12, 2]], [[7, 10], [6, 13], [5, 15]], [[7, 10], [8, 13], [9, 15]]] },
    { head: [5, 0], lines: [[[7, 5], [7, 9]], [[7, 6], [5, 8], [4, 10]], [[7, 6], [11, 5], [14, 3]], [[7, 9], [6, 12], [5, 14]], [[7, 9], [8, 12], [9, 14]]] },
  ],
};

const HEAD_RING: readonly Point[] = [[1, 0], [2, 0], [3, 0], [0, 1], [4, 1], [0, 2], [4, 2], [0, 3], [4, 3], [1, 4], [2, 4], [3, 4]];

function line([x0, y0]: Point, [x1, y1]: Point, put: (x: number, y: number) => void) {
  const dx = Math.abs(x1 - x0);
  const dy = -Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let [x, y] = [x0, y0];
  let error = dx + dy;
  for (;;) {
    put(x, y);
    if (x === x1 && y === y1) return;
    const twice = 2 * error;
    if (twice >= dy) { error += dy; x += sx; }
    if (twice <= dx) { error += dx; y += sy; }
  }
}

/** A pose's lit cells, each once, row by row. */
export function poseCells(pose: Pose): Point[] {
  const lit = new Set<number>();
  const put = (x: number, y: number) => {
    if (x >= 0 && y >= 0 && x < FIGURE_GRID && y < FIGURE_GRID) lit.add(y * FIGURE_GRID + x);
  };
  for (const [dx, dy] of HEAD_RING) put(pose.head[0] + dx, pose.head[1] + dy);
  for (const joints of pose.lines) for (let index = 1; index < joints.length; index += 1) line(joints[index - 1]!, joints[index]!, put);
  return [...lit].sort((a, b) => a - b).map((cell) => [cell % FIGURE_GRID, Math.floor(cell / FIGURE_GRID)] as const);
}

/** A pose as one SVG path: each row's runs of lit cells as one rectangle, so a frame is one element. */
function posePath(pose: Pose): string {
  const runs: string[] = [];
  let start: Point | null = null;
  let length = 0;
  const close = () => {
    if (start) runs.push(`M${start[0]} ${start[1]}h${length}v1h-${length}z`);
    start = null;
    length = 0;
  };
  for (const cell of poseCells(pose)) {
    if (start && cell[1] === start[1] && cell[0] === start[0] + length) length += 1;
    else {
      close();
      start = cell;
      length = 1;
    }
  }
  close();
  return runs.join("");
}

/** Each motion's frames as paths, worked out once. */
export const FIGURE_FRAMES: Record<FigureMotion, readonly string[]> = {
  idle: POSES.idle.map(posePath),
  working: POSES.working.map(posePath),
  asking: POSES.asking.map(posePath),
};
