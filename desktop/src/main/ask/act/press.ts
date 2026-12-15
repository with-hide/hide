// What a press lands on: which nodes take one, and whether one sends.

import type { AdNode } from "../agentDesktop";
import { repeatsInnerText } from "../roles";
import { isSendControl } from "./contract";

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
