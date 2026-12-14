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

/** Compares two snapshots/read views to detect observable UI changes (after click, press, submit). */
export function detectUiChange(before: ActReadView, after: ActReadView, beforeNode?: AdNode, afterNode?: AdNode): string | null {
  if (before.window.title !== after.window.title) return "window title changed";
  if (before.window.url !== after.window.url) return "window url changed";
  if (beforeNode && afterNode) {
    const beforeStates = [...(beforeNode.states ?? [])].sort().join(",");
    const afterStates = [...(afterNode.states ?? [])].sort().join(",");
    if (beforeStates !== afterStates) return "element state changed";
    if (normalizeFieldValue(readFieldText(beforeNode)) !== normalizeFieldValue(readFieldText(afterNode))) {
      return "element value changed";
    }
  }
  const beforeFocus = before.focus ? `${before.focus.role}:${before.focus.name}:${before.focus.value}` : "";
  const afterFocus = after.focus ? `${after.focus.role}:${after.focus.name}:${after.focus.value}` : "";
  if (beforeFocus !== afterFocus) return "focus changed";

  const beforePieceSig = before.pieces.map((p) => `${p.role}|${p.text}|${p.value ?? ""}|${(p.states ?? []).join(",")}`).join("\n");
  const afterPieceSig = after.pieces.map((p) => `${p.role}|${p.text}|${p.value ?? ""}|${(p.states ?? []).join(",")}`).join("\n");
  if (beforePieceSig !== afterPieceSig) return "window content changed";

  const beforeElSig = before.elements.map((e) => `${e.role}|${e.name}|${e.value ?? ""}|${(e.states ?? []).join(",")}`).join("\n");
  const afterElSig = after.elements.map((e) => `${e.role}|${e.name}|${e.value ?? ""}|${(e.states ?? []).join(",")}`).join("\n");
  if (beforeElSig !== afterElSig) return "interactive elements changed";

  return null;
}

/** Detects whether a scroll moved content: visibility changed, pieces changed, scrollbar moved, or element bounds shifted. */
export function detectScrollChange(beforeTree: AdNode, afterTree: AdNode, beforeView: ActReadView, afterView: ActReadView): string | null {
  const visibleBefore = beforeView.pieces.filter((p) => p.visible && p.text).map((p) => p.text).join("\n");
  const visibleAfter = afterView.pieces.filter((p) => p.visible && p.text).map((p) => p.text).join("\n");
  if (visibleBefore !== visibleAfter) return "visible items changed";

  // Compare vertical/horizontal positions of labelled leaf nodes that appear in both trees.
  const positions = (tree: AdNode): Map<string, AdRect> => {
    const out = new Map<string, AdRect>();
    const walk = (node: AdNode) => {
      const key = `${node.role}|${(node.name ?? node.value ?? "").trim()}`;
      if (node.bounds && key.length > node.role.length + 1 && !out.has(key)) {
        out.set(key, node.bounds);
      }
      for (const child of node.children ?? []) walk(child);
    };
    walk(tree);
    return out;
  };
  const beforePos = positions(beforeTree);
  const afterPos = positions(afterTree);
  let moved = 0;
  for (const [key, rectA] of beforePos) {
    const rectB = afterPos.get(key);
    if (!rectB) continue;
    if (Math.abs(rectA.y - rectB.y) > 2 || Math.abs(rectA.x - rectB.x) > 2) moved += 1;
  }
  if (moved > 0) return `content shifted (${moved} items moved)`;
  return null;
}

const SCROLL_CONTAINER_ROLES = new Set(["scrollarea", "list", "table", "grid", "outline", "feed", "webarea", "document"]);

/** Picks the best container ref in the snapshot for directional `agent-desktop scroll`. */
export function findScrollContainer(tree: AdNode): AdNode | null {
  let best: AdNode | null = null;
  let bestArea = -1;
  const walk = (node: AdNode) => {
    const offersScroll = (node.available_actions ?? []).includes("Scroll");
    if (node.ref_id && (offersScroll || SCROLL_CONTAINER_ROLES.has(node.role))) {
      const size = node.bounds ? node.bounds.width * node.bounds.height : 0;
      const bonus = offersScroll ? 10_000_000 : 0;
      if (size + bonus > bestArea) {
        bestArea = size + bonus;
        best = node;
      }
    }
    for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return best ?? (tree.ref_id ? tree : null);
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
