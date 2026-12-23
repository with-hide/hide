// What a screen step was asked about: the operator
// allows one exact action on one exact screen. `sceneOf` takes that screen's
// fingerprint from one read: the window, what the mouse is for and what is
// around it, and what else stands at the point. The act host takes it when
// it asks (`ActHost.askAbout`), and the screen step takes it again, the same
// way, right before the mouse acts (`../physical/step.ts`): any difference
// means the screen is not the one that was allowed, so nothing is done and
// the agent asks again. Nothing here looks for an element that moved.

import { createHash } from "node:crypto";
import { isDeepStrictEqual } from "node:util";
import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { hiddenByState } from "../roles";
import { holds, intersect } from "../rect";
import type { PhysicalPoint, PhysicalTarget } from "./contract";
import { alike, isNodeVisible, nodesWhere, PAGE_ROLES, pathTo, shownWhole } from "./find";
import { actOf, isOwnControl, namedFinal, takesPress } from "./press";
import { scrolls, scrollsOnly } from "./scroll";
import { isEditable, isSecure } from "./box";

export type SceneRead = { window: { pid: number; bounds?: AdRect }; snapshot: AdSnapshot };

/** One read's fingerprint of what a step is for, and where the mouse goes there. */
export type Scene = { target: PhysicalTarget; point: PhysicalPoint };

/**
 * Why a read gives no screen step: what it is for does not show (`moved`),
 * another of its name shows too (`ambiguous`), something stands over the
 * point (`covered`), or a click there does something hard to undo, which
 * the real mouse never does (`sends`).
 */
export type SceneRefusal = "moved" | "ambiguous" | "covered" | "sends";

/** The parts a fingerprint is compared by beside the window's own process and frame, for the log: which one changed, never what it held. */
export const SCENE_PARTS = ["parts", "around", "line", "beside", "complete"] as const;
export type ScenePart = (typeof SCENE_PARTS)[number];

/** Parts of a window drawn over the rest of it. */
const OVER_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "alert", "sheet", "popover", "menu"]);

/** A value by its digest alone, so nothing a window held is kept. */
export const digest = (value: unknown): string => createHash("sha256").update(JSON.stringify(value)).digest("hex");

const lasting = (states: readonly string[] | undefined): string[] => (states ?? []).filter((state) => state !== "focused").sort();

/**
 * All a read says of one node by itself, but its ref, which is new in every
 * read, and the keyboard focus, which Hide itself moves when it brings the
 * window forward for the step.
 */
const own = (node: AdNode): unknown[] => [
  node.role,
  node.subrole,
  node.name,
  ...(isSecure(node) ? [] : [node.value]),
  node.description,
  lasting(node.states),
  [...(node.available_actions ?? [])].sort(),
  node.bounds,
];
/**
 * `node` and all inside it that shows in `frame`, how much the read left out
 * included: what is hidden or beside the window is no part of the screen.
 * A hidden part that goes moves the places of those beside it, so what the
 * step is for is held by itself too (`PhysicalTarget.parts`).
 */
export function shownIn(frame: AdRect, node: AdNode): unknown[] {
  const inside = (node.children ?? []).flatMap((child) => shownIn(frame, child));
  if (hiddenByState(node.states) || (node.bounds && !intersect(node.bounds, frame))) return inside;
  return [[own(node), node.children_count, node.subtree_truncated, inside]];
}

/** Where `node` stands in `tree`, as the place of each child on the way down to it, or null when it is not in it. */
export function placeIn(tree: AdNode, node: AdNode): number[] | null {
  if (tree === node) return [];
  for (const [index, child] of (tree.children ?? []).entries()) {
    const rest = placeIn(child, node);
    if (rest) return [index, ...rest];
  }
  return null;
}

/** The nodes from `tree` down to `place`, both ends included, or null when nothing stands there. */
export function lineTo(tree: AdNode, place: readonly number[]): AdNode[] | null {
  const line = [tree];
  for (const index of place) {
    const next = line[line.length - 1]!.children?.[index];
    if (!next) return null;
    line.push(next);
  }
  return line;
}

/**
 * The middle of `shown` as a whole screen unit the mouse can go to, strictly
 * inside it: rounding never takes it onto or past an edge, and what shows
 * one unit or less is too little to point at.
 */
export function pointIn(shown: AdRect | null, unit: "point" | "pixel"): PhysicalPoint | null {
  if (!shown || !(shown.width > 1) || !(shown.height > 1)) return null;
  return { x: Math.round(shown.x + shown.width / 2), y: Math.round(shown.y + shown.height / 2), unit };
}

/** The part of `frame` that shows every one of `nodes` at once, or null when none does or where one stands is not known. */
function shownPart(frame: AdRect, nodes: readonly AdNode[]): AdRect | null {
  let shown: AdRect | null = frame;
  for (const node of nodes) shown = shown && node.bounds ? intersect(node.bounds, shown) : null;
  return shown;
}

/**
 * Where the mouse goes for `parts`, the last inside the first, whose ways
 * down from the window are `lines`: the middle of where they show at once in
 * the window, in every part that scrolls them, in what directly holds each,
 * and in everything between the two. Null when one of those hides them, or
 * stands at a place not known and so may (`shownPart`).
 */
function pointOf(frame: AdRect, lines: readonly (readonly AdNode[])[], unit: "point" | "pixel"): PhysicalPoint | null {
  return pointIn(shownOf(frame, lines), unit);
}

/** Where `parts` show at once, as `pointOf` tells it; null as it is. */
function shownOf(frame: AdRect, lines: readonly (readonly AdNode[])[]): AdRect | null {
  const line = new Set(lines.flat());
  if ([...line].some((node) => hiddenByState(node.states))) return null;
  const parts = lines.map((way) => way[way.length - 1]!);
  const holders = lines.map((way) => way[way.length - 2]);
  const last = lines[lines.length - 1];
  const between = last ? last.slice(last.indexOf(parts[0]!)) : [];
  const limits = [...line].filter((node) => scrolls(node) || holders.includes(node) || between.includes(node));
  // The window itself is told by its frame, whether or not its tree gives its place.
  const root = lines[0]?.[0];
  return shownPart(frame, [...limits, ...parts].filter((node) => node !== root || node.bounds));
}

/** Where the mouse, or a wheel sent in the background, goes for `nodes` of `tree`, as `pointOf` tells it; the window's own middle with none. */
export function pointFor(frame: AdRect, tree: AdNode, nodes: readonly AdNode[], unit: "point" | "pixel"): PhysicalPoint | null {
  const lines = nodes.map((node) => pathTo(tree, node));
  return lines.includes(null) ? null : pointOf(frame, lines as AdNode[][], unit);
}

/** Whether `node` may be what stands at `point`: its place holds it, or it is drawn over the window at a place the read does not know. */
const standsAt = (node: AdNode, point: PhysicalPoint): boolean => !hiddenByState(node.states) && (node.bounds ? holds(node.bounds, point) : OVER_ROLES.has(node.role));

/** What is drawn inside `node` at `point` and takes a press or words of its own, the outermost first; one whose place is not known may be there. */
export const drawnAt = (node: AdNode, point: PhysicalPoint): AdNode[] =>
  nodesWhere(node, (part) => part !== node && (takesPress(part) || isOwnControl(part) || isEditable(part)) && !hiddenByState(part.states) && (!part.bounds || holds(part.bounds, point)));

/** Places tried along the middle of what shows where its very middle holds something else. */
const SPOTS = [0.125, 0.875, 0.25, 0.75] as const;

/**
 * Where a click on `node` goes in `shown`: its middle, unless something that
 * takes a press of its own is drawn there (a delete button in a row) and
 * another place has none, or has only a part that may be the element's own
 * (`isOwnControl`). What it lands on there is judged too
 * (`ActHost.byPlace`). `refused` says whether a place cannot be clicked at all.
 */
function clickPoint(node: AdNode, shown: AdRect, middle: PhysicalPoint, refused: (point: PhysicalPoint) => boolean): PhysicalPoint {
  const cost = (point: PhysicalPoint): number => {
    const drawn = drawnAt(node, point);
    return drawn.some((part) => isOwnControl(part) || isEditable(part)) ? 2 : drawn.length > 0 ? 1 : 0;
  };
  let best = { point: middle, cost: cost(middle) };
  for (const along of SPOTS) {
    if (best.cost === 0) break;
    const point = { ...middle, x: Math.round(shown.x + shown.width * along) };
    if (!(point.x > shown.x && point.x < shown.x + shown.width)) continue;
    const at = cost(point);
    if (at < best.cost && !refused(point)) best = { point, cost: at };
  }
  return best.point;
}

/**
 * The fingerprint of the step at `places`: the element to click, or the pane
 * and the list in it the wheel is for (none: the whole window). Around a
 * click is all that shows of the page it is on, or of its window when it is
 * on none: the same button at the same place deletes another item once the
 * row beside it, or the one selected in another list, is another. A
 * browser's own bars are no part of its page (a tab's figures change all the
 * time). A wheel presses nothing: around it is what it scrolls. `confirmed`
 * is a click on a control that is hard to undo, which the operator said yes
 * to (`ActHost.confirmed`): the control itself is no reason to refuse it.
 * `pointed`: the place the agent named in a picture (`click --xy`), where
 * the mouse goes, the part there being what holds it.
 */
export function sceneOf(read: SceneRead, kind: "click" | "confirmed" | "scroll", places: readonly (readonly number[])[], unit: "point" | "pixel", pointed?: PhysicalPoint): Scene | SceneRefusal {
  const { tree } = read.snapshot;
  const frame = read.window.bounds;
  const lines = places.map((place) => lineTo(tree, place));
  if (!frame || lines.includes(null)) return "moved";
  const parts = lines.map((line) => line![line!.length - 1]!);
  // A click at the place the agent pointed at goes by that place, which tells it from any twin; the part need only show there.
  if (pointed) {
    const there = shownOf(frame, lines as AdNode[][]);
    if (kind !== "click" || !there || !holds(there, pointed)) return "moved";
  } else {
    if (parts.some((part) => alike(tree, part).filter((node) => shownWhole(node, frame)).length > 1)) return "ambiguous";
    if (parts.some((part) => !(kind !== "scroll" ? shownWhole(part, frame) : isNodeVisible(part, frame)))) return "moved";
  }
  const [first, list] = parts;
  if (first && list && !scrollsOnly(first, list)) return "moved";
  // Every part on the way down, the window first: what holds the target, never what stands over it.
  const line = [...new Set([tree, ...lines.flatMap((nodes) => nodes!)])];
  const shown = shownOf(frame, lines as AdNode[][]);
  const middle = pointed ?? pointIn(shown, unit);
  if (!shown || !middle) return "moved";

  const around = kind !== "scroll" ? (line.find((node) => PAGE_ROLES.has(node.role)) ?? tree) : (first ?? tree);
  const inAround = new Set(nodesWhere(around, () => true));
  const inside = new Set(first ? nodesWhere(first, () => true) : []);
  const standingAt = (point: PhysicalPoint): AdNode[] => nodesWhere(tree, (node) => standsAt(node, point));
  const refusedAt = (standing: readonly AdNode[]): SceneRefusal | null => {
    if (standing.some((node) => OVER_ROLES.has(node.role) && !line.includes(node))) return "covered";
    if (kind === "scroll") return null;
    // The press reaches what it is drawn in (`namedFinal`), and what is drawn at the point, in it or over it; one in it whose place is not known may be there.
    const reached = (node: AdNode): boolean => !line.includes(node) && takesPress(node) && actOf(node) !== null && !hiddenByState(node.states) && (standing.includes(node) || (inside.has(node) && !node.bounds));
    if ((kind === "click" && namedFinal(line)) || nodesWhere(tree, reached).length > 0) return "sends";
    // Another control at the same point, not inside the one asked about: which of the two a click reaches is not known.
    return standing.some((node) => takesPress(node) && !line.includes(node) && !inside.has(node)) ? "covered" : null;
  };
  if (refusedAt(standingAt(middle)) === "covered") return "covered";
  const point = kind !== "scroll" && !pointed ? clickPoint(first!, shown, middle, (place) => refusedAt(standingAt(place)) !== null) : middle;
  const refused = refusedAt(standingAt(point));
  if (refused) return refused;
  const beside = standingAt(point).filter((node) => !line.includes(node) && !inAround.has(node));
  return {
    point,
    target: {
      pid: read.window.pid,
      frame,
      // What a password box holds stays out of it, as out of every answer.
      parts: parts.map((part) => {
        const { role, name, value, description, states, available_actions, bounds } = part;
        return { role, name, ...(isSecure(part) ? {} : { value }), description, states: lasting(states), available_actions, bounds };
      }),
      at: places.map((place) => [...place]),
      around: digest(shownIn(frame, around)),
      line: digest(line.filter((node) => !inAround.has(node)).map(own)),
      beside: digest(beside.map(own)),
      complete: read.snapshot.complete,
    },
  };
}

/** The first part of the fingerprint but `held` (held to otherwise) that is not as it was asked about, or null when the screen is the one that was. */
export function changedPart(asked: PhysicalTarget, now: PhysicalTarget, held: readonly ScenePart[] = []): ScenePart | null {
  return SCENE_PARTS.find((part) => !held.includes(part) && !isDeepStrictEqual(asked[part], now[part])) ?? null;
}
