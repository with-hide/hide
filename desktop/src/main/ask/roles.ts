// How a pick and a bundle read a node of agent-desktop's tree: its role, the
// role a reader is told, whether a person operates it, whether it showed at
// the press, and whether its name only repeats the words inside it. One place, so the element a pick names and the pieces
// its bundle holds never call the same node two things (review O2).

import type { AdNode, AdRect } from "./agentDesktop";
import { contains, intersect } from "./rect";

/**
 * A node's role: a web heading is `heading` on macOS, and on Windows
 * `statictext` with the subrole `heading`, which is the heading all the same.
 */
export function nodeRole(node: AdNode): string {
  return node.subrole === "heading" ? "heading" : node.role;
}

/** agent-desktop's roles folded to the few a reader needs; any other role is told as it is. */
const FOLDED: Readonly<Record<string, string>> = {
  statictext: "text",
  textfield: "field",
  textarea: "field",
  edit: "field",
  searchfield: "field",
  timefield: "field",
  datefield: "field",
  radiobutton: "radio",
  menubutton: "button",
  disclosure: "button",
  switch: "checkbox",
  option: "item",
  listitem: "item",
  treeitem: "item",
  listbox: "list",
  outline: "list",
  grid: "table",
};

export function foldRole(role: string): string {
  return FOLDED[role] ?? role;
}

/** Roles a person presses, types into or changes. */
export const CONTROL_ROLES: ReadonlySet<string> = new Set([
  "button",
  "menubutton",
  "disclosure",
  "link",
  "textfield",
  "textarea",
  "edit",
  "searchfield",
  "timefield",
  "datefield",
  "checkbox",
  "switch",
  "radiobutton",
  "combobox",
  "slider",
  "incrementor",
  "tab",
  "menuitem",
  "option",
  "colorwell",
]);

/** Whether a node's own states say it was not on the screen, whatever its bounds. */
export function hiddenByState(states: readonly string[] | undefined): boolean {
  return (states ?? []).some((state) => state === "offscreen" || state === "invisible" || state === "hidden");
}

/**
 * Whether some of `b` showed at the press: not hidden by its states, inside the
 * window and a display, and not wholly under one window in front. A part
 * covered by two windows together still reads as shown; that rare case is not
 * worth a region union.
 */
export function shownAtPress(b: AdRect | undefined, states: readonly string[] | undefined, window: AdRect, displays: readonly AdRect[], inFront: readonly AdRect[]): boolean {
  if (!b || hiddenByState(states) || b.width <= 1 || b.height <= 1) return false;
  const inWindow = intersect(b, window);
  if (!inWindow) return false;
  const onScreen = displays.map((display) => intersect(inWindow, display)).filter((part): part is AdRect => part !== null);
  return onScreen.some((part) => !inFront.some((front) => contains(front, part)));
}

const clean = (text: string | undefined): string => (text ?? "").replace(/[\u200b\ufeff]/g, "").trim();

/** Whether `node` is a run of text, whose words are its value or else its name. */
export const isTextRole = (role: string): boolean => role === "statictext" || role === "text";

/**
 * The words a node shows, as written (not trimmed): a text run's value, or
 * its name when the value holds none; any other node's name, or else its
 * description (`role` as the reader names it, a heading's included). The one reading of a node's words, for a bundle's lines and
 * for what a box holds (`act/ladders.ts`), so the two never disagree.
 */
export function ownText(node: AdNode, role = node.role): string {
  // A run's value is its words whenever it holds any character, a lone space included: a box's text is its runs joined as written.
  if (isTextRole(role)) return (node.value ?? "").replace(/[\u200b\ufeff]/g, "") ? (node.value ?? "") : (node.name ?? "");
  return clean(node.name) ? (node.name ?? "") : (node.description ?? "");
}

/**
 * The words inside `node`, as a bundle's lines under it show them: each
 * descendant's own words (`ownText`) in reading order, joined as written.
 * The one reading of what a box holds (`act/ladders.ts`, `readBox`), so a
 * box whose words sit in a nested run or in a link's name is never read as
 * an empty one.
 */
export function innerText(node: AdNode): string {
  return (node.children ?? []).map((child) => ownText(child, nodeRole(child)) + innerText(child)).join("");
}

function texts(node: AdNode): string[] {
  return (node.children ?? []).flatMap((child) => [...(isTextRole(child.role) ? [clean(ownText(child))] : []), ...texts(child)]).filter(Boolean);
}

/** Whether a container's own name only repeats the words inside it, so a reader is told them once. */
export function repeatsInnerText(node: AdNode, name: string): boolean {
  if (!name || (node.children ?? []).length === 0) return false;
  const inner = texts(node);
  return inner.length > 0 && inner.every((words) => name.includes(words)) && inner.reduce((sum, words) => sum + words.length, 0) >= name.length * 0.5;
}
