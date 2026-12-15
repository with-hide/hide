// What a scroll moves: the list an element sits in, the part that scrolls it
// and its bar, never another list.

import type { AdNode, AdRect } from "../agentDesktop";
import { intersect } from "../rect";
import type { ActDirection } from "./contract";
import { PAGE_ROLES, pathTo } from "./find";

/** Containers of rows, which a scroll in a page means before any other scrolling part. */
export const LIST_ROLES: ReadonlySet<string> = new Set(["list", "table", "grid", "outline", "feed", "scrollarea"]);

const SCROLL_CONTAINER_ROLES = new Set(["scrollarea", "list", "table", "grid", "outline", "feed", "webarea", "document"]);

/** Whether `node` is a part that scrolls on its own, whether or not a ref lets it be scrolled. */
export const scrolls = (node: AdNode): boolean => (node.available_actions ?? []).includes("Scroll") || SCROLL_CONTAINER_ROLES.has(node.role);

const isScrollContainer = (node: AdNode): boolean => Boolean(node.ref_id) && scrolls(node);

/**
 * Whether `pane` scrolls `list` and nothing else: `list` is it or inside it,
 * and no other part that scrolls is inside `pane` beside `list` (what is inside `list` is its own).
 */
export function scrollsOnly(pane: AdNode, list: AdNode): boolean {
  if (pane !== list && pathTo(pane, list) === null) return false;
  const another = (node: AdNode): boolean => node !== list && ((scrolls(node) && pathTo(node, list) === null) || (node.children ?? []).some(another));
  return !(pane.children ?? []).some(another);
}

/** The list an element sits in, and the part to scroll for it: the list itself, or the pane that scrolls that list alone. */
export type ListAround = { list: AdNode; moved: AdNode };

/**
 * The nearest list around `target` that scrolls, the closest to it; none
 * when the first one met is the page itself (a web area or a document):
 * the page is no list, and what is beside the element in it is never
 * scrolled in its place. For a list no ref names, the pane around it is the
 * one to scroll when it scrolls that list alone; both are told, since the
 * pane stands for that list and no other that takes its place.
 */
export function listAround(tree: AdNode, target: AdNode): ListAround | null {
  const around = (pathTo(tree, target) ?? []).slice(0, -1).reverse().filter(scrolls);
  const list = around[0];
  if (!list || PAGE_ROLES.has(list.role)) return null;
  const pane = list.ref_id ? list : around.slice(1).find((node) => node.ref_id);
  return { list, moved: pane && !PAGE_ROLES.has(pane.role) && (pane === list || scrollsOnly(pane, list)) ? pane : list };
}

/**
 * Picks the container a directional `agent-desktop scroll` moves: the largest
 * that offers scrolling, looked for first inside the page a browser shows
 * (its largest web area), so the browser's own tab strip is never chosen
 * over the page.
 */
export function findScrollContainer(tree: AdNode): AdNode | null {
  const largest = (root: AdNode, accept: (node: AdNode) => boolean): AdNode | null => {
    let best: AdNode | null = null;
    let bestArea = -1;
    const walk = (node: AdNode) => {
      if (accept(node)) {
        const size = node.bounds ? node.bounds.width * node.bounds.height : 0;
        const bonus = (node.available_actions ?? []).includes("Scroll") ? 10_000_000 : 0;
        if (size + bonus > bestArea) {
          bestArea = size + bonus;
          best = node;
        }
      }
      for (const child of node.children ?? []) walk(child);
    };
    walk(root);
    return best;
  };
  // A browser's page is a web area (macOS) or a document (Windows, inside the renderer's own scrolling pane); inside it a list is what a scroll means.
  const page = largest(tree, (node) => node.role === "webarea" || node.role === "document");
  return (page
    ? largest(page, (node) => node !== page && Boolean(node.ref_id) && LIST_ROLES.has(node.role)) ?? largest(page, (node) => node !== page && isScrollContainer(node)) ?? (page.ref_id ? page : null)
    : null)
    ?? largest(tree, isScrollContainer)
    ?? (tree.ref_id ? tree : null);
}

/**
 * Finds the scroll bar on the requested axis (`up`/`down` -> vertical,
 * `left`/`right` -> horizontal) that belongs to `scope`, the container being
 * scrolled, never another list's: inside it, but not inside a list nested in
 * it, or beside it under its parent (a scroll area's bar is its sibling on
 * some systems) when `scope` is the only part of that parent that scrolls
 * and the bar runs along it.
 */
export function findScrollbar(tree: AdNode, scope: AdNode, direction: ActDirection): AdNode | null {
  const own = scrollbarIn(scope, direction);
  if (own) return own;
  const path = pathTo(tree, scope);
  const parent = path && path.length >= 2 ? path[path.length - 2]! : null;
  if (!parent || !scrollsOnly(parent, scope)) return null;
  const beside = (parent.children ?? []).filter((child) => child.role === "scrollbar" && runsAlong(child.bounds, scope.bounds, direction));
  return beside.length > 0 ? scrollbarIn({ role: "group", children: beside }, direction) : null;
}

/** Whether a bar stands along the edge of `list` on its axis: most of its length beside the list, and touching it within its own thickness. */
function runsAlong(bar: AdRect | undefined, list: AdRect | undefined, direction: ActDirection): boolean {
  if (!bar || !list) return false;
  const vertical = direction === "up" || direction === "down";
  const reach = vertical ? { ...list, x: list.x - bar.width, width: list.width + 2 * bar.width } : { ...list, y: list.y - bar.height, height: list.height + 2 * bar.height };
  const shared = intersect(bar, reach);
  return shared !== null && (vertical ? shared.height >= 0.5 * bar.height : shared.width >= 0.5 * bar.width);
}

function scrollbarIn(tree: AdNode, direction: ActDirection): AdNode | null {
  const vertical = direction === "up" || direction === "down";
  let best: AdNode | null = null;
  let bestLength = -1;
  const walk = (node: AdNode) => {
    // A list nested inside has bars of its own, which scroll it and not this one.
    if (node !== tree && node.role !== "scrollbar" && scrolls(node)) return;
    if (node.role === "scrollbar" && node.ref_id) {
      const b = node.bounds;
      const orientationMatches = !b || (vertical ? b.height >= b.width : b.width >= b.height);
      const length = b ? (vertical ? b.height : b.width) : 1;
      if (orientationMatches && length > bestLength) {
        bestLength = length;
        best = node;
      }
    }
    for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return best;
}

/**
 * Computes the next scrollbar value for one step in `direction`.
 * macOS AXScrollBar uses `0..1`; Windows UIA RangeValue often uses `0..100`.
 */
export function nextScrollbarValue(currentRaw: string | undefined, direction: ActDirection, amount: number): string | null {
  const current = currentRaw !== undefined && currentRaw !== "" ? Number(currentRaw) : Number.NaN;
  const base = Number.isFinite(current) ? current : 0.5;
  const isPercent = base > 1;
  const max = isPercent ? 100 : 1;
  const stepUnit = isPercent ? 15 : 0.15;
  const delta = stepUnit * Math.max(1, Math.min(amount, 10)) / 3;
  const forward = direction === "down" || direction === "right";
  const next = Math.max(0, Math.min(max, forward ? base + delta : base - delta));
  if (Math.abs(next - base) < 0.001) return null;
  return isPercent ? String(Math.round(next)) : next.toFixed(3);
}

/** Computes a scroll direction that would bring `target` into `windowBounds`. */
export function directionToward(target: AdRect | undefined, windowBounds: AdRect): ActDirection {
  if (!target) return "down";
  if (target.y < windowBounds.y) return "up";
  if (target.y + target.height > windowBounds.y + windowBounds.height) return "down";
  if (target.x < windowBounds.x) return "left";
  if (target.x + target.width > windowBounds.x + windowBounds.width) return "right";
  return "down";
}
