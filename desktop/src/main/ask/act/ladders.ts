// Pure helpers for `ActHost`: target window resolution, bounded `ActReadView`
// construction, element lookup, scrollbar value math, physical-point
// derivation, and before/after re-read change detection. Kept pure so every
// rule is pinned by fast unit tests on every OS.

import type { AdNode, AdRect, AdSnapshot } from "../agentDesktop";
import { buildBundle } from "../bundle";
import { isTextRole, ownText } from "../roles";
import type { PickWindow } from "../pick";
import {
  ACT_READ_LIMITS,
  utf8Bytes,
  type ActDirection,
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

/** A window a target could not be told from: what `ambiguous_target` lists so the agent can pass `--window <id>`. */
export type TargetCandidate = { id: string; app: string; title: string };

/** At most this many windows or apps are named back when a target is unclear or not found. */
const NAMED_BACK = 12;

export type TargetResolution =
  | { window: PickWindow }
  | { code: "no_target" | "window_not_found" }
  | { code: "app_not_found"; apps: string[] }
  | { code: "ambiguous_target"; candidates: TargetCandidate[] };

const candidate = (win: PickWindow): TargetCandidate => ({ id: win.id, app: win.app_name, title: win.title });

/**
 * Resolves the window to act on from the pickable windows, front to back
 * when `ordered`. An explicit `windowId` must be open; a named `app` must be
 * one app's exact name (case and outer spaces ignored), and its front window
 * is taken only when the order is known or it has one window; the picked
 * window must still be open with the same app (its id and pid). Anything
 * else is refused, never guessed: a wrong window is where a send would land.
 */
export function resolveTargetWindow(
  windows: readonly PickWindow[],
  ordered: boolean,
  selector: ActTargetSelector | undefined,
  picked: PickedTarget | null,
): TargetResolution {
  if (selector?.windowId) {
    const exact = windows.find((win) => win.id === selector.windowId);
    return exact ? { window: exact } : { code: "window_not_found" };
  }
  if (selector?.app !== undefined) {
    const needle = selector.app.trim().toLowerCase();
    const matches = needle ? windows.filter((win) => win.app_name.trim().toLowerCase() === needle) : [];
    if (matches.length === 0) {
      return { code: "app_not_found", apps: [...new Set(windows.map((win) => win.app_name.trim()).filter(Boolean))].slice(0, NAMED_BACK) };
    }
    const apps = new Set(matches.map((win) => win.pid));
    if (apps.size > 1 || (matches.length > 1 && !ordered)) {
      return { code: "ambiguous_target", candidates: matches.slice(0, NAMED_BACK).map(candidate) };
    }
    return { window: matches[0]! };
  }
  if (!picked) return { code: "no_target" };
  const same = windows.find((win) => win.id === picked.windowId && win.pid === picked.pid);
  return same ? { window: same } : { code: "window_not_found" };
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
    lists: bundle.completeness.lists,
    dropped: { ...bundle.completeness.dropped },
  };
}

/**
 * Cuts `view` to `max` bytes of JSON (principle 15): lines that did not
 * show go first, from the top, then elements that did not show, from the
 * end, then the oldest lines from the top and the last elements, the newest
 * lines at the bottom (a composer, the latest messages) kept longest; each
 * line or element cut is counted in `dropped.bytes`.
 */
export function fitReadView(view: ActReadView, max: number): ActReadView {
  const bytes = (value: unknown): number => utf8Bytes(JSON.stringify(value)) + 1;
  let total = bytes(view);
  if (total <= max) return view;
  const pieces = view.pieces.map((piece) => ({ piece, size: bytes(piece), keep: true }));
  const elements = view.elements.map((element) => ({ element, size: bytes(element), keep: true }));
  let cut = 0;
  const drop = (entry: { size: number; keep: boolean }) => {
    if (total <= max || !entry.keep) return;
    entry.keep = false;
    total -= entry.size;
    cut += 1;
  };
  for (const entry of pieces) if (!entry.piece.visible) drop(entry);
  for (const entry of [...elements].reverse()) if (!entry.element.visible) drop(entry);
  for (const entry of pieces) drop(entry);
  for (const entry of [...elements].reverse()) drop(entry);
  return {
    ...view,
    pieces: pieces.filter((entry) => entry.keep).map((entry) => entry.piece),
    elements: elements.filter((entry) => entry.keep).map((entry) => entry.element),
    dropped: { ...view.dropped, bytes: (view.dropped.bytes ?? 0) + cut },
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
 * What a box holds and whether that was read: its own `value`, or (for rich
 * editors such as Slack/Chromium contenteditable) its text runs' words, read
 * as a bundle reads them (`ownText`), when the value holds none. `read` is
 * false when neither gave words and the box has no value of its own to say
 * it is empty: such a box is unread, never taken for an empty one.
 */
export function readBox(node: AdNode | undefined): { text: string; read: boolean } {
  if (!node) return { text: "", read: false };
  const visible = (text: string) => text.replace(/[\u200b\ufeff]/g, "").trim() !== "";
  // A value with words is the box's text; one of spaces or a line break alone (an editor's empty mark) says nothing until its runs are read.
  if (typeof node.value === "string" && visible(node.value)) return { text: node.value, read: true };
  const parts: string[] = [];
  const walk = (current: AdNode) => {
    for (const child of current.children ?? []) {
      if (isTextRole(child.role)) parts.push(ownText(child));
      else walk(child);
    }
  };
  walk(node);
  // The runs joined as written, spaces and all: what a write over the whole box is built on.
  const runs = parts.join("");
  if (visible(runs)) return { text: runs, read: true };
  return { text: node.value ?? "", read: typeof node.value === "string" };
}

/** A box's text as `readBox` reads it. */
export function readFieldText(node: AdNode | undefined): string {
  return readBox(node).text;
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

/**
 * Whether a one-line field holds `expected` with its line breaks dropped or
 * turned into spaces, as a browser's `<input>` and a native one-line field
 * do: the write took, and the agent is told the field keeps one line.
 */
export function heldOnOneLine(observed: string, expected: string): boolean {
  if (!/[\r\n\u2028\u2029]/.test(expected)) return false;
  const seen = normalizeFieldValue(observed);
  return [expected.replace(/\r\n|[\r\n\u2028\u2029]/g, ""), expected.replace(/\r\n|[\r\n\u2028\u2029]/g, " ")].some((one) => seen === normalizeFieldValue(one));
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

/** Containers an element's effect shows inside: a sheet, a dialog or a form it belongs to. */
const REGION_ROLES = new Set(["dialog", "sheet", "alert", "form", "popover", "menu"]);

/** The nodes from `tree` down to `target`, both ends included, or null when it is not in the tree. */
function pathTo(tree: AdNode, target: AdNode): AdNode[] | null {
  const path: AdNode[] = [];
  const walk = (node: AdNode): boolean => {
    path.push(node);
    if (node === target) return true;
    for (const child of node.children ?? []) if (walk(child)) return true;
    path.pop();
    return false;
  };
  return walk(tree) ? path : null;
}

/** Whether `a` and `b` cover the same place: their overlap is at least half of the smaller one. */
function samePlace(a: AdRect | undefined, b: AdRect | undefined): boolean {
  if (!a || !b) return false;
  const w = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
  if (w <= 0 || h <= 0) return false;
  return w * h >= 0.5 * Math.min(a.width * a.height, b.width * b.height);
}

/**
 * The element acted on, found again in a fresh read: the one node of its
 * role, name and description that covers the same place. Anything else (it is gone, it
 * moved away, another of the same name covers the place too, or a box of
 * another name took its place) is undefined, and no write, Return or
 * physical point goes to it (review N2, S9).
 */
export function findSameNode(afterTree: AdNode, before: AdNode): AdNode | undefined {
  const name = (before.name ?? "").trim();
  const description = (before.description ?? "").trim();
  const found: AdNode[] = [];
  const walk = (node: AdNode) => {
    if (node.role === before.role && (node.name ?? "").trim() === name && (node.description ?? "").trim() === description && samePlace(node.bounds, before.bounds)) found.push(node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(afterTree);
  return found.length === 1 ? found[0] : undefined;
}

/**
 * The one node a real click or wheel may go to in a window: named `label`
 * (`elementLabel`: its name, else its description, else its role) among the
 * nodes that stand inside the window's own frame, `frame` in the read's unit
 * (mission-156 verify round 3: Windows' Aside hands a page's document twice,
 * once offset from the window's corner, so a copy outside the frame is no
 * candidate). Two such nodes anywhere in the frame are `ambiguous`, however
 * far apart, since the real mouse would press whichever it took; none is
 * null. One matcher for the act host and the screen step.
 */
export function onScreenTarget(tree: AdNode, frame: AdRect, label: string): AdNode | "ambiguous" | null {
  const within = (rect: AdRect) => rect.width > 0 && rect.height > 0 && rect.x >= frame.x && rect.y >= frame.y && rect.x + rect.width <= frame.x + frame.width && rect.y + rect.height <= frame.y + frame.height;
  const found: AdNode[] = [];
  const walk = (node: AdNode) => {
    if (node.bounds && within(node.bounds) && elementLabel(node, "") === label) found.push(node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  if (found.length > 1) return "ambiguous";
  return found[0] ?? null;
}

/**
 * The list a scroll moved, found again after it: the same role, name and
 * description. Its place is no part of who it is, since a list that is part
 * of a scrolling page moves with each scroll (review O4); place only tells
 * apart two lists that share all three.
 */
export function findScrolledNode(afterTree: AdNode, before: AdNode): AdNode | undefined {
  const name = (before.name ?? "").trim();
  const description = (before.description ?? "").trim();
  const found: AdNode[] = [];
  const walk = (node: AdNode) => {
    if (node.role === before.role && (node.name ?? "").trim() === name && (node.description ?? "").trim() === description) found.push(node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(afterTree);
  return found.length === 1 ? found[0] : findSameNode(afterTree, before);
}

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
 * (`effectScope`). Nothing else in the window counts.
 */
export function detectUiChange(
  before: { tree: AdNode; view: ActReadView },
  after: { tree: AdNode; view: ActReadView },
  beforeNode?: AdNode,
  options: { focus: boolean } = { focus: true },
): string | null {
  if (before.view.window.title !== after.view.window.title) return "window title changed";
  if (before.view.window.url !== after.view.window.url) return "window url changed";
  if (topLevel(before.tree) !== topLevel(after.tree)) return "a sheet or popup opened or closed";
  if (options.focus && focusKey(before.view) !== focusKey(after.view)) return "focus changed";
  if (!beforeNode) return null;
  const scope = effectScope(before.tree, beforeNode);
  const afterScope = scope === before.tree ? after.tree : findMatchingNode(after.tree, scope);
  if (!afterScope) return "the element's container closed";
  const afterNode = findMatchingNode(afterScope, beforeNode);
  if (!afterNode) return "the element is no longer shown";
  if (statesOf(beforeNode, options.focus) !== statesOf(afterNode, options.focus)) return "element state changed";
  if (normalizeFieldValue(readFieldText(beforeNode)) !== normalizeFieldValue(readFieldText(afterNode))) return "element value changed";
  if (contentOf(scope, options.focus) !== contentOf(afterScope, options.focus)) return "content changed around the element";
  return null;
}

/** Roles a person writes into (a composer, a form's box); a picker or a menu is not one. */
const EDITABLE_ROLES: ReadonlySet<string> = new Set(["textfield", "textarea", "edit", "searchfield"]);

/** Whether `node` is a box a person can write into now. */
export function isEditable(node: AdNode): boolean {
  const states = node.states ?? [];
  return EDITABLE_ROLES.has(node.role) && !states.includes("readonly") && !states.includes("disabled");
}

/** Roles of the page a browser or a web app shows (a web area on macOS, a document on Windows). */
const PAGE_ROLES: ReadonlySet<string> = new Set(["webarea", "document"]);

/** Whether `node` sits in a page a browser or a web app shows. */
export function inPage(tree: AdNode, node: AdNode): boolean {
  return (pathTo(tree, node) ?? []).some((step) => step !== node && PAGE_ROLES.has(step.role));
}

/**
 * What the writable boxes of a window hold now, whoever wrote it: `text`
 * when one holds any; `unknown` when that cannot be told: the read stopped
 * short (its tree incomplete, or any part of it cut at the depth limit, where
 * a box could sit unseen) or a box's value cannot be read (no value, and
 * nothing or only a cut part inside it); `empty` only when every box was
 * read whole and holds nothing. In a window that shows a page, only the
 * page's boxes count: the browser's own (its address bar holds the page's
 * address) are no message, and a page hands each box's words as its value or
 * its text runs, so a page's box with neither and nothing inside is an empty
 * one (review S2 of round 3). While a box holds a draft, a click
 * or a key in that window could send it (an unlabelled send button, Space,
 * an app's shortcut), and this round sending is the operator's own
 * (review S4): neither runs then, nor when it cannot be told.
 */
export function boxesHold(snapshot: AdSnapshot): "empty" | "text" | "unknown" {
  let held: "empty" | "text" | "unknown" = snapshot.complete ? "empty" : "unknown";
  const cut = (node: AdNode) => node.subtree_truncated === true || (node.children_count ?? 0) > (node.children ?? []).length;
  const pages: AdNode[] = [];
  const findPages = (node: AdNode) => {
    if (PAGE_ROLES.has(node.role)) pages.push(node);
    else for (const child of node.children ?? []) findPages(child);
  };
  findPages(snapshot.tree);
  const inPage = pages.length > 0;
  const walk = (node: AdNode) => {
    if (held === "text") return;
    if (cut(node)) held = "unknown";
    if (isEditable(node)) {
      const box = readBox(node);
      const handedNothing = inPage && node.value === undefined && !node.children?.length && !node.children_count;
      if (normalizeFieldValue(box.text).trim() !== "") held = "text";
      else if ((!box.read && !handedNothing) || cut(node)) held = "unknown";
    }
    for (const child of node.children ?? []) walk(child);
  };
  for (const root of inPage ? pages : [snapshot.tree]) walk(root);
  return held;
}

/** Whether `node` has the keyboard focus in the read it is from. */
export const isFocused = (node: AdNode): boolean => (node.states ?? []).includes("focused");

/**
 * The box a message is written in, looked for in the whole read tree (a
 * read's element list stops at its cap): the focused editable box, else the
 * bottom-most one shown.
 */
export function findComposer(tree: AdNode, windowBounds: AdRect): AdNode | null {
  let focused: AdNode | null = null;
  let bottom: AdNode | null = null;
  const walk = (node: AdNode) => {
    if (node.ref_id && isEditable(node)) {
      if (isFocused(node) && !focused) focused = node;
      if (isNodeVisible(node, windowBounds) && (!bottom || (node.bounds?.y ?? 0) >= (bottom.bounds?.y ?? 0))) bottom = node;
    }
    for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return focused ?? bottom;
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

/** Containers of rows, which a scroll in a page means before any other scrolling part. */
const LIST_ROLES: ReadonlySet<string> = new Set(["list", "table", "grid", "outline", "feed", "scrollarea"]);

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
 * scrolled, never another list's elsewhere in the window: inside it, or
 * beside it under its parent (a scroll area's bar is its sibling on some
 * systems).
 */
export function findScrollbar(tree: AdNode, scope: AdNode, direction: ActDirection): AdNode | null {
  const own = scrollbarIn(scope, direction);
  if (own) return own;
  const path = pathTo(tree, scope);
  const parent = path && path.length >= 2 ? path[path.length - 2]! : null;
  if (!parent) return null;
  const beside = (parent.children ?? []).filter((child) => child !== scope && child.role === "scrollbar");
  return beside.length > 0 ? scrollbarIn({ ...parent, children: beside }, direction) : null;
}

function scrollbarIn(tree: AdNode, direction: ActDirection): AdNode | null {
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
