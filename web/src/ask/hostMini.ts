// The screen mini (mission-156 takeover, Doop ③): what the desktop host hands
// the one-line window it shows when an app step needs the real mouse and
// keyboard, and what the window sends back. The host opens the shell's page
// with `?mini=1` and exposes `window.hideMini` through the mini's preload
// alone (`desktop/src/preload/mini.ts`). This file is the contract both sides
// compile against: the host owns the request and the run, the core owns the
// thread's question, and the page draws both and answers through the core.

/** The search parameter that makes the shell's page the mini's (`?mini=1`). */
export const MINI_PARAM = "mini";

/** The mini's size in DIPs, its shadow's room included (Doop ③: one line, about 370 wide, with room for a long Korean line). */
export const MINI_WINDOW = { width: 440, height: 84, margin: 12 } as const;

/** How long a finished step's line stays before it goes (Doop ③ 끝남: 3 s, fading from 2.5 s). */
export const MINI_DONE_MS = 3_000;

export type MiniActionKind = "click" | "fill" | "type" | "press" | "scroll" | "submit";

/** What the mini shows now. */
export type MiniView =
  | { kind: "idle" }
  /** A screen request waits for the operator's answer; `threadId` names the thread whose question it is too. */
  | { kind: "asking"; id: string; threadId: number | null; line: string }
  /** The step runs; 멈추기 stops it. */
  | { kind: "using"; id: string; threadId: number | null; line: string }
  /** The step ended; it goes after `MINI_DONE_MS`. */
  | { kind: "done"; id: string; threadId: number | null; line: string; outcome: "done" | "stopped" | "failed"; action: MiniActionKind; label: string; key: string | null; typed: number };

/** The host's side, as the page sees it. */
export type HideMiniBridge = {
  /** Every view the host shows, the current one first. */
  onView(listener: (view: MiniView) => void): () => void;
  /** The operator answered request `id`, here or on another screen: `allow` runs it, otherwise it is dropped. */
  settle(id: string, allow: boolean): void;
  /** 멈추기: the running step stops at once. */
  stop(): void;
  /** The expand arrow: Hide's window comes forward on the conversation. */
  expand(): void;
};

declare global {
  interface Window {
    hideMini?: HideMiniBridge;
  }
}

const KINDS: ReadonlySet<string> = new Set(["click", "fill", "type", "press", "scroll", "submit"]);
const OUTCOMES: ReadonlySet<string> = new Set(["done", "stopped", "failed"]);

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const isLine = (value: unknown, max: number): value is string => typeof value === "string" && value.length <= max;
const isThread = (value: unknown): value is number | null => value === null || (typeof value === "number" && Number.isInteger(value) && value > 0);

/** A view the host sent, or null for one of another shape (the page shows nothing rather than guess). */
export function readMiniView(value: unknown): MiniView | null {
  if (!isRecord(value)) return null;
  if (value.kind === "idle") return { kind: "idle" };
  if (!isLine(value.id, 64) || value.id === "" || !isThread(value.threadId) || !isLine(value.line, 200)) return null;
  const base = { id: value.id, threadId: value.threadId, line: value.line };
  if (value.kind === "asking" || value.kind === "using") return { kind: value.kind, ...base };
  if (value.kind !== "done") return null;
  if (typeof value.outcome !== "string" || !OUTCOMES.has(value.outcome) || typeof value.action !== "string" || !KINDS.has(value.action)) return null;
  if (!isLine(value.label, 200) || !(value.key === null || isLine(value.key, 64)) || typeof value.typed !== "number" || !Number.isInteger(value.typed) || value.typed < 0) return null;
  return { kind: "done", ...base, outcome: value.outcome as "done" | "stopped" | "failed", action: value.action as MiniActionKind, label: value.label, key: value.key, typed: value.typed };
}
