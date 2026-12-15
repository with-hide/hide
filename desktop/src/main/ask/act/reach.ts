// What a press or a key can send: the drafts of a window it reaches.
//
// A draft is a box that holds words, one whose words were not read, a box
// Hide wrote into in a turn still under way, or a part a read left out. A
// press reaches one when it may send it, which a button may, and anything
// whose kind does not say; a link, an entry of a list, a tab and a menu's
// item go somewhere or pick something and send no box's words, wherever they
// stand (`CHOOSING_ROLES`; one whose name speaks of sending is refused by
// that, `pressSends`). What may send reaches every draft in the part that is
// sent alone with it (a form, a search, a dialog, a sheet, a popover, a
// menu), whatever else the box is in. Where no such part holds both, it
// reaches a draft unless the read shows the two apart:
//
// - the box sits in such a part, and so the press is outside it;
// - the press is in a page the box is not in;
// - the box is the one-line box of a row of an app's own list, as its name
//   is, and the press is outside that row;
// - or the two share nothing but the window, or a page, as a whole, and the
//   press is on a control that says what it is.
//
// A press inside the box, on anything else that holds it, or on a control
// with no name is never apart. A key goes to what has the focus, and one with
// a modifier is an app's shortcut, which may reach anything in the window.

import type { AdNode, AdSnapshot } from "../agentDesktop";
import { hiddenByState } from "../roles";
import { hasWords, isEditable, isRowsOwn, normalizeFieldValue, readBox, saysNothing } from "./box";
import { ENTRY_ROLES, isCut, nodesWhere, PAGE_ROLES, pathTo, SENT_ALONE } from "./find";
import { CHOOSING_ROLES, takesPress } from "./press";

/** What a press reaches, worst first: a box Hide wrote into this turn, words, something not read, or nothing. */
export type Reach = "written" | "text" | "unknown" | "clear";
const RANK: Record<Reach, number> = { clear: 0, unknown: 1, text: 2, written: 3 };
const worse = (a: Reach, b: Reach): Reach => (RANK[a] >= RANK[b] ? a : b);

/** Boxes a read says nothing of are asked themselves, at most this many for one press; past it they stay unread. */
export const MAX_ASKED = 4;

/** What one box answers when it is asked what it holds; null: nothing, or it could not be asked. */
export type AskBox = (box: AdNode) => Promise<string | null>;

const shown = (node: AdNode): AdNode[] => (node.children ?? []).filter((child) => !hiddenByState(child.states));

/** Whether `line`, from the window down, is the window or a page as a whole: each part after the last page the one part shown in what holds it. */
function whole(line: readonly AdNode[]): boolean {
  let from = 0;
  line.forEach((node, index) => void (PAGE_ROLES.has(node.role) && (from = index)));
  return line.slice(from + 1).every((node, index) => shown(line[from + index]!).length === 1 && shown(line[from + index]!)[0] === node);
}

/** Whether the read shows a press at the end of `target` apart from the draft at the end of `box`, both lines from the window down. */
export function apart(box: readonly AdNode[], target: readonly AdNode[]): boolean {
  let shared = 0;
  while (shared < box.length && shared < target.length && box[shared] === target[shared]) shared += 1;
  const pressed = target[target.length - 1]!;
  const inside = shared === box.length;
  // They are not of one window, or the press is in the box.
  if (shared === 0 || (inside && isEditable(box.at(-1)!))) return false;
  if (CHOOSING_ROLES.has(pressed.role)) return true;
  // In a part the read left something out of.
  if (inside) return false;
  // Both in one part that is sent alone come first: its button sends every box of it, whatever else the box is in.
  if (box.slice(0, shared).some((node) => SENT_ALONE.has(node.role))) return false;
  // An app's own list keeps a row's name to its row, and a part the read left out of a row is that row's. In a page a row's box may be a reply a button outside the list sends.
  const rowsName = !isEditable(box.at(-1)!) || (isRowsOwn(box) && !box.some((node) => PAGE_ROLES.has(node.role)));
  // A press on what holds the box: on its row, or on a part of one, it selects the row the box names.
  if (shared === target.length) return rowsName && target.some((node) => ENTRY_ROLES.has(node.role));
  if (box.slice(shared).some((node) => SENT_ALONE.has(node.role))) return true;
  if (target.slice(shared).some((node) => PAGE_ROLES.has(node.role))) return true;
  if (rowsName && box.slice(shared).some((node) => ENTRY_ROLES.has(node.role))) return true;
  return whole(box.slice(0, shared)) && [pressed.name, pressed.description].some((words) => hasWords(words ?? ""));
}

/** How a press is made, for what it reaches: the box a key writes into, and whether it goes to a place and not to the element itself. */
export type Pressing = { writing?: AdNode; byPlace?: boolean };

type Draft = { line: AdNode[]; reach: Exclude<Reach, "clear">; ask?: AdNode };

/** Every draft of a window's read, with its line from the window down. */
function draftsIn(tree: AdNode): Draft[] {
  const out: Draft[] = [];
  const walk = (node: AdNode, line: AdNode[], page: boolean) => {
    const here = [...line, node];
    if (isEditable(node)) {
      const read = readBox(node, page);
      if (normalizeFieldValue(read.text) !== "") out.push({ line: here, reach: "text" });
      else if (!read.read) out.push({ line: here, reach: "unknown", ...(saysNothing(node) && node.ref_id ? { ask: node } : {}) });
    }
    if (isCut(node)) out.push({ line: here, reach: "unknown" });
    for (const child of node.children ?? []) walk(child, here, page || PAGE_ROLES.has(node.role));
  };
  walk(tree, [], false);
  return out;
}

/**
 * What a press on `target` of `snapshot` reaches, or a key with a modifier
 * when `target` is null. `written` are the boxes Hide wrote into in this
 * turn as the read has them; null when one of them is not found for sure, so
 * every press in the window that may send reaches it. A read that stopped short may hide a
 * draft anywhere. `writing` is a box the act writes into itself, no draft
 * of it. `byPlace` is a press on a place and not on the element itself (a
 * click posted to the window, the real mouse): it may land on anything in
 * the element that takes a press, so it reaches whatever any of them does.
 */
export async function reachOf(snapshot: AdSnapshot, target: AdNode | null, written: readonly AdNode[] | null, ask?: AskBox, { writing, byPlace = false }: Pressing = {}): Promise<Reach> {
  const { tree } = snapshot;
  const targets = target ? [target, ...(byPlace ? nodesWhere(target, (part) => part !== target && takesPress(part) && !hiddenByState(part.states)) : [])] : null;
  const lines = targets?.map((one) => pathTo(tree, one)) ?? null;
  const reaches = (line: readonly AdNode[] | null): boolean => !lines || !line || lines.some((at) => !at || !apart(line, at));
  // Where Hide wrote is not told for sure: whatever may send might send it.
  if (written === null ? !targets || targets.some((one) => !CHOOSING_ROLES.has(one.role)) : written.some((box) => reaches(pathTo(tree, box)))) return "written";
  let reach: Reach = snapshot.complete ? "clear" : "unknown";
  const asked: AdNode[] = [];
  for (const draft of draftsIn(tree)) {
    // The box a key writes into is that write's own, judged as one, never a draft beside it.
    if (draft.line.at(-1) === writing || !reaches(draft.line)) continue;
    if (draft.ask && ask && asked.length < MAX_ASKED) asked.push(draft.ask);
    else reach = worse(reach, draft.reach);
  }
  if (reach === "text") return reach;
  for (const box of asked) {
    const value = await ask!(box);
    reach = worse(reach, value === null ? "unknown" : normalizeFieldValue(value) === "" ? "clear" : "text");
  }
  return reach;
}

/** Whether a key is plain, and so goes to what has the focus alone: Shift is the only modifier it may have. */
export const plainKey = (key: string): boolean => key.replace(/\s+/g, "").toLowerCase().split("+").filter((part) => part !== "shift").length === 1;
