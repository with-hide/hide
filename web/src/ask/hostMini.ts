// The screen mini (mission-156 takeover, Doop ③): what the desktop host hands
// the one-line window it shows when an app step needs the real mouse (a
// click or a wheel scroll), and what the window sends back. The host opens the shell's page
// with `?mini=1` and exposes `window.hideMini` through the mini's preload
// alone (`desktop/src/preload/mini.ts`). This file is the contract both sides
// compile against: the host owns the request and the run, the core owns the
// thread's question, and the page draws both and answers through the core.

import type { CardBox } from "../hostAsk";

/** The search parameter that makes the shell's page the mini's (`?mini=1`). */
export const MINI_PARAM = "mini";

/** The most the mini's card takes, in DIPs (Doop ③: one line, about 370 wide, with room for a long Korean line on two), and how far it stands from the work area's edge. */
export const MINI_WINDOW = { width: 440, height: 76, margin: 12, /** Its room while it asks about a step that is hard to undo, whose words stand whole in it; the card takes what it needs of it. */ confirmHeight: 340 } as const;

/** The longest screen request id and step line; `hide-core/src/runtime/desk/ask.rs` holds the same two for its question. */
export const SCREEN_ID_MAX = 64;
export const SCREEN_LINE_MAX = 200;

/**
 * Where a request was asked: `pending` until `hided` says, `thread` when it is the thread's question too (its card is the
 * one answer), `mini` when only the mini asks. A request `hided` never placed is not answered anywhere (review S5).
 */
export type MiniAsked = "pending" | "thread" | "mini";

/** How long a finished step's line stays before it goes (Doop ③ 끝남: 3 s, fading from 2.5 s). */
export const MINI_DONE_MS = 3_000;

/** What a step does with the real mouse: a click or a wheel scroll; typing is the operator's own in this round (`screenStep`). */
export type MiniActionKind = "click" | "scroll";

/** A step that is hard to undo, by what it does (`desktop/src/main/ask/act/final.ts`). */
export type MiniFinalKind = "send" | "submit" | "delete" | "pay" | "step";

/** What a hard-to-undo step's card says beside its line: everything that goes with it, what could not be read, and the word of the button that does it. */
export type MiniConfirm = { text: string; note: string; yes: string };

/** Why a confirmed step pressed nothing, where the person can act on it: the part of the screen that changed, or that only they can press it. */
const WHYS = ["window", "room", "text", "control", "around", "unread", "off", "unrecorded", "by_hand", "opened", "denied"] as const;
export type MiniWhy = (typeof WHYS)[number];

/** The most characters of a card's text, as the core holds for its question (`SCREEN_TEXT_MAX` in `hide-core/src/runtime/desk/ask.rs`). */
export const MINI_TEXT_MAX = 20_000;

/** What the mini shows now. */
export type MiniView =
  | { kind: "idle" }
  /** A screen request waits for the operator's answer; `threadId` names its thread, `asked` where the answer is taken. */
  | ({ kind: "asking"; id: string; threadId: number | null; line: string; asked: MiniAsked; /** Set for a step that is hard to undo: the card shows it whole. */ confirm?: MiniConfirm } & MiniAt)
  /** The step runs; 멈추기 stops it. */
  | ({ kind: "using"; id: string; threadId: number | null; line: string; /** Set for a hard-to-undo step, pressed once in the background: no mouse moves and nothing stops it halfway. */ final?: MiniFinalKind } & MiniAt)
  /** The step ended; it goes after `MINI_DONE_MS`. */
  | ({ kind: "done"; id: string; threadId: number | null; line: string; outcome: MiniOutcome; action: MiniActionKind | MiniFinalKind; label: string; why?: MiniWhy } & MiniAt);

/**
 * Where the mini stands: `pill` when the operator folded the small window, whose pill it unfolds from in its place and
 * folds back into (Doop page `Hide & Peek 최종 UI (12-17)`, 03); absent where the system's notices appear.
 */
export type MiniAt = { at?: "pill" };

export type MiniOutcome = "done" | "unconfirmed" | "stopped" | "failed";

/** The host's side, as the page sees it. */
export type HideMiniBridge = {
  /** Every view the host shows, the current one first. */
  onView(listener: (view: MiniView) => void): () => void;
  /** The operator answered request `id` in the mini, for a request only the mini asks (`asked: "mini"`); a thread's request is answered on its card. */
  settle(id: string, allow: boolean): void;
  /** The page drew request `id`'s `kind` view: the host runs a step only once its `using` view, 멈추기 in it, stands (review S8). */
  shown(id: string, kind: Exclude<MiniView["kind"], "idle">): void;
  /** 멈추기: the running step stops at once. */
  stop(): void;
  /** The expand arrow, or `Hide에서 열기`: Hide's window comes forward on the conversation. */
  expand(): void;
  /** `작은 창에서 보기`, on a mini that unfolded from the folded small window's pill: the small window comes back. */
  small(): void;
  /** Where the page's card stands in its window, and whether a press on it is still held; the rest of the window lets the mouse through to what lies under it. */
  card(box: CardBox): void;
};

declare global {
  interface Window {
    hideMini?: HideMiniBridge;
  }
}

const FINALS: ReadonlySet<string> = new Set(["send", "submit", "delete", "pay", "step"]);
const KINDS: ReadonlySet<string> = new Set(["click", "scroll", ...FINALS]);
const OUTCOMES: ReadonlySet<string> = new Set(["done", "unconfirmed", "stopped", "failed"]);
const isWhy = (value: unknown): value is MiniWhy => (WHYS as readonly unknown[]).includes(value);

function readConfirm(value: unknown): MiniConfirm | null {
  if (!isRecord(value) || !isLine(value.text, MINI_TEXT_MAX) || !isLine(value.note, SCREEN_LINE_MAX) || !isLine(value.yes, 40) || value.yes === "") return null;
  return { text: value.text, note: value.note, yes: value.yes };
}

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const isLine = (value: unknown, max: number): value is string => typeof value === "string" && value.length <= max;
const isThread = (value: unknown): value is number | null => value === null || (typeof value === "number" && Number.isInteger(value) && value > 0);

/** A view the host sent, or null for one of another shape (the page shows nothing rather than guess). */
export function readMiniView(value: unknown): MiniView | null {
  if (!isRecord(value)) return null;
  if (value.kind === "idle") return { kind: "idle" };
  if (!isLine(value.id, SCREEN_ID_MAX) || value.id === "" || !isThread(value.threadId) || !isLine(value.line, SCREEN_LINE_MAX)) return null;
  const base = { id: value.id, threadId: value.threadId, line: value.line, ...(value.at === "pill" ? { at: "pill" as const } : {}) };
  if (value.kind === "asking") {
    const confirm = value.confirm === undefined ? undefined : readConfirm(value.confirm);
    if (confirm === null || (value.asked !== "pending" && value.asked !== "thread" && value.asked !== "mini")) return null;
    return { kind: "asking", ...base, asked: value.asked, ...(confirm ? { confirm } : {}) };
  }
  if (value.kind === "using") {
    if (value.final !== undefined && !(typeof value.final === "string" && FINALS.has(value.final))) return null;
    return { kind: "using", ...base, ...(value.final ? { final: value.final as MiniFinalKind } : {}) };
  }
  if (value.kind !== "done") return null;
  if (typeof value.outcome !== "string" || !OUTCOMES.has(value.outcome) || typeof value.action !== "string" || !KINDS.has(value.action)) return null;
  if (!isLine(value.label, SCREEN_LINE_MAX) || (value.why !== undefined && !isWhy(value.why))) return null;
  return { kind: "done", ...base, outcome: value.outcome as MiniOutcome, action: value.action as MiniActionKind | MiniFinalKind, label: value.label, ...(value.why ? { why: value.why } : {}) };
}
