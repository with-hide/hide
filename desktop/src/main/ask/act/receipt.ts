// Whether a hard-to-undo step was seen to be done: only something that was
// not on the screen before it counts, told from the read right before the
// press and one after it. An emptied box, a page that moved on, an old line
// with the same words or someone else's new line says nothing, and then the
// person is asked to look; nothing is ever pressed again for it.

import type { AdNode } from "../agentDesktop";
import { hiddenByState, nodeRole, ownText } from "../roles";
import { hasWords, isEditable, readFieldText } from "./box";
import type { ElementIdentity } from "./contract";
import { alike, ENTRY_ROLES, findSameNode, nodesWhere, pathTo } from "./find";
import { entryWords, squash, type FinalCard } from "./final";
import { saysTaken } from "./finalWords";

/** Lists by their own kind: what people say, or an app's rows; a pane that only scrolls is none. */
const ROWS_ROLES: ReadonlySet<string> = new Set(["list", "table", "grid", "outline", "feed", "log"]);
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
function rowsAround(tree: AdNode, node: AdNode): { rows: AdNode[]; at: number } | null {
  const line = pathTo(tree, node)!;
  const worded = (part: AdNode): AdNode[] => (part.children ?? []).filter((child) => !isBar(child) && !hiddenByState(child.states) && hasWords(entryWords(child)));
  const within = (part: AdNode): { rows: AdNode[]; at: number } => {
    const rows = worded(part);
    return { rows, at: rows.findIndex((row) => line.includes(row)) };
  };
  const holders = line.slice(0, -1).reverse();
  const list = holders.find((part) => ROWS_ROLES.has(part.role)) ?? holders.find((part) => worded(part).length > 1);
  return list ? within(list) : null;
}

/**
 * The words sent show as a new line: said once more than before, in the
 * last row of their list or with only new rows after it, and no longer in
 * the box. A line that stood there before, or that came into view because
 * the list moved, has old rows after it.
 */
function newLine(card: FinalCard, boxes: readonly ElementIdentity[], before: AdNode, after: AdNode): string | null {
  const sent = card.texts.map((one) => squash(one.text ?? "")).filter(Boolean);
  if (sent.length === 0) return null;
  // Of a form's boxes the longest is what was written; the rest name who wrote it.
  const words = sent.reduce((a, b) => (b.length > a.length ? b : a));
  if (boxes.some((box) => squash(readFieldText(findSameNode(after, box))) === words)) return null;
  const lines = saying(after, words);
  if (lines.length <= saying(before, words).length) return null;
  const stood = new Set(shown(before).map((node) => squash(entryWords(node))).filter(Boolean));
  const isNew = lines.some((node) => {
    const around = rowsAround(after, node);
    return around !== null && around.at >= 0 && around.rows.slice(around.at + 1).every((row) => !stood.has(squash(entryWords(row))));
  });
  return isNew ? "the words show as a new line" : null;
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
  return saysTaken(added(ownWords(before), ownWords(after))) ? "the page says it was received" : null;
}

const entries = (tree: AdNode): string[] => shown(tree).filter((node) => ENTRY_ROLES.has(node.role)).map((node) => squash(entryWords(node))).filter(Boolean);

/** The item is gone from its list while everything that stood beside it is still there. */
function itemGone(card: FinalCard, before: AdNode, after: AdNode): string | null {
  if (!card.item || openedOver(before, after)) return null;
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

/** What in `after` shows that the step of `card` was done, or null: not known. `boxes` are the ones its words were in; `room`: both reads show the same room, without which a line in the last row may be another room's. */
export function receiptOf(card: FinalCard, boxes: readonly ElementIdentity[], before: AdNode, after: AdNode, room: boolean): string | null {
  switch (card.kind) {
    case "send":
    case "submit":
      return (room ? newLine(card, boxes, before, after) : null) ?? taken(card, boxes, before, after);
    case "delete":
      return itemGone(card, before, after) ?? taken(card, boxes, before, after);
    case "pay":
      return taken(card, boxes, before, after);
    case "step":
      return null;
  }
}
