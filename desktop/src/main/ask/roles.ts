// How a pick and a bundle read a node of agent-desktop's tree: its role, the
// role a reader is told, whether a person operates it, and whether its states
// say it did not show. One place, so the element a pick names and the pieces
// its bundle holds never call the same node two things (review O2).

import type { AdNode } from "./agentDesktop";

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
