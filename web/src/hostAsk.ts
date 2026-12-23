// Ask with a hotkey: what the desktop host hands the small window it opens
// after Hide & Peek's chord (⇧⌘Space or Ctrl+Shift+Space until the operator picks another) and a pick of a window
// or a region (UI_BEHAVIOR.md, Ask with a hotkey). The host reads the screen
// at the press, builds one bundle (`desktop/src/main/ask/bundle.ts`) and sends
// it to the page through `window.hideAsk`, which only the small window's
// preload exposes. This file is the contract both sides compile against:
// the page owns the input, the chip and the answer; the host owns the read.

import type { LiveSpeechBridge, ProbedPath } from "./host";

/** A rectangle as `[x, y, width, height]` in the bundle's `unit`. */
export type AskRect = [number, number, number, number];

/** The search parameter that makes the shell's page the small window's (`?ask=1`, beside the token in the hash). */
export const ASK_PARAM = "ask";

/** Whether this page is the small window of Ask with a hotkey, whose preload gives it `window.hideAsk`: a page of the desktop app without its window bridge. */
export function askPage(): boolean {
  return typeof window !== "undefined" && "hideAsk" in window;
}

/** The bundle's format; a reader refuses another number rather than guess at its fields. */
export const ASK_BUNDLE_VERSION = 2;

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
  /**
   * `window`: the picked window alone, as it was drawn at the press, whatever stood in front of it.
   * `screen`: a region, as the screen showed it at the press, other windows included. A window with no picture of its own has none.
   */
  source: "window" | "screen";
  /** When the picture was taken, in Unix milliseconds: always the press, for every window and a region alike. */
  takenAt: number;
  /** False when the picture shows only part of what was picked (a region across two displays, a window partly off every display). */
  complete: boolean;
};

/** The semantic role buckets an app note counts its tries by (`desktop/src/main/ask/notes/appNotes.ts`). */
export type AskRoleKey =
  | "button"
  | "link"
  | "heading"
  | "paragraph"
  | "text"
  | "field"
  | "combobox"
  | "checkbox"
  | "radio"
  | "slider"
  | "tab"
  | "menuitem"
  | "image"
  | "table"
  | "cell"
  | "row"
  | "list"
  | "item"
  | "navigation"
  | "article"
  | "toolbar"
  | "dialog"
  | "landmark"
  | "element";

const ROLE_KEYS: Readonly<Record<string, AskRoleKey>> = {
  button: "button",
  link: "link",
  heading: "heading",
  paragraph: "paragraph",
  text: "text",
  field: "field",
  combobox: "combobox",
  checkbox: "checkbox",
  radio: "radio",
  slider: "slider",
  incrementor: "slider",
  tab: "tab",
  menuitem: "menuitem",
  image: "image",
  table: "table",
  cell: "cell",
  row: "row",
  list: "list",
  item: "item",
  navigation: "navigation",
  article: "article",
  toolbar: "toolbar",
  dialog: "dialog",
  alertdialog: "dialog",
  alert: "dialog",
  banner: "landmark",
  main: "landmark",
  contentinfo: "landmark",
  complementary: "landmark",
  form: "landmark",
  search: "landmark",
  region: "landmark",
  landmark: "landmark",
};


/** An app's name as the operator knows it: Windows names a process with its `.exe`, which no screen shows. */
export function shownAppName(name: string): string {
  return name.replace(/\.exe$/i, "");
}


/** The localized role bucket for an element's role as the bundle tells it (folded in `desktop/src/main/ask/roles.ts`), shared by the pick overlay and the small window's chip. */
export function askRoleKey(role: string): AskRoleKey {
  return ROLE_KEYS[role] ?? "element";
}

export type AskBundle = {
  v: typeof ASK_BUNDLE_VERSION;
  kind: "window" | "region";
  /** `point` on macOS (the main display's top left is 0,0; a display to its left has negative x), `pixel` on Windows. */
  unit: "point" | "pixel";
  /** When the hotkey was pressed, in Unix milliseconds: the window list and the region's picture are the screen at that moment. */
  capturedAt: number;
  /**
   * When the window's text was read: right after the press, the window in front first and the others in stacking order
   * after it, while the small window already has the keyboard (operator decision, 2026-12-14). What changed in between
   * is in the text and not in the press-time picture.
   */
  readAt: number;
  app: { name: string; pid: number };
  window: {
    /** agent-desktop's window id; empty for a region over no window, whose `title` and `app` are empty too. */
    id: string;
    title: string;
    /** The window's visible frame on the screen; every piece's `window` rectangle is measured from its top left. */
    bounds: AskRect;
    /**
     * `visible` when `bounds` is the frame a person sees. `approximate` on Windows when the system did not say the frame in
     * time: `bounds` then includes the window's invisible resize border (about 9 px left, right and bottom at 150%).
     */
    frame: "visible" | "approximate";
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
  /** What earlier tries in this app taught, as lines the agent reads, and how to leave another (`desktop/src/main/ask/notes/`). */
  known?: string[];
};

/** The chip's words for the pick, before the bundle is read. */
export type AskTarget = {
  kind: "window" | "region";
  /** Empty for a region over no window, or before the press's window list says whose it is. */
  app: string;
  title: string;
};

/**
 * One state of a pick, sent to the small window on every change: the
 * press, each new target, the read finishing. `session` changes with each
 * press, so a page can drop an update from an earlier one. A press starts
 * `folded` and `choosing`: the window has the keyboard and draws nothing,
 * while the overlay draws Hide's face beside the pointer.
 */
export type AskUpdate = {
  session: string;
  /** Which pick of the press it is of, from 0, which is none yet: each one the operator makes is a read of its own, however alike two are named. */
  pick: number;
  /** The overlay is up and a click or a drag still changes the target. */
  picking: boolean;
  /** Nothing of the card shows: the operator still chooses with the face, or drags. The box has the keyboard all the same. */
  folded: boolean;
  /** `choosing`: nothing is picked, so there is no target, and a question waits for one. */
  state: "choosing" | "reading" | "ready" | "failed";
  target: AskTarget | null;
  /** The picked app's icon as a PNG `data:` URL, once the system gave one. */
  icon: string | null;
  /** While its text is still read, the picture the press took of the pick, once it is in; a ready pick's is its bundle's. */
  preview: AskImage | null;
  /** The most the card may take on the display it stands on, in CSS pixels. */
  maxHeight: number;
  /**
   * Where the desk Hide stands from the card, which a tail on the card's edge points at: `down` under the card or `up`
   * over it, `x` its middle from the card's left; null while no desk Hide stands beside it.
   */
  tail: AskTail | null;
  /** The card's height the operator chose by its edges, which it stands at, its conversation scrolling inside; null while it follows what it holds. */
  height: number | null;
  bundle: AskBundle | null;
  /** Why the read failed: `permission` (macOS Accessibility missing), `read` (the reader answered with an error or nothing). */
  failure: "permission" | "read" | null;
};

export type AskTail = { side: "down" | "up"; x: number };

/** An update whose pick stands: what the box's chip draws. */
export type AskPicked = AskUpdate & { target: AskTarget };

/** Where a small window's page drew its card, in its window's own pixels, and whether a press that began on it is still held. */
export type CardBox = { x: number; y: number; width: number; height: number; held: boolean };

/**
 * Whether the hotkey conversation works now and what it does in a few words (`doing`, the working line's), the question
 * it waits on the operator for (`DeskThreadAsk.id`, a card of its own: a step hard to undo, the screen, its agent's
 * question) or null, and whether an answer waits unread: the desk Hide shows them by its pose and the bubble over it.
 */
/**
 * What the hotkey conversations do now (`hotkeyActivity`); `thread`, the desk thread whose conversation the small window
 * shows drawn, which the screen mini steps aside for: a question of that thread stands in the small window alone
 * (`miniWindow.ts`), and none while its list of past conversations stands in its place; `about`, the conversation
 * the desk Hide's pose and bubble speak of, the one that asks, else the one with an answer not read yet, which its `보기`
 * and a press on it show (review S1); null for neither; and `talking`, whether a conversation is chosen in the window,
 * drawn or not (its list standing, its page still read), which the size chosen by its edges stands at the height of: a
 * new one with nothing in it yet fits what it holds.
 */
export type AskActivity = { working: boolean; doing: string | null; asking: string | null; unread: boolean; thread: number | null; about: number | null; talking: boolean };

/** The most of `doing` the host takes, a bubble's one line. */
export const ASK_DOING_MAX = 120;

/** The activity the host may trust, or null. */
export function readAskActivity(value: unknown): AskActivity | null {
  if (!isRecord(value) || typeof value.working !== "boolean" || typeof value.unread !== "boolean" || !(value.asking === null || typeof value.asking === "string")) return null;
  if (!(value.doing === null || (typeof value.doing === "string" && value.doing.length <= ASK_DOING_MAX))) return null;
  const thread = (one: unknown): one is number | null => one === null || (typeof one === "number" && Number.isInteger(one) && one > 0);
  if (!thread(value.thread) || !thread(value.about) || typeof value.talking !== "boolean") return null;
  return { working: value.working, doing: value.doing, asking: value.asking, unread: value.unread, thread: value.thread, about: value.about, talking: value.talking };
}

/** What the small window's preload exposes; nothing else of the host reaches that page. */
export type HideAskBridge = {
  /** Registers, then asks for the current state, so a page that loads late still gets it. Returns the unsubscribe. */
  onUpdate(listener: (update: AskUpdate) => void): () => void;
  /** The Hide & Peek conversation Hide's window asked to continue here (`작은 창에서 이어가기`), which the window shows from then. Returns the unsubscribe. */
  onContinue(listener: (thread: number) => void): () => void;
  /** The page has drawn press `session`, so nothing of an earlier one is left in the window and it may show. */
  drawn(session: string): void;
  /** The question went out: close the overlay and keep the small window for the answer. */
  endPicking(): void;
  /**
   * `앱 붙이기`: picking comes on as the chord turns it on, with the window where it stands and its words kept, or, while
   * it is on, goes off as Esc turns it off.
   */
  pick(): void;
  /** Fold the small window into the desk Hide with the overlay (`×`, Esc); the page keeps its draft for the next press. */
  close(): void;
  /** Fold the small window into the desk Hide (`–`); the overlay goes. */
  fold(): void;
  /**
   * Hide's own window, brought forward (made again when the operator closed it, as the Dock's or the tray's Open Hide
   * makes it) and showing Hide Bot's room, where the conversation the small window asked in is kept (⌘Enter, `↗`); the
   * small window stays as it is.
   */
  openHide(): void;
  /** macOS's Accessibility settings, for a pick that could not be read for want of it; the pick ends, since its overlay stands over every window. */
  openSettings(): void;
  /** Where the page's card stands in its window, and whether a press on it is still held; the rest of the window lets the mouse through to what lies under it. */
  card(box: CardBox): void;
  /** The height the page's card needs, in CSS pixels; the host keeps it within `ASK_WINDOW`'s heights and on the screen. */
  setHeight(height: number): void;
  /** A press on the card's handle began or ended: the host moves the window with the pointer meanwhile, and keeps where it was let go. */
  move(phase: "start" | "end"): void;
  /**
   * A press on one of the card's outer edges or its corner began or ended: the host sizes the window with the pointer
   * meanwhile, within `ASK_WINDOW`'s widths and the work area's height, and keeps the size it was let go at.
   */
  resize(phase: "start" | "end", edge: AskEdge): void;
  /** Whether the conversation works, asks or holds an answer not read yet, told on each change. */
  activity(activity: AskActivity): void;
  /** Which of these paths of this computer exist and what they are, as the main window's host answers (`HostBridge.probePaths`): what the conversation's file chips are found by. */
  probePaths(paths: string[]): Promise<ProbedPath[]>;
  /** A path of this computer the conversation names, handed to the system as the main window's ⌘-click hands it (`HostBridge.openPath`): the small window has no Views to open it in. */
  openPath(path: string): void;
  /** On-device live speech words while dictating or talking in the small window (macOS); absent elsewhere. */
  liveSpeech?: LiveSpeechBridge;
};

/**
 * How much larger than its card the system window of a small window is, on each side, in CSS pixels: the window is
 * see-through and the page draws the card's shadow there (`WindowCard`), since the one the system draws comes with a
 * black line around the card on macOS and not at all on Windows. The small ask window's and the screen mini's.
 */
export const CARD_SHADOW = { top: 12, side: 20, bottom: 28 } as const;

/** The small window's card: its width, its edge included, and the heights it takes, in CSS pixels (Doop 리디자인 ②). */
export const ASK_WINDOW = {
  width: 382,
  minHeight: 60,
  initialHeight: 128,
  maxHeight: 640,
  /** The widths the operator may size the card to by its edges (operator, 2026-12-18). */
  minWidth: 360,
  maxWidth: 720,
  /** The least a card the operator sized stands, its box and keys whole under its head; at most the work area's height. */
  minChosenHeight: 200,
} as const;

/** The card's edge or corner a resize holds: its left edge, its top or bottom edge, or the corner between them. */
export type AskEdge = "left" | "top" | "bottom" | "top-left" | "bottom-left";

const EDGES: readonly string[] = ["left", "top", "bottom", "top-left", "bottom-left"];

/** An edge the host may trust, or null. */
export function readAskEdge(value: unknown): AskEdge | null {
  return typeof value === "string" && EDGES.includes(value) ? (value as AskEdge) : null;
}

declare global {
  interface Window {
    hideAsk?: HideAskBridge;
  }
}

const isRect = (value: unknown): value is AskRect => Array.isArray(value) && value.length === 4 && value.every((n) => typeof n === "number" && Number.isFinite(n));
const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/** The card's place the host may trust, or null. */
export function readCardBox(value: unknown): CardBox | null {
  if (!isRecord(value) || typeof value.held !== "boolean") return null;
  const { x, y, width, height, held } = value;
  if (![x, y, width, height].every((one) => typeof one === "number" && Number.isFinite(one) && one >= 0)) return null;
  return { x, y, width, height, held } as CardBox;
}

/**
 * The update the page may trust, or null. The host builds it, but what
 * crosses the bridge is checked all the same, and a bundle of another
 * version is refused rather than read with the wrong fields.
 */
export function readAskUpdate(value: unknown): AskUpdate | null {
  if (!isRecord(value)) return null;
  const { session, pick, picking, folded, state, target, icon, preview, maxHeight, tail, bundle, failure } = value;
  if (typeof session !== "string" || typeof picking !== "boolean" || typeof folded !== "boolean" || !isCount(pick)) return null;
  if (!(tail === null || (isRecord(tail) && (tail.side === "down" || tail.side === "up") && typeof tail.x === "number" && Number.isFinite(tail.x)))) return null;
  if (!(value.height === null || (typeof value.height === "number" && value.height > 0))) return null;
  if (!(icon === null || (typeof icon === "string" && icon.startsWith("data:image/png;base64,"))) || !isImage(preview) || (preview !== null && state !== "reading")) return null;
  if (typeof maxHeight !== "number" || !(maxHeight > 0)) return null;
  if (state === "choosing") return target === null && bundle === null && failure === null ? (value as AskUpdate) : null;
  if (!isRecord(target) || (target.kind !== "window" && target.kind !== "region") || typeof target.app !== "string" || typeof target.title !== "string") return null;
  // Each state carries exactly what it says: reading nothing yet, ready its bundle, failed its reason.
  if (state === "reading" && !(bundle === null && failure === null)) return null;
  // A ready bundle is of the pick its chip names: a region chip over a whole window's bundle would send what it does not show.
  if (state === "ready" && !(failure === null && isAskBundle(bundle) && bundle.kind === target.kind)) return null;
  if (state === "failed" && !(bundle === null && (failure === "permission" || failure === "read"))) return null;
  if (state !== "reading" && state !== "ready" && state !== "failed") return null;
  return value as AskUpdate;
}

const isCount = (value: unknown): boolean => typeof value === "number" && Number.isInteger(value) && value >= 0;
const isBounds = (value: unknown): boolean => value === null || (isRecord(value) && isRect(value.screen) && isRect(value.window));
const isStrings = (value: unknown): boolean => Array.isArray(value) && value.every((item) => typeof item === "string");
/** An optional field: absent, or of its type. */
const optional = (value: unknown, check: (value: unknown) => boolean): boolean => value === undefined || check(value);
const isText = (value: unknown): boolean => typeof value === "string";
const isShare = (value: unknown): boolean => typeof value === "number" && value >= 0 && value <= 1;

function isPiece(value: unknown, region: boolean): boolean {
  if (!isRecord(value) || typeof value.role !== "string" || typeof value.text !== "string" || !isCount(value.depth) || typeof value.visible !== "boolean" || !isBounds(value.bounds)) return false;
  if (!optional(value.ref, isText) || !optional(value.value, isText) || !optional(value.states, isStrings)) return false;
  // Coverage belongs to a region's pieces only.
  if (!region) return value.coverage === undefined && value.covered === undefined && value.confidence === undefined;
  return optional(value.coverage, (coverage) => coverage === "full" || coverage === "partial") && optional(value.covered, isShare) && optional(value.confidence, isShare);
}

function isElement(value: unknown): boolean {
  return isRecord(value) && typeof value.ref === "string" && typeof value.role === "string" && typeof value.name === "string" && isStrings(value.actions) && typeof value.visible === "boolean" && isBounds(value.bounds)
    && optional(value.value, isText) && optional(value.states, isStrings);
}

function isImage(value: unknown): boolean {
  if (value === null) return true;
  if (!isRecord(value)) return false;
  return value.mime === "image/jpeg" && typeof value.data === "string" && isCount(value.width) && isCount(value.height) && isRect(value.area) && typeof value.scale === "number" && value.scale > 0
    && (value.source === "window" || value.source === "screen") && typeof value.takenAt === "number" && typeof value.complete === "boolean";
}

function isCompleteness(value: unknown): boolean {
  if (!isRecord(value) || value.source !== "accessibility" || typeof value.complete !== "boolean") return false;
  if (value.text !== "read" && value.text !== "unavailable") return false;
  if (value.image !== "captured" && value.image !== "permission" && value.image !== "failed") return false;
  if (!Array.isArray(value.lists) || !value.lists.every((list) => isRecord(list) && typeof list.role === "string" && isCount(list.shown) && (list.total === null || isCount(list.total)) && (list.range === "complete" || list.range === "loaded"))) return false;
  return isRecord(value.dropped) && Object.values(value.dropped).every(isCount);
}

function isAskBundle(value: unknown): value is AskBundle {
  if (!isRecord(value) || value.v !== ASK_BUNDLE_VERSION) return false;
  const { kind, unit, app, window, focus, pieces, elements, completeness } = value;
  if ((kind !== "window" && kind !== "region") || (unit !== "point" && unit !== "pixel")) return false;
  if (typeof value.capturedAt !== "number" || typeof value.readAt !== "number") return false;
  if (!isRecord(app) || typeof app.name !== "string" || typeof app.pid !== "number") return false;
  if (!isRecord(window) || typeof window.id !== "string" || typeof window.title !== "string" || !isRect(window.bounds) || (window.frame !== "visible" && window.frame !== "approximate") || (window.url !== null && typeof window.url !== "string")) return false;
  if (focus !== null && !(isRecord(focus) && typeof focus.ref === "string" && typeof focus.role === "string" && typeof focus.name === "string" && typeof focus.value === "string")) return false;
  if (!Array.isArray(pieces) || !pieces.every((piece) => isPiece(piece, kind === "region"))) return false;
  if (!Array.isArray(elements) || !elements.every(isElement)) return false;
  // A region has its rectangle, and a window pick none.
  if (kind === "region" ? !(isRecord(value.region) && isRect(value.region.screen) && isRect(value.region.window)) : value.region !== undefined) return false;
  if (!isImage(value.image) || !optional(value.known, isStrings)) return false;
  // A bundle with neither text nor a picture says nothing; the host sends `failed` for it.
  if (isRecord(completeness) && completeness.text === "unavailable" && value.image === null) return false;
  return isCompleteness(completeness);
}

/** The most a message's context may take, in UTF-8 bytes: the core refuses the whole question past it (`DESK_CONTEXT_BYTES`). */
export const ASK_CONTEXT_BYTES = 128 * 1024;
/** What a bundle's own text is cut to when it is built (`buildBundle`), well under `ASK_CONTEXT_BYTES`: room is left for what is known about the app. */
export const ASK_TEXT_BUDGET = 120 * 1024;

const utf8Size = (text: string): number => new TextEncoder().encode(text).length;

/** One piece as a line an agent reads (`askBundleText`): indented by depth, with its role, ref, words, value and states, marked when it was off screen or only partly inside the region. */
export function askPieceLine(piece: AskPiece): string {
  const parts = [`${"  ".repeat(Math.min(piece.depth, 8))}${piece.role}`];
  if (piece.ref) parts.push(piece.ref);
  if (piece.text) parts.push(JSON.stringify(piece.text));
  if (piece.value) parts.push(`= ${JSON.stringify(piece.value)}`);
  if (piece.states?.length) parts.push(`(${piece.states.join(",")})`);
  if (!piece.visible) parts.push("[off screen]");
  if (piece.coverage === "partial") parts.push(`[partly inside: ${Math.round((piece.covered ?? 0) * 100)}%]`);
  return parts.join(" ");
}

/**
 * The bundle as lines an agent reads: the window, then each piece indented by
 * depth with its role, ref, value and states, marked when it was off screen or
 * only partly inside the region, then what was left out, and what is known
 * about the app.
 */
export function askBundleText(bundle: AskBundle): string {
  const head = [bundle.window.id === "" ? "a part of the screen, over no window" : `${bundle.app.name} · ${bundle.window.title}`];
  if (bundle.window.url) head.push(`url: ${bundle.window.url}`);
  if (bundle.window.frame === "approximate") head.push("(window coordinates include the window's invisible border)");
  if (bundle.region) head.push(`region (${bundle.unit}, screen): ${bundle.region.screen.join(", ")}`);
  const lines = bundle.pieces.map(askPieceLine);
  const notes: string[] = [];
  for (const list of bundle.completeness.lists) {
    if (list.range === "loaded") notes.push(`a ${list.role} holds only the ${list.shown} rows the app loaded`);
    else if (list.total !== null && list.total > list.shown) notes.push(`a ${list.role} shows ${list.shown} of ${list.total} rows`);
  }
  const dropped = Object.entries(bundle.completeness.dropped).filter(([, count]) => count > 0);
  if (dropped.length > 0) notes.push(`left out: ${dropped.map(([reason, count]) => `${count} ${reason}`).join(", ")}`);
  if (bundle.completeness.text === "unavailable") notes.push(bundle.window.id === "" ? "only its picture is attached" : "the window's text could not be read; only its picture is attached");
  if (bundle.image && !bundle.image.complete) notes.push("the picture shows only part of what was picked");
  else if (!bundle.completeness.complete) notes.push("the read stopped before the end of the window");
  const shown = [...head, ...lines, ...notes.map((note) => `(${note})`)].join("\n");
  // What is known is extra: it goes whole, or not at all where the window's own text leaves it no room.
  const known = bundle.known?.length ? `\n\n${bundle.known.join("\n")}` : "";
  return utf8Size(shown + known) <= ASK_CONTEXT_BYTES ? shown + known : shown;
}
