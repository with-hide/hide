// What a press lands on: which nodes take one, and which hard-to-undo act a
// control is called by.

import type { AdNode } from "../agentDesktop";
import { innerText } from "../roles";
import { ENTRY_ROLES, nodesWhere } from "./find";
import { isShortcut, namedAct, namedBeside, plain, saysYes, type FinalKind } from "./finalWords";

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

/** States of a control that opens or folds a part of its own. `collapsed` tells nothing: macOS reads it on every part of a Chromium page. */
const OPENING_STATES: ReadonlySet<string> = new Set(["haspopup", "expanded"]);

/**
 * Whether a press on `node` only opens something, whatever it is called: a
 * menu, a part it folds, or the dialog an ellipsis after its name promises
 * on macOS and Windows alike.
 */
export const opens = (node: AdNode): boolean =>
  node.role === "menubutton" || node.role === "disclosure" || (node.states ?? []).some((state) => OPENING_STATES.has(state)) || /(…|\.\.\.)$/.test(plain(node.name));

const wordsOf = (said: string | undefined): string[] => plain(said).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/**
 * Whether `node` is an entry of a list (a chat, a file, a mail, a channel),
 * or a cell of one, whose name is made of the words it holds and that holds
 * more than its name (a chat's name beside its latest line and time), as a
 * reader names a row: its name is content then, never a label of what a
 * press on it does. An entry that holds only its own name ("Delete issue" in
 * a command list, "결제하기" in a list of choices), a shortcut beside it or
 * not, is called by it.
 */
export function namedByContent(node: AdNode): boolean {
  if (!ENTRY_ROLES.has(node.role) && node.role !== "cell") return false;
  const own = wordsOf(node.name);
  // A shortcut shown beside an entry's name ("Ctrl+D", "⌘⌫") is no more words of it.
  const inside = new Set(nodesWhere(node, (one) => one !== node).flatMap((one) => [one.name, one.value, one.description].filter((said) => !isShortcut(said)).flatMap(wordsOf)));
  return own.every((word) => inside.has(word)) && [...inside].some((word) => !own.includes(word));
}

/** What `node` is called by its own label: none for an entry named by what it holds (`namedByContent`). */
const labelOf = (node: AdNode): string | undefined => (namedByContent(node) ? undefined : node.name);

/** The hard-to-undo act `node` itself is called by; a tab only shows what is behind it. */
export const actOf = (node: AdNode): FinalKind | null => (node.role === "tab" || opens(node) ? null : (namedAct(labelOf(node)) ?? namedAct(node.description)));

/** What a control that could mean anything sends when something is written beside it ("확인", "답장"), by its name. */
export const besideOf = (node: AdNode): FinalKind | null => namedBeside(labelOf(node)) ?? namedBeside(node.description);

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
  // An entry of a list, or a cell of one, says by its role what a press does: it opens it, whatever words it holds or lacks, unless its own label could mean anything.
  if (ENTRY_ROLES.has(node.role) || node.role === "cell") return besideOf(node) === null;
  const label = called(node) || innerText(node);
  return isName(label) && namedBeside(label) === null && !saysYes(label);
}

/**
 * The entry of a list a press on the last of `line` (the nodes from the
 * window down to it) is the press of: the entry itself, or what it holds
 * that takes no press of its own (its words, a box that only shows them, a
 * picture) and its cells, which are the entry's own parts. A control in it
 * (a delete button, a part with no name that may be a sign) is judged by its
 * own label and role.
 */
export function entryPressed(line: readonly AdNode[]): AdNode | null {
  const at = line.findLastIndex((node) => ENTRY_ROLES.has(node.role));
  return at >= 0 && line.slice(at + 1).every((node) => node.role === "cell" || !takesPress(node)) ? line[at]! : null;
}

/**
 * The hard-to-undo act a press on the last of `line` (the nodes from the
 * window down to it) is called by, and the control called so: itself, or
 * anything it sits in that takes a press, since the press reaches that too.
 * An entry named by what it holds speaks of nothing (`actOf`), and a control
 * that only opens something does nothing it is called by.
 */
export function namedFinal(line: readonly AdNode[]): { kind: FinalKind; node: AdNode } | null {
  const pressed = line.at(-1);
  if (!pressed || opens(pressed)) return null;
  for (const node of [...line].reverse()) {
    const kind = actOf(node);
    if (kind && (node === pressed || takesPress(node))) return { kind, node };
  }
  return null;
}
