// The one place that decides whether a step is hard to undo: sending,
// submitting, deleting or paying. Such a step is put to the operator once,
// as one card, before anything is pressed (`ActHost.needsConfirm`); every other
// step is done without asking.
//
// It is told from what the press would do: a control called by the act itself
// (`namedFinal`); Return in a box with a draft; beside words that are still to be sent
// (`reachOf`), a control with no name, or one whose name could mean anything
// ("확인", "OK", a link called "등록"); the yes of a dialog that asks about
// one. What only opens something (a menu, a dialog, a compose box, an entry
// of a list), a box, a setting and a search are none, and neither is a control whose name says
// something else (bold, attach, cancel, save as a draft), whatever is written
// beside it. No reader tells which button a form or a dialog takes as its
// default one. The agent may say a step is final too, which only ever adds
// the question: that is for what no read tells, such as a link or a button
// whose script sends the form around it and whose name says nothing of it.

import { isDeepStrictEqual } from "node:util";
import type { AdNode, AdSnapshot } from "../agentDesktop";
import { hiddenByState, innerText, ownText, nodeRole, repeatsInnerText } from "../roles";
import type { PickWindow } from "../pick";
import { hasWords, isEditable, isSecure, isSetting, normalizeFieldValue, pageAddress, readBox, returnSends, searches } from "./box";
import { isSendKey, normalizeKeyCombo, type ElementIdentity } from "./contract";
import { alike, calledAs, ENTRY_ROLES, entriesIn, entryAround, nodesWhere, PAGE_ROLES, pathTo, ROWS_ROLES } from "./find";
import { namedIn, namesOne, onlyReasks, saysAmount, saysNo, saysYes, type FinalKind } from "./finalWords";
import { actOf, besideOf, called, entryPressed, namedFinal, opens, takesPress, tellsItself } from "./press";
import { apart, sharedParts, type Reached, type ReachedBox } from "./reach";
import { digest, shownIn } from "./scene";

/** How the step is made: a press on the control, or a key into what has the focus. */
export type FinalPress = { kind: "click" } | { kind: "press"; key: string };

/** A hard-to-undo step as one read shows it: what it does, the control (or the element with the focus), and the boxes whose words go with it. */
export type Final = { kind: FinalKind; press: FinalPress; control: AdNode; label: string; boxes: ReachedBox[]; more: boolean };

/** What a press on `target` reaches in the read being judged (`reachOf`). */
export type Reaching = (target: AdNode, sends: boolean) => Promise<Reached>;

/** Parts an app puts over its window to ask or tell something. */
const ASKING_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "alert", "sheet"]);
const DELETE_KEYS: ReadonlySet<string> = new Set(["delete", "backspace", "forwarddelete"]);

/** A control beside a box that sends, submits or pays what is written in it, and which of those it does. */
type SendBeside = { node: AdNode; kind: FinalKind };

/** The controls shown beside the box at the end of `box` that send, submit or pay: those of the nearest part that holds one. */
function sendsBeside(tree: AdNode, box: readonly AdNode[]): SendBeside[] {
  const buttons = nodesWhere(tree, (node) => takesPress(node) && !isEditable(node) && !hiddenByState(node.states))
    .map((node) => ({ node, kind: actOf(node), line: pathTo(tree, node)! }))
    .filter(({ kind, line }) => (kind === "send" || kind === "submit" || kind === "pay") && !apart(box, line, true));
  const nearest = Math.max(0, ...buttons.map(({ line }) => sharedParts(box, line)));
  return buttons.filter(({ line }) => sharedParts(box, line) === nearest).map(({ node, kind }) => ({ node, kind: kind! }));
}

/**
 * What a Return in the box at the end of `box` does, told by the buttons of
 * the nearest part that holds one sending, submitting or paying (`beside`);
 * with none or with more than one kind there, a form is submitted and the
 * rest is sent.
 */
function byReturn(box: readonly AdNode[], beside: readonly SendBeside[]): FinalKind {
  const kinds = new Set(beside.map(({ kind }) => kind));
  return kinds.size === 1 ? [...kinds][0]! : box.some((node) => node.role === "form") ? "submit" : "send";
}

/** Every word in `node` once, its own name, what its boxes are called and hold, and `but` left out. */
const wordsOf = (node: AdNode, but?: AdNode): string[] =>
  (node.children ?? [])
    .filter((child) => child !== but && !isEditable(child))
    .flatMap((child) => (repeatsInnerText(child, child.name ?? "") ? wordsOf(child, but) : [ownText(child, nodeRole(child)), ...wordsOf(child, but)]));

/** What `dialog` asks about, when that is hard to undo; one that says how much asks about a payment. */
function asksAbout(dialog: AdNode): FinalKind | null {
  const words = [dialog.name ?? "", dialog.description ?? "", ...wordsOf(dialog)];
  return words.map(namedIn).find((kind) => kind !== null) ?? (saysAmount(words.join(" ")) ? "pay" : null);
}

/** Whether a whole window is a question of its own, as an app's native one is: words and buttons, and no page, list or box. */
const isQuestion = (window: AdNode): boolean => nodesWhere(window, (node) => PAGE_ROLES.has(node.role) || ROWS_ROLES.has(node.role) || isEditable(node)).length === 0;

/** What a dialog around the end of `line`, or a window that is one, asks about, when that is hard to undo. */
const askedAbout = (line: readonly AdNode[]): FinalKind | null => {
  const dialog = line.filter((node) => ASKING_ROLES.has(node.role)).at(-1) ?? (isQuestion(line[0]!) ? line[0] : undefined);
  return dialog ? asksAbout(dialog) : null;
};

/**
 * The yes of `dialog`, which an app put up right as it was told to do the
 * step of `card`: its one control that says yes or is called by that act, in
 * a dialog of words and answers alone that names the very thing the card was
 * about and only asks again about the same act (`onlyReasks`). Null when any
 * of that is not told, such as one that names nothing, another thing or more
 * than the one, or holds anything else to press, tick or fill in, and for
 * every payment, since the amount may be another: that yes is a step of its
 * own, with a card of its own.
 */
export function yesOf(dialog: AdNode, card: FinalCard): AdNode | null {
  if (card.kind === "pay") return null;
  const about = asksAbout(dialog);
  const answers = (node: AdNode): boolean => takesPress(node) && (saysYes(node.name) || saysNo(node.name) || actOf(node) === card.kind);
  // Words and answers, and nothing else in it: a check box, a link, a box or an entry may be one more thing it would do.
  const onlyAnswers = (node: AdNode): boolean => hiddenByState(node.states) || answers(node) || (!takesPress(node) && !isSetting(node) && !isEditable(node) && !ENTRY_ROLES.has(node.role) && (node.children ?? []).every(onlyAnswers));
  if (!(dialog.children ?? []).every(onlyAnswers)) return null;
  const yes = nodesWhere(dialog, (node) => node !== dialog && answers(node) && !saysNo(node.name) && !hiddenByState(node.states));
  if (yes.length !== 1 || !yes[0]!.ref_id || (yes[0]!.states ?? []).includes("disabled") || !(about === card.kind || (about === null && actOf(yes[0]!) === card.kind))) return null;
  const words = (node: AdNode): string[] => (answers(node) || hiddenByState(node.states) ? [] : [node.name ?? "", node.description ?? "", ownText(node, nodeRole(node)), ...(node.children ?? []).flatMap(words)]);
  // The yes itself may name the thing too ("2장 삭제").
  const said = [dialog.name ?? "", dialog.description ?? "", ...(dialog.children ?? []).flatMap(words), yes[0]!.name ?? ""].join(" ");
  return namesOne(said, card.names) && onlyReasks(said, card.names) ? yes[0]! : null;
}

/** A dialog or a sheet that was not there before the press, when the app asks something of its own first. */
export function openedOver(before: AdNode, after: AdNode): AdNode | null {
  const asks = (tree: AdNode): AdNode[] => nodesWhere(tree, (node) => ASKING_ROLES.has(node.role) && !hiddenByState(node.states));
  return asks(after).find((part) => alike(before, part).length === 0) ?? null;
}

/** What `dialog` says and offers, wherever it stands: told before its answer to be still the one that came up. */
export const askedWords = (dialog: AdNode): string => digest(nodesWhere(dialog, (node) => !hiddenByState(node.states)).map((node) => [node.role, node.name, node.description, ownText(node, nodeRole(node))]));

/** A dialog as it stands, all that shows in it, so its answer goes to that very one. */
export const dialogFact = (window: PickWindow, dialog: AdNode): string => digest(shownIn(window.bounds, dialog));

/** What a press on `control` does when that is hard to undo, else null. */
async function ofControl(tree: AdNode, control: AdNode, reaching: Reaching): Promise<Omit<Final, "press"> | null> {
  if (isEditable(control) || isSetting(control) || opens(control)) return null;
  const line = pathTo(tree, control) ?? [control];
  // A press on an entry's words or cells is the entry's own: told by its own label and role, never by the words it holds.
  const judged = entryPressed(line) ?? control;
  const label = called(judged);
  const named = namedFinal(line);
  // Beside a search a "clear" or a "go" works on the words looked up.
  if (named && !line.some((node) => node.role === "search" || isEditable(node))) {
    const { boxes, more } = await reaching(control, true);
    return { kind: named.kind, control, label: called(named.node) || label, boxes, more };
  }
  const beside = besideOf(judged);
  if (beside || !tellsItself(judged)) {
    const { reach, boxes, more } = await reaching(control, false);
    if (reach !== "clear") return { kind: beside ?? "submit", control, label, boxes, more };
  }
  const asked = saysYes(judged.name) ? askedAbout(line) : null;
  return asked ? { kind: asked, control, label, boxes: [], more: false } : null;
}

/**
 * What a key does when that is hard to undo. A plain Return in a box with
 * words, beside one control that sends, submits or pays them, is that
 * control's press (`press` says so), asked about and made as one: a key
 * reaches no app's window in the background on macOS or Windows, while the
 * control's own press does, and the card says what will be pressed. With
 * none, several, one disabled, one that would send any box but this one
 * alone, or a modifier (Shift+Return adds a line in most boxes), the key
 * stays itself.
 */
async function ofKey(tree: AdNode, key: string, control: AdNode, reaching: Reaching): Promise<(Omit<Final, "press"> & { press?: FinalPress }) | null> {
  const line = pathTo(tree, control) ?? [control];
  const inBox = line.findIndex((node) => isEditable(node));
  const combo = normalizeKeyCombo(key);
  const last = combo.split("+").at(-1)!;
  if (isSendKey(key)) {
    if (inBox >= 0) {
      const box = line.slice(0, inBox + 1);
      if (searches(box) || !returnSends(box)) return null;
      const { reach, boxes, more } = await reaching(box.at(-1)!, false);
      if (reach === "clear") return null;
      const beside = sendsBeside(tree, box);
      const one = beside.length === 1 && !combo.includes("+") && !(beside[0]!.node.states ?? []).includes("disabled") ? beside[0]!.node : null;
      const pressed = one && (await ofControl(tree, one, reaching));
      // Only a button that sends this very box and nothing else stands for its Return: one that would send another
      // box (the composer below a message being edited, with a draft of its own) is another step, so the key stays.
      if (pressed && !pressed.more && pressed.boxes.length === 1 && pressed.boxes[0]!.line.at(-1) === box.at(-1)) return { ...pressed, press: { kind: "click" } };
      return { kind: byReturn(box, beside), control, label: "", boxes, more };
    }
    const pressed = await ofControl(tree, control, reaching);
    if (pressed) return pressed;
    // In a dialog Return presses its default button, whatever has the focus.
    const dialog = [...line].reverse().find((node) => ASKING_ROLES.has(node.role));
    const button = dialog && nodesWhere(dialog, (node) => takesPress(node) && actOf(node) !== null)[0];
    const asked = button ? await ofControl(tree, button, reaching) : null;
    return asked && { ...asked, control };
  }
  if (normalizeKeyCombo(key) === "space" && inBox < 0) return ofControl(tree, control, reaching);
  if (DELETE_KEYS.has(last) && inBox < 0) return { kind: "delete", control, label: "", boxes: [], more: false };
  return null;
}

/** Whether `press` on `control` (for a key, the element with the focus) is hard to undo in this read, and what it is. `said`: the agent says it is. */
export async function finalOf(tree: AdNode, press: FinalPress, control: AdNode, said: boolean, reaching: Reaching): Promise<Final | null> {
  const found = press.kind === "click" ? await ofControl(tree, control, reaching) : await ofKey(tree, press.key, control, reaching);
  // A key may stand for the control it does the same as (`ofKey`), which is then what is pressed.
  if (found) return { press, ...found };
  if (!said) return null;
  const { boxes, more } = await reaching(control, true);
  return { kind: boxes.length > 0 ? "submit" : "step", press, control, label: called(control) || (press.kind === "press" ? press.key : ""), boxes, more };
}

/** The most shown of what stands in the window beside its title; a card that leaves some out says so. */
const NEAR_MAX = 300;
/** The most shown of what a delete or a payment is about. */
const ABOUT_MAX = 300;
/** The most of the control's name the card's sentence says. */
const LABEL_MAX = 60;

/** One box's words on the card: what the box is called, its words, or null for a password box, which shows none. */
export type FinalText = { name: string; text: string | null };

/**
 * The screen a hard-to-undo step was asked about, part by part, by digests
 * but for who the control is: the same parts are read again right before the
 * press, and any difference drops the operator's approval (`changedFact`).
 */
export type FinalFacts = {
  window: string;
  /** The room or the document: the window's title, its page's address, what stands in it as its name or its recipients (`standing`), and the entries picked in its lists. */
  room: string;
  /** Each box and every word in it. */
  text: string;
  /** Who the control is, what it does and whether it can be pressed, and, for a click, what in it takes a press of its own and where, since a click by place lands on that. */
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
  /** Everything that goes with the step is on the card. */
  whole: boolean;
  /** The read did not give what the card is for: the words sent, how much is paid, or what is deleted. */
  missing: boolean;
  /** The words of the row, the dialog or the part around the control a delete or a payment is about. */
  about: string;
  /** Whom a send or a submit goes to, as the window names them beside a recipients' label and its title does not; cut when it is long. */
  near: string;
  /** The entry of a list that a delete takes away, as its words alone. */
  item: string | null;
  /** What the thing the step is about is called, which an app's own question must say: the item, or whom and what is sent. */
  names: string[];
  facts: FinalFacts;
};

export const squash = (text: string): string => text.replace(/[\u200b\ufeff\s]/g, "");
const worded = (all: readonly string[]): string[] => all.filter((one) => /[\p{L}\p{N}]/u.test(one));
const clipped = (text: string, max: number): string => (text.length > max ? `${text.slice(0, max)}…` : text);
/** An entry of a list as its words say it. */
export const entryWords = (node: AdNode): string => {
  const inside = innerText(node);
  return hasWords(inside) ? inside : ownText(node, nodeRole(node));
};
/** What an entry is called: its first words, since the rest (the latest message, a count) change by themselves. */
const entryName = (node: AdNode): string => worded(wordsOf(node))[0] ?? ownText(node, nodeRole(node));
/** Who `node` is, told again by what it is called (`calledAs`), as every other element is. */
const identityOf = (node: AdNode): ElementIdentity => ({ role: node.role, name: calledAs(node), description: node.description, bounds: node.bounds });

/** The entries of the window's lists that are picked, those of the list `but` left out. */
const picked = (tree: AdNode, but?: AdNode): AdNode[] => entriesIn(tree).filter((node) => (node.states ?? []).includes("selected") && !(but && pathTo(but, node)));

const RECIPIENT = /^(to|cc|bcc|recipients?|send to|받는 ?(사람|이|분)|수신(인|자)?|참조|보낼 ?(곳|사람)|宛先|送信先|收件人|发送给)\s*:?$|^(to|받는 ?사람|宛先|收件人)\s*:/i;
const own = (node: AdNode): string[] => [node.name, node.description, ownText(node, nodeRole(node))].map((one) => (one ?? "").replace(/\s+/g, " ").trim()).filter(Boolean);

/**
 * What tells the room, the person or the document a window shows beside its
 * title, and nothing of what is said in it: its headings outside lists and
 * dialogs, everything beside a label that names recipients (a list of chips
 * too), and the lines at the head of the page or the window, where an app
 * puts a name with no heading. The history and what is written are none of
 * these. `rooms`, the headings that name the room or the person, `recipients` and the head lines are what a send's
 * card says beside its words.
 */
function standingParts(tree: AdNode): { headings: string[]; rooms: string[]; recipients: string[]; lines: string[] } {
  const root = nodesWhere(tree, (node) => PAGE_ROLES.has(node.role) && wordsOf(node).length > 0)[0] ?? tree;
  // Each heading, and whether it names the room: one that titles a list beside it with no box there (a sidebar's `Recents`) or
  // stands in a part that finds or leads elsewhere names nothing the words go to.
  const headings = (node: AdNode, aside = false): { words: string; room: boolean }[] => {
    if (ROWS_ROLES.has(node.role) || ASKING_ROLES.has(node.role) || isEditable(node) || hiddenByState(node.states)) return [];
    const children = node.children ?? [];
    // A list's title stands beside the list in a part with no box; the room's name stands beside its history and its box.
    const titles = children.some((child) => ROWS_ROLES.has(child.role)) && nodesWhere(node, isEditable).length === 0;
    const within = aside || ASIDE_ROLES.has(node.role) || node.role === "complementary";
    return [
      ...(nodeRole(node) === "heading" ? [{ words: entryWords(node), room: !aside }] : []),
      ...children.flatMap((child) => headings(child, within || (titles && nodeRole(child) === "heading"))),
    ];
  };
  const recipients = (node: AdNode): string[] => {
    if (ASKING_ROLES.has(node.role) && node !== root && asksAbout(node) !== null) return [];
    const children = (node.children ?? []).filter((child) => !hiddenByState(child.states));
    const labelled = children.some((child) => !isEditable(child) && own(child).some((one) => RECIPIENT.test(one)));
    return labelled ? children.flatMap((child) => [...own(child), ...nodesWhere(child, () => true).slice(1).flatMap(own)]) : children.flatMap(recipients);
  };
  // The lines before the first list, box or part of parts, where what is said or written starts.
  const lines: string[] = [];
  const head = (node: AdNode): boolean =>
    (node.children ?? []).filter((child) => !hiddenByState(child.states) && !ASIDE_ROLES.has(child.role) && !isSetting(child) && (isEditable(child) || !takesPress(child))).every((child) => {
      const said = worded(wordsOf({ role: "group", children: [child] }));
      if (endsHead(child)) return false;
      if (said.length === 0) return (child.children ?? []).length === 0 || head(child);
      // A header or a wrapper that comes first holds those lines; a part of parts after a line is where what is said starts.
      if (!isLine(child)) return lines.length === 0 && head(child);
      lines.push(said.join(" "));
      return true;
    });
  head(root);
  const flat = (all: string[]) => all.map((one) => one.replace(/\s+/g, " ").trim());
  const found = headings(tree);
  return { headings: flat(found.map(({ words }) => words)), rooms: flat(found.filter(({ room }) => room).map(({ words }) => words)), recipients: flat(recipients(root)), lines: flat(lines) };
}

/** Everything that tells the room a window shows beside its title (`standingParts`), which a step is held to. */
function standing(tree: AdNode): string[] {
  const { headings, recipients, lines } = standingParts(tree);
  return [...headings, ...recipients, ...lines];
}
/** Parts at the head of a page that name no one: what finds something, or leads elsewhere. */
const ASIDE_ROLES: ReadonlySet<string> = new Set(["search", "navigation", "toolbar", "menu", "tablist"]);
const endsHead = (node: AdNode): boolean => isEditable(node) || ROWS_ROLES.has(node.role) || ASKING_ROLES.has(node.role);
/** Whether `node` is one line: words, or parts that each are words. */
const isLine = (node: AdNode): boolean => (node.children ?? []).every((child) => !isEditable(child) && worded(wordsOf(child)).length === 0);

/** The entry of the one list that says `item`, as its words alone, and that list; null when none or more than one does. */
export function itemIn(tree: AdNode, item: string | null): { list: AdNode; entry: AdNode } | null {
  const found = item === null ? [] : entriesIn(tree).filter((node) => !hiddenByState(node.states) && squash(entryWords(node)) === item);
  return found.length === 1 ? { entry: found[0]!, list: pathTo(tree, found[0]!)!.at(-2) ?? tree } : null;
}

/**
 * Whether two reads of a window show the same room or document after a step
 * in it: its title, its page, the entries picked and what stands in it, word
 * for word, since a number may be all that tells two rooms apart. With
 * `item`, the entry a delete takes away, what is picked in that list is left
 * out: the app picks another one there.
 */
export function sameRoom(a: { title: string; tree: AdNode }, b: { title: string; tree: AdNode }, item: string | null = null): boolean {
  const list = itemIn(a.tree, item)?.list;
  const told = ({ title, tree }: { title: string; tree: AdNode }, but?: AdNode) => [title, ...standing(tree), ...picked(tree, but).map(entryName)];
  return pageAddress(a.tree) === pageAddress(b.tree) && isDeepStrictEqual(told(a, list), told(b, list && alike(b.tree, list)[0]));
}

/** What in `control` takes a press of its own, each by who it is and where it stands in it. */
const pressedIn = (control: AdNode): unknown[] =>
  nodesWhere(control, (node) => node !== control && takesPress(node) && !hiddenByState(node.states)).map(({ role, name, description, bounds }) => [role, name, description, bounds && control.bounds ? [bounds.x - control.bounds.x, bounds.y - control.bounds.y, bounds.width, bounds.height] : null]);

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
  // What a delete takes away is not what is written beside it.
  const texts: FinalText[] = final.kind === "delete" ? [] : boxes.filter(({ text }) => text !== "").map(({ node, text }) => ({ name: called(node), text }));
  const entry = entryAround(line);
  const asking = line.filter((node) => ASKING_ROLES.has(node.role)).at(-1);
  const held = entry && asking ? (line.indexOf(entry) > line.indexOf(asking) ? entry : asking) : (entry ?? asking);
  const chosen = picked(tree);
  const item = entry ?? (chosen.length === 1 ? chosen[0] : undefined);
  const byWords = (final.kind === "send" || final.kind === "submit") && texts.length > 0;
  // With no row and no dialog around it, what it is about is the nearest part that says anything beside the control.
  const around = [...line].slice(0, -1).reverse();
  const part = held ?? (item ? undefined : ((final.kind === "pay" ? around.find((node) => saysAmount(wordsOf(node, final.control).join(" "))) : undefined) ?? around.find((node) => worded(wordsOf(node, final.control)).length > 0)));
  // A send or a submit with no words to show is told as such, never by what is said around it.
  const about = final.kind === "send" || final.kind === "submit" ? "" : worded(part ? wordsOf(part, final.control) : item ? wordsOf(item) : []).join(" ").replace(/\s+/g, " ").trim();
  // What a person must see before they say yes, and this read does not give.
  const label = final.label.slice(0, LABEL_MAX);
  const missing = final.kind === "send" || final.kind === "submit" ? texts.length === 0 : final.kind === "pay" ? !saysAmount(about.slice(0, ABOUT_MAX)) && !saysAmount(label) : final.kind === "delete" && (about === "" || (asking !== undefined && held === asking && onlyReasks(about, [])));
  const title = window.title.replace(/\s+/g, " ");
  // Beside the words stands only what names whom they go to: a sidebar's headings (`Pinned · Projects · Recents`) name no
  // one, and stay in the facts the step is held to (operator, 2026-12-17).
  const told = standingParts(tree);
  const titles = new Set(told.headings.filter((one) => !told.rooms.includes(one)));
  const near = byWords ? [...new Set([...told.rooms, ...told.recipients, ...told.lines])].filter((one) => !titles.has(one) && !title.includes(one) && !about.includes(one)).join(" · ") : "";
  const page = line.find((node) => PAGE_ROLES.has(node.role)) ?? tree;
  return {
    kind: final.kind,
    press: final.press,
    control: identityOf(final.control),
    label,
    texts,
    whole: !missing && near.length <= NEAR_MAX && (final.kind === "delete" || (!final.more && boxes.every((box) => box.exact))),
    missing,
    about: clipped(about, ABOUT_MAX),
    near: clipped(near, NEAR_MAX),
    item: final.kind === "delete" && item && !(asking && held === asking) ? squash(entryWords(item)) : null,
    names: (final.kind === "delete" ? [item ? entryName(item) : (worded(part && !asking ? wordsOf(part, final.control) : [])[0] ?? "")] : [window.title, ...standing(tree), ...texts.map((one) => one.text ?? "")]).map((one) => one.replace(/\s+/g, " ").trim()).filter(Boolean),
    facts: {
      window: digest([window.id, window.pid]),
      room: digest([window.title, pageAddress(tree), standing(tree), chosen.map(entryName)]),
      // Where a box or the control stands is told by finding it again (`findSameNode`): a new message may move both a little.
      text: digest(boxes.map(({ node, text }) => [node.role, node.name, node.description, text ?? (node.value ?? "").length])),
      control: digest([final.control.role, final.control.name, final.control.description, (final.control.states ?? []).includes("disabled"), final.kind, final.label, final.press.kind === "click" ? pressedIn(final.control) : []]),
      around: byWords ? "" : digest(shownIn(window.bounds, held ?? page)),
    },
  };
}

/** The parts of a card's facts, for saying which one is not the same. */
export const FINAL_FACTS = ["window", "room", "text", "control", "around"] as const;
export type FinalFact = (typeof FINAL_FACTS)[number];

/** The first part of the screen that is not as the operator was asked about it, or null when all are. */
export const changedFact = (asked: FinalFacts, now: FinalFacts): FinalFact | null => FINAL_FACTS.find((part) => !isDeepStrictEqual(asked[part], now[part])) ?? null;
