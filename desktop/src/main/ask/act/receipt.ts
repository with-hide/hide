// Whether a hard-to-undo step was seen to be done: only something that was
// not on the screen before it counts, told from the read right before the
// press and one after it. An emptied box, a page that moved on, an old line
// with the same words or someone else's new line says nothing, and then the
// person is asked to look; nothing is ever pressed again for it.

import { isDeepStrictEqual } from "node:util";
import type { AdNode } from "../agentDesktop";
import { hiddenByState, nodeRole, ownText } from "../roles";
import { hasWords, isEditable, readFieldText } from "./box";
import type { ElementIdentity } from "./contract";
import { alike, findSameNode, nodesWhere, pathTo, readWhole, ROWS_ROLES } from "./find";
import { entryWords, itemIn, squash, type FinalCard } from "./final";
import { saysNot } from "./finalWords";

/** Parts drawn over a window that ask something, which an app may open before it does a step. */
const ASKS_ROLES: ReadonlySet<string> = new Set(["dialog", "alertdialog", "alert", "sheet"]);

/** What says nothing of its own, whatever a reader calls it. */
const isBar = (node: AdNode): boolean => node.role === "scrollbar" || node.role === "splitter" || node.role === "separator";

/** Every part of `tree` that shows, outside the boxes a person writes in. */
function shown(tree: AdNode, skip: (node: AdNode) => boolean = () => false): AdNode[] {
  if (hiddenByState(tree.states) || isEditable(tree) || isBar(tree) || skip(tree)) return [];
  return [tree, ...(tree.children ?? []).flatMap((child) => shown(child, skip))];
}

/** The innermost parts of `tree` that say `words` and nothing else. */
const saying = (tree: AdNode, words: string): AdNode[] => {
  const says = (node: AdNode): boolean => squash(entryWords(node)) === words;
  return shown(tree).filter((node) => says(node) && !(node.children ?? []).some((child) => !hiddenByState(child.states) && says(child)));
};

/** The rows of `part` that say anything. */
const rowsIn = (part: AdNode): AdNode[] => (part.children ?? []).filter((child) => !isBar(child) && !hiddenByState(child.states) && hasWords(entryWords(child)));

/** What holds the line `node` as one of its rows: the list it is in, else the nearest part with more than one row of words. */
function rowsAround(tree: AdNode, node: AdNode): { list: AdNode; rows: AdNode[]; at: number } | null {
  const line = pathTo(tree, node)!;
  const holders = line.slice(0, -1).reverse();
  const list = holders.find((part) => ROWS_ROLES.has(part.role)) ?? holders.find((part) => rowsIn(part).length > 1);
  if (!list) return null;
  const rows = rowsIn(list);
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

/** What a row says, times and read marks left out, since an app moves them from row to row by itself; `words` always counts. */
const rowSays = (row: AdNode, words: string): string =>
  shown(row).filter((one) => !(one.children ?? []).length).map((one) => ownText(one, nodeRole(one)).trim()).filter((one) => squash(one) === words || !NO_ONE.test(one)).map(squash).join("\n");

/**
 * The rows `now` has after the ones `then` ended with: its first rows are
 * the last of `then`, one by one, as a list keeps them when it only grew.
 * Null when they are not, so nothing tells which of them are new.
 */
function grownBy(then: readonly string[], now: readonly AdNode[], says: (row: AdNode) => string): AdNode[] | null {
  const rows = now.filter((row) => says(row) !== "");
  const was = then.filter((one) => one !== "");
  if (was.length === 0) return rows;
  for (let kept = Math.min(was.length, rows.length); kept > 0; kept -= 1) {
    if (rows.slice(0, kept).every((row, n) => says(row) === was[was.length - kept + n])) return rows.slice(kept);
  }
  return null;
}

/**
 * The words sent show as the person's own new line: in the one row that says
 * them among those their list grew by (`grownBy`), which says neither that
 * it failed nor that it still goes, and no longer in the box. A list either
 * read shows only part of may have held it all along.
 */
function newLine(card: FinalCard, boxes: readonly ElementIdentity[], title: string, before: AdNode, after: AdNode): string | null {
  const sent = card.texts.map((one) => squash(one.text ?? "")).filter(Boolean);
  if (sent.length === 0) return null;
  // Of a form's boxes the longest is what was written; the rest name who wrote it.
  const words = sent.reduce((a, b) => (b.length > a.length ? b : a));
  if (boxes.some((box) => squash(readFieldText(findSameNode(after, box))) === words)) return null;
  const isNew = saying(after, words).some((node) => {
    const around = rowsAround(after, node);
    if (!around || around.at < 0) return false;
    const was = alike(before, around.list);
    if (was.length !== 1 || !readWhole(around.list) || !readWhole(was[0]!)) return false;
    const says = (row: AdNode): string => rowSays(row, words);
    const grown = grownBy(rowsIn(was[0]!).map(says), around.rows, says);
    const row = around.rows[around.at]!;
    if (!grown?.includes(row) || grown.filter((one) => says(one).split("\n").includes(words)).length !== 1) return false;
    // What the row says beside the words: a name, a time, or that it did not go.
    const beside = shown(row).filter((one) => !(one.children ?? []).length && squash(ownText(one, nodeRole(one))) !== words).map((one) => ownText(one, nodeRole(one)));
    return !saysNot(beside) && isMine(title, after, node, around, words);
  });
  return isNew ? "the words show as a new line of the operator's own" : null;
}

/** The item is gone from its very list, whose other rows all stand as they did, in order. */
function itemGone(card: FinalCard, before: AdNode, after: AdNode): string | null {
  const held = itemIn(before, card.item);
  if (!held || openedOver(before, after)) return null;
  const lists = alike(after, held.list);
  if (lists.length !== 1 || !readWhole(held.list) || !readWhole(lists[0]!)) return null;
  const rows = (list: AdNode): string[] => rowsIn(list).map((row) => squash(entryWords(row)));
  const left = rows(held.list).filter((one) => one !== card.item);
  return left.length > 0 && left.length === rows(held.list).length - 1 && isDeepStrictEqual(rows(lists[0]!), left) ? "the item is no longer in its list" : null;
}

/** A dialog or a sheet that was not there before the press, when the app asks something of its own first. */
export function openedOver(before: AdNode, after: AdNode): AdNode | null {
  const asks = (tree: AdNode): AdNode[] => nodesWhere(tree, (node) => ASKS_ROLES.has(node.role) && !hiddenByState(node.states));
  return asks(after).find((part) => alike(before, part).length === 0) ?? null;
}

/**
 * What in `after` shows that the step of `card` was done, or null: not
 * known. Only the person's own new line or the one item gone tells it; a
 * page's words about a form or a payment are the person's to read. `boxes`
 * are the ones its words were in; `room`: both reads show the same room,
 * without which a line or a list may be another room's; `title`: the
 * window's now.
 */
export function receiptOf(card: FinalCard, boxes: readonly ElementIdentity[], before: AdNode, after: AdNode, room: boolean, title = ""): string | null {
  if (!room) return null;
  if (card.kind === "delete") return itemGone(card, before, after);
  return (card.kind === "send" || card.kind === "submit") ? newLine(card, boxes, title, before, after) : null;
}
