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

/**
 * Whether Windows itself makes the reader's press on `node` with the real
 * mouse (measured on Windows 11 with agent-desktop 1.4.1). The reader presses
 * by an element's default action, and for an entry of a list or a table
 * Windows carries that out as a double click at its place on the screen: the
 * pointer jumps and the page gets two clicks; with another window over it
 * nothing is clicked and the reader still says it was. An entry of a list or
 * a tree that offers `Select` is selected by the reader instead, with no
 * mouse; a row and a cell of a table never are. No press of these may go
 * through the reader there.
 */
export function pressedByMouse(node: AdNode): boolean {
  if (node.role === "row" || node.role === "cell") return true;
  return (node.role === "option" || node.role === "treeitem") && !(node.available_actions ?? []).includes("Select");
}

/** Controls a press on which is their own, wherever they are drawn: each of those roles, and one that switches or picks. */
const CONTROL_ROLES: ReadonlySet<string> = new Set([...PRESSED_ROLES, "checkbox", "switch", "radiobutton", "combobox"]);

/**
 * Whether a press that lands on `node`, inside another element, is `node`'s
 * own and not that element's: a control. A picture, a text, a group or a cell
 * may say it can be clicked only because what holds it can (Chromium's
 * "click ancestor").
 */
export const isOwnControl = (node: AdNode): boolean => CONTROL_ROLES.has(node.role);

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
