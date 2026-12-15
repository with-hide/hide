// The rules of a pick, apart from any window or screen (D2, mission-156 round 2):
// which windows a press offers, which window or element sits under the
// pointer, what a drag makes and whose window it is, and which windows stood
// in front of a picked one. Every rectangle is in agent-desktop's unit (points on macOS,
// physical pixels on Windows); the window list is front to back, as
// agent-desktop reads it.

import { ASK_LIMITS } from "../../../../web/src/hostAsk";
import type { AdNode, AdRect, AdWindow } from "./agentDesktop";
import { area, contains, holds, intersect } from "./rect";
import { CONTROL_ROLES, foldRole, nodeRole, repeatsInnerText, shownAtPress } from "./roles";

export type Point = { x: number; y: number };
export type PickWindow = AdWindow & { bounds: AdRect };

/** What a pick has picked: a window, a region of the screen over a window, or one element in a window. */
export type PickTargetState =
  | { kind: "window"; window: PickWindow }
  | { kind: "region"; window: PickWindow; region: AdRect; /** Where the drag began, which names its window. */ from: Point }
  | { kind: "element"; window: PickWindow; element: PickElement };

/** The target's own rectangle on the screen, an element's as far as it shows. */
export function targetRect(target: PickTargetState): AdRect {
  return target.kind === "region" ? target.region : target.kind === "element" ? target.element.hitBounds : target.window.bounds;
}

/**
 * What stands for a region's window when it lies over none, and until the press's window list says which one it is: no
 * app, no id, nothing an agent could act on.
 */
export const NO_WINDOW: PickWindow = { id: "", title: "", app_name: "", pid: 0, is_focused: false, bounds: { x: 0, y: 0, width: 0, height: 0 } };

/** Below this a window is a sliver (a status item, a hidden helper), not something a person picks. */
const MIN_SIDE = 40;


/** How much of an element's text its preview collects for the small window's chip, which cuts it shorter (`web/src/ask/ask.ts`). */
const PREVIEW_CHARS = 48;
/**
 * Elements a window offers a hover at most: the overlay tests the pointer against each on every move, and the
 * list goes to every display's overlay on each redraw. The smallest are kept, as the hover prefers them; the long
 * Aside page of I1 had 507, so the cap is met only by a page far longer, and a cut is logged (`ask.elements_cut`).
 */
export const MAX_PICK_ELEMENTS = 2000;
/**
 * An unnamed group covering at least this share of its window is the page's layout wrapper, not an element, even
 * when it has an action (a web page's wrappers often take a click): its blank space then picks the window. Measured on
 * the recheck's Aside test page, where such wrappers covered 70 % of the window and more.
 */
const WRAPPER_SHARE = 0.7;
/** Minimum side (in native units) for an unnamed image (e.g. a chat photo) to stand as a pickable element. */
const MIN_UNNAMED_IMAGE_SIDE = 24;

/** Pure structural/chrome roles that are never picked as sub-elements. */
const SKIP_ROLES = new Set([
  "window",
  "application",
  "scrollarea",
  "scrollbar",
  "splitter",
  "separator",
  "handle",
  "matte",
  "webarea",
  "document",
  "page",
  "browser",
  "layoutitem",
  "unknown",
  "pane",
  "helptag",
  "tooltip",
  "ruler",
  "rulermarker",
  "drawer",
  "popover",
  "sheet",
]);

/** Semantic web and desktop blocks meaningful even without explicit actions (I5). */
const SEMANTIC_ROLES = new Set([
  "heading",
  "paragraph",
  "table",
  "grid",
  "list",
  "outline",
  "listbox",
  "listitem",
  "treeitem",
  "cell",
  "row",
  "navigation",
  "banner",
  "main",
  "contentinfo",
  "complementary",
  "form",
  "search",
  "region",
  "article",
  "dialog",
  "alertdialog",
  "alert",
  "toolbar",
  "tablist",
  "tabpanel",
  "menu",
  "status",
]);

/**
 * Atomic controls and text blocks whose plain inner `statictext` (and unnamed
 * decorative images/groups) belong to the parent unit so hovering a button,
 * link, heading or paragraph outlines the unit itself rather than an inner text leaf.
 */
const TEXT_ABSORBING_ROLES = new Set([
  "button",
  "menubutton",
  "disclosure",
  "link",
  "heading",
  "paragraph",
  "tab",
  "menuitem",
  "checkbox",
  "switch",
  "radiobutton",
  "combobox",
  "slider",
  "textfield",
  "textarea",
  "edit",
  "searchfield",
  "option",
  "cell",
]);

/** Roles whose hover tag displays `<role> · <short name>` when a name is present. */
const NAMED_TAG_ROLES = new Set([
  "button",
  "link",
  "heading",
  "tab",
  "menuitem",
  "checkbox",
  "radio",
  "field",
  "combobox",
  "slider",
  "image",
  "navigation",
  "article",
  "toolbar",
  "dialog",
  "landmark",
  "banner",
  "main",
  "contentinfo",
  "complementary",
  "form",
  "search",
  "region",
  "group",
]);

/**
 * One hit-testable UI or web element extracted from a window's press-time
 * accessibility tree (I2, I5). Sorted smallest area first, deepest on ties.
 */
export type PickElement = {
  /** Stable tree path within the snapshot (`"0.2.1"`), resolving back to the exact `AdNode`. */
  id: string;
  /** Normalized semantic role (`button`, `link`, `heading`, `paragraph`, `text`, `image`, `table`, `list`, ...). */
  role: string;
  /** Actionable ref when the element itself holds one. */
  ref?: string;
  /** Short clean label for the element (empty for unnamed text/paragraphs). */
  name: string;
  /** Short reading-order text snippet for the small window chip. */
  snippet: string;
  /** True when the hover tag should show `<role> · <name>` instead of `<role> · 누르면 이것만`. */
  named: boolean;
  /** True element bounds on screen in native unit (`point` on macOS, `pixel` on Windows). */
  bounds: AdRect;
  /** Element bounds clamped to the window's visible area, used for hit-testing and drawing. */
  hitBounds: AdRect;
  /** Tree depth under the window root. */
  depth: number;
  /** Area of `hitBounds` in native unit², smallest wins hit-test. */
  area: number;
  /** True when wholly inside the window and a display, and not occluded by any window in front. */
  fullyVisible: boolean;
};

const clean = (text: string | undefined): string => (text ?? "").replace(/[\u200b\ufeff]/g, "").replace(/\s+/g, " ").trim();

const clip = (text: string, max: number): string => (text.length <= max ? text : `${text.slice(0, max - 1)}…`);


/**
 * The windows a person can pick: on the screen, not minimized, of a size, and
 * none of Hide's own (`ownPid`, the app's process, which owns every window it
 * shows: the main window, the overlay, the small window), so a pick is always
 * of something else on the screen.
 */
export function pickable(windows: readonly AdWindow[], ownPid: number): PickWindow[] {
  return windows.filter((window): window is PickWindow => {
    const b = window.bounds;
    return b !== undefined && b.width >= MIN_SIDE && b.height >= MIN_SIDE && window.minimized !== true && window.visible !== false && window.pid !== ownPid;
  });
}

/** The frontmost window under a point. */
export function windowAt(windows: readonly PickWindow[], point: Point): PickWindow | null {
  return windows.find((window) => holds(window.bounds, point)) ?? null;
}

/** A region's window: the one the drag started on, else the frontmost it reaches into, else none (a drag over the bare desktop). */
export function regionWindow(windows: readonly PickWindow[], start: Point, region: AdRect): PickWindow {
  return windowAt(windows, start) ?? windows.find((window) => intersect(window.bounds, region) !== null) ?? NO_WINDOW;
}

/** The windows in front of `id` at the press, whose area hid part of it. */
export function inFrontOf(windows: readonly PickWindow[], id: string): AdRect[] {
  const at = windows.findIndex((window) => window.id === id);
  return at < 0 ? [] : windows.slice(0, at).map((window) => window.bounds);
}

/**
 * The rectangle a drag from `from` to `to` makes. Whether the pointer moved
 * far enough to be a drag is the overlay page's call (`static/pick.js`,
 * `DRAG_THRESHOLD`, in the DIPs it sees), so it is decided once.
 */
export function dragRegion(from: Point, to: Point): AdRect {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.max(Math.abs(to.x - from.x), 1), height: Math.max(Math.abs(to.y - from.y), 1) };
}

/** Resolves a tree path (`"0.2.1"`) produced by `extractPickElements` back to its `AdNode`. */
export function findNodeByPath(tree: AdNode, id: string): AdNode | null {
  if (id === "") return tree;
  let current: AdNode | undefined = tree;
  for (const part of id.split(".")) {
    const index = Number(part);
    if (!Number.isInteger(index) || index < 0) return null;
    current = current?.children?.[index];
    if (!current) return null;
  }
  return current ?? null;
}

/** Collects a short reading-order text preview from a node and its descendants. */
function previewText(node: AdNode, limit = PREVIEW_CHARS): string {
  const parts: string[] = [];
  let len = 0;
  const push = (text: string) => {
    if (!text || len >= limit) return;
    if (parts.some((existing) => existing === text || existing.includes(text))) return;
    parts.push(text);
    len += text.length + 1;
  };
  const walk = (n: AdNode) => {
    if (len >= limit) return;
    const isText = n.role === "statictext" || n.role === "text";
    const own = isText ? clean(n.value) || clean(n.name) : clean(n.name) || clean(n.description) || clean(n.value);
    const kids = n.children ?? [];
    if (kids.length === 0 || isText || CONTROL_ROLES.has(n.role)) {
      push(own);
      if (kids.length === 0) return;
    }
    const before = parts.length;
    for (const child of kids) {
      walk(child);
      if (len >= limit) return;
    }
    if (parts.length === before && own) push(own);
  };
  walk(node);
  return parts.join(" ");
}

/** True when a `listitem`/`treeitem` holds only plain text (no sub-controls or nested semantic blocks). */
function isSimpleTextItem(node: AdNode): boolean {
  let hasText = false;
  const check = (n: AdNode): boolean => {
    for (const child of n.children ?? []) {
      const r = child.role;
      if (CONTROL_ROLES.has(r) || r === "heading" || r === "paragraph" || r === "table" || r === "list") return false;
      if (r === "image" && (clean(child.name) || clean(child.description))) return false;
      if (r === "statictext" || r === "text") {
        if (clean(child.value) || clean(child.name)) hasText = true;
      } else if (!check(child)) {
        return false;
      }
    }
    return true;
  };
  return check(node) && (hasText || Boolean(clean(node.name)));
}

/**
 * Extracts all visible, meaningful hit-testable elements from a window's
 * press-time snapshot (I2, I5). Pure layout containers with no text, role or
 * action are skipped; results are sorted smallest visible area first, deepest
 * tree depth on ties.
 */
export function extractPickElements(
  tree: AdNode,
  windowBounds: AdRect,
  displays: readonly AdRect[],
  inFront: readonly AdRect[],
): PickElement[] {
  const windowArea = area(windowBounds);
  if (windowArea <= 0) return [];
  const out: PickElement[] = [];

  const visit = (node: AdNode, path: string, depth: number, absorbed: boolean) => {
    const rawRole = nodeRole(node);
    const states = node.states ?? [];
    const kids = node.children ?? [];
    const b = node.bounds;

    const isControl = CONTROL_ROLES.has(rawRole);
    const isText = rawRole === "statictext" || rawRole === "text";
    const isImage = rawRole === "image";
    const isGroup = rawRole === "group";
    const isSemantic = SEMANTIC_ROLES.has(rawRole);
    const hasActions = (node.available_actions?.length ?? 0) > 0;
    const ownText = isText ? clean(node.value) || clean(node.name) : clean(node.name) || clean(node.description);
    const role = foldRole(rawRole);

    let included = false;
    const hitBounds = depth > 0 && !SKIP_ROLES.has(rawRole) && b ? intersect(b, windowBounds) : null;
    // Whether it showed is decided as the bundle decides it for its pieces (`roles.ts`).
    if (b && hitBounds && hitBounds.width > 1 && hitBounds.height > 1 && shownAtPress(b, states, windowBounds, displays, inFront)) {
      // Every semantic block counts whatever its size, a table or a main area as large as its window included;
      // only layout (a group with no action and no words of its own, or with no words and as large as the page) is passed through.
      let meaningful: boolean;
      if (isControl) {
        meaningful = true;
      } else if (isText) {
        meaningful = !absorbed && ownText.length > 0;
      } else if (isImage) {
        meaningful = ownText.length > 0 || hasActions || (!absorbed && hitBounds.width >= MIN_UNNAMED_IMAGE_SIDE && hitBounds.height >= MIN_UNNAMED_IMAGE_SIDE);
      } else if (isSemantic) {
        meaningful = ownText.length > 0 || hasActions || kids.length > 0;
      } else if (isGroup) {
        const pageWrapper = ownText.length === 0 && area(hitBounds) >= windowArea * WRAPPER_SHARE;
        meaningful = !absorbed && !pageWrapper && (hasActions || (ownText.length > 0 && !repeatsInnerText(node, ownText)));
      } else {
        // Other non-skipped roles: meaningful only when carrying text or an action.
        meaningful = !absorbed && (hasActions || ownText.length > 0);
      }
      if (meaningful) {
        const fullyVisible = contains(windowBounds, b) && displays.some((d) => contains(d, b)) && !inFront.some((front) => intersect(front, b) !== null);
        const snippet = previewText(node) || ownText;
        const labelSource = isText || rawRole === "paragraph" ? "" : ownText || (rawRole === "heading" ? snippet : "");
        const name = clip(labelSource, ASK_LIMITS.nameChars);
        const named = name.length > 0 && NAMED_TAG_ROLES.has(role);
        out.push({ id: path, role, ...(node.ref_id ? { ref: node.ref_id } : {}), name, snippet, named, bounds: b, hitBounds, depth, area: area(hitBounds), fullyVisible });
        included = true;
      }
    }

    const absorbBelow =
      absorbed ||
      (included && TEXT_ABSORBING_ROLES.has(rawRole)) ||
      (included && (rawRole === "listitem" || rawRole === "treeitem") && isSimpleTextItem(node));

    for (let index = 0; index < kids.length; index += 1) {
      const childPath = path === "" ? String(index) : `${path}.${index}`;
      visit(kids[index]!, childPath, depth + 1, absorbBelow);
    }
  };

  visit(tree, "", 0, false);
  out.sort((a, b) => a.area - b.area || b.depth - a.depth);
  return out;
}

/**
 * Hit-tests a point (in native units) against a window's extracted elements (I2):
 * returns the smallest visible element containing `point`, ties to the deepest.
 */
export function elementAt(elements: readonly PickElement[], point: Point): PickElement | null {
  let best: PickElement | null = null;
  for (const element of elements) {
    if (!holds(element.hitBounds, point)) continue;
    if (!best || element.area < best.area || (element.area === best.area && element.depth > best.depth)) {
      best = element;
    }
  }
  return best;
}
