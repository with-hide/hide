// Whether what stands at a place now is what stood there in the picture an
// agent pointed in (`click --xy`), looking at that part alone, so a clock, a
// badge or a message elsewhere in the window changing never stops the press.
//
// The picture's own pixels are what the agent saw: they are kept, lossless,
// as it is taken (`packPixels`), and right before a press a new picture taken
// the same way is compared with them, pixel by pixel, over the part pressed
// (`heldPart`): the row of a list the control sits in, so a row's button is
// held to its row's words too; else the control; else, with no control
// there, at most `PLACE_SIDE` across around the point. Exact, with no
// threshold: one changed pixel inside the part is a change, and none outside
// it counts.

import { deflateRawSync, inflateRawSync, constants } from "node:zlib";
import type { AdRect } from "../agentDesktop";
import { intersect } from "../rect";
import type { PhysicalPoint } from "./contract";

/**
 * The side of the part of the screen a place with no control is held to, in
 * the act's unit, centred on the point: about one control (the systems' least
 * touch target is 44 points on macOS, 40 pixels on Windows). A change in a
 * drawn part farther from the point than this is not seen.
 */
export const PLACE_SIDE = 44;

/** A picture's pixels as kept: four bytes each, row after row (`NativeImage.toBitmap`), packed without loss. */
export type KeptPixels = { width: number; height: number; packed: Buffer };

/** `bitmap`, a picture's pixels, packed without loss for keeping: the fastest packing, since a window's picture is mostly flat colour. */
export function packPixels(bitmap: Buffer): Buffer {
  return deflateRawSync(bitmap, { level: constants.Z_BEST_SPEED });
}

/**
 * Whether `now`'s pixels, of a picture as large as `kept`, are the same as
 * `kept`'s in every pixel of `pixels` (the picture's pixels), and in no other.
 */
export function samePixels(kept: KeptPixels, now: { width: number; height: number; bitmap: Buffer }, pixels: AdRect): boolean {
  if (kept.width !== now.width || kept.height !== now.height) return false;
  const then = inflateRawSync(kept.packed);
  const stride = kept.width * 4;
  if (then.length < stride * kept.height || now.bitmap.length < stride * kept.height) return false;
  const x0 = Math.max(0, pixels.x), x1 = Math.min(kept.width, pixels.x + pixels.width);
  const y0 = Math.max(0, pixels.y), y1 = Math.min(kept.height, pixels.y + pixels.height);
  for (let y = y0; y < y1; y += 1) {
    const from = y * stride + x0 * 4, to = y * stride + x1 * 4;
    if (then.compare(now.bitmap, from, to, from, to) !== 0) return false;
  }
  return true;
}

/**
 * The part of the screen a press at `point` is held to, in the act's unit:
 * `part`, the row the control pressed sits in or else the control, whole;
 * with no control there, at most `PLACE_SIDE` across around the point. Only
 * what `shown` (the picture) shows of it; null when it shows none.
 */
export function heldPart(point: PhysicalPoint, shown: AdRect, part?: AdRect): AdRect | null {
  const half = PLACE_SIDE / 2;
  return intersect(part ?? { x: point.x - half, y: point.y - half, width: PLACE_SIDE, height: PLACE_SIDE }, shown);
}

/**
 * `area` (the act's unit) in the pixels of a picture of `width` by `height`
 * that shows `shown`: every pixel any of it falls in. A picture at the
 * window's own pixels maps a part's edge onto a pixel's edge; one made
 * smaller blends a pixel or two beside the edge into it, which can only stop
 * a press.
 */
export function pixelsOf(area: AdRect, picture: { width: number; height: number; area: AdRect }): AdRect {
  const sx = picture.width / picture.area.width;
  const sy = picture.height / picture.area.height;
  const x = Math.floor((area.x - picture.area.x) * sx);
  const y = Math.floor((area.y - picture.area.y) * sy);
  return { x, y, width: Math.max(1, Math.ceil((area.x + area.width - picture.area.x) * sx) - x), height: Math.max(1, Math.ceil((area.y + area.height - picture.area.y) * sy) - y) };
}
