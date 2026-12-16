// The ask bundle (`web/src/hostAsk.ts`) built from what agent-desktop read at
// the press: its window list entry for the picked window and its snapshot of
// that window. Pure: the screen, the read and the picture come in, the bundle
// goes out, so the format is pinned by a test without a screen.
//
// The rules are report-round3-context's 묶음 규격 and report-round4-region's
// 영역 묶음 규격: text in reading order with roles and bounds, actionable
// elements with bounds, whether each showed on the screen, and, past a cap,
// a fixed drop order with every drop counted.

import { ASK_BUNDLE_VERSION, ASK_LIMITS, ASK_TEXT_BUDGET, askBundleText, askPieceLine, type AskBounds, type AskBundle, type AskElement, type AskImage, type AskList, type AskPickedElement, type AskPiece, type AskRect } from "../../../../web/src/hostAsk";
import type { AdNode, AdRect, AdSnapshot, AdWindow } from "./agentDesktop";
import { ENTRY_ROLES, PAGE_ROLES, ROWS_ROLES } from "./act/find";
import { clickable } from "./act/press";
import { findNodeByPath, type PickElement } from "./pick";
import { area, intersect } from "./rect";
import { CONTROL_ROLES, foldRole, nodeRole, ownText, repeatsInnerText, shownAtPress } from "./roles";

/** agent-desktop's action names as the bundle spells them. */
const ACTIONS: Readonly<Record<string, string>> = { Click: "click", SetValue: "set-value", TypeText: "type", Scroll: "scroll", Select: "select", Toggle: "toggle", Expand: "expand", Collapse: "collapse" };
/** Controls a press reaches even when the app lists no action for it. */
const PRESSABLE = new Set(["button", "link", "checkbox", "radiobutton", "tab", "menuitem", "menubutton", "switch", "option", "combobox"]);
/** Controls whose value is what a person typed or chose. */
const VALUED = new Set(["textfield", "textarea", "edit", "combobox", "slider", "searchfield"]);
const KEPT_STATES = new Set(["disabled", "focused", "checked", "selected", "expanded", "readonly", "secure"]);
/** Containers kept as a line of their own, so the reader sees the structure the words sit in. */
const STRUCTURE = new Set(["list", "table", "grid", "outline", "toolbar", "tablist", "dialog", "alert", "heading", "row", "listitem", "article", "webarea"]);
/** Lists whose rows an app may load as they scroll; inside web content nothing says how many there are. */
const ROW_LISTS = new Set(["list", "table", "grid", "outline", "feed"]);
/** An address as an address field shows one: a scheme, or a host with a dot or `localhost`, then anything. */
const URL_SHAPE = /^([a-z][a-z0-9+.-]*:\/\/\S+|([\w-]+(\.[\w-]+)+|localhost)(:\d+)?([/?#]\S*)?)$/i;
/** An address longer than this is cut (a page may carry its whole state in one). */
const URL_CHARS = 2_048;
/** A web list shorter than this fits on the screen and is not worth a note; a longer one may have loaded only part of its rows. */
const LOADED_LIST_ROWS = 10;
/** Lists noted at most, the longest first; the rest are counted in `dropped.lists`. */
const NOTED_LISTS = 10;
/** report-round4-region's proposal: an element this much inside a region counts as picked whole. */
const FULL_COVERAGE = 0.8;

export type BundleInput = {
  kind: "window" | "region" | "element";
  unit: "point" | "pixel";
  capturedAt: number;
  /** When the window's tree was read. */
  readAt: number;
  /** The picked window, `bounds` being its visible frame when `frame` says so. */
  window: AdWindow & { bounds: AdRect };
  frame: AskBundle["window"]["frame"];
  snapshot: AdSnapshot;
  /** The displays' bounds, in `unit`. */
  displays: readonly AdRect[];
  /** The windows in front of the picked one at the press, in `unit`. */
  inFront: readonly AdRect[];
  /** Region picks only, on the whole screen, in `unit`. */
  region?: AdRect;
  /** Element picks only: the hit-tested element resolved from `snapshot.tree`. */
  picked?: PickElement;
  image: AskImage | null;
  imageState: AskBundle["completeness"]["image"];
  textState: AskBundle["completeness"]["text"];
};

const clean = (text: string | undefined): string => (text ?? "").replace(/[\u200b\ufeff]/g, "").trim();
const rect = (b: AdRect): AskRect => [Math.round(b.x), Math.round(b.y), Math.round(b.width), Math.round(b.height)];


/** Whether `value` is an address and nothing else. */
export const isAddress = (value: string | undefined): boolean => URL_SHAPE.test(clean(value));

/** The address a window shows: a web area's own, else an address field's inside a toolbar. */
export function addressOf(tree: AdNode): string | null {
  const walk = (node: AdNode, inToolbar: boolean): string | null => {
    const value = clean(node.value);
    if (isAddress(value) && (node.role === "webarea" || (inToolbar && VALUED.has(node.role)))) return value;
    for (const child of node.children ?? []) {
      const found = walk(child, inToolbar || node.role === "toolbar");
      if (found) return found;
    }
    return null;
  };
  return walk(tree, false);
}

type Drafted = AskPiece & { structural: boolean };

/** An element given to the reader, with the line that shows it and the node it was read from. */
type Offered = { element: AskElement; piece: Drafted; node: AdNode; lands: AdNode | undefined };

/** Room for the note of what the last cut left out, which the head measured before it does not hold yet. */
const NOTE_BYTES = 64;
const utf8Bytes = (text: string): number => Buffer.byteLength(text, "utf8");

/** How much of an element a part inside it covers, across and down, to be that element to a person (a row and the part filling it). */
const COVERS = 0.9;

/**
 * Whether `inner` lies in `outer` and covers nearly all of it, by where each
 * stands: their overlap is at least `COVERS` of `outer`'s width and of its
 * height, and of `inner`'s own, so a part beside the row or larger than it
 * is not the row.
 */
function covers(inner: AdRect | undefined, outer: AdRect | undefined): boolean {
  const both = inner && outer && outer.width > 0 && outer.height > 0 && inner.width > 0 && inner.height > 0 ? intersect(inner, outer) : null;
  return both !== null && [both.width / outer!.width, both.height / outer!.height, both.width / inner!.width, both.height / inner!.height].every((share) => share >= COVERS);
}

/** Whether `node` is a part that only takes a click: no name, and no role of a control or an entry of its own. */
const isPart = (node: AdNode, role: string, inList: boolean): boolean => !CONTROL_ROLES.has(role) && !ENTRY_ROLES.has(role) && !inList && unnamed(node) && clickable(node);

/** Where a click on `element` (not a control) lands: the largest part inside it that only takes a click and covers it, if any. */
function landsOn(element: AdNode, panes: ReadonlySet<AdNode>): AdNode | undefined {
  let best: AdNode | undefined;
  const walk = (node: AdNode, inList: boolean) => {
    for (const child of node.children ?? []) {
      const role = nodeRole(child);
      if (child.ref_id !== undefined && !panes.has(child) && isPart(child, role, inList) && covers(child.bounds, element.bounds) && (!best || area(child.bounds!) > area(best.bounds!))) best = child;
      walk(child, ROWS_ROLES.has(role));
    }
  };
  walk(element, ROWS_ROLES.has(nodeRole(element)));
  return best;
}

const unnamed = (node: AdNode): boolean => clean(node.name) === "" && clean(node.description) === "";

/** The parts of `tree` that stand inside a list, each with the nearest list it stands in: one walk, for the whole read. */
function listedOf(tree: AdNode): ReadonlyMap<AdNode, AdNode> {
  const listed = new Map<AdNode, AdNode>();
  const walk = (node: AdNode, list: AdNode | undefined): void => {
    if (list) listed.set(node, list);
    for (const child of node.children ?? []) walk(child, ROWS_ROLES.has(node.role) ? node : list);
  };
  walk(tree, undefined);
  return listed;
}

/** The parts of `tree` that hold a list or a page somewhere inside them: one walk, for the whole read. */
function panesOf(tree: AdNode): ReadonlySet<AdNode> {
  const panes = new Set<AdNode>();
  const walk = (node: AdNode): boolean => {
    let holds = false;
    for (const child of node.children ?? []) if (walk(child) || ROWS_ROLES.has(child.role) || PAGE_ROLES.has(child.role)) holds = true;
    if (holds) panes.add(node);
    return holds;
  };
  walk(tree);
  return panes;
}

/**
 * What of the window a person presses, by its ref: a control, an entry of a
 * list (a row, an item, whatever a list holds, since macOS reads a page's
 * entry as a plain group), or anything else the reader says takes a click,
 * such as a page's row drawn as a plain group. Never the window, a page or a
 * list itself, which are pressed through what they hold; and never a part
 * with no name that a person does not read as one thing: one whose only part
 * is given already (a wrapper), or one of `panes`, which holds a list or a page.
 */
function isOffered(node: AdNode, role: string, inList: boolean, panes: ReadonlySet<AdNode>): boolean {
  if (node.ref_id === undefined || role === "window" || PAGE_ROLES.has(role) || ROWS_ROLES.has(role)) return false;
  if (CONTROL_ROLES.has(role) || ENTRY_ROLES.has(role) || inList) return true;
  if (!clickable(node)) return false;
  return !unnamed(node) || (!panes.has(node) && !wraps(node, panes));
}

/** Whether `node`'s only part, down a line of only parts, is one given already (`isOffered`). */
function wraps(node: AdNode, panes: ReadonlySet<AdNode>): boolean {
  const kids = node.children ?? [];
  if (kids.length !== 1) return false;
  const only = kids[0]!;
  return isOffered(only, nodeRole(only), ROWS_ROLES.has(nodeRole(node)), panes) || wraps(only, panes);
}

/** Whether any ancestor along `path` in `tree` is a `webarea` (so element subtrees keep web-list semantics). */
function ancestorInWeb(tree: AdNode, id: string): boolean {
  if (!id) return tree.role === "webarea";
  let current: AdNode | undefined = tree;
  if (current.role === "webarea") return true;
  for (const part of id.split(".")) {
    current = current?.children?.[Number(part)];
    if (!current) return false;
    if (current.role === "webarea") return true;
  }
  return false;
}

export function buildBundle(input: BundleInput): AskBundle {
  const win = input.window.bounds;
  const region = input.region;
  const picked = input.kind === "element" ? input.picked : undefined;
  const dropped: Record<string, number> = {};
  const drop = (reason: string, count = 1) => (dropped[reason] = (dropped[reason] ?? 0) + count);
  const lists: AskList[] = [];
  const pieces: Drafted[] = [];
  const elements: AskElement[] = [];
  // The elements that stand in a list, with that list (`listedOf`).
  const inLists = new Map<AskElement, AdNode>();
  let focus: AskBundle["focus"] = null;

  // A text past its cap keeps its first characters and an ellipsis, within the cap, and the cut is counted.
  const cut = (text: string, max: number): string => {
    if (text.length <= max) return text;
    drop("cut");
    return `${text.slice(0, max - 1)}…`;
  };
  const bounds = (b: AdRect | undefined): AskBounds | null => (b ? { screen: rect(b), window: rect({ ...b, x: b.x - win.x, y: b.y - win.y }) } : null);

  // The words inside `node` as its lines would say them: in a region, only what lies in it, as `visit` keeps it.
  const wordsShown = (node: AdNode): string =>
    (node.children ?? []).map((child) => (!region || (child.bounds !== undefined && intersect(child.bounds, region) !== null) ? ownText(child, nodeRole(child)) : "") + wordsShown(child)).join("");
  // `outer`: the nearest element given above `node`, which a part with no name of its own at the same place is one with.
  const visit = (node: AdNode, depth: number, labelAbove: string, inWeb: boolean, inList: boolean, outer: Offered | null) => {
    const role = nodeRole(node);
    const states = node.states ?? [];
    const kids = node.children ?? [];
    const web = inWeb || role === "webarea";
    if (node.children_count !== undefined && node.children_count > kids.length) {
      lists.push({ role: foldRole(role), shown: kids.length, total: node.children_count, range: "complete" });
      drop("rows_not_loaded", node.children_count - kids.length);
    } else if (inWeb && ROW_LISTS.has(role) && kids.length >= LOADED_LIST_ROWS) {
      lists.push({ role: foldRole(role), shown: kids.length, total: null, range: "loaded" });
    }
    let coverage: Pick<AskPiece, "coverage" | "covered" | "confidence"> = {};
    if (region && !node.bounds && role !== "window") {
      // With no place on the screen it cannot be shown to lie in the region: a control or a leaf is left out and counted, a container walked.
      if (kids.length === 0 || CONTROL_ROLES.has(role)) drop("unplaced");
      else for (const child of kids) visit(child, depth, labelAbove, web, ROWS_ROLES.has(role), outer);
      return;
    }
    if (region && node.bounds && role !== "window") {
      const inside = intersect(node.bounds, region);
      if (!inside) {
        // Nothing of it is in the region: a control or a leaf goes, a container is walked for what is.
        if (kids.length === 0 || CONTROL_ROLES.has(role)) drop("outside");
        else for (const child of kids) visit(child, depth, labelAbove, web, ROWS_ROLES.has(role), outer);
        return;
      }
      const covered = area(node.bounds) > 0 ? area(inside) / area(node.bounds) : 1;
      const full = covered >= FULL_COVERAGE;
      coverage = { coverage: full ? "full" : "partial", covered: Math.round(covered * 100) / 100, confidence: full ? 1 : 0.5 };
    }
    let text = clean(ownText(node, role));
    let control = isOffered(node, role, inList, panes);
    // A part with no name that only takes a click, inside an element given above it, is part of that element: inside
    // a control always, inside a row or another part only when it covers it (`covers`). The row is pressed at the largest
    // such part, where a click on it lands (`landsOn`), since a press on a part reaches what holds it and not the other way.
    if (node.ref_id !== undefined && outer && isPart(node, role, inList) && (CONTROL_ROLES.has(outer.node.role) || covers(node.bounds, outer.node.bounds))) {
      control = false;
      if (node === outer.lands) {
        outer.element.ref = node.ref_id!;
        outer.piece.ref = node.ref_id!;
        if (focus !== null && focus.ref === outer.node.ref_id) focus.ref = node.ref_id!;
      }
    }
    // A label inside a control that only repeats the control's name is said once.
    if (text && labelAbove && labelAbove.includes(text) && !control) {
      drop("duplicate");
      text = "";
    }
    const visible = shownAtPress(node.bounds, states, win, input.displays, input.inFront);
    const kept = states.filter((state) => KEPT_STATES.has(state)).sort();
    const value = VALUED.has(role) ? clean(node.value) : "";
    let piece: Drafted | null = null;
    let offered: Offered | null = null;
    if (control) {
      const actions = (node.available_actions ?? []).map((action) => ACTIONS[action]).filter((action): action is string => action !== undefined);
      if (PRESSABLE.has(role) && !actions.includes("click")) actions.unshift("click");
      // One with no name is called by the words in it, as a person reads it, and its line says them for the lines
      // below it, which are then not said again (`labelAbove`): its words count once against the text cap.
      if (!text) text = clean(wordsShown(node)).replace(/\s+/g, " ");
      const element: AskElement = { ref: node.ref_id!, role: foldRole(role), name: cut(text, ASK_LIMITS.nameChars), actions, bounds: bounds(node.bounds), visible };
      if (value) element.value = cut(value, ASK_LIMITS.valueChars);
      if (kept.length > 0) element.states = kept;
      elements.push(element);
      const list = listed.get(node);
      if (list) inLists.set(element, list);
      if (states.includes("focused")) focus = { ref: element.ref, role: element.role, name: element.name, value: element.value ?? "" };
      piece = { role: element.role, text: cut(text, ASK_LIMITS.pieceChars), depth, ref: element.ref, bounds: element.bounds, visible, structural: false, ...coverage };
      if (element.value) piece.value = element.value;
      if (kept.length > 0) piece.states = kept;
      offered = { element, piece, node, lands: CONTROL_ROLES.has(role) ? undefined : landsOn(node, panes) };
    } else if (text && role !== "window") {
      // A container whose name only repeats the words inside it keeps its place and loses the name.
      if (repeatsInnerText(node, text)) {
        drop("duplicate");
        text = "";
      }
      piece = { role: foldRole(role), text: cut(text, ASK_LIMITS.pieceChars), depth, bounds: bounds(node.bounds), visible, structural: text === "", ...coverage };
      if (kept.includes("selected")) piece.states = ["selected"];
    } else if (STRUCTURE.has(role) && kids.length > 0) {
      piece = { role: foldRole(role), text: "", depth, bounds: bounds(node.bounds), visible, structural: true, ...coverage };
    } else if (kids.length === 0) {
      drop("empty");
    }
    if (piece) pieces.push(piece);
    const below = piece ? depth + 1 : depth;
    // A part with no line of its own passes on the words above it, so a label two parts down is said once too.
    for (const child of kids) visit(child, below, control ? text : piece ? "" : labelAbove, web, ROWS_ROLES.has(role), offered ?? outer);
  };
  const root = picked ? findNodeByPath(input.snapshot.tree, picked.id) : input.snapshot.tree;
  // The element was found in this same snapshot, so its path always resolves; one that does not is a host bug, not a smaller pick.
  if (!root) throw new Error("the picked element is not in the snapshot it was found in");
  const panes = panesOf(root);
  const listed = listedOf(root);
  const rootInWeb = picked ? ancestorInWeb(input.snapshot.tree, picked.id) : false;
  visit(root, 0, "", rootInWeb, false, null);

  // Over a cap: what did not show goes first, from the top, then the oldest lines from the top, never the newest at
  // the bottom, where a composer and the latest messages sit; a window whose text is all off screen keeps its newest.
  // What is cut is measured as it is kept: a structural line counts only while a line under it stays (`prune`), and
  // the fewest lines go, found by halving, each line measured once.
  const trim = (from: Drafted[], cost: (piece: Drafted) => number, max: number, reason: string): Drafted[] => {
    const costs = new Map(from.map((piece) => [piece, cost(piece)]));
    const sum = (pieces: readonly Drafted[]): number => pieces.reduce((total, piece) => total + costs.get(piece)!, 0);
    if (sum(from) <= max) return from;
    // What did not show goes first, from the top, then what showed, the oldest first; the last line never goes.
    const order = [...from.filter((piece) => !piece.structural && !piece.visible), ...from.filter((piece) => !piece.structural && piece.visible)].slice(0, -1);
    const without = (count: number): Drafted[] => {
      const gone = new Set(order.slice(0, count));
      return prune(from.filter((piece) => !gone.has(piece)));
    };
    let low = 0;
    let high = order.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (sum(without(middle)) <= max) high = middle;
      else low = middle + 1;
    }
    for (const piece of order.slice(0, low)) drop(piece.visible ? reason : "offscreen");
    return without(low);
  };
  const kept = trim(prune(pieces), (piece) => piece.text.length + (piece.value?.length ?? 0), ASK_LIMITS.textChars, "over_budget");
  // Over the element cap: what did not show goes first, from the end; then what stands in a list, a scroll of which
  // brings it back, from the list that holds the most, its oldest first (from the top), as the text cap keeps a
  // chat's newest lines; then the end of the rest. A window's own controls outside every list (a composer's send, its
  // toolbars, its tabs) are reached no other way, and the composer stands last in a chat window.
  const shownElements = [...elements];
  while (shownElements.length > ASK_LIMITS.elements) {
    const hidden = shownElements.findLastIndex((element) => !element.visible);
    if (hidden < 0) break;
    shownElements.splice(hidden, 1);
    drop("offscreen_elements");
  }
  const perList = new Map<AdNode, number>();
  for (const element of shownElements) {
    const list = inLists.get(element);
    if (list) perList.set(list, (perList.get(list) ?? 0) + 1);
  }
  while (shownElements.length > ASK_LIMITS.elements && perList.size > 0) {
    const [longest] = [...perList].reduce((most, one) => (one[1] > most[1] ? one : most));
    shownElements.splice(shownElements.findIndex((element) => inLists.get(element) === longest), 1);
    const left = perList.get(longest)! - 1;
    if (left > 0) perList.set(longest, left);
    else perList.delete(longest);
    drop("elements");
  }
  if (shownElements.length > ASK_LIMITS.elements) {
    drop("elements", shownElements.length - ASK_LIMITS.elements);
    shownElements.length = ASK_LIMITS.elements;
  }
  // A line keeps a ref only for an element given: no more refs are handed than the element cap allows.
  const given = new Set(shownElements.map((element) => element.ref));
  for (const piece of kept) if (piece.ref !== undefined && !given.has(piece.ref)) delete piece.ref;

  // A list the app reported its total for is noted before a web list, then the longest first.
  const noted = [...lists].sort((a, b) => Number(b.total !== null) - Number(a.total !== null) || b.shown - a.shown);
  if (noted.length > NOTED_LISTS) drop("lists", noted.length - NOTED_LISTS);
  const address = addressOf(input.snapshot.tree);
  const bundle: AskBundle = {
    v: ASK_BUNDLE_VERSION,
    kind: input.kind,
    unit: input.unit,
    capturedAt: input.capturedAt,
    readAt: input.readAt,
    app: { name: cut(input.snapshot.app || input.window.app_name, ASK_LIMITS.nameChars), pid: input.window.pid },
    window: { id: input.window.id, title: cut(clean(input.window.title), ASK_LIMITS.nameChars), bounds: rect(win), frame: input.frame, url: address === null ? null : cut(address, URL_CHARS) },
    focus,
    pieces: kept.map(published),
    elements: shownElements,
    image: input.image,
    completeness: { source: "accessibility", complete: input.snapshot.complete, lists: noted.slice(0, NOTED_LISTS), dropped, text: input.textState, image: input.imageState },
  };
  if (region) bundle.region = { screen: rect(region), window: rect({ ...region, x: region.x - win.x, y: region.y - win.y }) };
  if (picked) {
    const lines = kept
      .map((piece) => (piece.value && piece.value !== piece.text ? (piece.text ? `${piece.text}: ${piece.value}` : piece.value) : piece.text))
      .filter((line) => line.length > 0);
    const subtreeText = lines.length > 0 ? lines.join("\n") : picked.snippet || picked.name;
    const pickedElement: AskPickedElement = {
      ...(picked.ref ? { ref: picked.ref } : {}),
      role: picked.role,
      name: cut(picked.name, ASK_LIMITS.nameChars),
      text: cut(subtreeText, ASK_LIMITS.textChars),
      bounds: { screen: rect(picked.bounds), window: rect({ ...picked.bounds, x: picked.bounds.x - win.x, y: picked.bounds.y - win.y }) },
      fullyVisible: picked.fullyVisible,
    };
    bundle.picked = pickedElement;
  }
  // Last, once: the text a conversation is handed (`askBundleText`) is cut to its budget, well under the core's cap,
  // by the same order as the text cap (what did not show, then the oldest), and its notes say how much went.
  const head = utf8Bytes(askBundleText({ ...bundle, pieces: [], ...(bundle.picked ? { picked: { ...bundle.picked, text: "" } } : {}) })) + NOTE_BYTES;
  const fitted = trim(kept, (piece) => utf8Bytes(askPieceLine(published(piece))) + 1, ASK_TEXT_BUDGET - head, "over_bytes");
  if (fitted !== kept) bundle.pieces = fitted.map(published);
  return bundle;
}

/** A drafted piece without the builder's own mark. */
function published(draft: Drafted): AskPiece {
  const piece: AskPiece & { structural?: boolean } = { ...draft };
  delete piece.structural;
  return piece;
}

/** Drops structural lines with nothing under them, the way an empty folder is left out of a listing. */
function prune(pieces: readonly Drafted[]): Drafted[] {
  const out: Drafted[] = [];
  for (const piece of [...pieces].reverse()) {
    const next = out[0];
    if (piece.structural && (!next || next.depth <= piece.depth)) continue;
    out.unshift(piece);
  }
  return out;
}
