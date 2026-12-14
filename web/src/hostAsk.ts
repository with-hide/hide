// Ask with a hotkey: what the desktop host hands the small window it opens
// after ⌘⇧Space (Ctrl+Shift+Space on Windows and Linux) and a pick of a window
// or a region (UI_BEHAVIOR.md, Ask with a hotkey). The host reads the screen
// at the press, builds one bundle (`desktop/src/main/ask/bundle.ts`) and sends
// it to the page through `window.hideAsk`, which only the small window's
// preload exposes. This file is the contract both sides compile against:
// the page owns the input, the chip and the answer; the host owns the read.

/** A rectangle as `[x, y, width, height]` in the bundle's `unit`. */
export type AskRect = [number, number, number, number];

/** The search parameter that makes the shell's page the small window's (`?ask=1`, beside the token in the hash). */
export const ASK_PARAM = "ask";

/** The bundle's format; a reader refuses another number rather than guess at its fields. */
export const ASK_BUNDLE_VERSION = 1;

/**
 * What one bundle holds at most (report-round3-context, 묶음 규격). Past a cap
 * the builder drops in a fixed order and counts what it dropped in
 * `completeness.dropped`, so a reader always knows it saw part of the screen.
 */
export const ASK_LIMITS = {
  /** All piece texts together. */
  textChars: 16_000,
  /** One piece's text. */
  pieceChars: 2_000,
  /** Actionable elements. */
  elements: 80,
  /** An element's or a title's name. */
  nameChars: 80,
  /** A field's value, the focused one's draft included. */
  valueChars: 400,
  /** The picture's long edge, in pixels. */
  imageLongEdge: 1_568,
  /** How deep the tree is read: Slack's composer sits 24 to 26 levels down. */
  depth: 60,
} as const;

/** Where a piece or an element is: on the whole screen, and from the picked window's top left. */
export type AskBounds = { screen: AskRect; window: AskRect };

/**
 * One piece of text in reading order: a line of words, a heading, a link, a
 * control's label. `depth` is its nesting under the window, for indenting.
 */
export type AskPiece = {
  role: string;
  text: string;
  depth: number;
  /** The element's ref when the piece is an actionable element (`elements`). */
  ref?: string;
  /** A field's or a combobox's value. */
  value?: string;
  states?: string[];
  bounds: AskBounds | null;
  /** Some of it showed on the screen at the press: inside the window and its display, not under a window in front, not scrolled away. */
  visible: boolean;
  /** Region picks only: whether the whole element lies inside the region, or only part of it. */
  coverage?: "full" | "partial";
  /** Region picks only: the share of the element's area inside the region, 0 to 1. */
  covered?: number;
  /**
   * Region picks only: 1 when the text is exactly what lies inside, 0.5 when a
   * partly covered element is given whole because no word positions were read.
   */
  confidence?: number;
  /**
   * Reserved for a later round, never set by this one: the words inside the
   * region with their bounds, and the element's text just before and after
   * them (report-round4-region, method 2). Until then a partly covered
   * element carries its whole `text` at `confidence` 0.5.
   */
  words?: { text: string; bounds: AskBounds }[];
  before?: string;
  after?: string;
};

/** Something on the screen that can be pressed, typed into or changed. */
export type AskElement = {
  /** agent-desktop's ref (`@<snapshot>:eN`); valid only for the snapshot it came from. */
  ref: string;
  role: string;
  name: string;
  value?: string;
  states?: string[];
  /** What the element offers: `click`, `set-value`, `type`, `scroll`, `select`, `toggle`, `expand`, `collapse`. */
  actions: string[];
  bounds: AskBounds | null;
  visible: boolean;
};

/** A list the app reported rows of: how many were read, and whether that is all of it. */
export type AskList = {
  role: string;
  shown: number;
  /** The app's own total; null when it reports none (a web list). */
  total: number | null;
  /** `loaded` when only what the app has loaded was read: a virtualized list may hold more beyond it. */
  range: "complete" | "loaded";
};

export type AskImage = {
  mime: "image/jpeg";
  /** Base64, without a `data:` prefix. */
  data: string;
  width: number;
  height: number;
  /** The screen rectangle the picture shows, in `unit`. */
  area: AskRect;
  /** Picture pixels per `unit`: `image px = (screen - area origin) * scale`. */
  scale: number;
};

export type AskBundle = {
  v: typeof ASK_BUNDLE_VERSION;
  kind: "window" | "region";
  /** `point` on macOS (the main display's top left is 0,0; a display to its left has negative x), `pixel` on Windows. */
  unit: "point" | "pixel";
  /** When the hotkey was pressed, in Unix milliseconds: everything here is the screen at that moment. */
  capturedAt: number;
  app: { name: string; pid: number };
  window: {
    /** agent-desktop's window id. */
    id: string;
    title: string;
    bounds: AskRect;
    /** The page's address when the window shows one in an address field; null otherwise. */
    url: string | null;
  };
  /** The element that had the keyboard, with its draft. */
  focus: { ref: string; role: string; name: string; value: string } | null;
  pieces: AskPiece[];
  elements: AskElement[];
  /** Region picks only. */
  region?: { screen: AskRect; window: AskRect };
  image: AskImage | null;
  completeness: {
    source: "accessibility";
    /** The tree was read to its end within the depth and the time allowed. */
    complete: boolean;
    lists: AskList[];
    /** What the caps and the region left out, by reason. */
    dropped: Record<string, number>;
    /** Whether the window's text was read; `unavailable` when the reader failed, and the picture alone stands for the window (report-round3-context: an app not ready in time). */
    text: "read" | "unavailable";
    /** Why there is no picture, when there is none. */
    image: "captured" | "permission" | "failed";
  };
};

/** The chip's words for the pick, before the bundle is read. */
export type AskTarget = { kind: "window" | "region"; app: string; title: string };

/**
 * One state of a pick, sent to the small window on every change: the
 * press, each new target, the read finishing. `session` changes with each
 * press, so a page can drop an update from an earlier one.
 */
export type AskUpdate = {
  session: string;
  /** The overlay is up and a click or a drag still changes the target. */
  picking: boolean;
  state: "reading" | "ready" | "failed";
  target: AskTarget;
  bundle: AskBundle | null;
  /** Why the read failed: `permission` (macOS Accessibility missing), `read` (the reader answered with an error or nothing). */
  failure: "permission" | "read" | null;
};

/** What the small window's preload exposes; nothing else of the host reaches that page. */
export type HideAskBridge = {
  /** Registers, then asks for the current state, so a page that loads late still gets it. Returns the unsubscribe. */
  onUpdate(listener: (update: AskUpdate) => void): () => void;
  /** The question went out: close the overlay and keep the small window for the answer. */
  endPicking(): void;
  /** Hide the small window and the overlay; the page keeps its draft for the next press. */
  close(): void;
  /**
   * Hide's own window, brought forward (made again when the operator closed it, as the Dock's or the tray's Open Hide
   * makes it) and showing Hide Bot's room, where the conversation the small window asked in is kept (⌘Enter).
   */
  openHide(): void;
  /** The height the page's content needs, in CSS pixels; the host keeps it within `ASK_WINDOW`'s heights and on the screen. */
  setHeight(height: number): void;
};

/** The small window's width and the heights it takes, in CSS pixels (Doop ①: input with a chip, then the answer under it). */
export const ASK_WINDOW = { width: 380, minHeight: 120, initialHeight: 176, maxHeight: 640 } as const;

declare global {
  interface Window {
    hideAsk?: HideAskBridge;
  }
}

const isRect = (value: unknown): value is AskRect => Array.isArray(value) && value.length === 4 && value.every((n) => typeof n === "number" && Number.isFinite(n));
const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/**
 * The update the page may trust, or null. The host builds it, but what
 * crosses the bridge is checked all the same, and a bundle of another
 * version is refused rather than read with the wrong fields.
 */
export function readAskUpdate(value: unknown): AskUpdate | null {
  if (!isRecord(value)) return null;
  const { session, picking, state, target, bundle, failure } = value;
  if (typeof session !== "string" || typeof picking !== "boolean") return null;
  if (state !== "reading" && state !== "ready" && state !== "failed") return null;
  if (failure !== null && failure !== "permission" && failure !== "read") return null;
  if (!isRecord(target) || (target.kind !== "window" && target.kind !== "region") || typeof target.app !== "string" || typeof target.title !== "string") return null;
  if (bundle !== null && !isAskBundle(bundle)) return null;
  if (state === "ready" && bundle === null) return null;
  return value as AskUpdate;
}

function isAskBundle(value: unknown): value is AskBundle {
  if (!isRecord(value) || value.v !== ASK_BUNDLE_VERSION) return false;
  const { kind, unit, app, window, pieces, elements, completeness } = value;
  if ((kind !== "window" && kind !== "region") || (unit !== "point" && unit !== "pixel")) return false;
  if (!isRecord(app) || typeof app.name !== "string" || typeof app.pid !== "number") return false;
  if (!isRecord(window) || typeof window.id !== "string" || typeof window.title !== "string" || !isRect(window.bounds)) return false;
  if (!Array.isArray(pieces) || !pieces.every((piece) => isRecord(piece) && typeof piece.role === "string" && typeof piece.text === "string" && typeof piece.visible === "boolean")) return false;
  if (!Array.isArray(elements) || !elements.every((element) => isRecord(element) && typeof element.ref === "string" && Array.isArray(element.actions))) return false;
  if (kind === "region" && !(isRecord(value.region) && isRect(value.region.screen) && isRect(value.region.window))) return false;
  return isRecord(completeness) && typeof completeness.complete === "boolean";
}

/**
 * The bundle as lines an agent reads: the window, then each piece indented by
 * depth with its role, ref, value and states, marked when it was off screen or
 * only partly inside the region, then what was left out.
 */
export function askBundleText(bundle: AskBundle): string {
  const head = [`${bundle.app.name} · ${bundle.window.title}`];
  if (bundle.window.url) head.push(`url: ${bundle.window.url}`);
  if (bundle.region) head.push(`region (${bundle.unit}, screen): ${bundle.region.screen.join(", ")}`);
  const lines = bundle.pieces.map((piece) => {
    const parts = [`${"  ".repeat(Math.min(piece.depth, 8))}${piece.role}`];
    if (piece.ref) parts.push(piece.ref);
    if (piece.text) parts.push(JSON.stringify(piece.text));
    if (piece.value) parts.push(`= ${JSON.stringify(piece.value)}`);
    if (piece.states?.length) parts.push(`(${piece.states.join(",")})`);
    if (!piece.visible) parts.push("[off screen]");
    if (piece.coverage === "partial") parts.push(`[partly inside: ${Math.round((piece.covered ?? 0) * 100)}%]`);
    return parts.join(" ");
  });
  const notes: string[] = [];
  for (const list of bundle.completeness.lists) {
    if (list.range === "loaded") notes.push(`a ${list.role} holds only the ${list.shown} rows the app loaded`);
    else if (list.total !== null && list.total > list.shown) notes.push(`a ${list.role} shows ${list.shown} of ${list.total} rows`);
  }
  const dropped = Object.entries(bundle.completeness.dropped).filter(([, count]) => count > 0);
  if (dropped.length > 0) notes.push(`left out: ${dropped.map(([reason, count]) => `${count} ${reason}`).join(", ")}`);
  if (bundle.completeness.text === "unavailable") notes.push("the window's text could not be read; only its picture is attached");
  else if (!bundle.completeness.complete) notes.push("the read stopped before the end of the window");
  return [...head, ...lines, ...notes.map((note) => `(${note})`)].join("\n");
}
