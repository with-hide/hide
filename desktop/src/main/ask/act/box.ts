// Boxes that take text: which nodes are one, what one holds and whether that
// was read exactly, and which one a message goes in.

import type { AdNode, AdRect } from "../agentDesktop";
import { addressOf } from "../bundle";
import { hiddenByState, isTextRole, nodeRole, ownText } from "../roles";
import { ENTRY_ROLES, inPage, insideFrame, isCut, isFocused, isNodeVisible, nodesWhere, PAGE_ROLES, pathTo, readWhole, SENT_ALONE } from "./find";
import { namedIn, plain } from "./finalWords";
import { actOf, besideOf, PRESSED_ROLES, takesPress, tellsItself } from "./press";
import { LIST_ROLES } from "./scroll";

/** Roles of a box whatever its read actions say (a composer, a form's box). */
export const EDITABLE_ROLES: ReadonlySet<string> = new Set(["textfield", "textarea", "edit", "searchfield"]);

/**
 * Controls whose value is a setting (a position, a toggle, a date, a
 * colour) and never words someone wrote, though they take `SetValue`; a
 * table's cell is content, and the editor it opens in place is a box of
 * its own.
 */
const SETTING_ROLES: ReadonlySet<string> = new Set([
  "scrollbar",
  "slider",
  "incrementor",
  "stepper",
  "spinbutton",
  "progressindicator",
  "levelindicator",
  "valueindicator",
  "splitter",
  "checkbox",
  "radiobutton",
  "switch",
  "colorwell",
  "datefield",
  "timefield",
  "cell",
]);

/**
 * Lists Chromium on Windows says take a value and typed text, whatever the
 * page made them: one that gives no words of its own is a list, and one
 * that does may hold what someone wrote.
 */
const WRITTEN_LISTS: ReadonlySet<string> = new Set(["listbox", "grid"]);

/**
 * Whether `node` is a box a person can write into now, by what it takes:
 * text typed in (`TypeText`) or a value written (`SetValue`), so an editable
 * combobox or an editor of any role counts, or a box's own role; never a
 * setting, a page itself (its boxes are inside it) or one read-only or
 * disabled.
 */
export function isEditable(node: AdNode): boolean {
  const states = node.states ?? [];
  if (states.includes("readonly") || states.includes("disabled") || PAGE_ROLES.has(node.role) || SETTING_ROLES.has(node.role)) return false;
  if (WRITTEN_LISTS.has(node.role) && !isFilled(node.value ?? "")) return false;
  const actions = node.available_actions ?? [];
  return EDITABLE_ROLES.has(node.role) || actions.includes("TypeText") || actions.includes("SetValue");
}

/** A password box: the reader says it is one and withholds its value, or gives a mask for it. */
/** Whether a press on `node` changes a setting of its own (a check box, a slider, a choice) and sends nothing; a table's cell may do anything. */
export const isSetting = (node: AdNode): boolean => (SETTING_ROLES.has(node.role) && node.role !== "cell") || node.role === "combobox";

/** States a reader gives a box whose words are withheld: a password box (`secure`), or one the system protects (`protected`). */
export const SECRET_STATES: ReadonlySet<string> = new Set(["secure", "protected"]);

/** A password box, by its states, or by its role or subrole where a reader names it so and gives no state. */
export const isSecure = (node: Pick<AdNode, "role" | "subrole" | "states">): boolean =>
  (node.states ?? []).some((state) => SECRET_STATES.has(state)) || /secure|password/i.test(`${node.role} ${node.subrole ?? ""}`);

/** The page's address a window shows (`addressOf`), never read from a password box. */
export const pageAddress = (tree: AdNode): string | null => addressOf(withoutSecrets(tree));

/** `tree` with what every password box holds left out (its value, its mask and all inside it), for what an agent is handed (`buildReadView`): its name and description stay, so the box can be told. */
export function withoutSecrets(tree: AdNode): AdNode {
  if (isSecure(tree)) {
    const kept: AdNode = { ...tree };
    delete kept.value;
    delete kept.children;
    delete kept.children_count;
    return kept;
  }
  return tree.children ? { ...tree, children: tree.children.map(withoutSecrets) } : tree;
}

/**
 * Whether Hide may write into `node` now: narrower than `isEditable`, which
 * takes anything that could hold a draft. A text box, or a combobox that
 * takes typed text and not only a choice (`TypeText`), is one whatever it is
 * called ("Reply"); any other node that takes a value
 * is one only when nothing says it is pressed (a role, a `Click`) or sends
 * (its name or description), since typing a space there would press it.
 */
export function isWritable(node: AdNode): boolean {
  if (!isEditable(node)) return false;
  if (EDITABLE_ROLES.has(node.role)) return true;
  if (node.role === "combobox") return (node.available_actions ?? []).includes("TypeText");
  return !PRESSED_ROLES.has(node.role) && !(node.available_actions ?? []).includes("Click") && !namedIn(node.name) && !namedIn(node.description);
}

const SEARCH_WORDS = /(^|[^a-z])(search|find|filter)([^a-z]|$)|검색|찾기|検索|搜索|搜尋|查找/;

/**
 * Whether the box at the end of `line`, from the window down, holds words to
 * look something up with: it is in a search, it is called one (macOS gives a
 * search field the role of any other), or it is a browser's own address bar.
 * Nothing in it is sent to anyone, so nothing is asked about it.
 */
export function searches(line: readonly AdNode[]): boolean {
  const box = line.at(-1)!;
  if (line.some((part) => part.role === "search") || box.role === "searchfield") return true;
  if (box.role === "textarea") return false;
  if ([box.name, box.description].some((said) => SEARCH_WORDS.test(plain(said)))) return true;
  return line.some((part) => part.role === "toolbar") && !line.some((part) => PAGE_ROLES.has(part.role)) && pageAddress(line[0]!) !== null;
}

/**
 * Whether the box at the end of `line` holds lines, where Return sends what
 * is written, as a message box does: one called a text area, a rich editor
 * (its words drawn as runs inside it, or the lone line break such an editor
 * holds when empty), one whose value holds a line break, and every box of an
 * app's own window, since no read tells its lines (macOS gives a text area
 * and a one-line box the same role). A page's one-line box (`<input>`) is
 * none.
 */
function holdsLines(line: readonly AdNode[]): boolean {
  const box = line.at(-1)!;
  if (box.role === "textarea" || !line.some((part) => part !== box && PAGE_ROLES.has(part.role))) return true;
  return /[\r\n]/.test(box.value ?? "") || words(box).length > 0;
}

/** Whether a press on `node` sends, submits or pays, by what it is called. */
const namedSend = (node: AdNode): boolean => {
  const kind = actOf(node) ?? besideOf(node);
  return kind === "send" || kind === "submit" || kind === "pay";
};

/** Whether `node` is a control that says nothing of what it does (a sign, no name), which may send. */
const signOnly = (node: AdNode): boolean => actOf(node) === null && besideOf(node) === null && !tellsItself(node);

/**
 * Whether a Return in the box at the end of `line` may send what is written
 * in it: a box in a form, a box that holds lines (`holdsLines`), or a
 * one-line box with a send in its place: the outermost part around it that
 * holds no other box, searched whole, lists included, but nothing hidden.
 * A send there is a control called by sending, submitting or paying, or one
 * that says nothing of what it does standing beside the box (its parent's or
 * the part above's own child), since signs with no name stand in any list.
 * Any other one-line box (a search, a jump to a channel or a file) only
 * looks something up or opens it.
 */
export function returnSends(line: readonly AdNode[]): boolean {
  if (line.some((part) => part.role === "form") || holdsLines(line)) return true;
  const box = line.at(-1)!;
  const shown = (part: AdNode, keep: (node: AdNode) => boolean): AdNode[] => nodesWhere(part, (node) => keep(node) && !(pathTo(part, node) ?? []).some((on) => hiddenByState(on.states)));
  const ancestors = line.slice(0, -1);
  let place: AdNode | undefined;
  for (const part of [...ancestors].reverse()) {
    if (shown(part, (node) => node !== box && isEditable(node)).length > 0) break;
    place = part;
  }
  const near = new Set(ancestors.slice(-2));
  const sends = (node: AdNode): boolean => node !== box && takesPress(node) && !isEditable(node) && (namedSend(node) || (signOnly(node) && near.has(parentIn(line[0]!, node)!)));
  return place !== undefined && shown(place, sends).length > 0;
}

/** The node `node` is a child of in `tree`. */
const parentIn = (tree: AdNode, node: AdNode): AdNode | undefined => (pathTo(tree, node) ?? []).at(-2);

/** What a box holds as a read gave it. */
export type BoxRead = {
  text: string;
  /** The box said what it holds: its value, or words inside it. */
  read: boolean;
  /** `text` is exactly all the box holds, so a write over the whole box can be built on it: its value, or text runs alone, with no part of it cut or withheld. */
  exact: boolean;
  /** The read said nothing of the box, so it is exact only once the box itself answers that it is empty, asked with the write (`ActHost.written`). */
  asks?: true;
  /** A password box, which shows nothing of what it holds: written on what is written alone, and never read back. */
  secret?: true;
  /**
   * The box does not tell what it holds, asked itself too: it is written
   * only by adding at its end (`append.ts`), never over it, so whatever a
   * person wrote there stays.
   */
  adds?: true;
};

export const withoutMarks = (text: string): string => text.replace(/[\u200b\ufeff]/g, "");

export const hasWords = (text: string): boolean => withoutMarks(text).trim() !== "";

/** Whether `text` holds anything a person typed, spaces that stand alone included; a line break alone is an editor's empty mark. */
export const isFilled = (text: string): boolean => withoutMarks(text).replace(/[\r\n]/g, "") !== "";

/** Whether everything inside `node` is a text run's own, each said once: what a box's runs joined rebuild exactly. */
/** A box's own controls (a search box's magnifier, a clear button): what they are called is none of the box's words. */
const CONTROL_ROLES: ReadonlySet<string> = new Set(["button", "menubutton"]);
const words = (node: AdNode): AdNode[] => (node.children ?? []).filter((child) => !CONTROL_ROLES.has(child.role));

/** The words inside a box as a bundle's lines show them (`innerText`), its own controls left out. */
export const wordsIn = (node: AdNode): string => words(node).map((child) => ownText(child, nodeRole(child)) + wordsIn(child)).join("");

function runsOnly(node: AdNode): boolean {
  return words(node).every((child) => {
    if (!isFilled(ownText(child, nodeRole(child)))) return runsOnly(child);
    return isTextRole(nodeRole(child)) && !isFilled(wordsIn(child));
  });
}

/**
 * Whether a box's value and what is inside it say the same, character for
 * character, but for line breaks only the value has (a text area gives a run
 * for each line), or only the value speaks: a space that shows inside and
 * not in the value is an edit the value does not have yet.
 */
function agrees(value: string, inside: string): boolean {
  if (!isFilled(inside)) return true;
  let at = 0;
  for (const char of value) {
    if (inside.startsWith(char, at)) at += char.length;
    else if (char !== "\r" && char !== "\n") return false;
  }
  return at === inside.length;
}

/**
 * What a box holds and whether that was read: its own `value`, or (for rich
 * editors such as Slack/Chromium contenteditable) the words inside it, read
 * by the one reader a bundle's lines use (`innerText`: nested runs and a
 * link's name included), when the value holds none. `read` is false when
 * neither gave words and the box has no value of its own to say it is
 * empty, and for a password box with no value, which the reader withholds:
 * such a box is unread, never taken for an empty one. `exact` is false when
 * the words cannot be rebuilt as the box holds them (a link's name, a run
 * said twice, a part the read left out, a value and insides that disagree,
 * spaces included): nothing is written over the whole box then. A page hands each box's words as its value or what is inside,
 * so a page's box (`inPage`) with neither is an empty one.
 */
export function readBox(node: AdNode | undefined, inPage = false): BoxRead {
  if (!node) return { text: "", read: false, exact: false };
  const { value } = node;
  const inside = wordsIn(node);
  // Where the words are: the value when it has any, else what is inside, spaces that stand alone included, else nothing.
  const fromValue = value !== undefined && hasWords(value);
  const fromInside = !fromValue && isFilled(inside);
  const text = fromInside ? inside : (value ?? "");
  const nothingHanded = value === undefined && !node.children?.length && !isCut(node);
  const read = fromInside || (value !== undefined && (fromValue || !isSecure(node))) || (inPage && nothingHanded && !isSecure(node));
  // One rule for all three: nothing withheld, nothing cut, and no words beside these.
  // Spaces are words too: a value of spaces alone beside other words inside is an edit one of the two does not show yet.
  const agreed = fromInside ? runsOnly(node) && (!isFilled(value ?? "") || agrees(value!, inside)) : agrees(text, inside);
  const exact = read && !isSecure(node) && readWhole(node) && agreed;
  return { text, read, exact };
}

/**
 * Whether the read of a window says nothing of what `node` holds, and shows
 * nothing in it but a button's own name (a search box's magnifier): a box
 * an app's own window draws reads so when it is empty, and when its value
 * was not given, so the box itself is asked (`ActHost.heldIn`).
 */
export const saysNothing = (node: AdNode): boolean => node.value === undefined && !isSecure(node) && readWhole(node) && !isFilled(wordsIn(node));

/**
 * Whether a box says the same in two reads in both ways a box says its
 * words, its value and what is inside it, since an edit may show in one of
 * them first; the marks of an empty one (nothing, a lone line break) are the
 * same.
 */
export function sameBox(a: AdNode, b: AdNode): boolean {
  const same = (one: string, other: string) => one === other || (normalizeFieldValue(one) === "" && normalizeFieldValue(other) === "");
  return same(a.value ?? "", b.value ?? "") && same(wordsIn(a), wordsIn(b));
}

/** A box's text as `readBox` reads it. */
export function readFieldText(node: AdNode | undefined): string {
  return readBox(node).text;
}

/**
 * Normalizes text for field value verification: removes zero-width characters
 * and treats a bare trailing newline in rich text composers (Slack's empty
 * box is `"\n"`) as empty when comparing against `""`.
 */
export function normalizeFieldValue(text: string): string {
  const cleaned = text.replace(/[\u200b\ufeff]/g, "").replace(/\r\n/g, "\n");
  if (cleaned === "\n") return "";
  return cleaned;
}

/** Whether `now` is `before` with `typed` put in at one place and nothing else changed. */
export function insertedInto(before: string, typed: string, now: string): boolean {
  if (now.length !== before.length + typed.length) return false;
  let same = 0;
  while (same < before.length && before[same] === now[same]) same += 1;
  // It went in at most where the two part ways, and what follows it is the rest of `before`.
  for (let at = same; at >= 0 && before.slice(at) === now.slice(at + typed.length); at -= 1) if (now.startsWith(typed, at)) return true;
  return false;
}

/** Whether `observed` satisfies a fill of `expected`. */
export function fieldValueMatches(observed: string, expected: string): boolean {
  const a = normalizeFieldValue(observed);
  const b = normalizeFieldValue(expected);
  if (a === b) return true;
  // Rich editors often keep a single trailing newline after text.
  if (b.length > 0 && a === `${b}\n`) return true;
  return false;
}

/**
 * Whether a one-line field holds `expected` with its line breaks dropped or
 * turned into spaces, as a browser's `<input>` and a native one-line field
 * do: the write took, and the agent is told the field keeps one line.
 */
export function heldOnOneLine(observed: string, expected: string): boolean {
  if (!/[\r\n\u2028\u2029]/.test(expected)) return false;
  const seen = normalizeFieldValue(observed);
  return [expected.replace(/\r\n|[\r\n\u2028\u2029]/g, ""), expected.replace(/\r\n|[\r\n\u2028\u2029]/g, " ")].some((one) => seen === normalizeFieldValue(one));
}

/** Whether `node` is a password box or stands inside one. */
export const inSecure = (tree: AdNode, node: AdNode): boolean => (pathTo(tree, node) ?? [node]).some(isSecure);

/**
 * Whether `read` may have left out a page or a box, so the one a message is
 * written in cannot be picked from what it shows (`findComposer`): it
 * stopped short, or cut a part other than a list's rows that are not loaded.
 */
export const mayHideBox = (read: { complete: boolean; tree: AdNode }): boolean =>
  !read.complete || nodesWhere(read.tree, (node) => node.subtree_truncated === true || (isCut(node) && !LIST_ROLES.has(node.role))).length > 0;

/**
 * Where `type` with no ref looks for the message box: a window's pages when
 * it shows any (never a browser's address bar), else the whole window.
 */
function boxRoots(tree: AdNode): AdNode[] {
  const pages: AdNode[] = [];
  const walk = (node: AdNode) => {
    if (PAGE_ROLES.has(node.role)) pages.push(node);
    else for (const child of node.children ?? []) walk(child);
  };
  walk(tree);
  return pages.length > 0 ? pages : [tree];
}

/**
 * Whether the box at the end of `line`, from the window down, is a list
 * row's own one-line box, as the row's name is: not one of several lines, or
 * one in a form of its own in the row, where something new is written.
 */
export function isRowsOwn(line: readonly AdNode[]): boolean {
  const part = line.slice(0, -1).reverse().find((one) => ENTRY_ROLES.has(one.role) || SENT_ALONE.has(one.role) || PAGE_ROLES.has(one.role));
  return part !== undefined && ENTRY_ROLES.has(part.role) && line.at(-1)!.role !== "textarea";
}

/** Whether `node` is a list row's own box (`isRowsOwn`) and holds words, as the row's name does; an empty one is where something new is written. */
const rowsWords = (tree: AdNode, node: AdNode): boolean => isRowsOwn(pathTo(tree, node) ?? [node]) && hasWords(readFieldText(node));

/**
 * The box a message is written in, looked for in the whole read tree (a
 * read's element list stops at its cap), inside the window's frame and, in
 * a window that shows a page, inside the page (`boxRoots`): the focused box
 * Hide may write into (`isWritable`), else the one such box shown. A list
 * row's own words (`rowsWords`, a calendar's name in its list) are no place
 * for a message unless they are being edited: an app's own list leaves them
 * out, and in a page, where a row's box may be a reply under way, one is
 * never taken alone but counts beside another. With several shown and none
 * focused, which is meant is not told, and every one is named back.
 */
export function findComposer(tree: AdNode, windowBounds: AdRect): { box: AdNode } | { boxes: AdNode[] } {
  const boxes = boxRoots(tree).flatMap((root) => nodesWhere(root, (node) => Boolean(node.ref_id) && isWritable(node) && insideFrame(node, windowBounds)));
  const focused = boxes.find(isFocused);
  const shown = boxes.filter((node) => isNodeVisible(node, windowBounds) && (inPage(tree, node) || !rowsWords(tree, node)));
  if (focused) return { box: focused };
  if (shown.length !== 1) return { boxes: shown };
  return rowsWords(tree, shown[0]!) ? { boxes: [] } : { box: shown[0]! };
}
