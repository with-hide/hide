// Whether what stands at a place now is what stood there in the picture an
// agent pointed in (`click --xy`), looking at that part alone, so a clock, a
// badge or a message elsewhere in the window changing never stops the press.
//
// Two ways, each exact, with no threshold:
// - By the read kept with the picture (`keptRead`, read right before it was
//   taken): the control a press goes to now is held to the control of the same
//   role at the same place then, by its words. The words are the control's own
//   name and value, or, with none, the words inside it.
// - By pixels, where words tell nothing (a canvas, a nameless icon, a place
//   with no control) or the kept read cannot say: the picture's own pixels
//   (`fingerprintOf`, kept as it is taken) against a new picture taken the
//   same way, cell by cell over the part pressed, at most `PLACE_SIDE` across
//   around the point.

import { createHash } from "node:crypto";
import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { intersect } from "../rect";
import { hiddenByState, innerText } from "../roles";
import type { PhysicalPoint } from "./contract";
import { nodesWhere } from "./find";
import { near } from "./hit";
import { takesPress } from "./press";

/** The side of a cell of the picture's pixels whose hash the fingerprint keeps: what a change smaller than a cell beside the part pressed can reach of it. */
export const CELL = 4;

/**
 * The longest side of the part of the screen held by pixels, in the act's
 * unit, centred on the point: about one control (the systems' least touch
 * target is 44 points on macOS, 40 pixels on Windows). A change in a drawn
 * part farther from the point than this is not seen.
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

/** Whether `then` and `now`, of pictures as large, are alike in every cell that `pixels` (the picture's pixels) touches. */
export function sameCells(then: Fingerprint, now: Fingerprint, pixels: AdRect): boolean {
  if (then.width !== now.width || then.height !== now.height) return false;
  const left = Math.max(0, Math.floor(pixels.x / CELL));
  const top = Math.max(0, Math.floor(pixels.y / CELL));
  const right = Math.min(then.columns - 1, Math.floor((pixels.x + pixels.width - 1) / CELL));
  const bottom = Math.min(Math.ceil(then.height / CELL) - 1, Math.floor((pixels.y + pixels.height - 1) / CELL));
  for (let row = top; row <= bottom; row += 1) {
    for (let column = left; column <= right; column += 1) {
      const at = row * then.columns + column;
      if (then.cells[at] !== now.cells[at]) return false;
    }
  }
  return true;
}

/** The part of the screen held by pixels: at most `PLACE_SIDE` across around `point`, inside `bounds` (the control pressed) when given, in the act's unit; null when nothing of it is in `shown`. */
export function placeArea(point: PhysicalPoint, shown: AdRect, bounds?: AdRect): AdRect | null {
  const half = PLACE_SIDE / 2;
  const square = { x: point.x - half, y: point.y - half, width: PLACE_SIDE, height: PLACE_SIDE };
  const inPart = bounds ? intersect(square, bounds) : square;
  return inPart ? intersect(inPart, shown) : null;
}

/** `area` (the act's unit) in the pixels of a picture of `width` by `height` that shows `shown`: every pixel any of it falls in. */
export function pixelsOf(area: AdRect, picture: { width: number; height: number; area: AdRect }): AdRect {
  const sx = picture.width / picture.area.width;
  const sy = picture.height / picture.area.height;
  const x = Math.floor((area.x - picture.area.x) * sx);
  const y = Math.floor((area.y - picture.area.y) * sy);
  return { x, y, width: Math.max(1, Math.ceil((area.x + area.width - picture.area.x) * sx) - x), height: Math.max(1, Math.ceil((area.y + area.height - picture.area.y) * sy) - y) };
}

/** One control of the kept read: its role, its place, and a digest of its words (`wordsOf`), empty when it says none. */
type KeptPart = { role: string; bounds: AdRect; words: string };

/** What a read kept with a picture holds: its controls alone, and whether the read was whole. */
export type KeptRead = { complete: boolean; parts: readonly KeptPart[] };

const collapse = (text: string | undefined): string => (text ?? "").replace(/[\u200b\ufeff]/g, "").replace(/\s+/g, " ").trim();
const saysAny = (text: string): boolean => /[\p{L}\p{N}]/u.test(text);

/** A digest of the words a control is told by: its own name and value, or with neither, the words inside it; empty when it says none. */
function wordsOf(node: AdNode): string {
  const own = `${collapse(node.name)}\n${collapse(node.value)}`;
  const words = saysAny(own) ? own : saysAny(innerText(node)) ? `\n\n${collapse(innerText(node))}` : "";
  return words ? createHash("sha256").update(words).digest("base64") : "";
}

/** The read of the window kept with its picture: each control that stands in it, and nothing else of it, so a large window costs a list, not its tree. */
export function keptRead(snapshot: AdSnapshot): KeptRead {
  const parts = nodesWhere(snapshot.tree, (node) => node.bounds !== undefined && !hiddenByState(node.states) && takesPress(node)).map((node) => ({ role: node.role, bounds: { ...node.bounds! }, words: wordsOf(node) }));
  return { complete: snapshot.complete, parts };
}

/** What the kept read tells of the control a press goes to now: `same`, `changed`, or `unknown` when its words cannot tell (it says none, the read stopped short, or two controls there disagree). */
export type HeldByRead = "same" | "changed" | "unknown";

/** Whether `now`, the control a press at a place goes to, is the control that stood at its place, of its role, in `kept`. */
export function heldByRead(kept: KeptRead, now: AdNode): HeldByRead {
  const words = wordsOf(now);
  if (!words || !now.bounds) return "unknown";
  const there = kept.parts.filter((part) => part.role === now.role && near(part.bounds, now.bounds!));
  // None of its role at its place in a whole read: what stood there was something else, or stood elsewhere.
  if (there.length === 0) return kept.complete ? "changed" : "unknown";
  const alike = there.filter((part) => part.words === words).length;
  if (alike === there.length) return "same";
  return alike === 0 ? "changed" : "unknown";
}
