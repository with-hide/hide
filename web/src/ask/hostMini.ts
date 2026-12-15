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
export const MINI_WINDOW = { width: 440, height: 76, margin: 12 } as const;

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

/** What the mini shows now. */
export type MiniView =
  | { kind: "idle" }
  /** A screen request waits for the operator's answer; `threadId` names its thread, `asked` where the answer is taken. */
  | { kind: "asking"; id: string; threadId: number | null; line: string; asked: MiniAsked }
  /** The step runs; 멈추기 stops it. */
  | { kind: "using"; id: string; threadId: number | null; line: string }
  /** The step ended; it goes after `MINI_DONE_MS`. */
  | { kind: "done"; id: string; threadId: number | null; line: string; outcome: "unconfirmed" | "stopped" | "failed"; action: MiniActionKind; label: string };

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
  /** The expand arrow: Hide's window comes forward on the conversation. */
  expand(): void;
  /** Where the page's card stands in its window, and whether a press on it is still held; the rest of the window lets the mouse through to what lies under it. */
  card(box: CardBox): void;
};

declare global {
  interface Window {
    hideMini?: HideMiniBridge;
  }
}

const KINDS: ReadonlySet<string> = new Set(["click", "scroll"]);
const OUTCOMES: ReadonlySet<string> = new Set(["unconfirmed", "stopped", "failed"]);

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const isLine = (value: unknown, max: number): value is string => typeof value === "string" && value.length <= max;
const isThread = (value: unknown): value is number | null => value === null || (typeof value === "number" && Number.isInteger(value) && value > 0);

/** A view the host sent, or null for one of another shape (the page shows nothing rather than guess). */
export function readMiniView(value: unknown): MiniView | null {
  if (!isRecord(value)) return null;
  if (value.kind === "idle") return { kind: "idle" };
  if (!isLine(value.id, SCREEN_ID_MAX) || value.id === "" || !isThread(value.threadId) || !isLine(value.line, SCREEN_LINE_MAX)) return null;
  const base = { id: value.id, threadId: value.threadId, line: value.line };
  if (value.kind === "asking") return value.asked === "pending" || value.asked === "thread" || value.asked === "mini" ? { kind: "asking", ...base, asked: value.asked } : null;
  if (value.kind === "using") return { kind: "using", ...base };
  if (value.kind !== "done") return null;
  if (typeof value.outcome !== "string" || !OUTCOMES.has(value.outcome) || typeof value.action !== "string" || !KINDS.has(value.action)) return null;
  if (!isLine(value.label, SCREEN_LINE_MAX)) return null;
  return { kind: "done", ...base, outcome: value.outcome as "unconfirmed" | "stopped" | "failed", action: value.action as MiniActionKind, label: value.label };
}
