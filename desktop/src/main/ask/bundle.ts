// The ask bundle (`web/src/hostAsk.ts`) built from what agent-desktop read at
// the press: its window list entry for the picked window and its snapshot of
// that window. Pure: the screen, the read and the picture come in, the bundle
// goes out, so the format is pinned by a test without a screen.
//
// The rules are report-round3-context's 묶음 규격 and report-round4-region's
// 영역 묶음 규격: text in reading order with roles and bounds, actionable
// elements with bounds, whether each showed on the screen, and, past a cap,
// a fixed drop order with every drop counted.

import { ASK_BUNDLE_VERSION, ASK_LIMITS, type AskBounds, type AskBundle, type AskElement, type AskImage, type AskList, type AskPiece, type AskRect } from "../../../../web/src/hostAsk";
import type { AdNode, AdRect, AdSnapshot, AdWindow } from "./agentDesktop";

/** agent-desktop's action names as the bundle spells them. */
const ACTIONS: Readonly<Record<string, string>> = { Click: "click", SetValue: "set-value", TypeText: "type", Scroll: "scroll", Select: "select", Toggle: "toggle", Expand: "expand", Collapse: "collapse" };
/** agent-desktop's roles folded to the few a reader needs. */
const ROLES: Readonly<Record<string, string>> = { statictext: "text", textfield: "field", textarea: "field", edit: "field", searchfield: "field", radiobutton: "radio", menubutton: "button", switch: "checkbox", option: "item", listitem: "item" };
/** Roles a person presses, types into or changes. */
const CONTROLS = new Set(["button", "textfield", "textarea", "edit", "checkbox", "radiobutton", "combobox", "link", "slider", "menuitem", "tab", "menubutton", "switch", "option", "searchfield"]);
/** Controls a press reaches even when the app lists no action for it. */
const PRESSABLE = new Set(["button", "link", "checkbox", "radiobutton", "tab", "menuitem", "menubutton", "switch", "option", "combobox"]);
/** Controls whose value is what a person typed or chose. */
const VALUED = new Set(["textfield", "textarea", "edit", "combobox", "slider", "searchfield"]);
const KEPT_STATES = new Set(["disabled", "focused", "checked", "selected", "expanded", "readonly", "secure"]);
/** Containers kept as a line of their own, so the reader sees the structure the words sit in. */
const STRUCTURE = new Set(["list", "table", "grid", "outline", "toolbar", "tablist", "dialog", "alert", "heading", "row", "listitem", "article", "webarea"]);
/** Lists whose rows an app may load as they scroll; inside web content nothing says how many there are. */
const ROW_LISTS = new Set(["list", "table", "grid", "outline", "feed"]);
/** An address as an address field shows one: a scheme, or a host with a dot, then anything. */
const URL_SHAPE = /^(https?:\/\/)?[\w-]+(\.[\w-]+)+(:\d+)?(\/\S*)?$/i;
/** A web list shorter than this fits on the screen and is not worth a note; a longer one may have loaded only part of its rows. */
const LOADED_LIST_ROWS = 10;
/** Lists noted at most, the longest first; the rest are counted in `dropped.lists`. */
const NOTED_LISTS = 10;
/** report-round4-region's proposal: an element this much inside a region counts as picked whole. */
const FULL_COVERAGE = 0.8;

export type BundleInput = {
  kind: "window" | "region";
  unit: "point" | "pixel";
  capturedAt: number;
  window: AdWindow & { bounds: AdRect };
  snapshot: AdSnapshot;
  /** The displays' bounds, in `unit`. */
  displays: readonly AdRect[];
  /** The windows in front of the picked one at the press, in `unit`. */
  inFront: readonly AdRect[];
  /** Region picks only, on the whole screen, in `unit`. */
  region?: AdRect;
  image: AskImage | null;
  imageState: AskBundle["completeness"]["image"];
  textState: AskBundle["completeness"]["text"];
};

const clean = (text: string | undefined): string => (text ?? "").replace(/[\u200b\ufeff]/g, "").trim();
const cut = (text: string, max: number): string => (text.length <= max ? text : `${text.slice(0, max)}…(+${text.length - max})`);
const rect = (b: AdRect): AskRect => [Math.round(b.x), Math.round(b.y), Math.round(b.width), Math.round(b.height)];
const area = (b: AdRect): number => Math.max(0, b.width) * Math.max(0, b.height);

function intersect(a: AdRect, b: AdRect): AdRect | null {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const right = Math.min(a.x + a.width, b.x + b.width);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null;
}

const contains = (outer: AdRect, inner: AdRect): boolean => inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height;

/**
 * Whether some of `b` showed at the press: inside the window and a display,
 * and not wholly under one window in front. A piece covered by two windows
 * together still reads as visible; that rare case is not worth a region union.
 */
function shown(b: AdRect | undefined, states: readonly string[], window: AdRect, displays: readonly AdRect[], inFront: readonly AdRect[]): boolean {
  if (!b || states.includes("offscreen") || b.width <= 1 || b.height <= 1) return false;
  const inWindow = intersect(b, window);
  if (!inWindow) return false;
  const onScreen = displays.map((display) => intersect(inWindow, display)).filter((part): part is AdRect => part !== null);
  return onScreen.some((part) => !inFront.some((front) => contains(front, part)));
}

function descendants(node: AdNode): AdNode[] {
  return (node.children ?? []).flatMap((child) => [child, ...descendants(child)]);
}

/** The address a window shows: a web area's own, else an address field's inside a toolbar. */
function addressOf(tree: AdNode): string | null {
  const walk = (node: AdNode, inToolbar: boolean): string | null => {
    const value = clean(node.value);
    if (value && URL_SHAPE.test(value) && (node.role === "webarea" || (inToolbar && VALUED.has(node.role)))) return value;
    for (const child of node.children ?? []) {
      const found = walk(child, inToolbar || node.role === "toolbar");
      if (found) return found;
    }
    return null;
  };
  return walk(tree, false);
}

type Drafted = AskPiece & { structural: boolean };

export function buildBundle(input: BundleInput): AskBundle {
  const win = input.window.bounds;
  const region = input.region;
  const dropped: Record<string, number> = {};
  const drop = (reason: string, count = 1) => (dropped[reason] = (dropped[reason] ?? 0) + count);
  const lists: AskList[] = [];
  const pieces: Drafted[] = [];
  const elements: AskElement[] = [];
  let focus: AskBundle["focus"] = null;

  const bounds = (b: AdRect | undefined): AskBounds | null => (b ? { screen: rect(b), window: rect({ ...b, x: b.x - win.x, y: b.y - win.y }) } : null);

  const visit = (node: AdNode, depth: number, labelAbove: string, inWeb: boolean) => {
    const role = node.role;
    const states = node.states ?? [];
    const kids = node.children ?? [];
    const web = inWeb || role === "webarea";
    if (node.children_count !== undefined && node.children_count > kids.length) {
      lists.push({ role: ROLES[role] ?? role, shown: kids.length, total: node.children_count, range: "complete" });
      drop("rows_not_loaded", node.children_count - kids.length);
    } else if (inWeb && ROW_LISTS.has(role) && kids.length >= LOADED_LIST_ROWS) {
      lists.push({ role: ROLES[role] ?? role, shown: kids.length, total: null, range: "loaded" });
    }
    let coverage: Pick<AskPiece, "coverage" | "covered" | "confidence"> = {};
    if (region && node.bounds && role !== "window") {
      const inside = intersect(node.bounds, region);
      if (!inside) {
        // Nothing of it is in the region: a control or a leaf goes, a container is walked for what is.
        if (kids.length === 0 || CONTROLS.has(role)) drop("outside");
        else for (const child of kids) visit(child, depth, labelAbove, web);
        return;
      }
      const covered = area(node.bounds) > 0 ? area(inside) / area(node.bounds) : 1;
      const full = covered >= FULL_COVERAGE;
      coverage = { coverage: full ? "full" : "partial", covered: Math.round(covered * 100) / 100, confidence: full ? 1 : 0.5 };
    }
    let text = role === "statictext" || role === "text" ? clean(node.value) || clean(node.name) : clean(node.name) || clean(node.description);
    const control = CONTROLS.has(role) && node.ref_id !== undefined;
    // A label inside a control that only repeats the control's name is said once.
    if (text && labelAbove && labelAbove.includes(text) && !control) {
      drop("duplicate");
      text = "";
    }
    const visible = shown(node.bounds, states, win, input.displays, input.inFront);
    const kept = states.filter((state) => KEPT_STATES.has(state)).sort();
    const value = VALUED.has(role) ? clean(node.value) : "";
    let piece: Drafted | null = null;
    if (control) {
      const actions = (node.available_actions ?? []).map((action) => ACTIONS[action]).filter((action): action is string => action !== undefined);
      if (PRESSABLE.has(role) && !actions.includes("click")) actions.unshift("click");
      const element: AskElement = { ref: node.ref_id!, role: ROLES[role] ?? role, name: cut(text, ASK_LIMITS.nameChars), actions, bounds: bounds(node.bounds), visible };
      if (value) element.value = cut(value, ASK_LIMITS.valueChars);
      if (kept.length > 0) element.states = kept;
      elements.push(element);
      if (states.includes("focused")) focus = { ref: element.ref, role: element.role, name: element.name, value: element.value ?? "" };
      piece = { role: element.role, text: cut(text, ASK_LIMITS.pieceChars), depth, ref: element.ref, bounds: element.bounds, visible, structural: false, ...coverage };
      if (element.value) piece.value = element.value;
      if (kept.length > 0) piece.states = kept;
    } else if (text && role !== "window") {
      // A container whose name only repeats the words inside it keeps its place and loses the name.
      const inner = descendants(node).filter((child) => child.role === "statictext" || child.role === "text").map((child) => clean(child.value) || clean(child.name)).filter(Boolean);
      if (kids.length > 0 && inner.length > 0 && inner.every((words) => text.includes(words)) && inner.reduce((sum, words) => sum + words.length, 0) >= text.length * 0.5) {
        drop("duplicate");
        text = "";
      }
      piece = { role: ROLES[role] ?? role, text: cut(text, ASK_LIMITS.pieceChars), depth, bounds: bounds(node.bounds), visible, structural: text === "", ...coverage };
      if (kept.includes("selected")) piece.states = ["selected"];
    } else if (STRUCTURE.has(role) && kids.length > 0) {
      piece = { role: ROLES[role] ?? role, text: "", depth, bounds: bounds(node.bounds), visible, structural: true, ...coverage };
    } else if (kids.length === 0) {
      drop("empty");
    }
    if (piece) pieces.push(piece);
    const below = piece ? depth + 1 : depth;
    for (const child of kids) visit(child, below, control ? text : "", web);
  };
  visit(input.snapshot.tree, 0, "", false);

  let kept = prune(pieces);
  // Over the cap: what did not show goes first, then the oldest lines from the top, never the newest at the bottom, where a composer and the latest messages sit.
  const size = (list: readonly Drafted[]) => list.reduce((sum, piece) => sum + piece.text.length + (piece.value?.length ?? 0), 0);
  if (size(kept) > ASK_LIMITS.textChars) {
    const before = kept.filter((piece) => !piece.structural).length;
    kept = prune(kept.filter((piece) => piece.visible || piece.structural));
    drop("offscreen", before - kept.filter((piece) => !piece.structural).length);
  }
  if (size(kept) > ASK_LIMITS.textChars) {
    const tail: Drafted[] = [];
    let total = 0;
    for (const piece of [...kept].reverse()) {
      const length = piece.text.length + (piece.value?.length ?? 0);
      if (total + length > ASK_LIMITS.textChars) {
        if (!piece.structural) drop("over_budget");
        continue;
      }
      tail.unshift(piece);
      total += length;
    }
    kept = prune(tail);
  }
  let shownElements = elements;
  if (shownElements.length > ASK_LIMITS.elements) {
    const visibleOnly = shownElements.filter((element) => element.visible);
    drop("offscreen_elements", shownElements.length - visibleOnly.length);
    shownElements = visibleOnly;
  }
  if (shownElements.length > ASK_LIMITS.elements) {
    drop("elements", shownElements.length - ASK_LIMITS.elements);
    shownElements = shownElements.slice(-ASK_LIMITS.elements);
  }

  // A list the app reported its total for is noted before a web list, then the longest first.
  const noted = [...lists].sort((a, b) => Number(b.total !== null) - Number(a.total !== null) || b.shown - a.shown);
  if (noted.length > NOTED_LISTS) drop("lists", noted.length - NOTED_LISTS);
  const bundle: AskBundle = {
    v: ASK_BUNDLE_VERSION,
    kind: input.kind,
    unit: input.unit,
    capturedAt: input.capturedAt,
    app: { name: input.snapshot.app || input.window.app_name, pid: input.window.pid },
    window: { id: input.window.id, title: cut(clean(input.window.title), ASK_LIMITS.nameChars), bounds: rect(win), url: addressOf(input.snapshot.tree) },
    focus,
    pieces: kept.map(published),
    elements: shownElements,
    image: input.image,
    completeness: { source: "accessibility", complete: input.snapshot.complete, lists: noted.slice(0, NOTED_LISTS), dropped, text: input.textState, image: input.imageState },
  };
  if (region) bundle.region = { screen: rect(region), window: rect({ ...region, x: region.x - win.x, y: region.y - win.y }) };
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
