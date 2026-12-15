// The one place that decides whether a step is hard to undo: sending,
// submitting, deleting or paying. Such a step is put to the operator once,
// as one card, before anything is pressed (`ActHost.askFinal`); every other
// step is done without asking.
//
// It is told from what the press would do: a control called by the act itself
// (`namedFinal`); the Return of a box; beside words that are still to be sent
// (`reachOf`), a control with no name, or one whose name could mean anything
// ("확인", "OK", a link called "등록"); the yes of a dialog that asks about
// one. What only opens something (a menu, a dialog, a compose box), a box, a
// setting and a search are none, and neither is a control whose name says
// something else (bold, attach, cancel, save as a draft), whatever is written
// beside it. No reader tells which button a form or a dialog takes as its
// default one. The agent may say a step is final too, which only ever adds
// the question: that is for what no read tells, such as a link or a button
// whose script sends the form around it and whose name says nothing of it.

import { isDeepStrictEqual } from "node:util";
import type { AdNode, AdSnapshot } from "../agentDesktop";
import { hiddenByState, innerText, ownText, nodeRole, repeatsInnerText } from "../roles";
import type { PickWindow } from "../pick";
import { hasWords, isEditable, isSecure, isSetting, normalizeFieldValue, pageAddress, readBox, searches } from "./box";
import { isActivatingKey, isSendKey, normalizeKeyCombo, type ElementIdentity } from "./contract";
import { entriesIn, entryAround, nodesWhere, PAGE_ROLES, pathTo } from "./find";
import { namedBeside, namedIn, saysYes, type FinalKind } from "./finalWords";
import { namedAct, namedFinal, opens, takesPress } from "./press";
import { apart, plainKey, sharedParts, type Reached, type ReachedBox } from "./reach";
import { digest, shownIn } from "./scene";
import { LIST_ROLES } from "./scroll";

/** How the step is made: a press on the control, or a key into what has the focus. */
export type FinalPress = { kind: "click" } | { kind: "press"; key: string };

/** A hard-to-undo step as one read shows it: what it does, the control (or the element with the focus), and the boxes whose words go with it. */
export type Final = { kind: FinalKind; press: FinalPress; control: AdNode; label: string; boxes: ReachedBox[]; more: boolean };

/** What a press on `target` reaches in the read being judged (`reachOf`); null: anything in the window. */
export type Reaching = (target: AdNode | null, sends: boolean) => Promise<Reached>;

/** Parts an app puts over its window to ask or tell something. */
const ASKING_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "alert", "sheet"]);
const DELETE_KEYS: ReadonlySet<string> = new Set(["delete", "backspace", "forwarddelete"]);
/** Shortcuts every app keeps for editing, saving or looking something up, which send nothing. */
const EDITING_KEYS: ReadonlySet<string> = new Set(["a", "b", "c", "f", "i", "k", "s", "u", "v", "x", "y", "z", "up", "down", "left", "right", "home", "end", "pageup", "pagedown", "tab", "escape", "esc", "backspace", "delete"]);

const called = (node: AdNode): string => (hasWords(node.name ?? "") ? node.name! : (node.description ?? "")).replace(/\s+/g, " ").trim();
const sayBeside = (node: AdNode): FinalKind | null => namedBeside(node.name) ?? namedBeside(node.description);
/** What a control that sends what is beside it would do, by its name. */
const sendsBeside = (node: AdNode): FinalKind | null => (takesPress(node) && !opens(node) ? (namedAct(node) ?? sayBeside(node)) : null);

/** The control that says it sends the box at the end of `box`, the nearest one, when one does. */
function submitOf(tree: AdNode, box: readonly AdNode[]): AdNode | undefined {
  const near = nodesWhere(tree, (node) => !hiddenByState(node.states) && sendsBeside(node) !== null)
    .map((node) => ({ node, line: pathTo(tree, node)! }))
    .filter(({ node, line }) => !apart(box, line, namedAct(node) !== null))
    .map(({ node, line }) => ({ node, shared: sharedParts(box, line) }));
  return near.sort((a, b) => b.shared - a.shared)[0]?.node;
}

/** Every word in `node` once, its own name, what its boxes are called and hold, and `but` left out. */
const wordsOf = (node: AdNode, but?: AdNode): string[] =>
  (node.children ?? [])
    .filter((child) => child !== but && !isEditable(child))
    .flatMap((child) => (repeatsInnerText(child, child.name ?? "") ? wordsOf(child, but) : [ownText(child, nodeRole(child)), ...wordsOf(child, but)]));

/** What a dialog around the end of `line` asks about, when that is hard to undo. */
function askedAbout(line: readonly AdNode[]): FinalKind | null {
  const dialog = [...line].reverse().find((node) => ASKING_ROLES.has(node.role));
  if (!dialog) return null;
  return [dialog.name, dialog.description, ...wordsOf(dialog)].map(namedIn).find((kind) => kind !== null) ?? null;
}

/** What a press on `control` does when that is hard to undo, else null. */
async function ofControl(tree: AdNode, control: AdNode, reaching: Reaching): Promise<Omit<Final, "press"> | null> {
  if (isEditable(control) || isSetting(control) || opens(control)) return null;
  const line = pathTo(tree, control) ?? [control];
  const label = called(control);
  const named = namedFinal(line);
  // Beside a search a "clear" or a "go" works on the words looked up.
  if (named && !line.some((node) => node.role === "search" || isEditable(node))) {
    const { boxes, more } = await reaching(control, true);
    return { kind: named.kind, control, label: called(named.node) || label, boxes, more };
  }
  const beside = sayBeside(control);
  // A sign ("↑", "➤") is no name: what it does is not told. An entry with none of its own is told by the words in it.
  if (beside || !/\p{L}/u.test(label || wordsOf(control).join(""))) {
    const { reach, boxes, more } = await reaching(control, false);
    if (reach !== "clear") return { kind: beside ?? "submit", control, label, boxes, more };
  }
  const asked = saysYes(control.name) ? askedAbout(line) : null;
  return asked ? { kind: asked, control, label, boxes: [], more: false } : null;
}

async function ofKey(tree: AdNode, key: string, control: AdNode, reaching: Reaching): Promise<(Omit<Final, "press"> & { press?: FinalPress }) | null> {
  const line = pathTo(tree, control) ?? [control];
  const inBox = line.findIndex((node) => isEditable(node));
  const last = normalizeKeyCombo(key).split("+").at(-1)!;
  if (isSendKey(key)) {
    if (inBox >= 0) {
      const box = line.slice(0, inBox + 1);
      if (searches(box)) return null;
      // The button that does the same is pressed in its place: a key sent to a window behind others may go nowhere.
      const button = submitOf(tree, box);
      const pressed = button?.ref_id && !(button.states ?? []).includes("disabled") ? await ofControl(tree, button, reaching) : null;
      if (pressed) return { ...pressed, press: { kind: "click" } };
      const { boxes, more } = await reaching(box.at(-1)!, false);
      return { kind: box.some((node) => node.role === "form") ? "submit" : "send", control, label: "", boxes, more };
    }
    const pressed = await ofControl(tree, control, reaching);
    if (pressed) return pressed;
    // In a dialog Return presses its default button, whatever has the focus.
    const dialog = [...line].reverse().find((node) => ASKING_ROLES.has(node.role));
    const button = dialog && nodesWhere(dialog, (node) => takesPress(node) && namedAct(node) !== null)[0];
    return button ? ofControl(tree, button, reaching) : null;
  }
  if (isActivatingKey(key)) return inBox >= 0 ? null : ofControl(tree, control, reaching);
  if (DELETE_KEYS.has(last) && inBox < 0) return { kind: "delete", control, label: "", boxes: [], more: false };
  if (plainKey(key) || EDITING_KEYS.has(last)) return null;
  // An app's own shortcut may reach any box of the window.
  const { reach, boxes, more } = await reaching(null, false);
  return reach === "clear" ? null : { kind: "submit", control, label: key, boxes, more };
}

/** Whether `press` on `control` (for a key, the element with the focus) is hard to undo in this read, and what it is. `said`: the agent says it is. */
export async function finalOf(tree: AdNode, press: FinalPress, control: AdNode, said: boolean, reaching: Reaching): Promise<Final | null> {
  const found = press.kind === "click" ? await ofControl(tree, control, reaching) : await ofKey(tree, press.key, control, reaching);
  if (found) return { press, ...found };
  if (!said) return null;
  const { boxes, more } = await reaching(control, true);
  return { kind: boxes.length > 0 ? "submit" : "step", press, control, label: called(control) || (press.kind === "press" ? press.key : ""), boxes, more };
}

/** The most of the boxes' words one card carries, in characters; what is past it is said, never left out unsaid. */
export const FINAL_TEXT_MAX = 16_000;
/** The most shown of what a delete or a payment is about. */
const ABOUT_MAX = 300;

/** One box's words on the card: what the box is called, its words, or null for a password box, which shows none. */
export type FinalText = { name: string; text: string | null };

/**
 * The screen a hard-to-undo step was asked about, part by part, by digests
 * but for who the control is: the same parts are read again right before the
 * press, and any difference drops the operator's approval (`changedFact`).
 */
export type FinalFacts = {
  window: string;
  /** The room or the document: the window's title, its page's address, its headings and the entries picked in its lists. */
  room: string;
  /** Each box and every word in it. */
  text: string;
  /** Who the control is, what it does and whether it can be pressed. */
  control: string;
  /** For what is judged by more than its words (a delete, a payment), all that shows of the row, the dialog or the page it is in. */
  around: string;
};

/** What the operator is asked about: the words of the card, and the facts held to them. */
export type FinalCard = {
  kind: FinalKind;
  press: FinalPress;
  control: ElementIdentity;
  label: string;
  texts: FinalText[];
  /** Every word that goes with the step is in `texts`. */
  whole: boolean;
  /** The words of the row or the dialog the step is about. */
  about: string;
  /** The entry of a list that a delete takes away, as its words alone. */
  item: string | null;
  facts: FinalFacts;
};

export const squash = (text: string): string => text.replace(/[\u200b\ufeff\s]/g, "");
/** An entry of a list as its words say it. */
export const entryWords = (node: AdNode): string => {
  const inside = innerText(node);
  return hasWords(inside) ? inside : ownText(node, nodeRole(node));
};
/** What an entry is called: its first words, since the rest (the latest message, a count) change by themselves. */
const entryName = (node: AdNode): string => wordsOf(node).find(hasWords) ?? ownText(node, nodeRole(node));
const identityOf = ({ role, name, description, bounds }: AdNode): ElementIdentity => ({ role, name, description, bounds });

/** The entries of the window's lists that are picked. */
const picked = (tree: AdNode): AdNode[] => entriesIn(tree).filter((node) => (node.states ?? []).includes("selected"));

/** What tells the room or the document a window shows: its headings outside its lists, whose own come and go with what is said there. */
function headings(tree: AdNode): string[] {
  if (LIST_ROLES.has(tree.role) && tree.role !== "scrollarea") return [];
  return [...(nodeRole(tree) === "heading" ? [entryWords(tree)] : []), ...(tree.children ?? []).flatMap(headings)];
}

/**
 * Whether two reads of a window show the same room or document after a step
 * in it: its title, its page, the entries picked and its headings, but for
 * the counts in them, which the step itself moves.
 */
export function sameRoom(a: { title: string; tree: AdNode }, b: { title: string; tree: AdNode }): boolean {
  const said = ({ title, tree }: { title: string; tree: AdNode }) => [title, ...headings(tree), ...picked(tree).map(entryName)].map((one) => one.replace(/\d+/g, ""));
  return pageAddress(a.tree) === pageAddress(b.tree) && isDeepStrictEqual(said(a), said(b));
}

/** The card and the facts of `final` in the read it was found in. */
export function cardOf(window: PickWindow, snapshot: AdSnapshot, final: Final): FinalCard {
  const { tree } = snapshot;
  const line = pathTo(tree, final.control) ?? [tree];
  const boxes = final.boxes.map(({ line: box, answered }) => {
    const node = box.at(-1)!;
    if (isSecure(node)) return { node, text: null, exact: true };
    const read = readBox(node, box.some((part) => part !== node && PAGE_ROLES.has(part.role)));
    return { node, text: normalizeFieldValue(answered ?? read.text), exact: answered !== undefined || (read.exact && isEditable(node)) };
  });
  let room = FINAL_TEXT_MAX;
  const texts: FinalText[] = [];
  let cut = false;
  for (const { node, text } of boxes) {
    // What a delete takes away is not what is written beside it.
    if (text === "" || final.kind === "delete") continue;
    const shown = text === null ? null : text.slice(0, Math.max(0, room));
    if (text !== null && shown !== text) cut = true;
    if (text !== null) room -= text.length;
    if (shown !== "") texts.push({ name: called(node), text: shown });
  }
  const entry = entryAround(line);
  const asking = line.filter((node) => ASKING_ROLES.has(node.role)).at(-1);
  const held = entry && asking ? (line.indexOf(entry) > line.indexOf(asking) ? entry : asking) : (entry ?? asking);
  const chosen = picked(tree);
  const item = entry ?? (chosen.length === 1 ? chosen[0] : undefined);
  const byWords = (final.kind === "send" || final.kind === "submit") && texts.length > 0;
  const about = byWords ? "" : (held ? wordsOf(held, final.control) : item ? wordsOf(item) : []).filter((one) => /[\p{L}\p{N}]/u.test(one)).join(" ").replace(/\s+/g, " ").trim();
  const page = line.find((node) => PAGE_ROLES.has(node.role)) ?? tree;
  return {
    kind: final.kind,
    press: final.press,
    control: identityOf(final.control),
    label: final.label.slice(0, 60),
    texts,
    whole: final.kind === "delete" || (!cut && !final.more && boxes.every((box) => box.exact) && (texts.length > 0 || final.kind === "pay" || final.kind === "step")),
    about: about.length > ABOUT_MAX ? `${about.slice(0, ABOUT_MAX)}…` : about,
    item: final.kind === "delete" && item && !(asking && held === asking) ? squash(entryWords(item)) : null,
    facts: {
      window: digest([window.id, window.pid]),
      room: digest([window.title, pageAddress(tree), headings(tree), chosen.map(entryName)]),
      // Where a box or the control stands is told by finding it again (`findSameNode`): a new message may move both a little.
      text: digest(boxes.map(({ node, text }) => [node.role, node.name, node.description, text ?? (node.value ?? "").length])),
      control: digest([final.control.role, final.control.name, final.control.description, (final.control.states ?? []).includes("disabled"), final.kind, final.label]),
      around: byWords ? "" : digest(shownIn(window.bounds, held ?? page)),
    },
  };
}

/** The parts of a card's facts, for saying which one is not the same. */
export const FINAL_FACTS = ["window", "room", "text", "control", "around"] as const;
export type FinalFact = (typeof FINAL_FACTS)[number];

/** The first part of the screen that is not as the operator was asked about it, or null when all are. */
export const changedFact = (asked: FinalFacts, now: FinalFacts): FinalFact | null => FINAL_FACTS.find((part) => !isDeepStrictEqual(asked[part], now[part])) ?? null;
