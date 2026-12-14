// The rectangle rules Ask with a hotkey uses in more than one place (the
// bundle, the picture, the pick), written once. A rectangle is `{x, y, width,
// height}` in whatever unit its caller holds.

export type Rect = { x: number; y: number; width: number; height: number };

export const area = (r: Rect): number => Math.max(0, r.width) * Math.max(0, r.height);

/** The part two rectangles share, or null when they only touch or are apart. */
export function intersect(a: Rect, b: Rect): Rect | null {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const right = Math.min(a.x + a.width, b.x + b.width);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null;
}

/** Whether `inner` lies wholly inside `outer`. */
export const contains = (outer: Rect, inner: Rect): boolean => inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height;

/** Whether a point lies inside, its right and bottom edges excluded. */
export const holds = (r: Rect, point: { x: number; y: number }): boolean => point.x >= r.x && point.y >= r.y && point.x < r.x + r.width && point.y < r.y + r.height;
