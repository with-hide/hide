// Where the guide's card stands: beside what its step points at and never over
// it. A pure function of boxes, so every step is placed by the one rule, on
// every window size, and a chapter names no side of its own.

export type Point = { x: number; y: number };
export type Size = { w: number; h: number };
export type Box = Point & Size;

/** The room between the card and what it stands beside. */
const GAP = 20;
/** The room kept to the window's edge; the top keeps the practice bar's row free as well. */
const EDGE = 16;
const TOP = 40;

const covers = (at: Point, card: Size, box: Box) => at.x < box.x + box.w && at.x + card.w > box.x && at.y < box.y + box.h && at.y + card.h > box.y;

/**
 * The top left corner for a card of size `card`: right, left, below or above
 * `target`, the first with room that covers neither it nor a layer in `avoid`
 * (an open palette or menu), or else beside that layer. A target that fills the
 * window leaves no room beside it, so the card stands in one of its corners,
 * the lower right first, where a terminal and a list hold the fewest words.
 * With nothing to point at it stands low in the middle.
 */
export function placeCard(card: Size, target: Box | null, avoid: readonly Box[], view: Size): Point {
  const right = view.w - card.w - EDGE;
  const bottom = view.h - card.h - EDGE;
  const x = (at: number) => Math.max(EDGE, Math.min(right, at));
  const y = (at: number) => Math.max(TOP, Math.min(bottom, at));
  /** The four places beside `box` that the window has room for, each slid along its side to stay inside the window. */
  const beside = (box: Box): Point[] => {
    const middle = { x: x(box.x + box.w / 2 - card.w / 2), y: y(box.y + box.h / 2 - card.h / 2) };
    return [
      { x: box.x + box.w + GAP, y: middle.y },
      { x: box.x - card.w - GAP, y: middle.y },
      { x: middle.x, y: box.y + box.h + GAP },
      { x: middle.x, y: box.y - card.h - GAP },
    ].filter((at) => at.x >= EDGE && at.x <= right && at.y >= TOP && at.y <= bottom);
  };
  const clear = (places: Point[], boxes: readonly Box[]) => places.find((at) => !boxes.some((box) => covers(at, card, box)));

  if (!target && !avoid.length) return { x: x(view.w / 2 - card.w / 2), y: y(view.h * 0.68) };
  const boxes = target ? [target, ...avoid] : avoid;
  const free = clear(boxes.flatMap(beside), boxes);
  if (free) return free;

  const inside = target ?? { x: 0, y: 0, ...view };
  const near = { x: x(inside.x + GAP), y: y(inside.y + GAP) };
  const far = { x: x(inside.x + inside.w - card.w - GAP), y: y(inside.y + inside.h - card.h - GAP) };
  const corners = [far, { x: far.x, y: near.y }, { x: near.x, y: far.y }, near];
  return clear([...corners, ...avoid.flatMap(beside)], avoid) ?? far;
}
