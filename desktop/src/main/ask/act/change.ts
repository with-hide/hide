// Whether a step took effect, told from the read before it and the one after.

import type { AdNode, AdRect } from "../agentDesktop";
import { normalizeFieldValue, readFieldText } from "./box";
import type { ActReadView } from "./contract";
import { findSameNode, isWhole, nodesWhere, pathTo } from "./find";

/** Containers an element's effect shows inside: a sheet, a dialog or a form it belongs to. */
export const REGION_ROLES = new Set(["dialog", "alertdialog", "sheet", "alert", "form", "popover", "menu"]);

/**
 * Where an act on `target` shows its effect: the sheet, dialog or form it is
 * in, else the nearest container that holds more than the element (single
 * child wrappers skipped), so a label beside a button is seen and a change
 * elsewhere in the window (a browser's tab strip, a new chat message, a
 * typing line) is not.
 */
export function effectScope(tree: AdNode, target: AdNode): AdNode {
  const path = pathTo(tree, target);
  if (!path || path.length < 2) return target;
  const ancestors = path.slice(0, -1).reverse();
  const region = ancestors.find((node) => REGION_ROLES.has(node.role));
  if (region) return region;
  return ancestors.find((node) => (node.children?.length ?? 0) > 1) ?? ancestors[ancestors.length - 1]!;
}

/** A node's states, sorted, the focus left out when it does not count. */
const statesOf = (node: AdNode, focus: boolean): string =>
  [...(node.states ?? [])].filter((state) => focus || state !== "focused").sort().join(",");

/** Every node of `root` with its role, name, value and states, in order: what "the content changed" compares. */
function contentOf(root: AdNode, focus: boolean): string {
  const out: string[] = [];
  const walk = (node: AdNode) => {
    out.push(`${node.role}|${(node.name ?? "").trim()}|${node.value ?? ""}|${statesOf(node, focus)}`);
    for (const child of node.children ?? []) walk(child);
  };
  walk(root);
  return out.join("\n");
}

/**
 * The window's own parts, its top-level children by role: a sheet, a popup
 * or a dialog opening or closing adds or takes one; a label changing on one
 * of them (a title, a count) is not one.
 */
function topLevel(tree: AdNode): string {
  return (tree.children ?? []).map((child) => child.role).join("\n");
}

const focusKey = (view: ActReadView): string => (view.focus ? `${view.focus.role}:${view.focus.name}:${view.focus.value}` : "");

/**
 * The one judge of whether a press or a key took effect, scoped to
 * what was acted on: the window's title or address, a sheet or popup opening
 * or closing, the focus, and, with an element, the element itself (gone, its
 * state, its value) and the content of the container it sits in
 * (`effectScope`). Nothing else in the window counts. The element is the
 * one that is it for sure in both reads (`findSameNode`), and its container
 * the part that holds it as many levels up in each; after a read that is not
 * whole (`isWhole`), only what it shows counts (`shownChange`).
 */
export function detectUiChange(
  before: { tree: AdNode; view: ActReadView },
  after: { tree: AdNode; view: ActReadView },
  beforeNode?: AdNode,
  options: { focus: boolean } = { focus: true },
): string | null {
  if (before.view.window.title !== after.view.window.title) return "window title changed";
  if (!isWhole({ complete: after.view.complete, tree: after.tree })) return beforeNode ? shownChange(before.tree, after.tree, beforeNode, options.focus) : null;
  if (before.view.window.url !== after.view.window.url) return "window url changed";
  if (topLevel(before.tree) !== topLevel(after.tree)) return "a sheet or popup opened or closed";
  if (options.focus && focusKey(before.view) !== focusKey(after.view)) return "focus changed";
  if (!beforeNode) return null;
  // An element not told for sure in the read before is not told in the one after either: no effect is claimed for it.
  if (findSameNode(before.tree, beforeNode) !== beforeNode) return null;
  const afterNode = findSameNode(after.tree, beforeNode);
  if (!afterNode) return "the element is no longer shown";
  const scope = effectScope(before.tree, beforeNode);
  const afterScope = sameAround(before.tree, scope, beforeNode, after.tree, afterNode);
  if (!afterScope) return "the element's container closed";
  if (statesOf(beforeNode, options.focus) !== statesOf(afterNode, options.focus)) return "element state changed";
  if (normalizeFieldValue(readFieldText(beforeNode)) !== normalizeFieldValue(readFieldText(afterNode))) return "element value changed";
  if (contentOf(scope, options.focus) !== contentOf(afterScope, options.focus)) return "content changed around the element";
  return null;
}

/** In the read after, what holds `afterNode` as `scope` held `beforeNode`: as many levels up, and of the same role, name and description; else undefined. */
function sameAround(beforeTree: AdNode, scope: AdNode, beforeNode: AdNode, afterTree: AdNode, afterNode: AdNode): AdNode | undefined {
  const was = pathTo(beforeTree, beforeNode)!;
  const now = pathTo(afterTree, afterNode)!;
  const up = was.length - 1 - was.indexOf(scope);
  const found = now[now.length - 1 - up];
  if (scope === beforeTree) return found === afterTree ? afterTree : undefined;
  return found && found.role === scope.role && (found.name ?? "").trim() === (scope.name ?? "").trim() && (found.description ?? "").trim() === (scope.description ?? "").trim() ? found : undefined;
}

/** Whether `now` could be `then` with part of what it says left out: the same role, and no word or state `then` did not have. */
const saysNoMore = (now: AdNode, then: AdNode, focus: boolean): boolean =>
  now.role === then.role &&
  (then.name ?? "").includes((now.name ?? "").trim()) &&
  (then.value ?? "").includes(now.value ?? "") &&
  (now.states ?? []).every((state) => (!focus && state === "focused") || (then.states ?? []).includes(state));

/**
 * What `detectUiChange` sees in a read after that left a part out: in the
 * element acted on, or else in its container, each found again for sure, a
 * node that says something none there said in the whole read before. What is
 * missing, moved up in order or cut short says nothing.
 */
function shownChange(before: AdNode, after: AdNode, beforeNode: AdNode, focus: boolean): string | null {
  const adds = (part: AdNode): boolean => {
    const now = part === before ? after : findSameNode(before, part) === part ? findSameNode(after, part) : undefined;
    const said = nodesWhere(part, () => true);
    return now !== undefined && nodesWhere(now, (node) => !said.some((then) => saysNoMore(node, then, focus))).length > 0;
  };
  if (adds(beforeNode)) return "element state changed";
  return adds(effectScope(before, beforeNode)) ? "content changed around the element" : null;
}

/**
 * Detects whether a scroll moved content inside `scope` (the container being
 * scrolled, as each of the two reads has it), never elsewhere in the window:
 * a browser's tab strip or a chat's typing line changes on its own and is not
 * a scroll. Moved means a labelled item present in both reads shifted by more
 * than 2 units, or went on or off screen.
 */
export function detectScrollChange(beforeScope: AdNode, afterScope: AdNode): string | null {
  const items = (root: AdNode): Map<string, { bounds: AdRect; offscreen: boolean }> => {
    const out = new Map<string, { bounds: AdRect; offscreen: boolean }>();
    const walk = (node: AdNode) => {
      const label = (node.name ?? node.value ?? "").trim();
      const key = `${node.role}|${label}`;
      if (node !== root && node.bounds && label && !out.has(key)) {
        out.set(key, { bounds: node.bounds, offscreen: (node.states ?? []).includes("offscreen") });
      }
      for (const child of node.children ?? []) walk(child);
    };
    walk(root);
    return out;
  };
  const before = items(beforeScope);
  const after = items(afterScope);
  let moved = 0;
  for (const [key, a] of before) {
    const b = after.get(key);
    if (!b) continue;
    if (Math.abs(a.bounds.y - b.bounds.y) > 2 || Math.abs(a.bounds.x - b.bounds.x) > 2 || a.offscreen !== b.offscreen) moved += 1;
  }
  return moved > 0 ? `content shifted (${moved} items moved)` : null;
}
