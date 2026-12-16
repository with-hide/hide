// Whether what stands at a place now is what stood there in the picture an
// agent pointed in (`click --xy`), looking at that part alone, so a clock, a
// badge or a message elsewhere in the window changing never stops the press.
//
// The picture's own pixels are what the agent saw: they are kept as it is
// taken (`fingerprintOf`), and right before a press a new picture taken the
// same way is compared with them, cell by cell, over the part pressed
// (`heldPart`): the entry of a list the control sits in, so a row's button is
// held to its row's words too; else the control; else, with no control
// there, at most `PLACE_SIDE` across around the point. Exact, with no
// threshold: one changed cell is a change.

import type { AdRect } from "../agentDesktop";
import { intersect } from "../rect";
import type { PhysicalPoint } from "./contract";

/** The side of a cell of the picture's pixels whose hash the fingerprint keeps: only cells wholly inside the part pressed are compared, so a change nearer its edge than this may not be seen. */
export const CELL = 4;

/**
 * The side of the part of the screen a place with no control is held to, in
 * the act's unit, centred on the point: about one control (the systems' least
 * touch target is 44 points on macOS, 40 pixels on Windows). A change in a
 * drawn part farther from the point than this is not seen.
 */
export const PLACE_SIDE = 44;

/** A picture's pixels as hashes of its `CELL`-wide cells, row by row: `columns` across, as large as the picture. */
export type Fingerprint = { width: number; height: number; columns: number; cells: Uint32Array };

/** The fingerprint of a bitmap of `width` by `height` pixels, four bytes each, row after row (`NativeImage.toBitmap`). */
export function fingerprintOf(bitmap: Uint8Array, width: number, height: number): Fingerprint {
  const stride = width * 4;
  if (bitmap.length < stride * height) throw new Error("bitmap_short");
  const columns = Math.ceil(width / CELL);
  const rows = Math.ceil(height / CELL);
  // FNV-1a over each cell's bytes, row by row: one pass over the bitmap.
  const cells = new Uint32Array(columns * rows).fill(0x811c9dc5);
  for (let y = 0; y < height; y += 1) {
    const row = Math.floor(y / CELL) * columns;
    const start = y * stride;
    for (let x = 0; x < width; x += 1) {
      const at = row + Math.floor(x / CELL);
      let hash = cells[at]!;
      for (let i = start + x * 4, end = i + 4; i < end; i += 1) hash = Math.imul(hash ^ bitmap[i]!, 0x01000193) >>> 0;
      cells[at] = hash;
    }
  }
  return { width, height, columns, cells };
}

/**
 * Whether `then` and `now`, of pictures as large, are alike over `pixels`
 * (the picture's pixels): in every cell wholly inside it, so a change beside
 * the part never counts; in every cell it touches when it is too small to
 * hold a whole one.
 */
export function sameCells(then: Fingerprint, now: Fingerprint, pixels: AdRect): boolean {
  if (then.width !== now.width || then.height !== now.height) return false;
  const rows = Math.ceil(then.height / CELL);
  const inner = (from: number, size: number, count: number) => ({ first: Math.max(0, Math.ceil(from / CELL)), last: Math.min(count - 1, Math.floor((from + size) / CELL) - 1) });
  const touched = (from: number, size: number, count: number) => ({ first: Math.max(0, Math.floor(from / CELL)), last: Math.min(count - 1, Math.floor((from + size - 1) / CELL)) });
  let across = inner(pixels.x, pixels.width, then.columns);
  let down = inner(pixels.y, pixels.height, rows);
  if (across.first > across.last) across = touched(pixels.x, pixels.width, then.columns);
  if (down.first > down.last) down = touched(pixels.y, pixels.height, rows);
  for (let row = down.first; row <= down.last; row += 1) {
    for (let column = across.first; column <= across.last; column += 1) {
      const at = row * then.columns + column;
      if (then.cells[at] !== now.cells[at]) return false;
    }
  }
  return true;
}

/**
 * The part of the screen a press at `point` is held to, in the act's unit:
 * `part`, the entry of a list the control pressed sits in or else the
 * control, whole; with no control there, at most `PLACE_SIDE` across around
 * the point. Only what `shown` (the picture) shows of it; null when it shows
 * none.
 */
export function heldPart(point: PhysicalPoint, shown: AdRect, part?: AdRect): AdRect | null {
  const half = PLACE_SIDE / 2;
  return intersect(part ?? { x: point.x - half, y: point.y - half, width: PLACE_SIDE, height: PLACE_SIDE }, shown);
}

/** `area` (the act's unit) in the pixels of a picture of `width` by `height` that shows `shown`: every pixel any of it falls in. */
export function pixelsOf(area: AdRect, picture: { width: number; height: number; area: AdRect }): AdRect {
  const sx = picture.width / picture.area.width;
  const sy = picture.height / picture.area.height;
  const x = Math.floor((area.x - picture.area.x) * sx);
  const y = Math.floor((area.y - picture.area.y) * sy);
  return { x, y, width: Math.max(1, Math.ceil((area.x + area.width - picture.area.x) * sx) - x), height: Math.max(1, Math.ceil((area.y + area.height - picture.area.y) * sy) - y) };
}

