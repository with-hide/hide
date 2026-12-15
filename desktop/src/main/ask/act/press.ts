// What a press lands on: which nodes take one, and which hard-to-undo act a
// control is called by.

import type { AdNode } from "../agentDesktop";
import { innerText, repeatsInnerText } from "../roles";
import { isShortcut, namedAct, namedBeside, namedIn, plain, saysYes, type FinalKind } from "./finalWords";

/** Roles a press acts on: one of these is never written into, whatever values it takes. */
export const PRESSED_ROLES: ReadonlySet<string> = new Set(["button", "menubutton", "disclosure", "link", "tab", "menuitem", "option", "listitem", "treeitem"]);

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

/** States of a control that opens or folds a part of its own. `collapsed` tells nothing: macOS reads it on every part of a Chromium page. */
const OPENING_STATES: ReadonlySet<string> = new Set(["haspopup", "expanded"]);

/**
 * Whether a press on `node` only opens something, whatever it is called: a
 * menu, a part it folds, or the dialog an ellipsis after its name promises
 * on macOS and Windows alike.
 */
export const opens = (node: AdNode): boolean =>
  node.role === "menubutton" || node.role === "disclosure" || (node.states ?? []).some((state) => OPENING_STATES.has(state)) || /(…|\.\.\.)$/.test(plain(node.name));

/** The hard-to-undo act `node` itself is called by; a tab only shows what is behind it. */
export const actOf = (node: AdNode): FinalKind | null => (node.role === "tab" || opens(node) ? null : (namedAct(node.name) ?? namedAct(node.description)));

/** What a control that could mean anything sends when something is written beside it ("확인", "답장"), by its name. */
export const besideOf = (node: AdNode): FinalKind | null => namedBeside(node.name) ?? namedBeside(node.description);

const isName = (label: string | undefined): boolean => /[\p{L}\p{N}]/u.test(label ?? "") && !isShortcut(label);

/** What a control is called: its name, or its description where that is a sign or a shortcut alone. */
export const called = (node: AdNode): string => ([node.name, node.description].find(isName) ?? "").replace(/\s+/g, " ").trim();

/**
 * Whether `node` says what it does, by what it is called or, with no name,
 * the words in it: a sign ("↑", "➤") and a shortcut are no name, and one that
 * could mean anything ("확인", "OK") says nothing, whatever describes it. The
 * one judge of it, for what a press reaches and for what is asked.
 */
export function tellsItself(node: AdNode): boolean {
  const label = called(node) || innerText(node);
  return isName(label) && namedBeside(label) === null && !saysYes(label);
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
    const kind = actOf(node);
    if (!kind) continue;
    if (node === pressed) return { kind, node };
    const entry = ENTRY_ROLES.has(node.role) && !clickable(node) && !namedIn(node.description) && repeatsInnerText(node, node.name ?? "");
    if (takesPress(node) && !entry) return { kind, node };
  }
  return null;
}
