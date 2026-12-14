// Pure helpers for `ActHost`: target window resolution, bounded `ActReadView`
// construction, element lookup, scrollbar value math, physical-point
// derivation, and before/after re-read change detection. Kept pure so every
// rule is pinned by fast unit tests on every OS.

import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { buildBundle } from "../bundle";
import type { PickWindow } from "../pick";
import {
  ACT_READ_LIMITS,
  type ActDirection,
  type ActReadElement,
  type ActReadView,
  type ActTargetSelector,
  type PhysicalPoint,
} from "./contract";

export type PickedTarget = {
  app: string;
  pid: number;
  windowId: string;
  title: string;
};

/**
 * Common localized macOS/Windows system app aliases so a Korean request
 * ("캘린더에 추가해줘") resolves on an English-locale OS and vice versa.
 */
const APP_ALIASES: readonly (readonly string[])[] = [
  ["calendar", "캘린더"],
  ["notes", "메모"],
  ["reminders", "미리 알림"],
  ["messages", "메시지"],
  ["mail", "메일"],
  ["kakaotalk", "카카오톡"],
  ["slack", "슬랙"],
  ["safari", "사파리"],
  ["finder", "파인더"],
  ["notepad", "메모장"],
  ["calculator", "계산기"],
];

function canonicalAliases(name: string): Set<string> {
  const lowered = name.trim().toLowerCase();
  const out = new Set<string>([lowered]);
  for (const group of APP_ALIASES) {
    if (group.includes(lowered)) {
      for (const alias of group) out.add(alias);
    }
  }
  return out;
}

/**
 * Resolves the window to act on from stacked, pickable windows (front to back).
 * Explicit `windowId` wins, then `app` (exact case-insensitive / localized
 * alias, then substring fallback), then the picked target (by windowId, then
 * same pid, then same app name).
 */
export function resolveTargetWindow(
  windows: readonly PickWindow[],
  selector: ActTargetSelector | undefined,
  picked: PickedTarget | null,
): { window: PickWindow } | { code: "no_target" | "app_not_found" | "window_not_found" } {
  if (selector?.windowId) {
    const exact = windows.find((win) => win.id === selector.windowId);
    return exact ? { window: exact } : { code: "window_not_found" };
  }
  if (selector?.app) {
    const aliases = canonicalAliases(selector.app);
    const exact = windows.find((win) => aliases.has(win.app_name.trim().toLowerCase()));
    if (exact) return { window: exact };
    const needle = selector.app.trim().toLowerCase();
    const partial = windows.find((win) => win.app_name.trim().toLowerCase().includes(needle));
    return partial ? { window: partial } : { code: "app_not_found" };
  }
  if (!picked) return { code: "no_target" };
  const byId = windows.find((win) => win.id === picked.windowId);
  if (byId) return { window: byId };
  const byPid = windows.find((win) => win.pid === picked.pid);
  if (byPid) return { window: byPid };
  const pickedAliases = canonicalAliases(picked.app);
  const byApp = windows.find((win) => pickedAliases.has(win.app_name.trim().toLowerCase()));
  return byApp ? { window: byApp } : { code: "window_not_found" };
}

/** Collects every node with a `ref_id` into a lookup map. */
export function indexNodes(tree: AdNode): Map<string, AdNode> {
  const map = new Map<string, AdNode>();
  const walk = (node: AdNode) => {
    if (node.ref_id) map.set(node.ref_id, node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return map;
}

/** Builds a bounded `ActReadView` from a window + snapshot using the same caps as `AskBundle`. */
export function buildReadView(input: {
  readId: string;
  readAt: number;
  unit: "point" | "pixel";
  window: PickWindow;
  snapshot: AdSnapshot;
  displays: readonly AdRect[];
}): ActReadView {
  const bundle = buildBundle({
    kind: "window",
    unit: input.unit,
    capturedAt: input.readAt,
    readAt: input.readAt,
    window: input.window,
    frame: "visible",
    snapshot: input.snapshot,
    displays: input.displays.length > 0 ? input.displays : [input.window.bounds],
    inFront: [],
    image: null,
    imageState: "failed",
    textState: "read",
  });
  return {
    readId: input.readId,
    readAt: input.readAt,
    unit: input.unit,
    app: bundle.app,
    window: { id: bundle.window.id, title: bundle.window.title, url: bundle.window.url },
    focus: bundle.focus,
    pieces: bundle.pieces.map((piece) => ({
      role: piece.role,
      text: piece.text,
      depth: piece.depth,
      ...(piece.ref === undefined ? {} : { ref: piece.ref }),
      ...(piece.value === undefined ? {} : { value: piece.value }),
      ...(piece.states === undefined ? {} : { states: piece.states }),
      visible: piece.visible,
    })),
    elements: bundle.elements.map((element) => ({
      ref: element.ref,
      role: element.role,
      name: element.name,
      ...(element.value === undefined ? {} : { value: element.value }),
      ...(element.states === undefined ? {} : { states: element.states }),
      actions: element.actions,
      visible: element.visible,
    })),
    complete: bundle.completeness.complete,
    dropped: bundle.completeness.dropped,
  };
}

/** Center point of a rectangle in screen coordinates. */
export function centerOf(rect: AdRect, unit: "point" | "pixel"): PhysicalPoint {
  return {
    x: Math.round(rect.x + rect.width / 2),
    y: Math.round(rect.y + rect.height / 2),
    unit,
  };
}

/** Human-readable short label for an element (used in `needs_physical` for the permission mini). */
export function elementLabel(node: AdNode | undefined, fallback: string): string {
  const raw = (node?.name || node?.description || node?.role || fallback).replace(/[\u200b\ufeff\s]+/g, " ").trim();
  return raw.slice(0, ACT_READ_LIMITS.nameChars) || fallback;
}

/**
 * Reads an editable node's effective text: its own `value`, or (for rich
 * editors such as Slack/Chromium contenteditable) concatenated descendant
 * static text when `value` is absent or empty.
 */
export function readFieldText(node: AdNode | undefined): string {
  if (!node) return "";
  if (typeof node.value === "string" && node.value.length > 0) return node.value;
  const parts: string[] = [];
  const walk = (current: AdNode) => {
    for (const child of current.children ?? []) {
      if (child.role === "statictext" || child.role === "text") {
        const piece = child.value ?? child.name ?? "";
        if (piece) parts.push(piece);
      } else {
        walk(child);
      }
    }
  };
  walk(node);
  return parts.length > 0 ? parts.join("") : (node.value ?? "");
}

/**
 * Normalizes text for field value verification: removes zero-width characters
 * and treats a bare trailing newline in rich text composers (report-round3-actions:
 * Slack's empty box is `"\n"`) as empty when comparing against `""`.
 */
export function normalizeFieldValue(text: string): string {
  const cleaned = text.replace(/[\u200b\ufeff]/g, "").replace(/\r\n/g, "\n");
  if (cleaned === "\n") return "";
  return cleaned;
}

/** Whether `observed` satisfies a fill of `expected`. */
export function fieldValueMatches(observed: string, expected: string): boolean {
  const a = normalizeFieldValue(observed);
  const b = normalizeFieldValue(expected);
  if (a === b) return true;
  // Rich editors often keep a single trailing newline after text.
  if (b.length > 0 && a === `${b}\n`) return true;
  return false;
}

function rectDistance(a: AdRect | undefined, b: AdRect | undefined): number {
  if (!a || !b) return Number.POSITIVE_INFINITY;
  return Math.abs(a.x - b.x) + Math.abs(a.y - b.y) + Math.abs(a.width - b.width) + Math.abs(a.height - b.height);
}

/**
 * Finds the corresponding node in a fresh snapshot after an action, matching by
 * role + name + bounds proximity (since ref IDs change on every snapshot).
 */
export function findMatchingNode(afterTree: AdNode, before: AdNode): AdNode | undefined {
  let best: AdNode | undefined;
  let bestScore = Number.POSITIVE_INFINITY;
  const beforeName = (before.name ?? "").trim();
  const walk = (node: AdNode) => {
    if (node.role === before.role) {
      const nameSame = (node.name ?? "").trim() === beforeName;
      const dist = rectDistance(node.bounds, before.bounds);
      // Prefer exact name + closest bounds; allow bounds-only match for unnamed fields whose value changed.
      const score = (nameSame ? 0 : 10_000) + (Number.isFinite(dist) ? dist : 5_000);
      if (score < bestScore && (nameSame || dist <= 40)) {
        bestScore = score;
        best = node;
      }
    }
    for (const child of node.children ?? []) walk(child);
  };
  walk(afterTree);
  return best;
}

/**
 * Where an act's effect is looked for: the page a browser shows when the
 * element is inside one (its outermost web area), else the whole window.
 * A browser's own tab strip, whose labels change on every read, is never
 * part of a page.
 */
export function effectScope(tree: AdNode, target?: AdNode): AdNode {
  if (target) {
    const path: AdNode[] = [];
    const walk = (node: AdNode): boolean => {
      path.push(node);
      if (node === target) return true;
      for (const child of node.children ?? []) if (walk(child)) return true;
      path.pop();
      return false;
    };
    if (walk(tree)) return path.find((node) => node.role === "webarea") ?? tree;
  }
  // No element (a key for the window): its largest page, or the window.
  let page: AdNode | null = null;
  const find = (node: AdNode) => {
    if (node.role === "webarea" && (!page || area(node) > area(page))) page = node;
    for (const child of node.children ?? []) find(child);
  };
  find(tree);
  return page ?? tree;
}

const area = (node: AdNode): number => (node.bounds ? node.bounds.width * node.bounds.height : 0);

/** Every labelled node of `root` with its value and states, in order: what "the content changed" compares. */
function contentOf(root: AdNode): string {
  const out: string[] = [];
  const walk = (node: AdNode) => {
    out.push(`${node.role}|${(node.name ?? "").trim()}|${node.value ?? ""}|${[...(node.states ?? [])].sort().join(",")}`);
    for (const child of node.children ?? []) walk(child);
  };
  walk(root);
  return out.join("\n");
}

/**
 * The one judge of whether a press, a key or a submit took effect: the
 * window's title or address, the acted element's state or value, the focus,
 * or the content of the part of the window the element is in
 * (`effectScope`) changed. A change elsewhere in the window (a browser's tab
 * strip) is not the act's.
 */
export function detectUiChange(
  before: { tree: AdNode; view: ActReadView },
  after: { tree: AdNode; view: ActReadView },
  beforeNode?: AdNode,
  afterNode?: AdNode,
): string | null {
  if (before.view.window.title !== after.view.window.title) return "window title changed";
  if (before.view.window.url !== after.view.window.url) return "window url changed";
  if (beforeNode && afterNode) {
    const beforeStates = [...(beforeNode.states ?? [])].sort().join(",");
    const afterStates = [...(afterNode.states ?? [])].sort().join(",");
    if (beforeStates !== afterStates) return "element state changed";
    if (normalizeFieldValue(readFieldText(beforeNode)) !== normalizeFieldValue(readFieldText(afterNode))) {
      return "element value changed";
    }
  }
  const focus = (view: ActReadView) => (view.focus ? `${view.focus.role}:${view.focus.name}:${view.focus.value}` : "");
  if (focus(before.view) !== focus(after.view)) return "focus changed";
  const scope = effectScope(before.tree, beforeNode);
  const afterScope = scope === before.tree ? after.tree : findMatchingNode(after.tree, scope);
  if (!afterScope) return "content changed";
  if (contentOf(scope) !== contentOf(afterScope)) return "content changed";
  return null;
}

/**
 * Detects whether a scroll moved content inside `scope` (the container being
 * scrolled, matched again in the fresh tree), never elsewhere in the window:
 * a browser's tab strip or a chat's typing line changes on its own and is not
 * a scroll. Moved means a labelled item present in both reads shifted by more
 * than 2 units, or went on or off screen.
 */
export function detectScrollChange(beforeTree: AdNode, afterTree: AdNode, scope?: AdNode): string | null {
  const beforeScope = scope ?? beforeTree;
  const afterScope = scope ? findMatchingNode(afterTree, scope) : afterTree;
  if (!afterScope) return null;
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

const SCROLL_CONTAINER_ROLES = new Set(["scrollarea", "list", "table", "grid", "outline", "feed", "webarea", "document"]);

const isScrollContainer = (node: AdNode): boolean =>
  Boolean(node.ref_id) && ((node.available_actions ?? []).includes("Scroll") || SCROLL_CONTAINER_ROLES.has(node.role));

/** The nearest container around `target` that scrolls, from the root's side the closest to it. */
export function scrollAncestor(tree: AdNode, target: AdNode): AdNode | null {
  const path: AdNode[] = [];
  const walk = (node: AdNode): boolean => {
    if (node === target) return true;
    path.push(node);
    for (const child of node.children ?? []) if (walk(child)) return true;
    path.pop();
    return false;
  };
  if (!walk(tree)) return null;
  for (let at = path.length - 1; at >= 0; at -= 1) if (isScrollContainer(path[at]!)) return path[at]!;
  return null;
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
  const page = largest(tree, (node) => node.role === "webarea");
  return (page ? largest(page, (node) => node !== page && isScrollContainer(node)) ?? (page.ref_id ? page : null) : null)
    ?? largest(tree, isScrollContainer)
    ?? (tree.ref_id ? tree : null);
}

/** Finds a scrollbar node matching the requested scroll axis (`up`/`down` -> vertical, `left`/`right` -> horizontal). */
export function findScrollbar(tree: AdNode, direction: ActDirection): AdNode | null {
  const vertical = direction === "up" || direction === "down";
  let best: AdNode | null = null;
  let bestLength = -1;
  const walk = (node: AdNode) => {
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

/** Picks the likely composer / input field in a read view (focused field first, else bottom-most editable field). */
export function findComposerElement(view: ActReadView, nodesByRef: ReadonlyMap<string, AdNode>): { element: ActReadElement; node: AdNode } | null {
  if (view.focus) {
    const el = view.elements.find((e) => e.ref === view.focus!.ref && e.role === "field");
    const node = el ? nodesByRef.get(el.ref) : undefined;
    if (el && node) return { element: el, node };
  }
  let bottom: { element: ActReadElement; node: AdNode; y: number } | null = null;
  for (const el of view.elements) {
    if (el.role !== "field") continue;
    if (el.states?.includes("readonly") || el.states?.includes("disabled")) continue;
    const node = nodesByRef.get(el.ref);
    if (!node) continue;
    const y = node.bounds?.y ?? 0;
    if (!bottom || y >= bottom.y) bottom = { element: el, node, y };
  }
  return bottom ? { element: bottom.element, node: bottom.node } : null;
}

/** Checks whether `node` is currently visible within `windowBounds` and not marked offscreen. */
export function isNodeVisible(node: AdNode, windowBounds: AdRect): boolean {
  if (!node.bounds || (node.states ?? []).includes("offscreen")) return false;
  if (node.bounds.width <= 1 || node.bounds.height <= 1) return false;
  return (
    node.bounds.x < windowBounds.x + windowBounds.width &&
    node.bounds.x + node.bounds.width > windowBounds.x &&
    node.bounds.y < windowBounds.y + windowBounds.height &&
    node.bounds.y + node.bounds.height > windowBounds.y
  );
}
