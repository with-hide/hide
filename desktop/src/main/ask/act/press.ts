// What a press lands on: which nodes take one, and which hard-to-undo act a
// control is called by.

import type { AdNode } from "../agentDesktop";
import { repeatsInnerText } from "../roles";
import { namedAlone, namedIn, plain, type FinalKind } from "./finalWords";

/** Roles a press acts on: one of these is never written into, whatever values it takes. */
export const PRESSED_ROLES: ReadonlySet<string> = new Set(["button", "menubutton", "disclosure", "link", "tab", "menuitem", "option", "listitem", "treeitem"]);

/**
 * Controls a press on which goes somewhere or picks something, and so sends
 * no box's words: a link, an entry of a list, a tab, a menu's item. A button,
 * and anything else whose kind says nothing of it, may.
 */
export const CHOOSING_ROLES: ReadonlySet<string> = new Set(["link", "row", "listitem", "treeitem", "option", "tab", "menuitem"]);

/** Whether a read says `node` can be clicked. */
export const clickable = (node: AdNode): boolean => (node.available_actions ?? []).includes("Click");

/** Whether `node` takes a press, whatever it is called. */
export const takesPress = (node: AdNode): boolean => PRESSED_ROLES.has(node.role) || clickable(node);

/** Roles of one entry of a list, which a reader names by the words in it. */
const ENTRY_ROLES: ReadonlySet<string> = new Set(["listitem", "treeitem", "option"]);

/** States of a control that opens or folds a part of its own. */
const OPENING_STATES: ReadonlySet<string> = new Set(["haspopup", "expanded", "collapsed"]);

/**
 * Whether a press on `node` only opens something, whatever it is called: a
 * menu, a part it folds, or the dialog an ellipsis after its name promises
 * on macOS and Windows alike.
 */
export const opens = (node: AdNode): boolean =>
  node.role === "menubutton" || node.role === "disclosure" || (node.states ?? []).some((state) => OPENING_STATES.has(state)) || /(…|\.\.\.)$/.test(plain(node.name));

/** The hard-to-undo act `node` itself is called by. What goes somewhere or picks something is one only when its label is that act alone; a tab never is. */
export function namedAct(node: AdNode): FinalKind | null {
  if (node.role === "tab" || opens(node)) return null;
  const named = CHOOSING_ROLES.has(node.role) && node.role !== "menuitem" ? namedAlone : namedIn;
  return named(node.name) ?? named(node.description);
}

/**
 * The hard-to-undo act a press on the last of `line` (the nodes from the
 * window down to it) is called by, and the control called so: itself, or
 * anything it sits in that takes a press, since the press reaches that too.
 * A list's entry that cannot be clicked itself and is only named by the
 * words in it (a message that says "send") speaks of nothing, and a control
 * that only opens something does nothing it is called by.
 */
export function namedFinal(line: readonly AdNode[]): { kind: FinalKind; node: AdNode } | null {
  const pressed = line.at(-1);
  if (!pressed || opens(pressed)) return null;
  for (const node of [...line].reverse()) {
    const kind = namedAct(node);
    if (!kind) continue;
    if (node === pressed) return { kind, node };
    const entry = ENTRY_ROLES.has(node.role) && !clickable(node) && !namedIn(node.description) && repeatsInnerText(node, node.name ?? "");
    if (takesPress(node) && !entry) return { kind, node };
  }
  return null;
}
