// Who an element of a read is, where it stands, and how it is told again in
// the next read. One rule for every act: what is written, pressed or sent to
// is the one element that is it for sure, never the nearest to it.

import type { AdNode, AdRect } from "../agentDesktop";
import { contains } from "../rect";
import { hiddenByState, innerText } from "../roles";
import type { ElementIdentity } from "./contract";

/** Roles of the page a browser or a web app shows (a web area on macOS, a document on Windows). */
export const PAGE_ROLES: ReadonlySet<string> = new Set(["webarea", "document"]);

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

/** Every node of `tree` that `matches`, in order: the one walk each way of finding an element goes by. */
export function nodesWhere(tree: AdNode, matches: (node: AdNode) => boolean): AdNode[] {
  return [...(matches(tree) ? [tree] : []), ...(tree.children ?? []).flatMap((child) => nodesWhere(child, matches))];
}

/** Whether `node` sits in a page a browser or a web app shows. */
export function inPage(tree: AdNode, node: AdNode): boolean {
  return (pathTo(tree, node) ?? []).some((step) => step !== node && PAGE_ROLES.has(step.role));
}

/** Whether `node` has the keyboard focus in the read it is from. */
export const isFocused = (node: AdNode): boolean => (node.states ?? []).includes("focused");

/** Whether the read left part of `node`'s children out: cut at its depth limit, or rows not loaded. */
export const isCut = (node: AdNode): boolean => node.subtree_truncated === true || (node.children_count ?? 0) > (node.children ?? []).length;

/** Whether the read gave all of what is inside `node`, at every depth. */
export const readWhole = (node: AdNode): boolean => !isCut(node) && (node.children ?? []).every(readWhole);

/**
 * Whether a read of a window is all of it. One that is not, whatever cut it
 * (its time, its depth limit, rows not loaded), only leaves things out: what
 * it shows is so, and what it does not show is not known to be gone, wherever
 * the cut part says it stands, since a part need not hold all that is in it.
 */
export const isWhole = (read: { complete: boolean; tree: AdNode }): boolean => read.complete && readWhole(read.tree);

/** Roles that take typed words: what is in one is what is written, never who it is. */
const WRITTEN_ROLES: ReadonlySet<string> = new Set(["textfield", "textarea", "edit", "searchfield", "combobox"]);

/**
 * What an element is called when it is told again: its name, or, for a part
 * with no name or description that takes a click and neither words nor a
 * scroll (a page's row drawn as a plain group, the part of a list's entry a
 * click lands on), the words in it, as a person reads it and as an agent is
 * told it; else the many wrappers with no name around it at the same place
 * would be it too.
 */
export function calledAs(node: ElementIdentity & Partial<Pick<AdNode, "available_actions" | "children" | "value">>): string {
  const name = (node.name ?? "").trim();
  if (name || (node.description ?? "").trim() || node.value !== undefined || WRITTEN_ROLES.has(node.role)) return name;
  const actions = node.available_actions ?? [];
  // What scrolls (a list, a scroll area) changes its words with each scroll, and is told by its place (`followList`).
  if (!actions.includes("Click") || ["TypeText", "SetValue", "Scroll"].some((action) => actions.includes(action)) || ROWS_ROLES.has(node.role) || node.role === "scrollarea") return name;
  return innerText(node as AdNode).replace(/[\u200b\ufeff]/g, "").replace(/\s+/g, " ").trim();
}

/**
 * The nodes of `tree` that could be `like`: its role, what it is called
 * (`calledAs`) and its description. The one rule of who an element is; a
 * caller adds where it stands.
 */
export function alike(tree: AdNode, like: ElementIdentity): AdNode[] {
  const name = calledAs(like);
  const description = (like.description ?? "").trim();
  return nodesWhere(tree, (node) => node.role === like.role && (node.description ?? "").trim() === description && calledAs(node) === name);
}

/** Whether `a` and `b` cover the same place: their overlap is at least half of the smaller one. */
export function samePlace(a: AdRect | undefined, b: AdRect | undefined): boolean {
  if (!a || !b) return false;
  const w = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
  if (w <= 0 || h <= 0) return false;
  return w * h >= 0.5 * Math.min(a.width * a.height, b.width * b.height);
}

/** Parts drawn as one thing of their own: a form, and what is drawn over the window. */
export const REGION_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "sheet", "alert", "form", "popover", "menu"]);

/** Parts a box is sent from alone: each of those, and a search. */
export const SENT_ALONE: ReadonlySet<string> = new Set([...REGION_ROLES, "search"]);

/** One entry of a list, a table or an outline: a box in it is its own, as a row's name is. */
export const ENTRY_ROLES: ReadonlySet<string> = new Set(["listitem", "treeitem", "option", "row"]);

/** Parts whose children are entries of one list: what people say, or an app's rows; a pane that only scrolls is none. */
export const ROWS_ROLES: ReadonlySet<string> = new Set(["list", "listbox", "table", "grid", "outline", "feed", "log"]);

/** The entry of a list the end of `line` sits in, the nearest one: one by its kind, or whatever a list holds, since macOS reads a page's list entry as a plain group. */
export const entryAround = (line: readonly AdNode[]): AdNode | undefined =>
  line.filter((node, index) => ENTRY_ROLES.has(node.role) || (index > 0 && ROWS_ROLES.has(line[index - 1]!.role))).at(-1);

/** Every entry of the lists in `tree` (`entryAround`). */
export function entriesIn(tree: AdNode, inList = false): AdNode[] {
  const inside = (tree.children ?? []).flatMap((child) => entriesIn(child, ROWS_ROLES.has(tree.role)));
  return inList || ENTRY_ROLES.has(tree.role) ? [tree, ...inside] : inside;
}

/**
 * The element acted on, found again in a fresh read: the one node of its
 * role, name and description that covers the same place, and, with `frame`,
 * stands wholly inside the window as it is now (`insideFrame`). A node that
 * holds another of its own role, name and place is one element drawn twice
 * (YouTube's side links hold a part named as they are), and the outer one,
 * which the read lists first, stands for it. Anything else (it is gone, it
 * moved away, another of the same name covers the place beside it, or a box
 * of another name took its place) is undefined, and no write, Return or
 * physical point goes to it.
 */
export function findSameNode(afterTree: AdNode, before: ElementIdentity, frame?: AdRect): AdNode | undefined {
  const found = alike(afterTree, before).filter((node) => samePlace(node.bounds, before.bounds) && (!frame || insideFrame(node, frame)));
  const outer = found.filter((node) => !found.some((other) => other !== node && holdsNode(other, node)));
  return outer.length === 1 ? outer[0] : undefined;
}

/** Whether `node` is somewhere inside `tree`. */
function holdsNode(tree: AdNode, node: AdNode): boolean {
  return (tree.children ?? []).some((child) => child === node || holdsNode(child, node));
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
 * part of a scrolling page moves with each scroll; place only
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
