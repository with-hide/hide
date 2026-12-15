// Pure helpers for `ActHost`: target window resolution, bounded `ActReadView`
// construction, element lookup, scrollbar value math, physical-point
// derivation, and before/after re-read change detection. Kept pure so every
// rule is pinned by fast unit tests on every OS.

import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot } from "../agentDesktop";
import { addressOf, buildBundle, isAddress } from "../bundle";
import { hiddenByState, innerText, isTextRole, nodeRole, ownText, repeatsInnerText } from "../roles";
import type { PickWindow } from "../pick";
import { contains, intersect } from "../rect";
import {
  ACT_READ_LIMITS,
  isSendControl,
  utf8Bytes,
  type ActDirection,
  type ActReadView,
  type ActTargetSelector,
  type ElementIdentity,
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
    snapshot: { ...input.snapshot, tree: withoutSecrets(input.snapshot.tree) },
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

/** Room kept for the count of what was cut (`,"bytes":N`), which the answer carries too. */
const DROPPED_COUNT_BYTES = 24;

/**
 * Cuts `view` to `max` bytes of JSON, every byte it returns counted, the
 * count of what was cut included (principle 15): lines that did not show
 * go first, from the top, then elements that did not show, from the end,
 * then the oldest lines from the top and the last elements, the newest
 * lines at the bottom (a composer, the latest messages) kept longest; each
 * line or element cut is counted in `dropped.bytes`. A read whose own
 * description (its window, its lists) is past the cap alone throws: an
 * answer over the cap is never returned.
 */
export function fitReadView(view: ActReadView, max: number): ActReadView {
  const bytes = (value: unknown): number => utf8Bytes(JSON.stringify(value));
  if (bytes(view) <= max) return view;
  // Each line or element takes its JSON and the comma before the next.
  const pieces = view.pieces.map((item) => ({ item, size: bytes(item) + 1, keep: true }));
  const elements = view.elements.map((item) => ({ item, size: bytes(item) + 1, keep: true }));
  const order = [
    ...pieces.filter((entry) => !entry.item.visible),
    ...elements.filter((entry) => !entry.item.visible).reverse(),
    ...pieces,
    ...[...elements].reverse(),
  ];
  let total = bytes(view) + DROPPED_COUNT_BYTES;
  let cut = 0;
  let next = 0;
  const dropNext = (): boolean => {
    while (next < order.length) {
      const entry = order[next]!;
      next += 1;
      if (!entry.keep) continue;
      entry.keep = false;
      total -= entry.size;
      cut += 1;
      return true;
    }
    return false;
  };
  while (total > max && dropNext());
  const fitted = (): ActReadView => ({
    ...view,
    pieces: pieces.filter((entry) => entry.keep).map((entry) => entry.item),
    elements: elements.filter((entry) => entry.keep).map((entry) => entry.item),
    dropped: { ...view.dropped, bytes: (view.dropped.bytes ?? 0) + cut },
  });
  // The sizes above are counted entry by entry; the answer itself is measured, and cut further while it is still over.
  let out = fitted();
  while (bytes(out) > max) {
    if (!dropNext()) throw new AgentDesktopError("read", "read_too_large");
    out = fitted();
  }
  return out;
}

/** Human-readable short label for an element (used in `needs_physical` for the permission mini). */
export function elementLabel(node: AdNode | undefined, fallback: string): string {
  const raw = (node?.name || node?.description || node?.role || fallback).replace(/[\u200b\ufeff\s]+/g, " ").trim();
  return raw.slice(0, ACT_READ_LIMITS.nameChars) || fallback;
}

/** What a box holds as a read gave it. */
export type BoxRead = {
  text: string;
  /** The box said what it holds: its value, or words inside it. */
  read: boolean;
  /** `text` is exactly all the box holds, so a write over the whole box can be built on it: its value, or text runs alone, with no part of it cut or withheld. */
  exact: boolean;
  /** The read said nothing of the box, so it is exact only once the box itself answers that it is empty, asked with the write (`ActHost.written`). */
  asks?: true;
};

const withoutMarks = (text: string): string => text.replace(/[\u200b\ufeff]/g, "");
const hasWords = (text: string): boolean => withoutMarks(text).trim() !== "";
/** Whether `text` holds anything a person typed, spaces that stand alone included; a line break alone is an editor's empty mark. */
const isFilled = (text: string): boolean => withoutMarks(text).replace(/[\r\n]/g, "") !== "";

/** A password box: the reader says it is one and withholds its value, or gives a mask for it. */
/** States a reader gives a box whose words are withheld: a password box (`secure`), or one the system protects (`protected`). */
export const SECRET_STATES: ReadonlySet<string> = new Set(["secure", "protected"]);

/** A password box, by its states, or by its role or subrole where a reader names it so and gives no state. */
export const isSecure = (node: Pick<AdNode, "role" | "subrole" | "states">): boolean =>
  (node.states ?? []).some((state) => SECRET_STATES.has(state)) || /secure|password/i.test(`${node.role} ${node.subrole ?? ""}`);

/** The page's address a window shows (`addressOf`), never read from a password box. */
export const pageAddress = (tree: AdNode): string | null => addressOf(withoutSecrets(tree));

/** `tree` with every password box's value, name, description and all inside it left out, for what an agent is handed (`buildReadView`). */
export function withoutSecrets(tree: AdNode): AdNode {
  if (isSecure(tree)) {
    const kept: AdNode = { ...tree };
    delete kept.value;
    delete kept.name;
    delete kept.description;
    delete kept.children;
    delete kept.children_count;
    return kept;
  }
  return tree.children ? { ...tree, children: tree.children.map(withoutSecrets) } : tree;
}

/** Whether everything inside `node` is a text run's own, each said once: what a box's runs joined rebuild exactly. */
function runsOnly(node: AdNode): boolean {
  return (node.children ?? []).every((child) => {
    if (!isFilled(ownText(child, nodeRole(child)))) return runsOnly(child);
    return isTextRole(nodeRole(child)) && !isFilled(innerText(child));
  });
}

/**
 * Whether a box's value and what is inside it say the same, character for
 * character, but for line breaks only the value has (a text area gives a run
 * for each line), or only the value speaks: a space that shows inside and
 * not in the value is an edit the value does not have yet.
 */
function agrees(value: string, inside: string): boolean {
  if (!isFilled(inside)) return true;
  let at = 0;
  for (const char of value) {
    if (inside.startsWith(char, at)) at += char.length;
    else if (char !== "\r" && char !== "\n") return false;
  }
  return at === inside.length;
}

/** Whether the read left part of `node`'s children out: cut at its depth limit, or rows not loaded. */
const isCut = (node: AdNode): boolean => node.subtree_truncated === true || (node.children_count ?? 0) > (node.children ?? []).length;

/** Whether the read gave all of what is inside `node`, at every depth. */
const readWhole = (node: AdNode): boolean => !isCut(node) && (node.children ?? []).every(readWhole);

/**
 * Whether a read of a window is all of it. One that is not, whatever cut it
 * (its time, its depth limit, rows not loaded), only leaves things out: what
 * it shows is so, and what it does not show is not known to be gone, wherever
 * the cut part says it stands, since a part need not hold all that is in it.
 */
export const isWhole = (read: { complete: boolean; tree: AdNode }): boolean => read.complete && readWhole(read.tree);

/**
 * What a box holds and whether that was read: its own `value`, or (for rich
 * editors such as Slack/Chromium contenteditable) the words inside it, read
 * by the one reader a bundle's lines use (`innerText`: nested runs and a
 * link's name included), when the value holds none. `read` is false when
 * neither gave words and the box has no value of its own to say it is
 * empty, and for a password box with no value, which the reader withholds:
 * such a box is unread, never taken for an empty one. `exact` is false when
 * the words cannot be rebuilt as the box holds them (a link's name, a run
 * said twice, a part the read left out, a value and insides that disagree,
 * spaces included): nothing is written over the whole box then. A page hands each box's words as its value or what is inside,
 * so a page's box (`inPage`) with neither is an empty one.
 */
export function readBox(node: AdNode | undefined, inPage = false): BoxRead {
  if (!node) return { text: "", read: false, exact: false };
  const { value } = node;
  const inside = innerText(node);
  // Where the words are: the value when it has any, else what is inside, spaces that stand alone included, else nothing.
  const fromValue = value !== undefined && hasWords(value);
  const fromInside = !fromValue && isFilled(inside);
  const text = fromInside ? inside : (value ?? "");
  const nothingHanded = value === undefined && !node.children?.length && !isCut(node);
  const read = fromInside || (value !== undefined && (fromValue || !isSecure(node))) || (inPage && nothingHanded && !isSecure(node));
  // One rule for all three: nothing withheld, nothing cut, and no words beside these.
  // Spaces are words too: a value of spaces alone beside other words inside is an edit one of the two does not show yet.
  const agreed = fromInside ? runsOnly(node) && (!isFilled(value ?? "") || agrees(value!, inside)) : agrees(text, inside);
  const exact = read && !isSecure(node) && readWhole(node) && agreed;
  return { text, read, exact };
}

/**
 * Whether the read of a window says nothing of what `node` holds, and shows
 * nothing in it but a button's own name (a search box's magnifier): a box
 * an app's own window draws reads so when it is empty, and when its value
 * was not given, so the box itself is asked (`ActHost.heldIn`).
 */
export const saysNothing = (node: AdNode): boolean => {
  const shows = (part: AdNode): boolean => part.role !== "button" && (isFilled(ownText(part, nodeRole(part))) || (part.children ?? []).some(shows));
  return node.value === undefined && !isSecure(node) && readWhole(node) && !(node.children ?? []).some(shows);
};

/**
 * Whether a box says the same in two reads in both ways a box says its
 * words, its value and what is inside it, since an edit may show in one of
 * them first; the marks of an empty one (nothing, a lone line break) are the
 * same.
 */
export function sameBox(a: AdNode, b: AdNode): boolean {
  const same = (one: string, other: string) => one === other || (normalizeFieldValue(one) === "" && normalizeFieldValue(other) === "");
  return same(a.value ?? "", b.value ?? "") && same(innerText(a), innerText(b));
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
const REGION_ROLES = new Set(["dialog", "alertdialog", "sheet", "alert", "form", "popover", "menu"]);

/** The nodes from `tree` down to `target`, both ends included, or null when it is not in the tree. */
export function pathTo(tree: AdNode, target: AdNode): AdNode[] | null {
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

/** Every node of `tree` that `matches`, in order: the one walk each way of finding an element goes by. */
export function nodesWhere(tree: AdNode, matches: (node: AdNode) => boolean): AdNode[] {
  return [...(matches(tree) ? [tree] : []), ...(tree.children ?? []).flatMap((child) => nodesWhere(child, matches))];
}

/**
 * The nodes of `tree` that could be `like`: its role, name and description.
 * The one rule of who an element is; a caller adds where it stands.
 */
export function alike(tree: AdNode, like: ElementIdentity): AdNode[] {
  const name = (like.name ?? "").trim();
  const description = (like.description ?? "").trim();
  return nodesWhere(tree, (node) => node.role === like.role && (node.name ?? "").trim() === name && (node.description ?? "").trim() === description);
}

/**
 * The element acted on, found again in a fresh read: the one node of its
 * role, name and description that covers the same place, and, with `frame`,
 * stands wholly inside the window as it is now (`insideFrame`). Anything
 * else (it is gone, it moved away, another of the same name covers the place
 * too, or a box of another name took its place) is undefined, and no write,
 * Return or physical point goes to it (review N2, S9).
 */
export function findSameNode(afterTree: AdNode, before: ElementIdentity, frame?: AdRect): AdNode | undefined {
  const found = alike(afterTree, before).filter((node) => samePlace(node.bounds, before.bounds) && (!frame || insideFrame(node, frame)));
  return found.length === 1 ? found[0] : undefined;
}

/**
 * Whether `node` stands wholly inside the window's own frame: a page's
 * document handed a second time beside the real one (Windows' Aside) does
 * not. What is scrolled out of view may: Chromium gives it as a sliver (1
 * high) on the frame's edge, which a background step still reaches by its
 * ref and a screen step never may (`shownWhole`).
 */
export function insideFrame(node: Pick<AdNode, "bounds">, frame: AdRect): boolean {
  return node.bounds !== undefined && node.bounds.width > 0 && node.bounds.height > 0 && contains(frame, node.bounds);
}

/**
 * Whether the real mouse may go to `node`: wholly inside the window's frame
 * (`insideFrame`) and shown there, so never at the sliver Chromium leaves of
 * what is scrolled out of view, where something else stands.
 */
export function shownWhole(node: AdNode, frame: AdRect): boolean {
  return insideFrame(node, frame) && isNodeVisible(node, frame);
}

/**
 * A list fixed before a scroll: the node as read last, and whether any read
 * since it was fixed held another of its role, name and description, so only
 * its place tells it again from then on.
 */
export type PinnedList = { node: AdNode; twins: boolean };

/** Fixes `node` of `tree` as the list a scroll moves. */
export function pinList(tree: AdNode, node: AdNode): PinnedList {
  return { node, twins: alike(tree, node).length > 1 };
}

/**
 * Looks for the pinned list in the next read: the one node of its role, name
 * and description. Its place is no part of who it is, since a list that is
 * part of a scrolling page moves with each scroll (review O4); place only
 * tells apart lists that share all three, and once a read held a twin the
 * list is told by its place alone, so a twin left behind is never taken for
 * it. `here` says whether this read holds it; every read is followed, so a
 * twin seen once is remembered.
 */
export function followList(afterTree: AdNode, pin: PinnedList): { pin: PinnedList; here: boolean } {
  const found = alike(afterTree, pin.node);
  const twins = pin.twins || found.length > 1;
  const node = twins ? findSameNode(afterTree, pin.node) : found[0];
  // A list that had a place and has none now is not told for sure either.
  const here = node !== undefined && (node.bounds !== undefined || pin.node.bounds === undefined);
  return { pin: { node: node ?? pin.node, twins }, here };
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
 * (`effectScope`). Nothing else in the window counts. The read before is
 * always whole, since nothing is pressed in a window read in part
 * (`boxesHold`); after a read that is not (`isWhole`), only what it shows
 * counts (`shownChange`).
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

/** Roles of a box whatever its read actions say (a composer, a form's box). */
const EDITABLE_ROLES: ReadonlySet<string> = new Set(["textfield", "textarea", "edit", "searchfield"]);

/**
 * Controls whose value is a setting (a position, a toggle, a date, a
 * colour) and never words someone wrote, though they take `SetValue`; a
 * table's cell is content, and the editor it opens in place is a box of
 * its own.
 */
const SETTING_ROLES: ReadonlySet<string> = new Set([
  "scrollbar",
  "slider",
  "incrementor",
  "stepper",
  "spinbutton",
  "progressindicator",
  "levelindicator",
  "valueindicator",
  "splitter",
  "checkbox",
  "radiobutton",
  "switch",
  "colorwell",
  "datefield",
  "timefield",
  "cell",
]);

/**
 * Whether `node` is a box a person can write into now, by what it takes:
 * text typed in (`TypeText`) or a value written (`SetValue`), so an editable
 * combobox or an editor of any role counts, or a box's own role; never a
 * setting, a page itself (its boxes are inside it) or one read-only or
 * disabled.
 */
export function isEditable(node: AdNode): boolean {
  const states = node.states ?? [];
  if (states.includes("readonly") || states.includes("disabled") || PAGE_ROLES.has(node.role) || SETTING_ROLES.has(node.role)) return false;
  const actions = node.available_actions ?? [];
  return EDITABLE_ROLES.has(node.role) || actions.includes("TypeText") || actions.includes("SetValue");
}

/** Roles a press acts on: one of these is never written into, whatever values it takes. */
export const PRESSED_ROLES: ReadonlySet<string> = new Set(["button", "menubutton", "disclosure", "link", "tab", "menuitem", "option", "listitem", "treeitem"]);

/**
 * Whether Hide may write into `node` now: narrower than `isEditable`, which
 * takes anything that could hold a draft. Never a password box. A text box, or a combobox that
 * takes typed text and not only a choice (`TypeText`), is one whatever it is
 * called ("Reply"); any other node that takes a value
 * is one only when nothing says it is pressed (a role, a `Click`) or sends
 * (its name or description), since typing a space there would press it.
 */
export function isWritable(node: AdNode): boolean {
  if (!isEditable(node) || isSecure(node)) return false;
  if (EDITABLE_ROLES.has(node.role)) return true;
  if (node.role === "combobox") return (node.available_actions ?? []).includes("TypeText");
  return !PRESSED_ROLES.has(node.role) && !(node.available_actions ?? []).includes("Click") && !isSendControl(node.name, node.description);
}

/** Whether a read says `node` can be clicked. */
const clickable = (node: AdNode): boolean => (node.available_actions ?? []).includes("Click");
/** Whether `node` takes a press, whatever it is called. */
export const takesPress = (node: AdNode): boolean => PRESSED_ROLES.has(node.role) || clickable(node);

/** Roles of one entry of a list, which a reader names by the words in it. */
const ENTRY_ROLES: ReadonlySet<string> = new Set(["listitem", "treeitem", "option"]);

/**
 * Whether a press on the last of `line` (the nodes from the window down to
 * it) sends: it speaks of sending itself, or anything it sits in that takes
 * a press does, since the press reaches that too. A list's entry that
 * cannot be clicked itself and is only named by the words in it (a message
 * that says "send") speaks of nothing.
 */
export function pressSends(line: readonly AdNode[]): boolean {
  return line.some((node, index) => {
    if (!isSendControl(node.name, node.description)) return false;
    if (index === line.length - 1) return true;
    const entry = ENTRY_ROLES.has(node.role) && !clickable(node) && !isSendControl(node.description) && repeatsInnerText(node, node.name ?? "");
    return takesPress(node) && !entry;
  });
}

/** Roles of the page a browser or a web app shows (a web area on macOS, a document on Windows). */
export const PAGE_ROLES: ReadonlySet<string> = new Set(["webarea", "document"]);

/**
 * Where `type` with no ref looks for the message box: a window's pages when
 * it shows any (never a browser's address bar), else the whole window.
 */
function boxRoots(tree: AdNode): AdNode[] {
  const pages: AdNode[] = [];
  const walk = (node: AdNode) => {
    if (PAGE_ROLES.has(node.role)) pages.push(node);
    else for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return pages.length > 0 ? pages : [tree];
}

/** Whether `node` sits in a page a browser or a web app shows. */
export function inPage(tree: AdNode, node: AdNode): boolean {
  return (pathTo(tree, node) ?? []).some((step) => step !== node && PAGE_ROLES.has(step.role));
}

/** What a window's boxes hold in one read (`boxesHold`). */
export type BoxesHold = "empty" | "text" | "unknown";

/**
 * What stands in the way of a press or a key in a window
 * (`ActHost.windowHolds`): Hide wrote there in a turn still under way
 * (`written`), whatever its boxes read now, else what they hold.
 */
export type WindowHolds = BoxesHold | "written";

/** An address as it is compared: without what a browser's bar leaves out of it (its scheme, `www.`, a closing slash) and with its letters as they read. */
function plainAddress(value: string | undefined): string {
  const bare = (value ?? "").replace(/[\u200b\ufeff]/g, "").trim().replace(/^https?:\/\//i, "").replace(/^www\./i, "").replace(/\/$/, "");
  try {
    return decodeURI(bare);
  } catch {
    return bare;
  }
}

/** Whether a bar holding `shown` shows the address `own` a page tells of itself: the same, or its host alone (Safari). */
const showsAddress = (shown: string | undefined, own: string | undefined): boolean => [plainAddress(own), plainAddress(own).split(/[/?#]/)[0]].includes(plainAddress(shown));

/**
 * What a browser draws around its page, as far as it is known to be no
 * draft: the field its toolbar shows the page's address in (in a toolbar
 * outside the page and above it, in no form or dialog of its own, holding an
 * address and nothing else, the page's when that tells it), that one
 * toolbar, and whether a part stands above the page. Null in a window that
 * shows no page, or more than one, since which one a bar is of is not known
 * then, and in an app that only draws part of itself as one (Slack,
 * a chat with a composer of its own). A link written before the step was
 * asked about, alone in a box of a plain toolbar above a page that tells no
 * address (Chrome's does not on macOS), cannot be told from an address bar.
 */
type BrowserFrame = { address: AdNode; toolbar: AdNode; above: (node: AdNode) => boolean };

/** Whether a node only holds others: a page or a group with no words, nothing to act on it by but being scrolled to, and no ref. */
const isBlank = (node: AdNode): boolean =>
  (PAGE_ROLES.has(node.role) || node.role === "group") && !node.ref_id && !(node.available_actions ?? []).some((action) => action !== "ScrollTo") && ![node.name, node.value, node.description].some((text) => hasWords(text ?? ""));

/** Whether a page's document holds nothing at any depth, in a read that cut none of it. */
const isShell = (page: AdNode): boolean => readWhole(page) && nodesWhere(page, (node) => !isBlank(node)).length === 0;

/**
 * The pages a window shows, each whole: not a frame inside another, nor one
 * that is hidden (another tab's), has no area or lies beside the window.
 * Windows' Aside hands an empty document (`isShell`) where the page itself
 * stands, its bounds a pixel off at a fractional scale: one that covers the
 * same place as the one page that holds something is that page's, not
 * another. Two that both hold something stay two, as does an empty one in a
 * place of its own (a side panel still loading).
 */
function shownPages(tree: AdNode): AdNode[] {
  const walk = (node: AdNode): AdNode[] => {
    if (hiddenByState(node.states)) return [];
    if (!PAGE_ROLES.has(node.role)) return (node.children ?? []).flatMap(walk);
    const { bounds } = node;
    return !bounds || (bounds.width > 1 && bounds.height > 1 && (!tree.bounds || intersect(bounds, tree.bounds))) ? [node] : [];
  };
  const shown = walk(tree);
  const [page, another] = shown.filter((one) => !isShell(one));
  return page && !another ? shown.filter((one) => one === page || !samePlace(one.bounds, page.bounds)) : shown;
}

/** Roles of one entry of a list, a table or an outline, and of a cell in it. */
const ROW_ROLES: ReadonlySet<string> = new Set([...ENTRY_ROLES, "row", "cell"]);

/** Where a part of a window stands for what its boxes are (`standingIn`): in a row the app itself draws in its own list, in a part of its own, or in neither. */
type Standing = "row" | "apart" | null;

/**
 * Where what `node` holds stands, given where `node` does. A page, whose form
 * may stand in any list, a form and a dialog are parts of their own to the
 * last thing in them, so a row in one is none of the app's list's.
 */
const standingIn = (node: AdNode, at: Standing): Standing => (at === "apart" || PAGE_ROLES.has(node.role) || REGION_ROLES.has(node.role) ? "apart" : at === "row" || ROW_ROLES.has(node.role) ? "row" : null);

/**
 * Whether a box is the name a row of the app's own list goes by (a calendar
 * in Calendar's sidebar, a file in a list), which the app lets be edited in
 * place: a one-line box in such a row (`standingIn`) is one, and is no draft,
 * but while the keyboard is in it.
 */
const isRowName = (node: AdNode, at: Standing): boolean => at === "row" && node.role === "textfield" && !isSecure(node) && nodesWhere(node, isFocused).length === 0;

/**
 * Whether a box is an app's own search box with nothing typed in it: one
 * line that hands no value and holds only the button it is searched by,
 * which goes by the box's own name (as macOS draws one). That name is the
 * button's, never words typed there, and what is typed is the box's value.
 */
const isEmptySearch = (node: AdNode): boolean => {
  const inside = node.children ?? [];
  const searches = (child: AdNode): boolean => child.role === "button" && !child.children?.length && hasWords(child.name ?? "") && (child.name ?? "").trim() === (node.name ?? "").trim();
  return node.role === "textfield" && node.value === undefined && !isSecure(node) && !isCut(node) && inside.length === 1 && inside.every(searches);
};

/** The address a browser's own bar shows in this read (`browserFrame`), or null. */
export const barAddress = (tree: AdNode): string | null => browserFrame(tree)?.address.value ?? null;

function browserFrame(tree: AdNode): BrowserFrame | null {
  const pages = shownPages(tree);
  const [page] = pages;
  if (!page || pages.length > 1) return null;
  const above = ({ bounds }: AdNode): boolean => bounds !== undefined && page.bounds !== undefined && bounds.y + bounds.height <= page.bounds.y;
  const walk = (node: AdNode, toolbar: AdNode | null): BrowserFrame | null => {
    if (PAGE_ROLES.has(node.role) || REGION_ROLES.has(node.role)) return null;
    // An address bar Aside gives no size says nothing of where it stands.
    const placed = !node.bounds || node.bounds.height <= 0 || above(node);
    if (toolbar && EDITABLE_ROLES.has(node.role) && placed && isAddress(node.value) && (!isAddress(page.value) || showsAddress(node.value, page.value))) return { address: node, toolbar, above };
    for (const child of node.children ?? []) {
      const found = walk(child, node.role === "toolbar" ? node : toolbar);
      if (found) return found;
    }
    return null;
  };
  return walk(tree, null);
}

/** A pop-up menu's button, which agent-desktop calls a combobox too: pressed, it opens its choices; one with the keyboard in it may be typed into. */
const isMenu = (node: AdNode): boolean => node.role === "combobox" && !isFocused(node) && ["Click", "Expand"].every((action) => (node.available_actions ?? []).includes(action));

/** Whether `node` is the one row of a browser's tabs: it holds the row (a tab list) and is no taller, so only what stands beside the tabs is in it (Chrome's tab search), above the page. */
function isTabRow(node: AdNode, frame: BrowserFrame): boolean {
  const height = node.bounds?.height ?? 0;
  return height > 0 && frame.above(node) && nodesWhere(node, (part) => part.role === "tablist" && (part.bounds?.height ?? 0) >= height).length > 0;
}

/**
 * What the writable boxes of a window hold now, whoever wrote it: `text`
 * when one holds any, a space included; `unknown` when that cannot be told:
 * the read stopped short (its tree incomplete, or any part of it cut at the
 * depth limit, where a box could sit unseen) or a box's value cannot be read
 * (no value, and nothing or only a cut part inside it); `empty` only when
 * every box was read whole and holds nothing but an editor's empty mark.
 * Every box in the window counts, in its page and beside it (an app may draw
 * its messages as a page and its composer itself), but for what is known to
 * be no draft, in a browser's window alone (`browserFrame`): its address
 * bar, and of the boxes that hand no words at all a menu in that bar's own
 * toolbar or in the row of tabs (`isMenu`, `isTabRow`), and a tab's name,
 * which has no size in the tab it is of (as Windows' Aside lists it). In any
 * app's window the name of a row of its own list is none either
 * (`isRowName`), and its own search box with nothing typed in it is empty
 * (`isEmptySearch`). A form or a dialog is a part of its own, wherever it is drawn, and any other
 * box that cannot be read counts. A page hands each box's words as its value
 * or its text runs, so a page's box with neither and nothing inside is an
 * empty one (review S2 of round 3). While a box holds a
 * draft, a click or a key in that window could send it (an unlabelled send
 * button, Space, an app's shortcut), and this round sending is the
 * operator's own (review S4): neither runs then, nor when it cannot be told.
 */
export function boxesHold(snapshot: AdSnapshot): BoxesHold {
  let held: BoxesHold = snapshot.complete ? "empty" : "unknown";
  const frame = browserFrame(snapshot.tree);
  // What `node` sits in: a page, or one of the browser's own parts.
  type Place = "page" | "apart" | "bar" | "tab" | null;
  const placeOf = (node: AdNode, place: Place): Place => {
    if (place === "page" || PAGE_ROLES.has(node.role)) return "page";
    if (!frame || place === "apart" || REGION_ROLES.has(node.role)) return "apart";
    if (place === "tab" || node.role === "tab") return "tab";
    return place === "bar" || node === frame.toolbar || isTabRow(node, frame) ? "bar" : null;
  };
  const walk = (node: AdNode, place: Place, at: Standing) => {
    if (held === "text") return;
    if (isCut(node)) held = "unknown";
    if (isEditable(node) && node !== frame?.address && !isRowName(node, at) && !(place !== "page" && isEmptySearch(node))) {
      const box = readBox(node, place === "page");
      const wordless = node.value === undefined && !node.children?.length && !isSecure(node);
      const sizeless = node.bounds !== undefined && node.bounds.width <= 0 && node.bounds.height <= 0;
      const known = wordless && ((place === "bar" && isMenu(node)) || (place === "tab" && sizeless && !isFocused(node)));
      if (normalizeFieldValue(box.text) !== "") held = "text";
      else if (!box.read && !known) held = "unknown";
    }
    const within = placeOf(node, place);
    for (const child of node.children ?? []) walk(child, within, standingIn(node, at));
  };
  walk(snapshot.tree, null, null);
  return held;
}

/**
 * Whether `read` may have left out a page or a box, so the one a message is
 * written in cannot be picked from what it shows (`findComposer`): it
 * stopped short, or cut a part other than a list's rows that are not loaded.
 */
export const mayHideBox = (read: { complete: boolean; tree: AdNode }): boolean =>
  !read.complete || nodesWhere(read.tree, (node) => node.subtree_truncated === true || (isCut(node) && !LIST_ROLES.has(node.role))).length > 0;

/** Whether `node` has the keyboard focus in the read it is from. */
export const isFocused = (node: AdNode): boolean => (node.states ?? []).includes("focused");

/** Whether the keyboard is in a password box: nothing is written then, and no other box is taken in its place. */
export const focusInSecure = (tree: AdNode): boolean => nodesWhere(tree, (node) => isSecure(node) && nodesWhere(node, isFocused).length > 0).length > 0;

/** Whether `node` is a password box or stands inside one. */
export const inSecure = (tree: AdNode, node: AdNode): boolean => (pathTo(tree, node) ?? [node]).some(isSecure);

/**
 * The box a message is written in, looked for in the whole read tree (a
 * read's element list stops at its cap): the focused box Hide may write
 * into (`isWritable`), inside the window's frame and, in a window that shows
 * a page, inside the page (`boxRoots`), else the
 * bottom-most one shown; never the name of a row (`isRowName`).
 */
export function findComposer(tree: AdNode, windowBounds: AdRect): AdNode | null {
  let focused: AdNode | null = null;
  let bottom: AdNode | null = null;
  const walk = (node: AdNode, at: Standing) => {
    if (node.ref_id && isWritable(node) && insideFrame(node, windowBounds) && !isRowName(node, at)) {
      if (isFocused(node) && !focused) focused = node;
      if (isNodeVisible(node, windowBounds) && (!bottom || (node.bounds?.y ?? 0) >= (bottom.bounds?.y ?? 0))) bottom = node;
    }
    for (const child of node.children ?? []) walk(child, standingIn(node, at));
  };
  for (const root of boxRoots(tree)) walk(root, null);
  return focused ?? bottom;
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

/** Containers of rows, which a scroll in a page means before any other scrolling part. */
const LIST_ROLES: ReadonlySet<string> = new Set(["list", "table", "grid", "outline", "feed", "scrollarea"]);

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

/** Checks whether `node` is currently visible within `windowBounds` and not hidden by its own states (`hiddenByState`). */
export function isNodeVisible(node: AdNode, windowBounds: AdRect): boolean {
  if (!node.bounds || hiddenByState(node.states)) return false;
  if (node.bounds.width <= 1 || node.bounds.height <= 1) return false;
  return (
    node.bounds.x < windowBounds.x + windowBounds.width &&
    node.bounds.x + node.bounds.width > windowBounds.x &&
    node.bounds.y < windowBounds.y + windowBounds.height &&
    node.bounds.y + node.bounds.height > windowBounds.y
  );
}
