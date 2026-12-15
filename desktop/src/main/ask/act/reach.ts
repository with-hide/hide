// What a press or a key can send: the drafts of a window it reaches. Whether
// that is hard to undo, and so asked first, is `final.ts`'s.
//
// A draft is a box that holds words, one whose words were not read, a box
// Hide wrote into in a turn still under way, or a part a read left out. A
// press reaches one when it may send it, which a button may, and anything
// whose kind does not say; a link, an entry of a list, a tab and a menu's
// item go somewhere or pick something and send no box's words, wherever they
// stand (`CHOOSING_ROLES`; one called by the act itself is judged by that,
// `namedFinal`). Words in a search box or in a browser's address bar are
// looked up, not sent, so they are no draft. What may send reaches every draft in the part that is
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
import { hasWords, isEditable, isRowsOwn, normalizeFieldValue, readBox, saysNothing, searches } from "./box";
import { ENTRY_ROLES, isCut, PAGE_ROLES, pathTo, SENT_ALONE } from "./find";
import { CHOOSING_ROLES } from "./press";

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

/**
 * What is known of a press: it `may` send what it stands beside, as its kind
 * says; it sends what it is `beside`, whatever its kind ("확인", a Return);
 * or it `sends` by its own name, and so goes with whatever is written that
 * no part of its own holds, such as a chat window's one box.
 */
export type Sending = "may" | "beside" | "sends";

/** How many parts `a` and `b`, lines from the window down, share. */
export function sharedParts(a: readonly AdNode[], b: readonly AdNode[]): number {
  let shared = 0;
  while (shared < a.length && shared < b.length && a[shared] === b[shared]) shared += 1;
  return shared;
}

/** Whether the read shows a press at the end of `target` apart from the draft at the end of `box`, both lines from the window down. */
export function apart(box: readonly AdNode[], target: readonly AdNode[], sending: Sending = "may"): boolean {
  const shared = sharedParts(box, target);
  const pressed = target[target.length - 1]!;
  const inside = shared === box.length;
  // They are not of one window, or the press is in the box.
  if (shared === 0 || (inside && isEditable(box.at(-1)!))) return false;
  if (sending === "may" && CHOOSING_ROLES.has(pressed.role)) return true;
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
  return sending !== "sends" && whole(box.slice(0, shared)) && [pressed.name, pressed.description].some((words) => hasWords(words ?? ""));
}

type Draft = { line: AdNode[]; reach: Exclude<Reach, "clear">; ask?: AdNode };

/** One box a press reaches: its line from the window down, and the words it answered when only it could say them. */
export type ReachedBox = { line: AdNode[]; answered?: string };

/** What a press reaches, the boxes it does, and whether more may be there than they (a read that stopped short, a box Hide wrote into and cannot find). */
export type Reached = { reach: Reach; boxes: ReachedBox[]; more: boolean };

/** Every draft of a window's read, with its line from the window down. */
function draftsIn(tree: AdNode): Draft[] {
  const out: Draft[] = [];
  const walk = (node: AdNode, line: AdNode[], page: boolean) => {
    const here = [...line, node];
    if (isEditable(node) && !searches(here)) {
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
 * when `target` is null, and the boxes it does. `written` are the boxes Hide
 * wrote into in this turn as the read has them; null when one of them is not
 * found for sure, so every press in the window that may send reaches it. A
 * read that stopped short may hide a draft anywhere.
 */
export async function reachOf(snapshot: AdSnapshot, target: AdNode | null, written: readonly AdNode[] | null, ask?: AskBox, sending: Sending = "may"): Promise<Reached> {
  const { tree } = snapshot;
  const at = target ? pathTo(tree, target) : null;
  const reaches = (line: readonly AdNode[] | null): boolean => !at || !line || !apart(line, at, sending);
  const wrote = (written ?? []).map((box) => pathTo(tree, box)).filter((line): line is AdNode[] => line !== null && reaches(line));
  // Where Hide wrote is not told for sure: whatever may send might send it.
  const lost = written === null && (!target || sending !== "may" || !CHOOSING_ROLES.has(target.role));
  let reach: Reach = lost || wrote.length > 0 ? "written" : snapshot.complete ? "clear" : "unknown";
  const boxes: ReachedBox[] = wrote.map((line) => ({ line }));
  const asked: AdNode[][] = [];
  for (const draft of draftsIn(tree)) {
    if (!reaches(draft.line) || boxes.some((box) => box.line.at(-1) === draft.line.at(-1))) continue;
    if (draft.ask && ask && asked.length < MAX_ASKED) asked.push(draft.line);
    else {
      reach = worse(reach, draft.reach);
      boxes.push({ line: draft.line });
    }
  }
  for (const line of asked) {
    const value = await ask!(line.at(-1)!);
    if (value !== null && normalizeFieldValue(value) === "") continue;
    reach = worse(reach, value === null ? "unknown" : "text");
    boxes.push({ line, ...(value === null ? {} : { answered: value }) });
  }
  return { reach, boxes, more: lost || !snapshot.complete };
}

/** Whether a key is plain, and so goes to what has the focus alone: Shift is the only modifier it may have. */
export const plainKey = (key: string): boolean => key.replace(/\s+/g, "").toLowerCase().split("+").filter((part) => part !== "shift").length === 1;
