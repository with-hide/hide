// Whether a hard-to-undo step was seen to be done: only something that was
// not on the screen before it counts, told from the read right before the
// press and one after it. An emptied box, a page that moved on, an old line
// with the same words or someone else's new line says nothing, and then the
// person is asked to look; nothing is ever pressed again for it.

import type { AdNode } from "../agentDesktop";
import { hiddenByState, nodeRole, ownText } from "../roles";
import { hasWords, isEditable, readFieldText } from "./box";
import type { ElementIdentity } from "./contract";
import { alike, ENTRY_ROLES, entriesIn, findSameNode, nodesWhere, pathTo, readWhole, ROWS_ROLES } from "./find";
import { entryWords, squash, type FinalCard } from "./final";
import { saysDone, saysNot } from "./finalWords";

/** Parts drawn over a window that ask something, which an app may open before it does a step. */
const ASKS_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "alert", "sheet"]);

/** What says nothing of its own, whatever a reader calls it. */
const isBar = (node: AdNode): boolean => node.role === "scrollbar" || node.role === "splitter" || node.role === "separator";

/** Every part of `tree` that shows, outside the boxes a person writes in. */
function shown(tree: AdNode, skip: (node: AdNode) => boolean = () => false): AdNode[] {
  if (hiddenByState(tree.states) || isEditable(tree) || isBar(tree) || skip(tree)) return [];
  return [tree, ...(tree.children ?? []).flatMap((child) => shown(child, skip))];
}

/** How many of each `one` there are. */
function counted(all: readonly string[]): Map<string, number> {
  const out = new Map<string, number>();
  for (const one of all) out.set(one, (out.get(one) ?? 0) + 1);
  return out;
}

/** What is in `now` more often than in `then`. */
function added(then: readonly string[], now: readonly string[]): string[] {
  const left = counted(then);
  return now.filter((one) => {
    const had = left.get(one) ?? 0;
    if (had > 0) left.set(one, had - 1);
    return had === 0;
  });
}

/** The innermost parts of `tree` that say `words` and nothing else. */
const saying = (tree: AdNode, words: string): AdNode[] => {
  const says = (node: AdNode): boolean => squash(entryWords(node)) === words;
  return shown(tree).filter((node) => says(node) && !(node.children ?? []).some((child) => !hiddenByState(child.states) && says(child)));
};

/** What holds the line `node` as one of its rows: the list it is in, else the nearest part with more than one row of words. */
function rowsAround(tree: AdNode, node: AdNode): { list: AdNode; rows: AdNode[]; at: number } | null {
  const line = pathTo(tree, node)!;
  const worded = (part: AdNode): AdNode[] => (part.children ?? []).filter((child) => !isBar(child) && !hiddenByState(child.states) && hasWords(entryWords(child)));
  const holders = line.slice(0, -1).reverse();
  const list = holders.find((part) => ROWS_ROLES.has(part.role)) ?? holders.find((part) => worded(part).length > 1);
  if (!list) return null;
  const rows = worded(list);
  return { list, rows, at: rows.findIndex((row) => line.includes(row)) };
}

/** A name an app marks as the person's own, wherever it shows it: "김하나 (나)", "Hana (you)". */
const MARKED = /^(.+?)\s*\((나|본인|you|me|自分|私|我)\)$/i;
/** What stands for the person themselves as who said a line, and a room that holds no one else. */
const SELF = /^(나|me|you|自分|私|我)$/i;
const ALONE = /나와의 ?채팅|나에게|\((나|you|me|自分|私|我)\)|^(note to self|saved messages)$/i;
/** Words of a row that name no one: a time, a date, a read mark. */
const NO_ONE = /^[\d\s:.,/\-~년월일시분초]*(오전|오후|am|pm|읽음|안 ?읽음|read|seen|delivered|방금|지금|now|just now|today|yesterday|오늘|어제|편집됨|edited|既読)?[\d\s:.,/\-~년월일시분초]*$/i;

/**
 * Whether the line `node` is the person's own, by what the screen shows: the
 * room holds no one else, the row or the nearest one above it that names who
 * speaks names them, or the line stands against the right edge, where chats
 * put one's own. Anything else is not told, and someone else in a room may
 * have said the very same words.
 */
function isMine(title: string, tree: AdNode, node: AdNode, around: { list: AdNode; rows: AdNode[]; at: number }, words: string): boolean {
  if (ALONE.test(title)) return true;
  const names = new Set(nodesWhere(tree, () => true).flatMap((one) => [one.name, one.value]).map((one) => MARKED.exec((one ?? "").trim())?.[1]).filter((one): one is string => Boolean(one)).map(squash));
  const speakers = (row: AdNode): string[] => shown(row).filter((one) => !(one.children ?? []).length).map((one) => ownText(one, nodeRole(one)).trim()).filter((one) => /\p{L}/u.test(one) && !NO_ONE.test(one) && squash(one) !== words);
  for (const row of around.rows.slice(0, around.at + 1).reverse()) {
    const said = speakers(row);
    if (said.length === 0) continue;
    if (said.some((one) => SELF.test(one) || names.has(squash(one)))) return true;
    break;
  }
  const [line, list] = [node.bounds, around.list.bounds];
  if (!line || !list || speakers(around.rows[around.at]!).length > 0) return false;
  const left = line.x - list.x;
  const right = list.x + list.width - (line.x + line.width);
  return right >= 0 && left > list.width * 0.2 && left > right * 2;
}

/**
 * The words sent show as the person's own new line: said once more than
 * before, in the last row of their list or with only new rows after it, with
 * no mark in that row that it failed or still goes, and no longer in the
 * box. A line that stood there before, or that came into view because the
 * list moved, has old rows after it; a list either read shows only part of
 * may have held it all along.
 */
function newLine(card: FinalCard, boxes: readonly ElementIdentity[], title: string, before: AdNode, after: AdNode): string | null {
  const sent = card.texts.map((one) => squash(one.text ?? "")).filter(Boolean);
  if (sent.length === 0) return null;
  // Of a form's boxes the longest is what was written; the rest name who wrote it.
  const words = sent.reduce((a, b) => (b.length > a.length ? b : a));
  if (boxes.some((box) => squash(readFieldText(findSameNode(after, box))) === words)) return null;
  const lines = saying(after, words);
  if (lines.length !== saying(before, words).length + 1) return null;
  const stood = new Set(shown(before).map((node) => squash(entryWords(node))).filter(Boolean));
  const isNew = lines.some((node) => {
    const around = rowsAround(after, node);
    if (!around || around.at < 0 || !readWhole(around.list) || alike(before, around.list).some((list) => !readWhole(list))) return false;
    const row = around.rows[around.at]!;
    // What the row says beside the words: a name, a time, or that it did not go.
    const beside = shown(row).filter((one) => !(one.children ?? []).length && squash(ownText(one, nodeRole(one))) !== words).map((one) => ownText(one, nodeRole(one)));
    return !saysNot(beside) && around.rows.slice(around.at + 1).every((one) => !stood.has(squash(entryWords(one)))) && isMine(title, after, node, around, words);
  });
  return isNew ? "the words show as a new line of the operator's own" : null;
}

/** Words of the page itself, with what its lists hold left out: those are people's, or other items'. */
const ownWords = (tree: AdNode): string[] =>
  shown(tree, (node) => ROWS_ROLES.has(node.role) || ENTRY_ROLES.has(node.role)).map((node) => ownText(node, nodeRole(node)).trim()).filter(hasWords);

/** The page says, in words it did not say before, that it took it, and the words are no longer in their boxes. */
function taken(card: FinalCard, boxes: readonly ElementIdentity[], before: AdNode, after: AdNode): string | null {
  const still = boxes.some((box) => {
    const text = squash(readFieldText(findSameNode(after, box)));
    return text !== "" && card.texts.some((one) => squash(one.text ?? "") === text);
  });
  if (still || openedOver(before, after)) return null;
  return saysDone(card.kind, added(ownWords(before), ownWords(after))) ? "the page says it was received" : null;
}

const entries = (tree: AdNode): string[] => entriesIn(tree).filter((node) => !hiddenByState(node.states) && !isBar(node)).map((node) => squash(entryWords(node))).filter(Boolean);

/** Whether every list of `tree` was read whole: one that leaves rows out tells none of them gone. */
const listsWhole = (tree: AdNode): boolean => nodesWhere(tree, (node) => ROWS_ROLES.has(node.role) && !hiddenByState(node.states)).every(readWhole);

/** The item is gone from its list while everything that stood beside it is still there. */
function itemGone(card: FinalCard, before: AdNode, after: AdNode): string | null {
  if (!card.item || openedOver(before, after) || !listsWhole(before) || !listsWhole(after)) return null;
  const then = entries(before);
  const now = entries(after);
  if (!then.includes(card.item)) return null;
  const gone = added(now, then);
  return gone.length === 1 && gone[0] === card.item && then.length > 1 ? "the item is no longer in its list" : null;
}

/** A dialog or a sheet that was not there before the press, when the app asks something of its own first. */
export function openedOver(before: AdNode, after: AdNode): AdNode | null {
  const asks = (tree: AdNode): AdNode[] => nodesWhere(tree, (node) => ASKS_ROLES.has(node.role) && !hiddenByState(node.states));
  return asks(after).find((part) => alike(before, part).length === 0) ?? null;
}

/** What in `after` shows that the step of `card` was done, or null: not known. `boxes` are the ones its words were in; `room`: both reads show the same room, without which a line in the last row may be another room's; `title`: the window's now. */
export function receiptOf(card: FinalCard, boxes: readonly ElementIdentity[], before: AdNode, after: AdNode, room: boolean, title = ""): string | null {
  switch (card.kind) {
    case "send":
    case "submit":
      return (room ? newLine(card, boxes, title, before, after) : null) ?? taken(card, boxes, before, after);
    case "delete":
      return itemGone(card, before, after) ?? taken(card, boxes, before, after);
    case "pay":
      return taken(card, boxes, before, after);
    case "step":
      return null;
  }
}
