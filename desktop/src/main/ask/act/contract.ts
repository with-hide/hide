// Ask with a hotkey: the contract between `hided` (`hide app`) and
// the desktop host's act module (`desktop/src/main/ask/act/`), and the
// `needs_physical` payload that `takeover` turns into the permission mini.
//
// Every app action crosses the desktop host's existing loopback gateway as one
// host call (`POST /app-act`, `DesktopHost.setHostCall`, checked with the
// control token) and answers one `ActResult`:
//   - `ok`             background read/act finished; `changed` says whether the
//                      re-read observed a change, and `read` holds fresh refs
//   - `needs_physical` background ladder could not achieve the effect; `reason`
//                      and `physical` name the exact physical step to ask for
//   - `needs_confirm`  the step is hard to undo (`final.ts`): nothing was pressed, and
//                      `confirm` is what the operator is asked about once
//   - `noted`          a line about the window's app was kept; nothing in the window was read or done
//   - `refused`        precondition or system error, with a stable `code`

import { ASK_LIMITS, type AskList } from "../../../../../web/src/hostAsk";
import type { InterfaceLanguage } from "../../../../../web/src/i18n/locale";
import type { AdNode, AdRect } from "../agentDesktop";
import type { FinalCard } from "./final";

/**
 * One act call's overall deadline in the desktop host, counted from the
 * moment the host takes the call, its wait behind earlier acts included
 * (bounded, principle 15).
 */
export const ACT_DEADLINE_MS = 14_000;

/** The host call `hided` posts a `hide app` command to (`DesktopHost.setHostCall`). */
export const ACT_PATH = "/app-act";

/** How long the gateway's socket waits for one act: above `ACT_DEADLINE_MS`, below `hided`'s own 18 s. */
export const ACT_SOCKET_MS = 16_000;

/** Maximum request body accepted on `POST /app-act`, in bytes: the scoped WebSocket frame `hided` takes a command in (64 KiB). */
export const ACT_MAX_BODY_BYTES = 64 * 1024;

/**
 * Maximum text accepted for `fill` / `type`, in UTF-8 bytes, the same count
 * `hided` checks (`MAX_TEXT_BYTES`): with JSON's escapes for line breaks and
 * tabs it fits the command's 64 KiB frame.
 */
export const ACT_MAX_TEXT_BYTES = 16_000;

/** The most one answer's read may take as JSON, in bytes: it is cut to this, oldest lines first, and says so (`dropped.bytes`). */
export const ACT_MAX_READ_BYTES = 256 * 1024;

/** The longest line `hide app note` leaves about an app, in characters (`MAX_NOTE_CHARS` in `hided/src/app_cli.rs`). */
export const ACT_MAX_NOTE_CHARS = 200;

/** The longest `why` a click at a place carries, in characters (`MAX_WHY_CHARS` in `hided/src/app_cli.rs`). */
export const ACT_MAX_WHY_CHARS = 120;

/** Maximum scroll amount accepted in one `scroll` call. */
export const ACT_MAX_SCROLL_AMOUNT = 50;

/** Maximum number of attempts recorded in one ladder trace. */
export const ACT_MAX_ATTEMPTS = 8;

/**
 * Keys that send a message or submit a form, with any modifiers before them
 * (`return`, `cmd+enter`, `alt+shift+return`): in a box they are its submit,
 * which the operator confirms (`final.ts`), but for a search.
 */
const SEND_KEYS: ReadonlySet<string> = new Set(["return", "enter", "kp_enter", "numpadenter"]);

/** A text's size in UTF-8 bytes, as `hided` counts it. */
export function utf8Bytes(text: string): number {
  return new TextEncoder().encode(text).length;
}

/** Line breaks `agent-desktop type` would play as Return, which sends in a chat. */
const LINE_BREAK = /[\r\n\u2028\u2029]/;

/** Whether `text` holds a line break, which `type` refuses (`use_fill`: a field's value keeps line breaks). */
export function hasLineBreak(text: string): boolean {
  return LINE_BREAK.test(text);
}

/** Reused caps for each `ActReadView` so results stay bounded like `AskBundle`. */
export const ACT_READ_LIMITS = {
  textChars: ASK_LIMITS.textChars,
  pieceChars: ASK_LIMITS.pieceChars,
  elements: ASK_LIMITS.elements,
  nameChars: ASK_LIMITS.nameChars,
  valueChars: ASK_LIMITS.valueChars,
  depth: ASK_LIMITS.depth,
} as const;

export type ActDirection = "up" | "down" | "left" | "right";

/** A window as the hotkey picked it (`hostAsk.ts` bundle: app name and pid, agent-desktop window id, title). */
export type ActPicked = { app: string; pid: number; windowId: string; title: string };

export type ActTargetSelector = {
  /** Named app (e.g. "Calendar", "캘린더"); resolved to its frontmost window. Omit to use the picked window. */
  app?: string;
  /** Specific agent-desktop window id (e.g. "w-12345"). */
  windowId?: string;
};

export type ActAction =
  | { kind: "read" }
  /** `replace`: the operator asked for the words in the box to be replaced, or agreed to it; `append`: added after them. With neither, only an empty box is written. */
  | { kind: "fill"; ref: string; text: string; replace?: true; append?: true }
  /** `final`: the agent says the step is hard to undo, which can only add the question (`final.ts`). */
  | { kind: "click"; ref: string; final?: true }
  /**
   * A click at a place in a picture `screenshot` took (`shot`, its id): `xy` in that picture's pixels, from its top left.
   * `why`: what the press is for, in the agent's words, said where the operator is asked.
   */
  | { kind: "click"; xy: { x: number; y: number }; shot: string; why?: string; final?: true }
  /** A fresh picture of the target window, saved to a file the agent opens (`shots.ts`); nothing in the window is done. */
  | { kind: "screenshot" }
  | { kind: "scroll"; direction?: ActDirection; ref?: string; amount?: number }
  | { kind: "type"; text: string; ref?: string }
  | { kind: "press"; key: string; ref?: string; final?: true }
  /** A line the agent leaves about the target window's app (`../notes/`); nothing in the window is read or done. */
  | { kind: "note"; text: string };

/** Host call frame sent by `hided` over `POST /app-act`. */
export type ActRequest = {
  /** Conversation or pane id for audit logging and takeover routing (e.g. "thread:42", "pane:h1:p1", "local"). */
  conversationId: string;
  /** Numeric Hide Bot thread id when called from a Hide Bot seat; used by `takeover` for phone 내 차례. */
  threadId?: number;
  /** The window that conversation was last asked over with the hotkey, kept by the core with the message: the default target. */
  picked?: ActPicked;
  /**
   * The caller's turn, by its place in the order its conversation's turns
   * started (a Hide Bot thread's; a pane caller has none): a read's refs and
   * the write lock a write takes hold for that turn, until a later one.
   */
  turn?: number;
  target?: ActTargetSelector;
  action: ActAction;
};

/** Screen coordinates in the bundle's `unit` (`point` on macOS, `pixel` on Windows). */
export type PhysicalPoint = {
  x: number;
  y: number;
  unit: "point" | "pixel";
};

/** Who an element is: its role, name and description, and where it stood in the read it is from. */
export type ElementIdentity = Pick<AdNode, "role" | "name" | "description" | "bounds">;

/**
 * The screen a screen step was asked about, as the read behind the request
 * had it (`sceneOf`): the window's app process and its frame; the element to
 * click, or what the wheel scrolls (the pane, then the list in it when that
 * is another; none for a whole window) and its place in the window's tree;
 * and digests of everything around it, so nothing a window held is kept.
 * Taken again right before the mouse acts, it must be the same in every
 * part, else nothing is done. It stays inside the desktop app: an agent's
 * answer does not carry it (`Takeover.handle`).
 */
export type PhysicalTarget = {
  pid: number;
  frame: AdRect;
  /** Each part by itself: who it is, what it takes and its states, but for the keyboard focus. */
  parts: (ElementIdentity & Pick<AdNode, "value" | "states" | "available_actions">)[];
  /** Each part's place in the tree: the index of each child on the way down to it. */
  at: number[][];
  /** All that shows of the page, or the window, a click's element is on, or of what the wheel scrolls. */
  around: string;
  /** What that sits in, up to the window, each by itself. */
  line: string;
  /** What else in the window stands at the point. */
  beside: string;
  /** A click at a place named in a picture: that picture and the part of the screen it is held to (`held.ts`), which must still show what the picture did right before the mouse, in place of all that shows of the page. */
  held?: PlaceHeld;
  /** Whether the read was whole. */
  complete: boolean;
};

/** What a click at a place is held to: the picture `shot` it was named in, and the parts of the screen, in the act's unit, that must still show what the picture did. */
export type PlaceHeld = { shot: string; areas: { x: number; y: number; width: number; height: number }[] };

/** Exact physical action `takeover` asks permission for and runs via `--headed`. */
export type PhysicalAction =
  | {
      kind: "click";
      app: string;
      windowId: string;
      windowTitle: string;
      target: PhysicalTarget;
      /** The page's address when the window is a browser's, read with the step (`addressOf`): a screen step acts only on the same page. */
      address?: string;
      ref?: string;
      label: string;
      point: PhysicalPoint;
      /** A background press went and nothing it reaches changed: it may have run, so the operator is told to look first and allow only if it did not. */
      mayHaveRun?: true;
      /** The point is the one the agent named in a picture (`click --xy`), not a place Hide chose in the element: the step goes there and nowhere else. */
      pointed?: true;
    }
  | {
      kind: "fill";
      app: string;
      windowId: string;
      windowTitle: string;
      /** The page's address when the window is a browser's, read with the step (`addressOf`): a screen step acts only on the same page. */
      address?: string;
      ref?: string;
      label: string;
      point: PhysicalPoint;
      /** What was to be written; left out for a password box, whose words no answer holds. */
      text?: string;
    }
  | {
      kind: "type";
      app: string;
      windowId: string;
      windowTitle: string;
      /** The page's address when the window is a browser's, read with the step (`addressOf`): a screen step acts only on the same page. */
      address?: string;
      ref?: string;
      label: string;
      point: PhysicalPoint;
      /** What was to be written; left out for a password box, whose words no answer holds. */
      text?: string;
    }
  | {
      kind: "press";
      app: string;
      windowId: string;
      windowTitle: string;
      /** The page's address when the window is a browser's, read with the step (`addressOf`): a screen step acts only on the same page. */
      address?: string;
      ref?: string;
      label: string;
      point?: PhysicalPoint;
      /** The key; left out when it was for a password box. */
      key?: string;
      /** The key went and nothing it reaches changed: it may have run, so the operator looks first. */
      mayHaveRun?: true;
    }
  | {
      kind: "scroll";
      app: string;
      windowId: string;
      windowTitle: string;
      target: PhysicalTarget;
      /** The page's address when the window is a browser's, read with the step (`addressOf`): a screen step acts only on the same page. */
      address?: string;
      ref?: string;
      label: string;
      point: PhysicalPoint;
      direction: ActDirection;
      amount: number;
      /** No list to scroll was found: the wheel goes to the whole window, at its center where it stands then. */
      whole?: true;
    };

/** A hard-to-undo step waiting for the operator: the window it is in, and the card (`FinalCard`), whose facts stay in the desktop app. */
export type ActConfirm = FinalCard & {
  app: string;
  windowId: string;
  windowTitle: string;
  pid: number;
  /** The agent said it is final, so it is asked about whatever the screen tells. */
  said: boolean;
};

export type ActReadElement = {
  /** Fresh ref from this read; valid only until the next read. */
  ref: string;
  role: string;
  name: string;
  value?: string;
  states?: string[];
  actions: string[];
  visible: boolean;
};

export type ActReadPiece = {
  role: string;
  text: string;
  depth: number;
  ref?: string;
  value?: string;
  states?: string[];
  visible: boolean;
};

/** A list the read saw only part of: rows the app had not loaded (`complete`), or a long web list whose loaded rows were read (`loaded`). */
export type ActReadList = AskList;

export type ActReadView = {
  /** Monotonic read id for this session; its refs become stale once a newer read runs. */
  readId: string;
  readAt: number;
  unit: "point" | "pixel";
  app: { name: string; pid: number };
  window: { id: string; title: string; url: string | null };
  focus: { ref: string; role: string; name: string; value: string } | null;
  pieces: ActReadPiece[];
  elements: ActReadElement[];
  complete: boolean;
  /** Lists the read saw only part of (the bundle's `completeness.lists`). */
  lists: ActReadList[];
  /** What was left out and how much, by why (`bytes`: lines cut to fit `ACT_MAX_READ_BYTES`). */
  dropped: Record<string, number>;
};

export type ActStepOutcome = "verified" | "unchanged" | "unsupported" | "denied" | "failed";

export type ActStepAttempt = {
  step: string;
  outcome: ActStepOutcome;
  detail?: string;
};

export type ActPhysicalReason =
  | "no_background_action"
  | "unchanged_after_background"
  | "policy_denied"
  | "no_scrollable_container";

export type ActRefusalCode =
  | "no_target"
  | "app_not_found"
  | "window_not_found"
  | "stale_ref"
  | "element_not_found"
  | "send_by_user"
  | "replaces_text"
  | "use_fill"
  | "permission_denied"
  | "unsupported_os"
  | "host_unavailable"
  | "busy"
  | "timed_out"
  | "read_failed"
  | "invalid_request"
  | "ambiguous_target"
  | "unconfirmed"
  | "not_focused"
  | "changed_since_picture";

/** What a click at a place found there (`click --xy`): its role and name, and the entry of a list it sits in, for the agent to hold to what it meant. */
export type ActFound = { role: string; name: string; entry?: string };

export type ActResult =
  | {
      status: "ok";
      changed: boolean;
      via: string;
      observed: string;
      attempts: ActStepAttempt[];
      read: ActReadView;
      found?: ActFound;
    }
  | {
      status: "needs_physical";
      changed: false;
      reason: ActPhysicalReason;
      message: string;
      attempts: ActStepAttempt[];
      physical: PhysicalAction;
      read: ActReadView;
      found?: ActFound;
      /** The screen request `takeover` holds for it and the line its mini and question show (`../physical/`). */
      takeover?: ActTakeover;
    }
  /** The line was kept for `app`. */
  | { status: "noted"; changed: false; app: string }
  /** A picture of the window was saved at `path` (`shots.ts`): `id` names it to `click --xy`, whose point is in its `width` by `height` pixels. */
  | { status: "screenshot"; changed: false; id: string; path: string; width: number; height: number; app: string; windowId: string; windowTitle: string }
  | {
      status: "needs_confirm";
      changed: false;
      message: string;
      confirm: ActConfirm;
      read: ActReadView;
      found?: ActFound;
      takeover?: ActTakeover;
    }
  | {
      status: "refused";
      changed: false;
      code: ActRefusalCode;
      message: string;
      nextAction: string;
      found?: ActFound;
    };

/** A request `takeover` opened for a `needs_physical` or a `needs_confirm` result: its id and what the step will do, in the operator's language; for a hard-to-undo step the card's words too (`ConfirmWords`). */
export type ActTakeover = { id: string; line: string; language: InterfaceLanguage; confirm?: ConfirmWords };

/** A confirmation card's words in the operator's language, its first line being the request's `line`: what goes with the step, what could not be shown, and the word of the button that does it. */
export type ConfirmWords = { text: string; note: string; yes: string };

/** Where the conversation's screen step stands: still asked or running on each result, then how it ended, carried once (`../physical/`). */
export type ActScreenOutcome = { id: string; outcome: "asking" | "running" | "done" | "unconfirmed" | "stopped" | "failed" | "declined" | "expired"; did: string };

export const ACT_REFUSAL_CODES: ReadonlySet<ActRefusalCode> = new Set([
  "no_target",
  "app_not_found",
  "window_not_found",
  "stale_ref",
  "element_not_found",
  "send_by_user",
  "replaces_text",
  "use_fill",
  "permission_denied",
  "unsupported_os",
  "host_unavailable",
  "busy",
  "timed_out",
  "read_failed",
  "invalid_request",
  "ambiguous_target",
  "unconfirmed",
  "not_focused",
  "changed_since_picture",
]);

export const ACT_PHYSICAL_REASONS: ReadonlySet<ActPhysicalReason> = new Set([
  "no_background_action",
  "unchanged_after_background",
  "policy_denied",
  "no_scrollable_container",
]);

const DIRECTIONS: ReadonlySet<string> = new Set(["up", "down", "left", "right"]);

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

function hasControlChar(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) return true;
  }
  return false;
}

const isNonEmptyLine = (value: unknown, max: number): value is string =>
  typeof value === "string" && value.length > 0 && value.length <= max && !hasControlChar(value);

/** Whether `ref` has the `@<id>` shape used by agent-desktop and `hide app`. */
export function isActRef(value: unknown): value is string {
  return typeof value === "string" && value.length >= 2 && value.length <= 128 && value.startsWith("@") && !/\s/.test(value) && !hasControlChar(value);
}

/** A key combo as agent-desktop reads it (`parse_combo_normalized`): every space removed, lower case. */
export function normalizeKeyCombo(key: string): string {
  return key.replace(/\s+/g, "").toLowerCase();
}

/** Whether `key` is Return or Enter: its last part as agent-desktop reads it, whatever the modifiers before it. */
export function isSendKey(key: string): boolean {
  const parts = normalizeKeyCombo(key).split("+");
  return SEND_KEYS.has(parts[parts.length - 1] ?? "");
}

/** A control character a field's text may not hold: anything below space but a line break or a tab, and DEL. */
function hasStrayControl(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if ((code < 0x20 && code !== 0x09 && code !== 0x0a && code !== 0x0d) || code === 0x7f) return true;
  }
  return false;
}

function parseTarget(value: unknown): ActTargetSelector | undefined | null {
  if (value === undefined) return undefined;
  if (!isRecord(value)) return null;
  const target: ActTargetSelector = {};
  if (value.app !== undefined) {
    // A blank name would match every app.
    if (!isNonEmptyLine(value.app, 256) || value.app.trim() === "") return null;
    target.app = value.app.trim();
  }
  if (value.windowId !== undefined) {
    if (!isNonEmptyLine(value.windowId, 128)) return null;
    target.windowId = value.windowId;
  }
  return target;
}

/** A place in a picture, in its pixels: a finite number; one outside the picture is refused by the act (`pointOnScreen`). */
const isPixel = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);

const isFlag = (value: unknown): value is boolean | undefined => value === undefined || typeof value === "boolean";

function parseAction(value: unknown): ActAction | null {
  if (!isRecord(value) || typeof value.kind !== "string") return null;
  switch (value.kind) {
    case "read":
      return { kind: "read" };
    case "fill":
      if (!isActRef(value.ref) || typeof value.text !== "string" || utf8Bytes(value.text) > ACT_MAX_TEXT_BYTES || hasStrayControl(value.text)) return null;
      if (!isFlag(value.replace) || !isFlag(value.append) || (value.replace === true && value.append === true)) return null;
      return { kind: "fill", ref: value.ref, text: value.text, ...(value.replace === true ? { replace: true as const } : {}), ...(value.append === true ? { append: true as const } : {}) };
    case "click": {
      if (!isFlag(value.final)) return null;
      const final = value.final ? { final: true as const } : {};
      if (value.ref !== undefined) return isActRef(value.ref) && value.xy === undefined && value.shot === undefined && value.why === undefined ? { kind: "click", ref: value.ref, ...final } : null;
      const xy = value.xy;
      if (!isRecord(xy) || !isPixel(xy.x) || !isPixel(xy.y) || !isNonEmptyLine(value.shot, 64)) return null;
      // Counted in characters, as `hided` counts them.
      if (value.why !== undefined && (typeof value.why !== "string" || value.why.trim() === "" || hasControlChar(value.why) || [...value.why].length > ACT_MAX_WHY_CHARS)) return null;
      return { kind: "click", xy: { x: xy.x, y: xy.y }, shot: value.shot, ...(value.why === undefined ? {} : { why: value.why.trim() }), ...final };
    }
    case "screenshot":
      return { kind: "screenshot" };
    case "scroll": {
      const hasDirection = value.direction !== undefined;
      const hasRef = value.ref !== undefined;
      if (hasDirection === hasRef) return null;
      let amount: number | undefined;
      if (value.amount !== undefined) {
        if (typeof value.amount !== "number" || !Number.isInteger(value.amount) || value.amount < 1 || value.amount > ACT_MAX_SCROLL_AMOUNT) return null;
        amount = value.amount;
      }
      if (hasDirection) {
        if (typeof value.direction !== "string" || !DIRECTIONS.has(value.direction)) return null;
        return { kind: "scroll", direction: value.direction as ActDirection, ...(amount === undefined ? {} : { amount }) };
      }
      if (!isActRef(value.ref)) return null;
      return { kind: "scroll", ref: value.ref, ...(amount === undefined ? {} : { amount }) };
    }
    case "type":
      // A tab would be played as the Tab key; a line break is refused `use_fill` by the host, with the command that writes it.
      if (typeof value.text !== "string" || value.text.length === 0 || utf8Bytes(value.text) > ACT_MAX_TEXT_BYTES || hasStrayControl(value.text) || value.text.includes("\t")) return null;
      if (value.ref !== undefined && !isActRef(value.ref)) return null;
      return { kind: "type", text: value.text, ...(value.ref === undefined ? {} : { ref: value.ref }) };
    case "press":
      if (!isNonEmptyLine(value.key, 64)) return null;
      if ((value.ref !== undefined && !isActRef(value.ref)) || !isFlag(value.final)) return null;
      return { kind: "press", key: value.key, ...(value.ref === undefined ? {} : { ref: value.ref }), ...(value.final ? { final: true as const } : {}) };
    case "note":
      if (typeof value.text !== "string" || value.text.trim() === "" || hasControlChar(value.text) || [...value.text].length > ACT_MAX_NOTE_CHARS) return null;
      return { kind: "note", text: value.text };
    default:
      return null;
  }
}

/** Validates an incoming `POST /app-act` body from `hided`, or returns null. */
export function parseActRequest(value: unknown): ActRequest | null {
  if (!isRecord(value)) return null;
  if (!isNonEmptyLine(value.conversationId, 256)) return null;
  let threadId: number | undefined;
  if (value.threadId !== undefined && value.threadId !== null) {
    if (typeof value.threadId !== "number" || !Number.isInteger(value.threadId) || value.threadId <= 0) return null;
    threadId = value.threadId;
  }
  let turn: number | undefined;
  if (value.turn !== undefined && value.turn !== null) {
    if (typeof value.turn !== "number" || !Number.isSafeInteger(value.turn) || value.turn < 0) return null;
    turn = value.turn;
  }
  let picked: ActPicked | undefined;
  if (value.picked !== undefined && value.picked !== null) {
    const p = value.picked;
    if (!isRecord(p) || !isNonEmptyLine(p.app, 1024) || !isNonEmptyLine(p.windowId, 1024) || typeof p.title !== "string" || p.title.length > 1024 || typeof p.pid !== "number" || !Number.isSafeInteger(p.pid)) return null;
    picked = { app: p.app, pid: p.pid, windowId: p.windowId, title: p.title };
  }
  const target = parseTarget(value.target);
  if (target === null) return null;
  const action = parseAction(value.action);
  if (!action) return null;
  return {
    conversationId: value.conversationId,
    ...(threadId === undefined ? {} : { threadId }),
    ...(turn === undefined ? {} : { turn }),
    ...(picked === undefined ? {} : { picked }),
    ...(target === undefined ? {} : { target }),
    action,
  };
}

function isPoint(value: unknown): value is PhysicalPoint {
  return (
    isRecord(value) &&
    typeof value.x === "number" &&
    Number.isFinite(value.x) &&
    typeof value.y === "number" &&
    Number.isFinite(value.y) &&
    (value.unit === "point" || value.unit === "pixel")
  );
}

function isPhysicalAction(value: unknown): value is PhysicalAction {
  if (!isRecord(value) || typeof value.kind !== "string") return false;
  if (typeof value.app !== "string" || typeof value.windowId !== "string" || typeof value.windowTitle !== "string" || typeof value.label !== "string") return false;
  if (value.ref !== undefined && typeof value.ref !== "string") return false;
  switch (value.kind) {
    case "click":
      return isPoint(value.point);
    case "fill":
    case "type":
      return isPoint(value.point) && (value.text === undefined || typeof value.text === "string");
    case "press":
      return (value.key === undefined || typeof value.key === "string") && (value.point === undefined || isPoint(value.point));
    case "scroll":
      return isPoint(value.point) && typeof value.direction === "string" && DIRECTIONS.has(value.direction) && typeof value.amount === "number" && Number.isInteger(value.amount) && value.amount >= 1;
    default:
      return false;
  }
}

function isReadView(value: unknown): value is ActReadView {
  if (!isRecord(value)) return false;
  if (typeof value.readId !== "string" || typeof value.readAt !== "number" || (value.unit !== "point" && value.unit !== "pixel")) return false;
  if (!isRecord(value.app) || typeof value.app.name !== "string" || typeof value.app.pid !== "number") return false;
  if (!isRecord(value.window) || typeof value.window.id !== "string" || typeof value.window.title !== "string" || (value.window.url !== null && typeof value.window.url !== "string")) return false;
  if (value.focus !== null && !(isRecord(value.focus) && typeof value.focus.ref === "string" && typeof value.focus.role === "string" && typeof value.focus.name === "string" && typeof value.focus.value === "string")) return false;
  return Array.isArray(value.pieces) && Array.isArray(value.elements) && typeof value.complete === "boolean" && Array.isArray(value.lists) && isRecord(value.dropped);
}

function isAttempt(value: unknown): value is ActStepAttempt {
  return (
    isRecord(value) &&
    typeof value.step === "string" &&
    (value.outcome === "verified" || value.outcome === "unchanged" || value.outcome === "unsupported" || value.outcome === "denied" || value.outcome === "failed") &&
    (value.detail === undefined || typeof value.detail === "string")
  );
}

/** Validates an `ActResult` envelope against the contract. */
export function isActResult(value: unknown): value is ActResult {
  if (!isRecord(value) || typeof value.status !== "string" || typeof value.changed !== "boolean") return false;
  if (value.status === "ok") {
    return typeof value.via === "string" && typeof value.observed === "string" && Array.isArray(value.attempts) && value.attempts.every(isAttempt) && isReadView(value.read);
  }
  if (value.status === "needs_physical") {
    return (
      value.changed === false &&
      typeof value.reason === "string" &&
      ACT_PHYSICAL_REASONS.has(value.reason as ActPhysicalReason) &&
      typeof value.message === "string" &&
      Array.isArray(value.attempts) &&
      value.attempts.every(isAttempt) &&
      isPhysicalAction(value.physical) &&
      isReadView(value.read)
    );
  }
  if (value.status === "needs_confirm") return value.changed === false && typeof value.message === "string" && isRecord(value.confirm) && typeof value.confirm.kind === "string" && isReadView(value.read);
  if (value.status === "noted") return value.changed === false && typeof value.app === "string";
  if (value.status === "screenshot") return value.changed === false && typeof value.id === "string" && typeof value.path === "string" && typeof value.width === "number" && typeof value.height === "number" && typeof value.app === "string" && typeof value.windowId === "string" && typeof value.windowTitle === "string";
  if (value.status === "refused") {
    return (
      value.changed === false &&
      typeof value.code === "string" &&
      ACT_REFUSAL_CODES.has(value.code as ActRefusalCode) &&
      typeof value.message === "string" &&
      typeof value.nextAction === "string"
    );
  }
  return false;
}
