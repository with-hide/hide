// Ask with a hotkey: the desktop host's app-action runner.
//
// Receives `ActRequest` from `hided` over the existing loopback host gateway
// (`POST /app-act`), resolves the target window (the window the conversation
// was asked over by default, or a named app's front window), validates refs
// against the latest read only, executes background-first ladders through
// the bundled `agent-desktop` serial runner (plus Windows MSAA/wheel
// background fallbacks), re-reads after every step to confirm the observed
// effect, and returns one structured `ActResult`.
//
// Every step goes through one runner (`attempt`): run the child with the
// act's time left, read the window again whatever the child answered, and
// judge the read with the act's own test. Physical input is never performed
// here: when every background step fails or reads unchanged, `ActHost`
// returns `needs_physical` with the reason and the exact `PhysicalAction`,
// placed from the latest read, for node `takeover` to ask permission for.
//
// A step that is hard to undo (`final.ts`) is never made by the act that asks
// for it: it answers `needs_confirm`, and `confirmed` makes it, once, when the
// operator said yes on its card (`../physical/takeover.ts`).

import { ASK_LIMITS } from "../../../../../web/src/hostAsk";
import type { LogFields } from "../../log";
import { AgentDesktopError, parseSnapshot, parseWindows, type AdNode, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "../agentDesktop";
import { createHash } from "node:crypto";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { holds } from "../rect";
import { pickable, type PickWindow } from "../pick";
import { stackWindows, type MacStack } from "../stack";
import type { HostCall } from "../../browserCdp";
import {
  ACT_DEADLINE_MS,
  ACT_MAX_ATTEMPTS,
  ACT_MAX_BODY_BYTES,
  ACT_MAX_READ_BYTES,
  ACT_SOCKET_MS,
  hasLineBreak,
  isSendKey,
  parseActRequest,
  type ActAction,
  type ActConfirm,
  type ActDirection,
  type ActFound,
  type ActPhysicalReason,
  type ActRefusalCode,
  type ActRequest,
  type ActResult,
  type PlaceHeld,
  type ActStepAttempt,
  type ActStepOutcome,
  type ActTargetSelector,
  type ElementIdentity,
  type PhysicalAction,
  type PhysicalPoint,
} from "./contract";
import { fieldValueMatches, findComposer, heldOnOneLine, inSecure, insertedInto, isEditable, isWritable, mayHideBox, normalizeFieldValue, pageAddress, readBox, readFieldText, sameBox, saysNothing, searches, type BoxRead } from "./box";
import { detectScrollChange, detectUiChange } from "./change";
import { alike, findSameNode, followList, indexNodes, inPage, insideFrame, isFocused, isNodeVisible, isWhole, nodesWhere, pathTo, pinList, shownWhole, type PinnedList } from "./find";
import { askedWords, cardOf, changedFact, dialogFact, finalOf, openedOver, sameRoom, yesOf, type Final, type FinalFact, type FinalPress, type Reaching } from "./final";
import { hiddenByState, innerText } from "../roles";
import { actOf, called, pressedByMouse, takesPress, tellsItself } from "./press";
import { reachOf, type AskBox, type Reached } from "./reach";
import { directionToward, findScrollbar, findScrollContainer, listAround, nextScrollbarValue, scrollsOnly } from "./scroll";
import { resolveTargetWindow, type PickedTarget } from "./target";
import { buildReadView, elementLabel, fitReadView } from "./view";
import { placeIn, pointFor, pointIn, sceneOf, type Scene, drawnAt } from "./scene";
import { inSight, type PressMarker } from "./arrow";
import type { AppNotes } from "../notes/appNotes";
import { WIN_ACT_DEADLINE_MS, type MsaaOutcome, type WinBackgroundFallback } from "./winMsaa";
import { aimAt, sameWindow, type HitTester } from "./hit";
import { addedWhole, type Appended, type AppendWay, type BoxAppender } from "./append";
import { heldParts, pixelsOf, samePixels } from "./held";
import { pointOnScreen, type Picture, type Shot, type ShotRefusal, type ShotWay, type Shots } from "./shots";

type Log = { event(name: string, fields: LogFields): void };

export type ActReader = Pick<
  AgentDesktop,
  | "actFolder"
  | "releaseActFolder"
  | "actFoldersHeld"
  | "actListWindows"
  | "actSnapshot"
  | "actSetValue"
  | "actClick"
  | "actFocus"
  | "actScroll"
  | "actScrollTo"
  | "actPress"
  | "actValue"
  | "actUnit"
>;

export type ActHostDeps = {
  /** Whether Ask with a hotkey is on: while it is off no act runs, and one under way starts no further child. */
  on: () => boolean;
  platform: NodeJS.Platform;
  ownPid: number;
  passThrough?: (window: AdWindow) => boolean;
  /** Hide's own small windows a background press goes through (the idle pick overlay, the small window, the mini): they do not cover a place pointed at in a picture. Any other window does. */
  seeThrough?: (window: AdWindow) => boolean;
  reader: ActReader | null;
  stack: Pick<MacStack, "read"> | null;
  winFallback: WinBackgroundFallback | null;
  displays: () => readonly AdRect[];
  log: Log;
  /** Where Hide presses in the background, drawn for a moment over a target in sight (`arrow.ts`); none in tests. */
  marker?: PressMarker | null;
  /** What is learned of each app: the acts that did not go through, and the lines agents leave (`../notes/`); none in tests. */
  notes?: Pick<AppNotes, "ended" | "keep"> | null;
  /** Pictures of a window for `screenshot`, and where they are kept for `click --xy` (`shots.ts`); none: neither runs. */
  shots?: {
    /** The reader's picture of the window, saved to `file`, as kept (`readerPicture`); null when it is not one. */
    fromFile?(file: string, window: ShotWindow): Picture | null;
    /** A capture of the window by the host (macOS: the system's capture of the window alone; else the app's capture of every window), when the reader gave none. */
    take(window: ShotWindow): Promise<Picture | null>;
    store: Pick<Shots, "keep" | "usable" | "clear" | "find" | "get" | "turnBegan" | "forget">;
    /** Ends the capture's helper, when it has one. */
    stop?(): Promise<void>;
  } | null;
  /** What stands at a place of a window, by its app's accessibility (`hit.ts`); none: `click --xy` does not run. */
  hits?: HitTester | null;
  /** Adds words at the end of a box that does not tell what it holds (`append.ts`); none: the operator writes there. */
  appender?: BoxAppender | null;
  sleep?: (ms: number) => Promise<void>;
  now?: () => number;
};

/** The window a picture is taken of: its id and its frame. */
type ShotWindow = { id: string; bounds: AdRect };

type ReadSession = {
  readId: string;
  /** The conversation whose read this is: its refs are that conversation's alone. */
  conversationId: string;
  /** The turn it was read in (`ActRequest.turn`): its refs are that turn's alone. */
  turn: number | undefined;
  /** Whether the act that read it named its window (`--app`, `--window`), else the conversation's window then (`pickedKey`). */
  explicit: boolean;
  pickedKey: string | null;
  window: PickWindow;
  homeDir: string;
  snapshot: AdSnapshot;
  view: ReturnType<typeof buildReadView>;
  nodesByRef: Map<string, AdNode>;
};

/** A write inside a checked turn of the reader's line (`ActHost.checked`): it runs its commands through `run`, within `ms`. */
type Write = (run: (args: readonly string[]) => Promise<unknown>, ms: number) => Promise<unknown>;

/** A step's own test of the read after it: what it observed, or null. */
type Judge = (after: ReadSession) => string | null | Promise<string | null>;

/** How long a step's effect is looked for, and whether each look lists the windows again first, so the window's title is the one of that moment. */
type Polling = { budget: number; relist?: true };

type Classified = { outcome: Exclude<ActStepOutcome, "verified" | "unchanged">; detail: string };

/** One background step's answer: what the read after it observed (null: nothing), that read, and the child's error if it had one. */
type Attempted = { observed: string | null; after: ReadSession; error: Classified | null };

const MAX_QUEUE = 8;
/** One agent-desktop step's own cap (its verbs' deadline). */
const STEP_MS = 4_000;
/** What a child may run past its own deadline before it is ended (`CHILD_SLACK_MS` in agentDesktop.ts). */
const CHILD_RESERVE_MS = 2_000;
/** Too little time to start one more child. */
const MIN_STEP_MS = 300;
/** Re-read poll delays after an action (immediate, 100, 250, 500 ms, capped at 3 s). */
const VERIFY_POLL_DELAYS_MS = [0, 100, 250, 500] as const;
const VERIFY_BUDGET_MS = 3_000;
/** A confirmed step's whole time, its read before, its press and the one read after it included; no caller waits on it. */
const FINAL_DEADLINE_MS = 30_000;
/** One confirmed press as a whole turn of the reader's line: its own read of the windows and of the window, then the press. */
const FINAL_TURN_MS = 12_000;
const DEFAULT_SCROLL_AMOUNT = 3;
/** How many times one scroll rung repeats while the list moves and the element is still out of view. */
const MAX_SCROLL_REPEATS = 6;
/** Act state folders left by failed removals past which no new read starts (principle 15). */
const MAX_HELD_FOLDERS = 16;
/**
 * Windows locked by writes at once, across conversations (principle 15): at
 * the cap, locks of windows no longer open go, and a write that still finds
 * no room is refused, since dropping a lock would let a press send a draft.
 */
const MAX_WRITE_LOCKS = 64;
/** Boxes whose words Hide remembers as its own, each by a digest of them (`ActHost.keepMine`). */
const MAX_WROTE = 64;
/** Boxes of one window locked one by one for a conversation; past it the window is locked whole, which holds back more and never less. */
const MAX_LOCKED_BOXES = 16;

/** A window as a lock and a ref name it: its id and its app's process, so an id another app reuses is another window. */
const windowKey = (window: { id: string; pid: number }): string => `${window.id}:${window.pid}`;

const defaultSleep = (ms: number): Promise<void> =>
  ms <= 0 ? Promise.resolve() : new Promise((resolve) => setTimeout(resolve, ms));

/** One act verb's arguments with its own deadline (at most a step's) before its words. */
const timed = (verb: readonly string[], words: readonly string[], ms: number): string[] => [...verb, "--timeout-ms", String(Math.max(250, Math.min(Math.floor(ms), STEP_MS))), "--", ...words];

function refused(code: ActRefusalCode, message: string, nextAction: string): Extract<ActResult, { status: "refused" }> {
  return { status: "refused", changed: false, code, message, nextAction };
}

/** When the window is read after a focus or an MSAA write: once when it was denied or found no box, since it moved nothing then, else as after any step. */
const waitsIfRan = (error: Classified | null): readonly number[] => (error?.outcome === "denied" || error?.outcome === "unsupported" ? [0] : VERIFY_POLL_DELAYS_MS);

/** The system refused the reader: nothing was done, and no later step can do better. */
class PermissionDenied extends Error {}

/**
 * A write the check right before it stopped, with nothing written: the box
 * takes no text now, or what it holds could not be told.
 */
class Guarded extends Error {
  constructor(
    readonly why: "unread" | "readonly" | "changed" | "moved" | "timed_out" | "refused",
    readonly result?: ActResult,
  ) {
    super(why);
  }
}

/** A confirmed step the check inside its own turn stopped, with nothing pressed: what is not as the operator was shown. */
class Dropped extends Guarded {
  constructor(readonly part: FinalFact | "unread") {
    super("changed");
  }
}

/** Keys that move the caret or close something, and so write nothing into the box that has the focus. */
const MOVING_KEYS: ReadonlySet<string> = new Set(["up", "down", "left", "right", "arrowup", "arrowdown", "arrowleft", "arrowright", "home", "end", "pageup", "pagedown", "escape", "esc"]);

/**
 * Whether a key may write into what has the focus: any key, with any
 * modifiers (a paste, a word erased), but one that only moves the caret or
 * closes something with no modifier beside Shift.
 */
const writesKey = (key: string): boolean => {
  const parts = key.replace(/\s+/g, "").toLowerCase().split("+");
  return !(parts.filter((part) => part !== "shift").length === 1 && MOVING_KEYS.has(parts[parts.length - 1]!));
};

/** What a write into a box that does not tell what it holds answers, by way, once the box's own count shows exactly the words. */
const SILENT_WRITTEN: Record<AppendWay, string> = {
  empty: "written into the box, which was empty by its own count; it does not tell what it holds, so it counts exactly the written characters",
  end: "added at the end of the box, which does not tell what it holds, so whatever was in it stays; the box counts exactly the added characters more",
  all: "written over all the box held, as asked; it does not tell what it holds, so it counts exactly the written characters",
};
const SILENT_STEP: Record<AppendWay, string> = { empty: "write_empty", end: "append_end", all: "replace_all" };

/** A write into a box that does not tell what it holds that may have run: no read shows it, so it is looked for in a picture, never written again blind. */
const addUnknown = (): ActResult =>
  refused("unconfirmed", "The words may have been written into the box, and the box does not tell what it holds, so no read shows whether they are there", "Look at the box in `hide app screenshot`; write the words again only if they are not there, else ask the operator");

/** A key that may take from a box that does not tell what it holds is never pressed there: what it would take is not known. */
const keyIntoUnread = (): ActResult =>
  refused("read_failed", "The box does not tell what it holds, so a key that may write or erase there is not pressed", "Put text in with `hide app fill` (with `--append` or `--replace` when it holds words); leave any other edit there to the operator");

/** What a write into a password box answers: it ran, and is not read back, since such a box shows nothing of what it holds. */
const SECRET_WRITTEN = "written into a password box, which shows nothing of what it holds, so it was not read back";

/** A Windows fallback's answer other than success, as a step error. */
class StepFailure extends Error {
  constructor(readonly classified: Classified) {
    super(classified.detail);
  }
}

function classifyError(error: unknown): Classified & { timedOut: boolean } {
  if (error instanceof StepFailure) return { ...error.classified, timedOut: false };
  if (error instanceof AgentDesktopError) {
    if (error.code === "ACTION_NOT_SUPPORTED") return { outcome: "unsupported", detail: error.code, timedOut: false };
    if (error.code === "POLICY_DENIED") return { outcome: "denied", detail: error.code, timedOut: false };
    return { outcome: "failed", detail: error.code, timedOut: error.code === "timed_out" };
  }
  return { outcome: "failed", detail: error instanceof Error ? error.message : "unknown", timedOut: false };
}

const isPermission = (error: unknown): boolean =>
  error instanceof PermissionDenied || (error instanceof AgentDesktopError && (error.reason === "permission" || error.code === "PERM_DENIED"));

function physicalReasonFrom(attempts: readonly ActStepAttempt[]): ActPhysicalReason {
  if (attempts.some((a) => a.outcome === "denied")) return "policy_denied";
  if (attempts.some((a) => a.outcome === "unchanged")) return "unchanged_after_background";
  return "no_background_action";
}

/** What an attempt is recorded as: verified, the child's error, or a success the read did not show. */
function attemptOf(step: string, attempted: Attempted, unchanged: string): ActStepAttempt {
  if (attempted.observed) return { step, outcome: "verified", ...(attempted.error ? { detail: `applied despite ${attempted.error.detail}` } : {}) };
  if (attempted.error) return { step, outcome: attempted.error.outcome, detail: attempted.error.detail };
  return { step, outcome: "unchanged", detail: unchanged };
}

/** The real mouse never goes where a control that is hard to undo stands: only its own background press, confirmed, does that. */
const sendByUser = (): ActResult =>
  refused("send_by_user", "A control that does something hard to undo stands where the real mouse would go", "Ask the operator to do this step themselves, or press that control itself by its own ref if that is what they asked for");

const featureOff = (): ActResult =>
  refused("host_unavailable", "Ask with a hotkey is off on this computer, and app actions are part of it", "Tell the operator it is turned on in Settings › Labs; do not retry until then");

const gone = (): ActResult => refused("element_not_found", "The element is no longer in the window, or another element took its place", "Run `hide app read` and act on a fresh ref");

/** At most this many windows or boxes are named back when which one is meant is not told; the rest are counted. */
const NAMED_BACK = 12;
/** The answers one `hide thread ask` offers at most (`MAX_ASK_OPTIONS` in `hide-core/src/model/desk.rs`); past it the question is answered in words. */
const ASK_OPTIONS = 6;

/** `all` as `line` names each, with how many were left out past `NAMED_BACK`. */
const namedBack = <T>(all: readonly T[], line: (one: T) => string): string =>
  all.slice(0, NAMED_BACK).map(line).join(", ") + (all.length > NAMED_BACK ? `, and ${all.length - NAMED_BACK} more not named here` : "");

/**
 * How the agent settles which of several is meant: from what the operator
 * already said, else by one question, only where a person could tell them
 * all apart by `names`, their own (a role is no name); where two share a
 * name or one has none, the operator shows it themselves (`instead`).
 */
function askWhich(names: readonly string[], what: string, instead: string): string {
  const told = names.map((name) => name.trim());
  if (told.some((name) => name === "") || new Set(told).size < told.length) return `Their names do not tell them apart, so do not ask which: ask the operator to ${instead}.`;
  const how = told.length <= ASK_OPTIONS ? "with these names as the choices (`hide thread ask` with one `--option` each in a Hide Bot thread)" : "in one question with no choices, which they answer in their own words (`hide thread ask` in a Hide Bot thread)";
  return `Use the ${what} the operator's words already name; if they name none, ask them once which, ${how}, and never ask the same again.`;
}

/** The most of a box's words a refusal says back. */
const HELD_SHOWN = 300;

/**
 * The box holds words Hide did not write: whether to add after them or
 * replace them is the operator's to say, once. The refusal says what is
 * there, its words or, for a box that does not show them, how many
 * characters, so the agent can ask about it.
 */
const replacesText = (held: { words: string } | { count: number }): ActResult => {
  const what =
    "words" in held
      ? `: ${JSON.stringify(held.words.slice(0, HELD_SHOWN))}${held.words.length > HELD_SHOWN ? `, and ${held.words.length - HELD_SHOWN} more characters` : ""}`
      : `: ${held.count} characters, which the box does not show`;
  return refused(
    "replaces_text",
    `The box already holds words that Hide did not write${what}; Hide writes only into an empty box unless told to add after them or replace them`,
    "If what the operator asked already says to add after what is there or to replace it (a new search, an address, \"change it to\"), run `hide app fill` on that box with `--append` or `--replace`; otherwise ask them once which (`hide thread ask` with `--option` answers in a Hide Bot thread) and run the fill the way they chose",
  );
};

const notOneBox = (): ActResult =>
  refused("element_not_found", "The box is gone, or another of the same name stands where it is, so which one to write is not certain", "Run `hide app read` and pass the ref of the one box");

const outOfFrame = (): ActResult =>
  refused("element_not_found", "The element is not wholly inside its window as it is now, so Hide goes no further there", "Scroll it into view with `hide app scroll <ref>`, read the window again and use the fresh ref");

const notABox = (): ActResult =>
  refused("element_not_found", "The element is not a box that takes text: Hide writes only into a box", "Run `hide app read` and pass the ref of an input field");

const unreadBox = (): ActResult =>
  refused("read_failed", "What the box holds could not be read whole, such as a link in it or a part left out, so Hide writes nothing over it", "Run `hide app read` once more; if the box still reads in part, ask the operator to write there themselves");

const twoAlike = (): ActResult =>
  refused("element_not_found", "Another of the same name shows in the window too, so a screen step cannot be told which one is meant", "Ask the operator to do this step themselves");

const coveredOver = (): ActResult =>
  refused("element_not_found", "Something else stands over the place a screen step would go, such as a dialog or another control", "Run `hide app read`, deal with what stands over it first, or ask the operator to do this step themselves");

const noListAround = (): ActResult =>
  refused("element_not_found", "No list around the element scrolled it into view, and no other list is guessed", "Run `hide app read` and scroll the list it is in by direction");

/**
 * `like` in the read `tree` for a click at `point`: of the parts of its role,
 * name, description and place that hold the point, the innermost, when they
 * sit one in another (an app's nested boxes of one place); none when two
 * stand apart.
 */
function innermostAt(tree: AdNode, like: AdNode, point: PhysicalPoint): AdNode | undefined {
  const there = alike(tree, like).filter((node) => node.bounds && like.bounds && sameBounds(node.bounds, like.bounds) && holds(node.bounds, point));
  const inner = there.filter((node) => !there.some((other) => other !== node && (pathTo(node, other) ?? []).length > 0));
  return inner.length === 1 ? inner[0] : undefined;
}

const sameBounds = (a: AdRect, b: AdRect): boolean => a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

/** An entry of a list, as a person tells one from another: by the words it shows. */
const ENTRY_ROLES: ReadonlySet<string> = new Set(["row", "treeitem", "listitem", "option", "cell", "tab", "menuitem", "link"]);
/** The longest name told back of what stands at a place. */
const FOUND_CHARS = 80;

/** What a part is called as a person reads it: its name, else the words in it. */
const labelOf = (node: AdNode): string => [...(called(node) || (node.value ?? "").trim() || innerText(node)).replace(/\s+/g, " ").trim()].slice(0, FOUND_CHARS).join("");

/** A row of a list: what a control in it is held to with it, since the same control on another row is another press. */
const ROW_ROLES: ReadonlySet<string> = new Set(["row", "treeitem", "listitem", "option"]);

/** The row `node` is, or sits in nearest, else the entry it is or sits in, else itself: the part a press at a place on it is held to (`held.ts`). */
function heldOf(tree: AdNode, node: AdNode): AdNode {
  const line = [...(pathTo(tree, node) ?? [node])].reverse();
  return line.find((part) => ROW_ROLES.has(part.role)) ?? entryOf(tree, node) ?? node;
}

/** The entry `node` is, or sits in: what a row's press is told by. */
function entryOf(tree: AdNode, node: AdNode): AdNode | undefined {
  return [...(pathTo(tree, node) ?? [])].reverse().find((part) => ENTRY_ROLES.has(part.role));
}

/** What a press at a place goes to (the very part pressed): its role and name, and the entry of a list it sits in when it is not one itself. */
function foundAt(tree: AdNode, node: AdNode): ActFound {
  const entry = entryOf(tree, node);
  return { role: node.role, name: labelOf(node), ...(entry && entry !== node ? { entry: labelOf(entry) } : {}) };
}

/** Why a picture is not one a point may go by, and what to do. */
const SHOT_REFUSED: Record<ShotRefusal, string> = {
  unknown: "That picture is not the latest Hide took of this window for this conversation",
  other_window: "That picture is of another window than the one this click goes to",
  earlier_turn: "That picture was taken in an earlier turn of this conversation",
  moved: "The window moved or changed size since that picture was taken",
  outside: "The point is outside that picture",
};
const staleShot = (why: ShotRefusal): ActResult =>
  why === "outside"
    ? refused("invalid_request", SHOT_REFUSED.outside, "Pass a point inside the picture's width and height, in its pixels from its top left")
    : refused("stale_ref", SHOT_REFUSED[why], "Run `hide app screenshot` again, look at the new picture and point in it");

/** What stands at the place now is not what stood there in the picture: a list reordered, a row replaced, a drawn part redrawn. */
const changedSincePicture = (): Extract<ActResult, { status: "refused" }> =>
  refused(
    "changed_since_picture",
    "What stands at that place now is not what stood there in the picture; nothing was pressed",
    "Run `hide app screenshot` again, find what you meant in the new picture and point at it there; if the same place changes again right after a new picture, it is moving: do not point at it again, use `hide app read` and a ref, or ask the operator",
  );

/** The place is behind another window: the picture may not show what is there now, and a screen step could not reach it. */
const behindAnother = (): ActResult =>
  refused("element_not_found", "Another window stands over that place of the window", "Ask the operator to bring the window forward, or to do this step themselves; then take a new picture");

/**
 * A press at the place an agent pointed at in a picture (`click --xy`): the
 * point on the screen, whether a control stands there (else only the place
 * is pressed, by place), and what it is for, in the agent's words.
 */
type Pointed = { point: PhysicalPoint; control: boolean; why?: string; held: PlaceHeld };

/** A click went to a place with no control there: what it did shows only in a picture, so the agent looks before anything else. */
const placePressed = (): ActResult =>
  refused("unconfirmed", "The click went to that place once; nothing there tells its effect to accessibility", "Run `hide app screenshot` and look at whether it took effect; never press it again until you know it did not");

/** A press that went, or may have, with nothing seen of it: it is never made again, by this way or another. */
const mayHaveRun = (): ActResult =>
  refused("unconfirmed", "The press went, but nothing it reaches changed in the read after it; it may still take effect", "Run `hide app read` and check what changed; never press it again, by any way, until you know it did not run");

const listGone = (): ActResult => refused("element_not_found", "The list it scrolled is no longer in the window", "Run `hide app read` and scroll by a fresh ref");

/** Where words Hide wrote are: the conversation that wrote them and the window, which no name of a person's is in. */
const wroteAt = (request: ActRequest, window: PickWindow): string => JSON.stringify([request.conversationId, windowKey(window)]);

/** What stands for words kept as Hide's own: a digest, so no text is kept. */
const digestOf = (text: string): string => createHash("sha256").update(normalizeFieldValue(text)).digest("hex");

/** A write that ran, or may have, with the box not showing it: it is not made again by this way or another. */
const writeUnknown = (): ActResult =>
  refused("unconfirmed", "A write may have run, and the box does not show it; it may still take effect", "Run `hide app read` and check the box before writing more");

/**
 * How a confirmed step ended: `done` when it was pressed once, whatever it
 * did, which the agent tells from the window and Hide does not try to prove;
 * `unconfirmed` when it may have been pressed (its answer was lost, the
 * window could not be read after it, or the app asked something of its own
 * that Hide left unanswered, `opened`); `failed` with nothing pressed, `code`
 * saying why: the part of the screen that changed (`FinalFact`), or what
 * stopped it. Nothing ends it pressed twice.
 */
export type FinalOutcome = {
  outcome: "done" | "unconfirmed" | "failed";
  did: string;
  code?: FinalFact | "unread" | "off" | "unrecorded" | "by_hand" | "opened" | "denied";
  /** It was pressed and nothing around it changed at all in the read right after it: what the app's notes count (`AppNotes`). */
  still?: true;
};

/** What the agent does with a confirmed press: Hide reads the window once after it and leaves telling whether it went to the agent. */
const LOOK = "whether it went shows in the window, which `hide app read` shows as it is now (`hide app screenshot` for a picture): tell the operator what you see there, such as the new message at the bottom, and when it does not show, ask them to look; if the app asks something of its own about it, press its yes with `--final`, which shows the operator a card of its own; never press the step itself again";
/** How long a confirmed press is let settle before the window is read, so a question the app puts up for it (a sheet that slides in, a modal whose reader tree lands a moment later) has finished drawing. */
const DIALOG_SETTLE_MS = 400;

const FACT_SAID: Record<FinalFact | "unread", string> = {
  window: "the window is closed",
  room: "the window shows another room or document now",
  text: "the words in the box are not the ones the operator was shown",
  control: "the control is gone or is another one now",
  around: "what stands around the control changed",
  unread: "the window could not be read whole right before the press",
};
const dropped = (code: FinalFact | "unread"): FinalOutcome => ({ outcome: "failed", code, did: `nothing was pressed: ${FACT_SAID[code]}. Read the window again and, if the step is still what the operator wants, run it again, which asks them anew` });

export class ActHost {
  /** The running act's default window, deadline and whether it started a step that acts: acts run one at a time (`queue`). */
  private picked: PickedTarget | null = null;
  private deadline = 0;
  /** Whether the confirmed step being made was told to stop, whatever the switch says since. */
  private halted: () => boolean = () => false;
  private acted = false;
  /** How long the running act's latest whole read took: what the next one needs (`timeFor`). */
  private readMs = 0;
  /** The element the running act is for, whose kind its result is counted under (`AppNotes.ended`). */
  private about: AdNode | null = null;
  private latestRead: ReadSession | null = null;
  /** The act under way: what each read it takes is bound to (its conversation's turn and window). */
  private request: ActRequest | null = null;
  /** The boxes each conversation wrote into in its turn under way, by their window (`windowKey`), with that turn; null: the window whole, past `MAX_LOCKED_BOXES`. */
  private readonly locks = new Map<string, { turn: number | undefined; windows: Map<string, ElementIdentity[] | null> }>();
  /** The windows open at this act's latest list of them (`windowKey`), which tells a lock whose window closed. */
  private open: Set<string> | null = null;
  /** The boxes whose words Hide itself put there, each with the conversation and window it was in and a digest of the last words read in it, newest last: those words are no one else's to ask about. */
  private wrote: { at: string; box: ElementIdentity; digest: string }[] = [];
  private readSeq = 0;
  /** Bumped when Ask with a hotkey is turned off (`off`): an act begun before it starts no further step, capture or question. */
  private era = 0;
  /** The running act's era. */
  private actEra = 0;
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;
  private stopped = false;
  private readonly sleep: (ms: number) => Promise<void>;
  private readonly now: () => number;

  constructor(private readonly deps: ActHostDeps) {
    this.sleep = deps.sleep ?? defaultSleep;
    this.now = deps.now ?? Date.now;
  }

  /** Latest read session's readId (for tests). */
  getLatestReadId(): string | null {
    return this.latestRead?.readId ?? null;
  }

  /**
   * Refuses what waits, ends the Windows helpers and hands the latest read's
   * folder back; the reader's own stop, which the quit runs after this one,
   * waits for its children and removes every folder it owns.
   */
  async stop(): Promise<void> {
    this.stopped = true;
    const held = this.latestRead;
    this.latestRead = null;
    if (held && this.deps.reader) this.deps.reader.releaseActFolder(held.homeDir);
    this.deps.shots?.store.clear();
    await Promise.all([this.deps.winFallback?.stop(), this.deps.hits?.stop(), this.deps.appender?.stop(), this.deps.shots?.stop?.()]);
  }

  /**
   * Runs `job` in this host's one queue, after every act call queued before
   * it and before any queued after (`../physical/`): a screen step the
   * operator allowed never runs beside a background step, and a `hide app
   * read` sent meanwhile answers once it ended.
   */
  exclusive<T>(job: () => Promise<T>): Promise<T> {
    const turn = this.queue.then(job);
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  /** Entry point of the `POST /app-act` host call (`actHostCall`). */
  async handle(raw: unknown): Promise<ActResult> {
    const request = parseActRequest(raw);
    if (!request) {
      return refused("invalid_request", "Invalid app act request", "Check the command arguments and retry");
    }
    if (this.stopped) {
      return refused("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    }
    if ((this.deps.platform !== "darwin" && this.deps.platform !== "win32") || !this.deps.reader) {
      return refused("unsupported_os", "App actions are supported on macOS and Windows only", "See docs/INSTALL.md for system support");
    }
    if (!this.deps.on()) return featureOff();
    // A line break in `type` is a Return keystroke, which sends in a chat: text with line breaks is written with `fill`.
    if (request.action.kind === "type" && hasLineBreak(request.action.text)) {
      return refused("use_fill", "Typed text cannot hold a line break, which the app reads as Return", "Use `hide app fill <ref> <text>`, which keeps line breaks in the field");
    }
    if (this.waiting >= MAX_QUEUE) {
      return refused("busy", "Too many app actions are already queued", "Wait for the current app action to finish and retry");
    }
    // The act's time runs from here, its wait behind earlier acts included, so `hided`'s wait always sees the answer.
    const accepted = this.now();
    const deadline = accepted + ACT_DEADLINE_MS;
    this.waiting += 1;
    const turn = this.queue.then(async (): Promise<ActResult> => {
      this.waiting -= 1;
      const result = await this.run(request, deadline);
      this.logOutcome(request, result, this.now() - accepted);
      // One that did not go through read its window first, so the latest read is of that window.
      if (this.latestRead) this.deps.notes?.ended({ app: this.latestRead.window.app_name, action: request.action.kind, role: this.about?.role ?? null, result });
      return result;
    });
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  private async run(request: ActRequest, deadline: number): Promise<ActResult> {
    if (this.stopped) {
      return refused("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    }
    if (!this.deps.on()) return featureOff();
    this.picked = request.picked ?? null;
    this.request = request;
    this.open = null;
    this.actEra = this.era;
    this.deadline = deadline;
    this.acted = false;
    this.readMs = 0;
    this.about = null;
    this.observeTurn(request);
    if (!this.timeFor()) {
      return refused("timed_out", "App action waited too long behind earlier ones and did nothing", "Run the command again");
    }
    if (this.deps.reader!.actFoldersHeld() >= MAX_HELD_FOLDERS) {
      return refused("read_failed", "Hide could not clean up its earlier reads of this window", "Quit and reopen the Hide desktop app, then retry");
    }
    try {
      const result = await this.execute(request);
      // Turned off meanwhile: nothing ran, or what is left needs the real mouse, which nobody is asked for now.
      if (!this.deps.on() && (result.status === "needs_physical" || (result.status === "refused" && result.code === "timed_out"))) return featureOff();
      if (result.status === "needs_confirm" && !this.deps.on()) return featureOff();
      return "attempts" in result ? { ...result, attempts: result.attempts.slice(0, ACT_MAX_ATTEMPTS) } : result;
    } catch (error) {
      if (isPermission(error)) return this.permissionRefusal();
      if (error instanceof Guarded) return !this.deps.on() && !this.acted ? featureOff() : this.guarded(error);
      const classified = classifyError(error);
      if (!this.deps.on() && !this.acted) return featureOff();
      // A step that may have acted and could not be read after: what it did is unknown, so it is never retried blind.
      if (this.acted) {
        return refused(
          "unconfirmed",
          `App action ran but its result could not be read (${classified.detail})`,
          "Run `hide app read` and check what changed before acting again; never send twice",
        );
      }
      return classified.timedOut
        ? refused("timed_out", "App action exceeded its time limit before it acted", "Run `hide app read` to check the window's current state")
        : refused("read_failed", `App action failed before it acted (${classified.detail})`, "Run `hide app read` and retry");
    }
  }

  /** A later message of a conversation ends its turn: the windows it wrote into in the one before are let go. */
  private observeTurn(request: ActRequest): void {
    if (request.turn !== undefined) this.deps.shots?.store.turnBegan(request.conversationId, request.turn);
    const held = this.locks.get(request.conversationId);
    if (held && request.turn !== undefined && (held.turn === undefined || request.turn > held.turn)) this.locks.delete(request.conversationId);
  }

  private lockCount(): number {
    let count = 0;
    for (const held of this.locks.values()) count += held.windows.size;
    return count;
  }

  /** The entry of `node` in `at` among the boxes whose words this conversation wrote (`wrote`). */
  private wroteIn(request: ActRequest, at: ReadSession, node: AdNode): (typeof this.wrote)[number] | undefined {
    const key = wroteAt(request, at.window);
    return this.wrote.find((one) => one.at === key && findSameNode(at.snapshot.tree, one.box) === node);
  }

  /** Whether `node` of `at` holds exactly the last words Hide put there for this conversation. */
  private mine(request: ActRequest, at: ReadSession, node: AdNode, text: string): boolean {
    return this.wroteIn(request, at, node)?.digest === digestOf(text);
  }

  /** Notes `text`, which Hide just put in `node`, as its own words there, in place of any before; past `MAX_WROTE` the oldest go, and replacing those asks. */
  private keepMine(request: ActRequest, after: ReadSession, node: AdNode, text: string): void {
    const box = findSameNode(after.snapshot.tree, node);
    if (!box) return;
    const before = this.wroteIn(request, after, box);
    const { role, name, description, bounds } = box;
    this.wrote = [...this.wrote.filter((one) => one !== before), { at: wroteAt(request, after.window), box: { role, name, description, bounds }, digest: digestOf(text) }].slice(-MAX_WROTE);
  }

  /** Locks `box` of `window` for the conversation's turn before a write into it runs (`lockWindow`). */
  private lockBox(request: ActRequest, window: PickWindow, box: AdNode): ActResult | null {
    const full = this.lockWindow(request, window);
    if (full) return full;
    const { windows } = this.locks.get(request.conversationId)!;
    const boxes = windows.get(windowKey(window));
    if (!boxes) return null;
    const { role, name, description, bounds } = box;
    if (!boxes.some((one) => one.role === role && one.name === name && one.description === description && isDeepStrictEqual(one.bounds, bounds))) boxes.push({ role, name, description, bounds });
    if (boxes.length > MAX_LOCKED_BOXES) windows.set(windowKey(window), null);
    return null;
  }

  /**
   * What a press on `target` of `window` could send in the read right
   * before it (`reachOf`): a box Hide
   * wrote into in a turn still under way (the write lock, whichever
   * conversation wrote) and a draft a box holds or may hold. A box a read
   * says nothing of is asked itself, by `ask`.
   */
  private reach(window: { id: string; pid: number }, snapshot: AdSnapshot, target: AdNode, ask: AskBox | undefined, sends: boolean): Promise<Reached> {
    const key = windowKey(window);
    const written: AdNode[] = [];
    for (const held of this.locks.values()) {
      const boxes = held.windows.get(key);
      if (boxes === null) return reachOf(snapshot, target, null, ask, sends);
      for (const box of boxes ?? []) {
        const found = findSameNode(snapshot.tree, box);
        if (!found) return reachOf(snapshot, target, null, ask, sends);
        written.push(found);
      }
    }
    return reachOf(snapshot, target, written, ask, sends);
  }

  /** Whether a click on `target` is hard to undo in the read right before it, by the one judge (`finalOf`): what a screen step may never make (`../physical/step.ts`). */
  async hardToUndo(window: { id: string; pid: number }, snapshot: AdSnapshot, target: AdNode, point: PhysicalPoint, ask?: AskBox): Promise<boolean> {
    const judge = (node: AdNode) => finalOf(snapshot.tree, { kind: "click" }, node, false, (one, sends) => this.reach(window, snapshot, one, ask, sends));
    return ((await judge(target)) ?? (await this.byPlace(target, point, judge))) !== null;
  }

  /**
   * What a click by place on `target` may do beside what `target` itself does:
   * the first step hard to undo among what it lands on at `point`, and what
   * in it does not say what it does, wherever that is drawn. A control that
   * says something else, or that the click goes beside, adds nothing.
   */
  private async byPlace(target: AdNode, point: PhysicalPoint, judge: (node: AdNode) => Promise<Final | null>): Promise<Final | null> {
    const there = drawnAt(target, point);
    for (const node of [...there, ...nodesWhere(target, (part) => part !== target && takesPress(part) && !there.includes(part) && actOf(part) === null && !tellsItself(part) && !hiddenByState(part.states))]) {
      const final = await judge(node);
      if (final) return final;
    }
    return null;
  }

  /** What `press` on `node` of the read `at` does when that is hard to undo (`finalOf`), its boxes asked through the act's own reader. */
  private final(at: ReadSession, press: FinalPress, node: AdNode, said: boolean): Promise<Final | null> {
    return finalOf(at.snapshot.tree, press, node, said, (target, sends) => this.reach(at.window, at.snapshot, target, (box) => this.valueIn(at, box), sends));
  }

  /** What one box of the read `at` answers when it is asked itself; null when it says nothing. */
  private async valueIn(at: ReadSession, box: AdNode): Promise<string | null> {
    try {
      return await this.deps.reader!.actValue(box.ref_id!, at.homeDir, this.stepMs());
    } catch (error) {
      if (isPermission(error)) throw error;
      return null;
    }
  }

  /**
   * Locks `window` for the conversation's turn before its first write runs;
   * with no room, the locks of windows this act's list showed closed go
   * first, and a write that still finds none is refused (`busy`).
   */
  private lockWindow(request: ActRequest, window: PickWindow): ActResult | null {
    const key = windowKey(window);
    const held = this.locks.get(request.conversationId) ?? { turn: request.turn, windows: new Map<string, ElementIdentity[] | null>() };
    if (held.windows.has(key)) return null;
    if (this.lockCount() >= MAX_WRITE_LOCKS && this.open) {
      for (const [conversation, other] of this.locks) {
        for (const locked of other.windows.keys()) if (!this.open.has(locked)) other.windows.delete(locked);
        if (other.windows.size === 0) this.locks.delete(conversation);
      }
    }
    if (this.lockCount() >= MAX_WRITE_LOCKS) {
      this.deps.log.event("ask.act.locks_full", { conversation_id: request.conversationId, locks: this.lockCount() });
      return refused("busy", "Hide holds as many write locks as it keeps, and writes nothing more until they end", "Tell the operator; the locks end with each conversation's next message");
    }
    held.windows.set(key, []);
    this.locks.set(request.conversationId, held);
    return null;
  }

  private permissionRefusal(): ActResult {
    return this.deps.platform === "darwin"
      ? refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings")
      : refused("permission_denied", "The system refused Hide access to the window", "Run Hide as the same user as the app and retry");
  }

  private logOutcome(request: ActRequest, result: ActResult, elapsedMs: number): void {
    const base: LogFields = {
      conversation_id: request.conversationId,
      action: request.action.kind,
      status: result.status,
      changed: result.changed,
      elapsed_ms: elapsedMs,
    };
    if (request.threadId !== undefined) base.thread_id = request.threadId;
    if (result.status === "ok") {
      base.via = result.via;
      base.attempts = result.attempts.length;
    } else if (result.status === "needs_physical") {
      base.reason = result.reason;
      base.physical_kind = result.physical.kind;
      base.attempts = result.attempts.length;
    } else if (result.status === "needs_confirm") {
      base.final = result.confirm.kind;
    } else if (result.status === "refused") {
      base.code = result.code;
    }
    this.deps.log.event("ask.act", base);
  }

  /** The act's time left, none once Ask with a hotkey is turned off, also off and on again since it began: the act then ends as one out of time does. */
  private left(): number {
    return this.live() ? this.deadline - this.now() : 0;
  }

  /** Whether the running act may start its next step: Ask with a hotkey is on, and was not turned off since the act began. */
  private live(): boolean {
    return this.deps.on() && this.actEra === this.era;
  }

  /**
   * Ask with a hotkey was turned off: an act under way starts nothing more
   * (each step looks at its era first), and every picture goes.
   */
  off(): void {
    this.era += 1;
    this.deps.shots?.store.clear();
  }

  /** A conversation ended or was deleted: its pictures go at once. */
  ended(conversationId: string): void {
    this.deps.shots?.store.forget(conversationId);
  }

  /** Whether one more child fits in the act's time left, and a whole read of this window in it. */
  private timeFor(): boolean {
    return this.left() - CHILD_RESERVE_MS >= Math.max(MIN_STEP_MS, this.readMs);
  }

  /**
   * What the next agent-desktop child may take: the act's time left, less
   * the child's own slack, at most one step's; with too little left the act
   * ends before starting it, so no child outlives the act (principle 15) and
   * `hided`'s 18 s wait sees the answer.
   */
  private stepMs(): number {
    const left = this.left() - CHILD_RESERVE_MS;
    if (left < MIN_STEP_MS) throw new AgentDesktopError("read", "timed_out");
    return Math.min(left, STEP_MS);
  }

  /** Whether a Windows PowerShell fallback (`WIN_ACT_DEADLINE_MS`) and the read after it fit in the act's time left. */
  private fallbackFits(): boolean {
    return this.left() >= WIN_ACT_DEADLINE_MS + CHILD_RESERVE_MS + MIN_STEP_MS;
  }

  private unit(): "point" | "pixel" {
    return this.deps.platform === "win32" ? "pixel" : "point";
  }

  private nextReadFolder(): { readId: string; homeDir: string } {
    this.readSeq += 1;
    return { readId: `r-${this.readSeq}`, homeDir: this.deps.reader!.actFolder(this.readSeq) };
  }

  private installRead(next: ReadSession): void {
    const previous = this.latestRead;
    this.latestRead = next;
    if (previous && previous.homeDir !== next.homeDir) {
      this.deps.reader!.releaseActFolder(previous.homeDir);
    }
  }

  /** `listStackedWindows` into a folder of its own, let go again. */
  private async stackedNow(): Promise<{ windows: AdWindow[]; ordered: boolean }> {
    const { homeDir } = this.nextReadFolder();
    try {
      return await this.listStackedWindows(homeDir);
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
  }

  /** Every window, Hide's own among them, front to back when the order is known (Windows lists that way; macOS needs its stack read). */
  private async listStackedWindows(homeDir: string): Promise<{ windows: AdWindow[]; ordered: boolean }> {
    const [listed, stack] = await Promise.all([
      this.deps.reader!.actListWindows(homeDir, this.stepMs()),
      this.deps.stack ? this.deps.stack.read().catch(() => null) : Promise.resolve(null),
    ]);
    this.noteOpen(listed as readonly AdWindow[]);
    const ordered = this.deps.platform === "win32" || stack !== null;
    return { windows: stackWindows(listed as readonly AdWindow[], stack, this.deps.passThrough), ordered };
  }

  private noteOpen(listed: readonly AdWindow[]): void {
    this.open = new Set(listed.map(windowKey));
  }

  /** `window` as it is now when it is still open as the same app's (its id and its process), its frame now included, else null. */
  private async openNow(window: PickWindow): Promise<PickWindow | null> {
    const { homeDir } = this.nextReadFolder();
    try {
      const listed = (await this.deps.reader!.actListWindows(homeDir, this.stepMs())) as readonly AdWindow[];
      this.noteOpen(listed);
      return pickable(listed, this.deps.ownPid).find((open) => open.id === window.id && open.pid === window.pid) ?? null;
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
  }

  /**
   * Takes a fresh snapshot of `window` into a new state folder and installs
   * it as `latestRead`. agent-desktop answers a read its time cut with what
   * it had by then and no error: what is missing in one is never taken for
   * gone (`missed`, `detectUiChange`).
   */
  private async readWindow(window: PickWindow, conversationId: string): Promise<ReadSession> {
    const { readId, homeDir } = this.nextReadFolder();
    try {
      const started = this.now();
      const snapshot = await this.deps.reader!.actSnapshot(window.id, homeDir, this.stepMs());
      if (snapshot.complete) this.readMs = this.now() - started;
      const view = fitReadView(
        buildReadView({ readId, readAt: this.now(), unit: this.unit(), window, snapshot, displays: this.deps.displays() }),
        ACT_MAX_READ_BYTES,
      );
      const request = this.request;
      const session: ReadSession = {
        readId,
        conversationId,
        turn: request?.turn,
        explicit: Boolean(request?.target?.app || request?.target?.windowId),
        pickedKey: request?.picked ? windowKey({ id: request.picked.windowId, pid: request.picked.pid }) : null,
        window,
        homeDir,
        snapshot,
        view,
        nodesByRef: indexNodes(snapshot.tree),
      };
      this.installRead(session);
      return session;
    } catch (error) {
      this.deps.reader!.releaseActFolder(homeDir);
      throw error;
    }
  }

  /** Resolves the target window by selector or the conversation's picked window, or refuses. */
  private async resolveWindow(selector: ActTargetSelector | undefined, read?: { windows: AdWindow[]; ordered: boolean }): Promise<{ window: PickWindow } | { refusal: ActResult }> {
    const listed = read ?? (await this.stackedNow());
    const resolved = resolveTargetWindow(pickable(listed.windows, this.deps.ownPid), listed.ordered, selector, this.picked);
    if ("window" in resolved) return resolved;
    switch (resolved.code) {
      case "no_target":
        return { refusal: refused("no_target", "No app window was picked for this conversation", "Pass `--app <name>` or ask over an app with the hotkey first") };
      case "app_not_found":
        return {
          refusal: refused(
            "app_not_found",
            "No open window belongs to an app of that exact name",
            resolved.apps.length > 0 ? `Pass one of the open apps' names exactly: ${resolved.apps.join(", ")}` : "Open the app and retry",
          ),
        };
      case "ambiguous_target":
        return {
          refusal: refused(
            "ambiguous_target",
            "More than one window matches and which is in front is unknown",
            `${askWhich(resolved.candidates.map((c) => c.title), "window", "bring the one they mean to the front")} Then pass \`--window <id>\` for it: ${namedBack(resolved.candidates, (c) => `${c.id} (${c.app}: ${JSON.stringify(c.title)})`)}`,
          ),
        };
      case "window_not_found":
        return {
          refusal: refused(
            "window_not_found",
            selector?.windowId ? (selector.app === undefined ? "That window is no longer open" : "No open window of that app has that id") : "The window this conversation was asked over is no longer open",
            "Ask over the window again with the hotkey, or pass `--app <name>`",
          ),
        };
    }
  }

  /**
   * Resolves a ref against the latest read, refusing a ref of an older read,
   * of another conversation's read, of an earlier turn, of the window the
   * conversation was asked over before it changed, or of another window
   * than the one named (A2), and one whose window closed or whose id another
   * app took: an agent never acts on an outdated or someone else's read.
   */
  private async requireLatestRef(
    ref: string,
    request: ActRequest,
  ): Promise<{ session: ReadSession; node: AdNode; window: PickWindow } | { refusal: ActResult }> {
    const current = this.latestRead;
    const stale = refused("stale_ref", "Element ref is not from this conversation's latest read", "Run `hide app read` to get fresh element refs");
    if (!current || current.conversationId !== request.conversationId) return { refusal: stale };
    if (current.turn !== request.turn) {
      return { refusal: refused("stale_ref", "Element ref is from an earlier turn of this conversation", "Run `hide app read` to get fresh element refs") };
    }
    const selector = request.target;
    const pickedKey = request.picked ? windowKey({ id: request.picked.windowId, pid: request.picked.pid }) : null;
    if (!selector?.app && !selector?.windowId && !current.explicit && pickedKey !== current.pickedKey) {
      return { refusal: refused("stale_ref", "Element ref is from a read of the window this conversation was asked over before, which has changed", "Run `hide app read` to read the conversation's window now") };
    }
    if (selector?.windowId && selector.windowId !== current.window.id) {
      return { refusal: refused("stale_ref", "Element ref belongs to a different window", "Run `hide app read` for the target window first") };
    }
    if (selector?.app) {
      const resolved = await this.resolveWindow(selector);
      if ("refusal" in resolved) return resolved;
      if (resolved.window.id !== current.window.id) {
        return { refusal: refused("stale_ref", "Element ref belongs to a different window than the named app", "Run `hide app read --app <name>` first") };
      }
    }
    const node = current.nodesByRef.get(ref);
    if (!node) return { refusal: stale };
    const window = await this.openNow(current.window);
    if (!window) {
      return { refusal: refused("window_not_found", "The window that read was of is closed, or its number now belongs to another app", "Run `hide app read` for the window now") };
    }
    this.about = node;
    return { session: current, node, window };
  }

  /**
   * The box a ref names, before the first write: told apart for sure in the
   * read the ref came from and in the window read now (`boxNow`). Anything
   * else is refused before anything is written.
   */
  private async freshBox(found: { session: ReadSession; node: AdNode; window: PickWindow }, request: ActRequest): Promise<{ session: ReadSession; node: AdNode; held: BoxRead } | { refusal: ActResult }> {
    const named = this.boxAt(found.session, found.node);
    if ("refusal" in named) return named;
    if (named.node !== found.node) return { refusal: notOneBox() };
    const session = await this.readWindow(found.window, request.conversationId);
    const now = await this.boxNow(session, found.node);
    return "refusal" in now ? now : { session, node: now.node, held: now.held };
  }

  /** The box written into, in the latest read: `node` found again for sure, inside the window's frame, no password box, and one that takes text now. */
  private boxAt(after: ReadSession, node: AdNode): { node: AdNode } | { refusal: ActResult } {
    const same = findSameNode(after.snapshot.tree, node, after.window.bounds);
    if (!same?.ref_id) return { refusal: this.missed(after, node, notOneBox()) };
    return isWritable(same) ? { node: same } : { refusal: notABox() };
  }

  /**
   * The one rule of what may be written into, asked of the latest read
   * before every write, the first included, and every point handed for one:
   * the box (`boxAt`), and every word it holds read exactly (`heldIn`).
   * Once a step ran, a box that no longer reads so may hold what it wrote.
   */
  private async boxNow(after: ReadSession, node: AdNode): Promise<{ node: AdNode; held: BoxRead } | { refusal: ActResult }> {
    const box = this.boxAt(after, node);
    if ("refusal" in box) return box;
    const held = await this.heldIn(after, box.node);
    return held.exact || held.adds ? { node: box.node, held } : { refusal: this.acted ? this.unreadAfter() : unreadBox() };
  }

  /** What a check right before a write that stopped it answers: nothing was written by that step. */
  private guarded(error: Guarded): ActResult {
    switch (error.why) {
      case "readonly":
        return notABox();
      case "moved":
        return refused("not_focused", "The focus moved away from where the key was meant to go before it was pressed", "Run `hide app read` and press the key again only where the focus is now");
      case "timed_out":
        return this.acted
          ? refused("unconfirmed", "A step ran, and no time was left to check the next write before it", "Run `hide app read` and check the box before writing more")
          : refused("timed_out", "App action ran out of time before it wrote anything", "Run `hide app read` to check the window's current state");
      case "refused":
        return error.result!;
      case "changed":
      case "unread":
        return this.acted ? this.unreadAfter() : unreadBox();
    }
  }

  private unreadAfter(): ActResult {
    return refused("unconfirmed", "A write was tried, and what the box holds now could not be read whole", "Run `hide app read` and check the box before writing more");
  }

  /**
   * Reads the target now for a ref-less action (`scroll <dir>`, `type`,
   * `press`): the window may have changed since the agent's last
   * read, and the change check compares against this read.
   */
  private async baseline(request: ActRequest): Promise<{ session: ReadSession } | { refusal: ActResult }> {
    const resolved = await this.resolveWindow(request.target);
    if ("refusal" in resolved) return resolved;
    return { session: await this.readNow(resolved.window, request.conversationId) };
  }

  /**
   * The window read right before an act: once more when that read stopped
   * short and a whole one still fits, since a window's first read after a
   * while takes its reader longest (macOS Calendar: about 5 s cold, under 2 s
   * after).
   */
  private async readNow(window: PickWindow, conversationId: string): Promise<ReadSession> {
    const first = await this.readWindow(window, conversationId);
    return first.snapshot.complete || !this.timeFor() ? first : this.readWindow(window, conversationId);
  }

  /**
   * Re-reads `window` across bounded poll intervals (`waits`) until `judge`
   * observes the expected effect, the verification budget ends, or no whole
   * read fits in the act's time left. The first
   * read always runs: without it the step's result is unknown, and the act
   * ends `unconfirmed`.
   */
  private async pollVerify(window: PickWindow, conversationId: string, judge: Judge, waits: readonly number[], how: Polling): Promise<{ observed: string | null; after: ReadSession }> {
    const pollEnd = Math.min(this.deadline, this.now() + how.budget);
    let last: ReadSession | null = null;
    for (const wait of waits) {
      if (last) {
        if (this.now() + wait >= pollEnd || !this.timeFor()) break;
        await this.sleep(wait);
        if (!this.timeFor()) break;
      }
      const now = how.relist ? await this.openNow(window) : window;
      if (!now) throw new AgentDesktopError("read", "window_gone");
      last = await this.readWindow(now, conversationId);
      const observed = await judge(last);
      if (observed !== null) return { observed, after: last };
    }
    return { observed: null, after: last! };
  }

  /**
   * The one step runner: runs `run` with the act's time left, then reads the
   * window again whatever it answered (an agent-desktop error can come after
   * the effect), and judges that read. `waits`
   * says how often it is read again, by the child's error.
   */
  private async attempt(
    run: (ms: number) => Promise<unknown>,
    window: PickWindow,
    conversationId: string,
    judge: Judge,
    waits: (error: Classified | null) => readonly number[] = () => VERIFY_POLL_DELAYS_MS,
    how: Polling = { budget: VERIFY_BUDGET_MS },
  ): Promise<Attempted> {
    const ms = this.stepMs();
    const actedBefore = this.acted;
    this.acted = true;
    let error: Classified | null = null;
    try {
      await run(ms);
    } catch (caught) {
      if (isPermission(caught)) throw new PermissionDenied();
      // The check before the write stopped it: nothing was written.
      if (caught instanceof Guarded) {
        this.acted = actedBefore;
        throw caught;
      }
      // Its time ran out while it waited behind a pick's reads: it never started, so this step did nothing.
      if (caught instanceof AgentDesktopError && caught.code === "not_started") {
        this.acted = actedBefore;
        throw new AgentDesktopError("read", "timed_out");
      }
      const { outcome, detail } = classifyError(caught);
      error = { outcome, detail };
    }
    const verified = await this.pollVerify(window, conversationId, judge, waits(error), how);
    return { ...verified, error };
  }

  /** A Windows MSAA write as a step: anything but `ok` is the step's error. */
  private msaaRun(at: ReadSession, box: AdNode, held: BoxRead, text: string): (ms: number) => Promise<unknown> {
    return this.written(at, box, held, async (_run, ms) => {
      const outcome: MsaaOutcome = await this.deps.winFallback!.setMsaaValue(at.window.id, box.bounds!, text, ms);
      if (outcome === "refused") throw new Guarded("unread");
      if (outcome !== "ok") throw new StepFailure({ outcome: outcome === "failed" ? "failed" : "unsupported", detail: outcome });
    });
  }

  private ok(via: string, changed: boolean, observed: string, attempts: ActStepAttempt[], after: ReadSession): ActResult {
    return { status: "ok", changed, via, observed, attempts, read: after.view };
  }

  private needsPhysical(message: string, attempts: ActStepAttempt[], physical: PhysicalAction, after: ReadSession, reason = physicalReasonFrom(attempts)): ActResult {
    return { status: "needs_physical", changed: false, reason, message, attempts, physical, read: after.view };
  }

  /** A step that is hard to undo, left unmade: what the operator is asked about once (`cardOf`). */
  private needsConfirm(at: ReadSession, final: Final, said: boolean): ActResult {
    const confirm: ActConfirm = { ...cardOf(at.window, at.snapshot, final), app: at.window.app_name, windowId: at.window.id, windowTitle: at.window.title, pid: at.window.pid, said };
    return { status: "needs_confirm", changed: false, message: "This step is hard to undo, so the operator confirms it first; nothing was pressed", confirm, read: at.view };
  }

  /**
   * Makes a step the operator confirmed, once: right before it the window is
   * read again and held, part by part, against what they were shown
   * (`changedFact`); any difference presses nothing. `begin` writes down that
   * it starts, right before the press, and its false stops it: from then on
   * nothing makes it again, not even a lost answer or a restart. Only a way
   * the app refused, which did nothing, lets the next one go, after the same
   * check. An app that asks something of its own right then ("are you sure?")
   * is answered as part of the same step, by the one yes of that very dialog
   * (`yesOf`), or not at all. What only the real mouse reaches is the
   * person's. `halted`: this step was told to stop, which nothing takes back.
   * Run inside the host's queue (`exclusive`).
   */
  async confirmed(asked: ActConfirm, conversationId: string, begin: () => boolean, halted: () => boolean = () => false): Promise<FinalOutcome> {
    this.halted = halted;
    const off: FinalOutcome = { outcome: "failed", code: "off", did: "nothing was pressed: Ask with a hotkey is off, or the app is quitting" };
    if (this.isOff()) return off;
    this.picked = null;
    this.request = { conversationId, action: { kind: "read" } };
    this.open = null;
    this.deadline = this.now() + FINAL_DEADLINE_MS;
    this.acted = false;
    this.readMs = 0;
    const started = this.now();
    let outcome: FinalOutcome;
    try {
      outcome = await this.makeFinal(asked, conversationId, begin);
    } catch (error) {
      if (this.acted) outcome = { outcome: "unconfirmed", did: `it was pressed, or may have been, and the window could not be read after it; ${LOOK}` };
      else if (this.isOff()) outcome = off;
      else if (isPermission(error)) outcome = { outcome: "failed", code: "denied", did: "nothing was pressed: the system refused Hide access to the window" };
      else outcome = error instanceof Guarded && error.why === "refused" ? { outcome: "failed", code: "unrecorded", did: "nothing was pressed: Hide could not write down that the step starts" } : dropped(error instanceof Dropped ? error.part : "unread");
    }
    // Counted with the app's other tries: only the mouse or keyboard reaches it, or it showed nothing at all.
    const tried = outcome.code === "by_hand" ? { status: "needs_physical" as const } : outcome.still ? { status: "refused" as const, code: "unconfirmed" as const } : null;
    if (tried) this.deps.notes?.ended({ app: asked.app, action: asked.press.kind === "click" ? "click" : "press", role: asked.control.role, result: tried });
    this.deps.log.event("ask.final_ran", { conversation_id: conversationId, final: asked.kind, outcome: outcome.outcome, ...(outcome.code ? { code: outcome.code } : {}), elapsed_ms: this.now() - started });
    return outcome;
  }

  /** Whether the reader's press on `node` would be the real mouse's own on this system (`pressedByMouse`). */
  private byRealMouse(node: AdNode): boolean {
    return this.deps.platform === "win32" && pressedByMouse(node);
  }

  /** Turned off or quitting: an approval given before it presses nothing more. */
  private isOff(): boolean {
    return this.stopped || !this.deps.on() || this.halted();
  }

  private async makeFinal(asked: ActConfirm, conversationId: string, begin: () => boolean): Promise<FinalOutcome> {
    const ways: ("ax" | "window_event")[] = asked.press.kind === "click" && this.deps.platform === "win32" && this.deps.winFallback ? ["ax", "window_event"] : ["ax"];
    let begun = false;
    const start = () => {
      if (this.isOff() || (!begun && !begin())) throw new Guarded("refused");
      begun = true;
    };
    for (const way of ways) {
      // The window as it is now, its title and whose it is included: each way goes by its own look, never by the one before.
      const window = await this.openNow({ id: asked.windowId, pid: asked.pid } as PickWindow);
      if (!window) return dropped("window");
      const before = await this.readNow(window, conversationId);
      const held = await this.holdsStill(asked, before, (target, sends) => this.reach(before.window, before.snapshot, target, (box) => this.valueIn(before, box), sends));
      if ("changed" in held) return dropped(held.changed);
      if (way === "window_event" && (!before.snapshot.complete || !this.fallbackFits())) break;
      const { node } = held;
      const run = this.finalPress(before, asked, way, start);
      const mark = asked.press.kind === "click" ? await this.markAt(before, node) : null;
      const pressed = await this.finalStep((ms) => this.marked(mark, () => run(ms)), before, conversationId);
      const dialog = openedOver(before.snapshot.tree, pressed.after.snapshot.tree);
      if (dialog) return this.answerDialog(asked, before, dialog, conversationId);
      if (pressed.error && pressed.error.outcome !== "failed") {
        // The app refused it, so nothing ran yet.
        this.acted = false;
        continue;
      }
      const still = detectUiChange({ tree: before.snapshot.tree, view: before.view }, { tree: pressed.after.snapshot.tree, view: pressed.after.view }, node) === null;
      return this.pressedOnce(before.window, pressed, "pressed once", still);
    }
    return { outcome: "failed", code: "by_hand", did: "nothing was pressed: only the real mouse or keyboard reaches this control, so ask the operator to do this last step themselves" };
  }

  /**
   * A confirmed press that went: `done` when its answer came back, else
   * `unconfirmed`, since it may have run; either way the agent tells from the
   * window whether it went, and nothing presses it again. `still`: nothing
   * around it changed in the read right after it.
   */
  private pressedOnce(window: PickWindow, pressed: Attempted, what: string, still: boolean): FinalOutcome {
    const seen = still ? ", and nothing around it changed in the read right after it" : "";
    if (pressed.error) return { outcome: "unconfirmed", did: `${what}, or may have been: its answer was lost${seen}; ${LOOK}`, ...(still ? { still } : {}) };
    // What Hide wrote there went with the press, or the box still shows it, which the next press is judged by.
    for (const [conversation, held] of this.locks) {
      held.windows.delete(windowKey(window));
      if (held.windows.size === 0) this.locks.delete(conversation);
    }
    return { outcome: "done", did: `${what}${seen}; ${LOOK}`, ...(still ? { still } : {}) };
  }

  /** One press of a confirmed step and one read of its window once it settled (`DIALOG_SETTLE_MS`), as it is listed then: no proof of its effect is waited for. */
  private finalStep(run: (ms: number) => Promise<unknown>, before: ReadSession, conversationId: string): Promise<Attempted> {
    const settled = async (ms: number): Promise<unknown> => {
      try {
        return await run(ms);
      } finally {
        await this.sleep(DIALOG_SETTLE_MS);
      }
    };
    return this.attempt(settled, before.window, conversationId, () => null, () => [0], { budget: 0, relist: true });
  }

  /**
   * The app's own question about a confirmed step, which came up right as it
   * was pressed: answered once, by the one yes of that dialog, while the
   * room, the dialog (`came`, as it first showed) and the yes are still
   * exactly those (`yesOf`). Anything
   * else leaves it to the person, and a press there later is asked anew.
   */
  private async answerDialog(asked: ActConfirm, before: ReadSession, came: AdNode, conversationId: string): Promise<FinalOutcome> {
    const left: FinalOutcome = { outcome: "unconfirmed", code: "opened", did: "the app asks something of its own before it does it, and Hide left that unanswered: read the window and, if it asks about what the operator allowed, press its yes with `--final`, which shows them a card of its own" };
    await this.sleep(DIALOG_SETTLE_MS);
    const window = await this.openNow(before.window);
    if (!window) return left;
    const opened = await this.readNow(window, conversationId);
    const dialog = openedOver(before.snapshot.tree, opened.snapshot.tree);
    const there = { title: opened.window.title, tree: opened.snapshot.tree };
    const yes = dialog && askedWords(dialog) === askedWords(came) && yesOf(dialog, asked);
    if (!yes || !opened.snapshot.complete || !sameRoom({ title: asked.windowTitle, tree: before.snapshot.tree }, there, asked.item)) return left;
    const fact = dialogFact(opened.window, dialog);
    const run = (ms: number) =>
      this.finalTurn(opened, ms, async (now, press) => {
        const standing = findSameNode(now.snapshot.tree, dialog);
        const answer = standing && findSameNode(standing, yes);
        if (!standing || !answer?.ref_id || this.byRealMouse(answer) || !now.snapshot.complete || dialogFact(now.window, standing) !== fact || !sameRoom({ title: asked.windowTitle, tree: before.snapshot.tree }, { title: now.window.title, tree: now.snapshot.tree }, asked.item) || this.isOff()) throw new Guarded("changed");
        return press(["click"], [answer.ref_id]);
      });
    let pressed: Attempted;
    try {
      pressed = await this.finalStep(run, opened, conversationId);
    } catch (error) {
      if (error instanceof Guarded) return left;
      throw error;
    }
    // The app refused the press on its yes, so the question still stands.
    if (pressed.error && pressed.error.outcome !== "failed") return left;
    return this.pressedOnce(opened.window, pressed, "pressed once and the app's own question answered once", false);
  }

  /** Whether the window `at` is still, part by part, the one the operator was shown for `asked` (`changedFact`), with the control and what it does there. */
  private async holdsStill(asked: ActConfirm, at: ReadSession, reaching: Reaching): Promise<{ node: AdNode; final: Final } | { changed: FinalFact | "unread" }> {
    if (asked.whole && !at.snapshot.complete) return { changed: "unread" };
    // Which part is not the same is told before the control is called gone: another room has none of it.
    if (at.window.title !== asked.windowTitle) return { changed: "room" };
    const found = findSameNode(at.snapshot.tree, asked.control, at.window.bounds);
    const node = asked.press.kind === "click" || (found && isFocused(found)) ? found : undefined;
    const final = node?.ref_id ? await finalOf(at.snapshot.tree, asked.press, node, asked.said, reaching) : null;
    if (!node || !final) return { changed: "control" };
    const changed = changedFact(asked.facts, cardOf(at.window, at.snapshot, final).facts);
    return changed ? { changed } : { node, final };
  }

  /**
   * The one background press of a confirmed step, as one turn of the reader's
   * line: the windows and the whole window read again inside it, held against
   * what the operator was shown by the same judge as the card was made by,
   * every box and its every word included, then `start`, then the press by
   * that very read's ref, or at that read's place posted to the window's own
   * queue (`window_event`), with no other read of this app between them.
   */
  private finalPress(at: ReadSession, asked: ActConfirm, way: "ax" | "window_event", start: () => void): (ms: number) => Promise<unknown> {
    return (ms) =>
      this.finalTurn(at, ms, async (now, press, ask) => {
        const held = await this.holdsStill(asked, now, (target, sends) => this.reach(now.window, now.snapshot, target, ask, sends));
        if ("changed" in held) throw new Dropped(held.changed);
        // A press Windows would make with the real mouse is not made, told by this last read alone: the next way goes.
        if (way === "ax" && asked.press.kind === "click" && this.byRealMouse(held.node)) throw new StepFailure({ outcome: "unsupported", detail: "real_mouse" });
        if (way === "window_event") {
          const place = placeIn(now.snapshot.tree, held.node);
          const scene = place && now.snapshot.complete && sceneOf({ window: now.window, snapshot: now.snapshot }, "confirmed", [place], this.unit());
          // Something else stands at the point: this way does not go, and nothing was pressed.
          if (!scene || typeof scene === "string") throw new StepFailure({ outcome: "unsupported", detail: "covered" });
          start();
          const sent = await this.deps.winFallback!.postClick(now.window.id, scene.point);
          if (sent !== "sent") throw new StepFailure({ outcome: sent === "failed" ? "failed" : "unsupported", detail: sent });
          return undefined;
        }
        start();
        return asked.press.kind === "click" ? press(["click"], [held.node.ref_id!]) : press(["press", "--window-id", now.window.id], [asked.press.key]);
      });
  }

  /** A turn of the reader's line that reads `at`'s window once more, as it is listed now, and hands `job` that read, its press and a box asked itself. */
  private finalTurn(at: ReadSession, _ms: number, job: (now: ReadSession, press: (verb: readonly string[], words: readonly string[]) => Promise<unknown>, ask: AskBox) => Promise<unknown>): Promise<unknown> {
    const end = this.now() + Math.min(FINAL_TURN_MS, this.left() - CHILD_RESERVE_MS);
    const left = (): number => {
      const ms = Math.min(end - this.now(), this.left());
      if (ms < MIN_STEP_MS) throw new Guarded("timed_out");
      return Math.min(ms, STEP_MS);
    };
    let sent = false;
    return this.deps.reader!.actUnit(at.homeDir, end - this.now(), async (run) => {
      const listed = parseWindows(await run(["list-windows", "--timeout-ms", String(left())]));
      const window = pickable(listed, this.deps.ownPid).find((open) => open.id === at.window.id && open.pid === at.window.pid);
      if (!window) throw new Dropped("window");
      const snapshot = parseSnapshot(await run(["snapshot", "--window-id", window.id, "--include-bounds", "--max-depth", String(ASK_LIMITS.depth), "--timeout-ms", String(left())]));
      const ask: AskBox = async (box) => {
        const value = await this.askNow(run, box, "value", left);
        return typeof value === "string" ? value : null;
      };
      return job({ ...at, window, snapshot }, (verb, words) => {
        const command = verb[0] === "press" ? [...verb, "--", ...words] : timed(verb, words, left());
        sent = true;
        return run(command);
      }, ask);
    }).catch((error: unknown) => {
      // Before the press was sent nothing ran, whatever failed: a read that failed is no press whose answer was lost.
      if (sent || error instanceof Guarded || error instanceof StepFailure || isPermission(error) || (error instanceof AgentDesktopError && error.code === "not_started")) throw error;
      throw new Guarded("unread");
    });
  }

  /**
   * A press that went with nothing seen of it: never made again by itself,
   * but the operator, who sees the screen, may allow one real click when it
   * did not happen, told so (`mayHaveRun`); with nowhere a screen step could
   * go, it ends `unconfirmed`.
   */
  private askIfNotPressed(after: ReadSession, node: AdNode, attempts: ActStepAttempt[], pointed?: Pointed): ActResult {
    const at = this.locate(after, node, pointed);
    const scene = "refusal" in at ? null : this.askAbout(after, "click", [at.node], pointed);
    if ("refusal" in at || !scene || "refusal" in scene) return mayHaveRun();
    return this.needsPhysical(
      "The press went and nothing it reaches changed, so it may have run: the operator is asked to look and to allow one real click only if it did not",
      attempts,
      { kind: "click", ...this.window(after), ...at.at, ...scene, label: pointed?.why ?? this.labelOf(after, node, "button"), mayHaveRun: true, ...(pointed ? { pointed: true as const } : {}) },
      after,
      "unchanged_after_background",
    );
  }

  /**
   * Where the arrow goes for a press on `node` of `at` (`PressMarker`): the
   * element's middle, when it shows whole in its window and that window is
   * the first on the screen there, in an order read now; null otherwise, or
   * with the arrow off.
   */
  private async markAt(at: ReadSession, node: AdNode, pointed?: Pointed): Promise<PhysicalPoint | null> {
    if (!this.deps.marker?.on || !node.bounds || (!pointed && !shownWhole(node, at.window.bounds))) return null;
    const point = pointed?.point ?? pointIn(node.bounds, this.unit());
    if (!point) return null;
    const { homeDir } = this.nextReadFolder();
    try {
      const listed = await this.listStackedWindows(homeDir);
      return inSight(listed.windows, listed.ordered, at.window, point, this.deps.displays()) ? point : null;
    } catch (error) {
      if (isPermission(error)) throw error;
      return null;
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
  }

  /** Runs a press with the arrow at `point` while it runs, gone again before anything reads the result. */
  private async marked<T>(point: PhysicalPoint | null, press: () => Promise<T>): Promise<T> {
    if (!point) return press();
    this.deps.marker!.show(point);
    try {
      return await press();
    } finally {
      this.deps.marker!.hide();
    }
  }

  /** Whether `node` is missed only because it does not stand in the window's frame, as it was or as the latest read has it. */
  private outOfView(after: ReadSession, node: AdNode): boolean {
    return !insideFrame(node, after.window.bounds) || findSameNode(after.snapshot.tree, node) !== undefined;
  }

  /** Why `node` is not found for sure in the read `after`: it does not stand in the window's frame, the read may have left it out, or else `otherwise`. */
  private missed(after: ReadSession, node: AdNode, otherwise: ActResult): ActResult {
    if (this.outOfView(after, node)) return outOfFrame();
    return isWhole(after.snapshot) ? otherwise : this.readInPart();
  }

  /** The window was read only in part, and what the act goes by is not in that part: whether it is gone, or what a step that ran did, is not known. */
  private readInPart(): ActResult {
    return this.acted
      ? refused("unconfirmed", "The step ran, but the window was read only in part after it, so what it did is not known", "Run `hide app read` and check what changed before acting again; never send twice")
      : refused("read_failed", "The window was read only in part, and the element is not in that part, so whether it is still there is not known", "Run `hide app read` and act on a fresh ref");
  }

  /** Whether a press or a key that showed no effect may have had one the read after it left out; one the app refused did nothing. */
  private effectUnseen(pressed: Attempted): boolean {
    return (!pressed.error || pressed.error.outcome === "failed") && !isWhole(pressed.after.snapshot);
  }

  /** Where a screen step may go for `node` in the latest read `after`: its fresh ref and its middle, or why it may not (gone, or not showing whole in the window's frame). */
  private locate(after: ReadSession, node: AdNode, pointed?: Pointed): { at: { ref?: string; point: PhysicalPoint }; node: AdNode } | { refusal: ActResult } {
    // The part at a pointed place may be the window itself, or a page larger than it, and boxes of its very place may hold it: the innermost of them at the point is it, and it need only show there (`sceneOf`).
    const matched = pointed ? innermostAt(after.snapshot.tree, node, pointed.point) : findSameNode(after.snapshot.tree, node, after.window.bounds);
    if (!matched?.bounds) return { refusal: this.missed(after, node, gone()) };
    const point = pointed ? pointed.point : shownWhole(matched, after.window.bounds) ? pointIn(matched.bounds, this.unit()) : null;
    if (!point) return { refusal: outOfFrame() };
    return { at: { ...(matched.ref_id ? { ref: matched.ref_id } : {}), point }, node: matched };
  }

  /**
   * The screen a click on, or a wheel over, `nodes` of the latest read is
   * asked about (`sceneOf`), or why the operator is not asked: a step that
   * could not go right now is refused here and never put to them. Its point
   * must be on a display, since the mouse stops at a display's edge.
   */
  private askAbout(after: ReadSession, kind: "click" | "scroll", nodes: readonly AdNode[], pointed?: Pointed): Scene | { refusal: ActResult } {
    const places = nodes.map((node) => placeIn(after.snapshot.tree, node));
    const scene = places.includes(null) ? "moved" : sceneOf({ window: after.window, snapshot: after.snapshot }, kind, places as number[][], this.unit(), pointed?.point);
    if (scene === "ambiguous") return { refusal: twoAlike() };
    if (scene === "covered") return { refusal: coveredOver() };
    if (scene === "sends") return { refusal: sendByUser() };
    if (scene === "moved" || !this.deps.displays().some((display) => holds(display, scene.point))) return { refusal: outOfFrame() };
    // A step at a place named in a picture is held to that picture up to the mouse; it stays with what the step is held to, never in the answer.
    return pointed ? { ...scene, target: { ...scene.target, held: pointed.held } } : scene;
  }

  private window(after: ReadSession) {
    // The title whole, as the window has it, for a screen step to tell the same conversation (the read's is cut).
    const address = pageAddress(after.snapshot.tree);
    return { app: after.window.app_name, windowId: after.window.id, windowTitle: after.window.title, ...(address ? { address } : {}) };
  }

  private async execute(request: ActRequest): Promise<ActResult> {
    const { action } = request;
    switch (action.kind) {
      case "read":
        return this.runRead(request);
      case "fill":
        return this.runFill(action.ref, action.text, action.replace === true ? "replace" : action.append === true ? "append" : null, request);
      case "click":
        return "ref" in action ? this.runClick(action.ref, action.final === true, request) : this.runPointed(action, request);
      case "screenshot":
        return this.runScreenshot(request);
      case "scroll":
        return this.runScroll(action, request);
      case "type":
        return this.runType(action.text, action.ref, request);
      case "press":
        return this.runPress(action.key, action.ref, action.final === true, request);
      case "note":
        return this.runNote(action.text, request);
    }
  }

  /** Keeps a line about the app of the act's target window, told as any act's is. */
  private async runNote(text: string, request: ActRequest): Promise<ActResult> {
    const resolved = await this.resolveWindow(request.target);
    if ("refusal" in resolved) return resolved.refusal;
    if (!this.deps.on()) return featureOff();
    const app = resolved.window.app_name;
    return this.deps.notes?.keep(app, text)
      ? { status: "noted", changed: false, app }
      : refused("host_unavailable", "The line was not kept: Hide could not write its notes file on this computer", "Go on without it; nothing in the window was touched");
  }

  // --- read -------------------------------------------------------------------

  private async runRead(request: ActRequest): Promise<ActResult> {
    const base = await this.baseline(request);
    if ("refusal" in base) return base.refusal;
    const { view } = base.session;
    return this.ok("read", false, `read ${view.pieces.length} pieces and ${view.elements.length} elements`, [{ step: "read", outcome: "verified" }], base.session);
  }

  // --- fill ladder: set-value -> Windows MSAA accValue -> needs_physical ------

  /**
   * A page shows a box's value written from outside only once the box has
   * the page's focus (Chromium, measured: the read stays one write
   * behind for seconds): a write into a page's box that the read does not
   * show yet is read again after that box is focused, so the write is judged
   * by what the box holds and a draft it left is seen by the next press. A
   * focus that was denied (as Windows denies one from behind) is not waited
   * on (`waitsIfRan`).
   */
  private async settle(tried: Attempted, node: AdNode, window: PickWindow, conversationId: string, judge: Judge): Promise<Attempted> {
    if (tried.observed || !this.timeFor()) return tried;
    // A focus writes nothing, and a value its page shows late is what it waits for, so the words need not be read whole here.
    const fresh = this.boxAt(tried.after, node);
    if ("refusal" in fresh || !inPage(tried.after.snapshot.tree, fresh.node)) return tried;
    const homeDir = tried.after.homeDir;
    const focused = await this.attempt((ms) => this.deps.reader!.actFocus(fresh.node.ref_id!, homeDir, ms), window, conversationId, judge, waitsIfRan);
    return focused.observed ? focused : { ...tried, after: focused.after };
  }

  private async runFill(given: string, asked: string, how: "replace" | "append" | null, request: ActRequest): Promise<ActResult> {
    const named = await this.requireLatestRef(given, request);
    if ("refusal" in named) return named.refusal;
    const found = await this.freshBox(named, request);
    if ("refusal" in found) return found.refusal;
    const { session, node, held: first0 } = found;
    // A box that does not tell what it holds is written by its own count: only empty, unless the operator said to add after or replace what is there.
    if (first0.adds) return this.writeSilent("fill", session, node, first0, asked, how === "replace" ? "all" : how === "append" ? "end" : "empty", request);
    // A password box shows nothing of what it holds, so nothing is added after it.
    if (how === "append" && first0.secret) return refused("read_failed", "A password box shows nothing of what it holds, so nothing is added after its words", "Run the fill without `--append`, which writes the box whole, if that is what the operator asked");
    // Added after the words there: the whole box is then those words and the new ones.
    const text = how === "append" ? `${first0.text}${asked}` : asked;
    const { window } = session;
    const ref = node.ref_id!;
    const id = request.conversationId;
    const attempts: ActStepAttempt[] = [];
    // The field must still be there, no password box, and hold exactly the text as read now: a field gone, protected or read in part is never one that took it.
    const changed = !fieldValueMatches(readFieldText(node), text);
    const ours = this.mine(request, session, node, first0.text);
    const judge = async (after: ReadSession): Promise<string | null> => {
      const held = await this.wordsNow(after, node);
      if (held === null) return null;
      const exact = fieldValueMatches(held, text);
      if (!exact && !heldOnOneLine(held, text)) return null;
      if (changed || ours) this.keepMine(request, after, node, held);
      return exact ? "field value verified" : "field value verified on one line: the field keeps no line breaks";
    };
    // Words someone else put there go only when the operator means them to: asked once, unless what they asked already says so.
    if (changed && how === null && normalizeFieldValue(first0.text) !== "" && !ours) return replacesText({ words: first0.text });
    if (first0.secret) {
      return this.secretWrite(session, node, request, [
        { step: text === "" ? "clear" : "set_value", fits: () => true, run: (at, box) => this.written(at, box.node, box.held, (run, ms) => run(text === "" ? timed(["clear"], [box.node.ref_id!], ms) : timed(["set-value"], [box.node.ref_id!, text], ms))) },
        { step: "msaa_value", fits: () => this.deps.platform === "win32" && this.deps.winFallback !== null && this.fallbackFits(), run: (at, box) => this.msaaRun(at, box.node, box.held, text) },
      ], "fill");
    }

    const step1 = text === "" ? "clear" : "set_value";
    const first = await this.settle(
      await this.attempt(
        this.written(session, node, first0, (run, ms) => run(text === "" ? timed(["clear"], [ref], ms) : timed(["set-value"], [ref, text], ms))),
        window,
        id,
        judge,
      ),
      node,
      window,
      id,
      judge,
    );
    attempts.push(attemptOf(step1, first, "reported success but the read after showed the old value"));
    if (first.observed) return this.ok(step1, changed, first.observed, attempts, first.after);
    if (first.error?.outcome === "failed") return writeUnknown();
    let after = first.after;

    // Every later write goes to the same box, told apart for sure, still taking text and holding the very words it held before, in the read right before it: what someone wrote meanwhile was never agreed to go.
    const byHand = (at: ReadSession): ActResult => this.physicalWrite("fill", "Background value write did not update the field; physical keyboard input is needed", attempts, at, node, text);
    let box = await this.untouched(after, node, first0, () => byHand(after));
    if ("stop" in box) return box.stop;
    // A `clear` that left text: an explicit empty set-value on the fresh ref.
    if (text === "" && this.timeFor()) {
      const fresh = box;
      const second = await this.settle(await this.attempt(this.written(after, fresh.node, fresh.held, (run, ms) => run(timed(["set-value"], [fresh.node.ref_id!, ""], ms))), window, id, judge), node, window, id, judge);
      attempts.push(attemptOf("set_value_empty", second, "reported success but the field still holds text"));
      if (second.observed) return this.ok("set_value_empty", changed, second.observed, attempts, second.after);
      if (second.error?.outcome === "failed") return writeUnknown();
      after = second.after;
      box = await this.untouched(after, node, first0, () => byHand(after));
      if ("stop" in box) return box.stop;
    }

    // Windows: MSAA IAccessible.accValue for apps that ignore UIA (KakaoTalk), at the field's place in the latest read.
    if (this.deps.platform === "win32" && this.deps.winFallback && this.fallbackFits()) {
      const msaa = await this.attempt(this.msaaRun(after, box.node, box.held, text), window, id, judge, waitsIfRan);
      attempts.push(attemptOf("msaa_value", msaa, "value unchanged after MSAA write"));
      if (msaa.observed) return this.ok("msaa_value", changed, msaa.observed, attempts, msaa.after);
      if (msaa.error?.outcome === "failed") return writeUnknown();
      after = msaa.after;
      box = await this.untouched(after, node, first0, () => byHand(after));
      if ("stop" in box) return box.stop;
    }
    return byHand(after);
  }

  // --- click ladder: accessibility press -> needs_physical --------------------

  private async runClick(ref: string, said: boolean, request: ActRequest): Promise<ActResult> {
    const found = await this.requireLatestRef(ref, request);
    if ("refusal" in found) return found.refusal;
    // The window as it is now, right before the press.
    const session = await this.readNow(found.window, request.conversationId);
    // Only what stands in the window's frame is pressed, in the background too: a copy of a page beside the window is never the target, and a row out of view is scrolled to first.
    const node = findSameNode(session.snapshot.tree, found.node, session.window.bounds);
    if (!node?.ref_id) return this.outOfView(session, found.node) ? outOfFrame() : gone();
    return this.pressIn(session, node, said, request);
  }

  // --- screenshot and click at a place ------------------------------------------

  /** A picture of the target window, kept for the conversation's turn as that window's latest (`shots.ts`). */
  private async runScreenshot(request: ActRequest): Promise<ActResult> {
    const shots = this.deps.shots;
    if (!shots) return refused("unsupported_os", "Pictures of an app window are not taken on this system", "Use `hide app read` and refs");
    const resolved = await this.resolveWindow(request.target);
    if ("refusal" in resolved) return resolved.refusal;
    const { window } = resolved;
    const taken = await this.pictureOf(window);
    if (!this.live()) return featureOff();
    if (!taken) {
      return refused(
        "read_failed",
        "Hide could not take a picture of the window",
        this.deps.platform === "darwin" ? "Ask the operator to let Hide record the screen (System Settings › Privacy & Security › Screen Recording), then retry; meanwhile use `hide app read`" : "Retry once; meanwhile use `hide app read`",
      );
    }
    const shot = shots.store.keep(taken.picture, request.conversationId, request.turn, window, taken.way);
    return { status: "screenshot", changed: false, id: shot.id, path: shot.path, width: shot.width, height: shot.height, app: window.app_name, windowId: window.id, windowTitle: window.title };
  }

  /** A picture of `window` and how it was taken: the reader's own, else the host's own capture (`take`), which starts only while the act is still live; `way` takes it only that way, as a picture compared with one is. Null when none came. */
  private async pictureOf(window: ShotWindow, way?: ShotWay): Promise<{ picture: Picture; way: ShotWay } | null> {
    const fromReader = way === "app" ? null : await this.readerPicture(window);
    if (fromReader) return { picture: fromReader, way: "reader" };
    if (way === "reader" || !this.live()) return null;
    const picture = await this.deps.shots!.take(window);
    return picture && { picture, way: "app" };
  }

  /**
   * Whether `areas` of the screen show what they did in `shot`: a new picture
   * of the window, taken the way `shot` was (`again`, or taken now), alike in
   * every pixel of it (`held.ts`); `failed` when no new picture came. A
   * picture of another size or place is of a window drawn otherwise, and
   * nothing in it is held to the first.
   */
  private async heldSince(shot: Shot, areas: readonly AdRect[], again?: Promise<{ picture: Picture } | null>): Promise<"same" | "changed" | "failed"> {
    const started = this.now();
    const now = await (again ?? this.pictureOf(shot.window, shot.way));
    const same = now ? now.picture.width === shot.width && now.picture.height === shot.height && sameBounds(now.picture.area, shot.area) && areas.every((area) => samePixels(shot, now.picture, pixelsOf(area, shot))) : null;
    this.deps.log.event("ask.act_place_held", { same, ms: this.now() - started });
    return same === null ? "failed" : same ? "same" : "changed";
  }

  /**
   * Whether the parts of the screen a screen step's click is held to still
   * show what its picture did, right before the real mouse goes
   * (`StepOptions.pictured`): false when they do not, when the picture is
   * gone, when Ask with a hotkey was turned off, or when no new picture came.
   * It runs in the host's queue, in the screen step's turn (`exclusive`),
   * the operator having allowed it maybe long after the act that asked: it
   * takes one step's time of its own for the new picture.
   */
  async pictured(held: PlaceHeld): Promise<boolean> {
    const shot = this.deps.shots?.store.get(held.shot);
    if (!shot || !this.deps.on()) return false;
    this.actEra = this.era;
    this.deadline = this.now() + STEP_MS + CHILD_RESERVE_MS;
    // An earlier act's long read is no measure of this one picture.
    this.readMs = 0;
    return (await this.heldSince(shot, held.areas)) === "same" && this.live();
  }

  /** The reader's own picture of `window` alone, or null when it gave none in time or takes none here (macOS): then the host's own capture is the way. */
  private async readerPicture(window: ShotWindow): Promise<Picture | null> {
    const fromFile = this.deps.shots?.fromFile;
    if (!fromFile || !this.timeFor()) return null;
    const { homeDir } = this.nextReadFolder();
    try {
      const file = path.join(homeDir, "window.png");
      await this.deps.reader!.actUnit(homeDir, this.stepMs(), (run) => run(["screenshot", "--window-id", window.id, file]));
      return fromFile(file, window);
    } catch {
      return null;
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
  }

  /**
   * A click at the place an agent pointed at in a picture: the picture must
   * be the window's latest for this conversation's turn, with the window
   * where it stood and as large, and nothing of another app over the place.
   * The app tells what stands there (`hits`), which is laid over a read of
   * the window now (`aimAt`): a control there is pressed as a ref is, by the
   * same ways and checks; with none, only the place is, by place (a posted
   * click on Windows, else the real mouse, asked).
   */
  private async runPointed(action: Extract<ActAction, { kind: "click"; xy: unknown }>, request: ActRequest): Promise<ActResult> {
    const { shots, hits } = this.deps;
    if (!shots || !hits) return refused("unsupported_os", "A click at a place in a picture is not made on this system", "Use `hide app read` and click by ref");
    // With no window named and none asked over, the picture names its own: the one it was taken of, as it is open now.
    const taken = shots.store.find(action.shot, request.conversationId);
    const selector = request.target?.app || request.target?.windowId || this.picked ? request.target : taken ? { windowId: taken.window.id } : undefined;
    // One look at the windows, front to back, both finds the window and tells what stands over the place (a list takes about 0.8 s on macOS).
    const stacked = await this.stackedNow();
    const resolved = await this.resolveWindow(selector, stacked);
    if ("refusal" in resolved) return resolved.refusal;
    const { window } = resolved;
    const shot = shots.store.usable(action.shot, request.conversationId, request.turn, window);
    if (typeof shot === "string") return staleShot(shot);
    const point = pointOnScreen(shot, action.xy, this.unit());
    if (!point) return staleShot("outside");
    if (!stacked.ordered) return refused("read_failed", "Which window stands in front could not be read", "Retry once; if it fails again, use `hide app read` and refs");
    // Each later look at the window holds it to the picture too: one that moved or changed size since is another picture's.
    const listed = stacked.windows.find((one) => one.id === window.id && one.pid === window.pid);
    if (!listed?.bounds || !sameBounds(listed.bounds, shot.window.bounds)) return staleShot("moved");
    // Only Hide's own small windows let a background press through; any other window over the place covers it.
    if (!inSight(stacked.windows.filter((one) => !this.deps.seeThrough?.(one)), true, window, point, this.deps.displays())) return behindAnother();
    const session = await this.readNow(window, request.conversationId);
    const root = session.snapshot.tree.bounds;
    if (root && !sameWindow(root, shot.window.bounds)) return staleShot("moved");
    if (!this.live()) return featureOff();
    // The new picture the place is held to is taken after the read, beside the app's answer, so it costs little of the act's time; a change after the read shows in it.
    const again = this.pictureOf(window, shot.way).catch(() => null);
    const hit = await hits.at(window, point, this.stepMs());
    if (!this.live()) return featureOff();
    if (hit === "failed") return refused("read_failed", "Hide could not ask the app what stands at that place", "Retry once; if it fails again, use `hide app read` and refs, or ask the operator to do this step");
    if (hit !== "nothing" && hit.window && !sameWindow(hit.window, window.bounds)) return behindAnother();
    const aim = hit === "nothing" ? ({ node: session.snapshot.tree, control: false } as const) : aimAt(session.snapshot.tree, hit.parts, point);
    if (aim === "ambiguous") return twoAlike();
    // The read holds nothing of what stands there: whole, the place is only the window's; in part, what it left out may be.
    if (aim === "unmatched" && !isWhole(session.snapshot)) return this.readInPart();
    const { node, control } = aim === "unmatched" ? { node: session.snapshot.tree, control: false } : aim;
    this.about = node;
    // What is told back is what is pressed: the part at the place, or the nearest that does the same thing, never another.
    const found = foundAt(session.snapshot.tree, node);
    // Right before the press: the part it goes to must show what the picture did there, that part alone, so a change elsewhere in the window is no matter. A control is held with the row it sits in: the same button in another row is another press, and one reaching past its row is held to its own pixels too.
    const areas = heldParts(point, shot.area, control ? node.bounds : undefined, control ? heldOf(session.snapshot.tree, node).bounds : undefined);
    const held = areas.length > 0 ? await this.heldSince(shot, areas, again) : "changed";
    if (!this.live()) return featureOff();
    if (held === "failed") return { ...refused("read_failed", "Hide could not take a new picture to see whether that place still shows what the picture did", "Retry once; if it fails again, use `hide app read` and refs"), found };
    if (held === "changed") return { ...changedSincePicture(), found };
    const result = await this.pressIn(session, node, action.final === true, request, { point, control, held: { shot: shot.id, areas }, ...(action.why ? { why: action.why } : {}) });
    // What was found goes with whatever came of it, a refusal and a question included.
    return result.status === "noted" || result.status === "screenshot" ? result : ({ ...result, found } as ActResult);
  }

  /**
   * The click ladder on `node` of the read `session`, as a ref's: what is
   * hard to undo is asked about first; the reader's press, but where Windows
   * makes it with the real mouse; a click posted to the window's own queue
   * where its kind takes one; then the real mouse, asked. `pointed`: at the
   * place an agent named, where the reader's press goes only to a control.
   */
  private async pressIn(session: ReadSession, node: AdNode, said: boolean, request: ActRequest, pointed?: Pointed): Promise<ActResult> {
    // What is pressed is the node read now, so what it does is judged by this read.
    const press: FinalPress = { kind: "click" };
    const final = await this.final(session, press, node, said);
    // A step hard to undo is made, once the operator said yes, by its control's own press: a place with none is theirs.
    if (final) return pointed && !pointed.control ? sendByUser() : this.needsConfirm(session, final, said);
    const before = { tree: session.snapshot.tree, view: session.view };
    const mark = await this.markAt(session, node, pointed);
    // A press Windows would make with the real mouse is not made: the next way goes, as after one the app refused. A place with no control there is pressed by place alone.
    const made = !this.byRealMouse(node) && (!pointed || (pointed.control && node.ref_id !== undefined));
    const pressed: Attempted =
      !made
        ? { observed: null, after: session, error: { outcome: "unsupported", detail: pointed && !pointed.control ? "no_control" : "real_mouse" } }
        : await this.attempt(
            (ms) => this.marked(mark, () => this.deps.reader!.actClick(node.ref_id!, session.homeDir, ms)),
            session.window,
            request.conversationId,
            (after) => detectUiChange(before, { tree: after.snapshot.tree, view: after.view }, node),
            // A press the reader refused did nothing: one read, not the wait for an effect (about 1 s of reads on Windows, where a tree row takes no Invoke).
            waitsIfRan,
          );
    const attempts = [attemptOf("ax_press", pressed, "reported success but nothing around the element changed")];
    if (pressed.observed) return this.ok("ax_press", true, pressed.observed, attempts, pressed.after);
    // A box that has the focus now was the click's whole effect when it already had it before.
    const now = findSameNode(pressed.after.snapshot.tree, node);
    if (made && now && isEditable(now) && isFocused(now)) {
      attempts[0] = { step: "ax_press", outcome: "verified", detail: "the field has the focus" };
      return this.ok("ax_press", false, "the field has the focus", attempts, pressed.after);
    }
    if (this.effectUnseen(pressed)) return this.readInPart();
    // Unless the app refused it, the press went, and an effect may come late: it is never made again by itself (principle 11); the operator, who sees the screen, is asked.
    if (!pressed.error || pressed.error.outcome === "failed") return this.askIfNotPressed(pressed.after, node, attempts, pointed);
    // The app refused it, or it was not made, so nothing ran: the next way may go, the window's own event first where its kind is known to take one.
    let latest = pressed.after;
    const at = this.locate(latest, node, pointed);
    if ("refusal" in at) return at.refusal;
    const asked = this.askAbout(latest, "click", [at.node], pointed);
    if ("refusal" in asked) return asked.refusal;
    // What the next press would reach is judged by the read it goes by, as the first one was.
    const turned = await this.final(latest, press, at.node, said);
    if (turned) return this.needsConfirm(latest, turned, said);
    // From here a click goes to a place, and so to whatever of the element's own stands there: one that may be hard to undo is asked about as the agent's own mark is.
    if (await this.byPlace(at.node, asked.point, (part) => this.final(latest, press, part, false))) {
      if (pointed && !pointed.control) return sendByUser();
      const marked = await this.final(latest, press, at.node, true);
      if (marked) return this.needsConfirm(latest, marked, true);
    }
    // A read that stopped short may leave out what stands over the place: no click is posted on it.
    if (this.deps.platform === "win32" && this.deps.winFallback && latest.snapshot.complete && this.fallbackFits()) {
      const point = asked.point;
      const before2 = { tree: latest.snapshot.tree, view: latest.view };
      const posted = await this.attempt(
        () =>
          this.marked(mark && point, async () => {
            const sent = await this.deps.winFallback!.postClick(latest.window.id, point);
            // No window of a known kind there: nothing was posted. A helper that failed may have posted it, and that is not known.
            if (sent !== "sent") throw new StepFailure({ outcome: sent === "failed" ? "failed" : "unsupported", detail: sent });
          }),
        latest.window,
        request.conversationId,
        (after) => detectUiChange(before2, { tree: after.snapshot.tree, view: after.view }, at.node),
        waitsIfRan,
      );
      attempts.push(attemptOf("window_event", posted, "the window took the click and nothing around the element changed"));
      if (posted.observed) return this.ok("window_event", true, posted.observed, attempts, posted.after);
      if (this.effectUnseen(posted)) return this.readInPart();
      // A place with no control shows its effect in pictures, not in a read: the agent looks at a new one, and nothing is pressed again meanwhile.
      if (pointed && !pointed.control && (!posted.error || posted.error.outcome === "failed")) return placePressed();
      if (!posted.error || posted.error.outcome === "failed") return this.askIfNotPressed(posted.after, node, attempts, pointed);
      latest = posted.after;
    }
    const again = this.locate(latest, node, pointed);
    if ("refusal" in again) return again.refusal;
    const scene = this.askAbout(latest, "click", [again.node], pointed);
    if ("refusal" in scene) return scene.refusal;
    return this.needsPhysical(
      pointed && !pointed.control ? "Nothing at that place can be pressed in the background; physical click is needed" : "No background way could press the element; physical click is needed",
      attempts,
      { kind: "click", ...this.window(latest), ...again.at, ...scene, label: pointed?.why ?? this.labelOf(latest, node, "button"), ...(pointed ? { pointed: true as const } : {}) },
      latest,
    );
  }

  // --- scroll ladder: scroll-to -> scroll container -> scrollbar value -> win wheel -> needs_physical

  private async runScroll(action: Extract<ActAction, { kind: "scroll" }>, request: ActRequest): Promise<ActResult> {
    const amount = action.amount ?? DEFAULT_SCROLL_AMOUNT;
    const id = request.conversationId;
    const attempts: ActStepAttempt[] = [];
    let current: ReadSession;
    let direction: ActDirection;
    let target: AdNode | undefined;
    // What is scrolled, then the list the element sits in when that is another: fixed before the first step, what "moved" and "in view" are judged inside.
    let pins: PinnedList[] = [];
    // Every read is followed: once one of them is gone from a read, or cannot be told from another, the act ends with this answer, whatever stands there later.
    let lost: ActResult | null = null;
    const follow = (after: ReadSession): void => {
      const ending = (): ActResult => (isWhole(after.snapshot) ? listGone() : this.readInPart());
      pins = pins.map((pin) => {
        const found = followList(after.snapshot.tree, pin);
        if (!found.here) lost ??= ending();
        return found.pin;
      });
      // A pane stands for the list only while it holds that list and scrolls nothing else.
      const [moved, list] = pins;
      if (moved && list && !scrollsOnly(moved.node, list.node)) lost ??= ending();
    };
    const scrolledNode = (): AdNode | undefined => pins[0]?.node;

    if (action.ref) {
      const found = await this.requireLatestRef(action.ref, request);
      if ("refusal" in found) return found.refusal;
      current = { ...found.session, window: found.window };
      target = found.node;
      // The list fixed before the first step: the one the element sits in. With none, scroll-to-visible is the only step, never another list.
      const first = current;
      const around = listAround(current.snapshot.tree, target);
      pins = around ? [...new Set([around.moved, around.list])].map((node) => pinList(first.snapshot.tree, node)) : [];
      // Rung 1: scroll-to-visible (AXScrollToVisible / UIA ScrollItemPattern), judged by the element being in view.
      const scrolled = await this.attempt((ms) => this.deps.reader!.actScrollTo(action.ref!, first.homeDir, ms), first.window, id, (after) => {
        follow(after);
        return lost ? null : this.inView(after, target!, scrolledNode());
      });
      attempts.push(attemptOf("scroll_to", scrolled, "the element is still out of view"));
      if (scrolled.observed) {
        const moved = detectScrollChange(around?.moved ?? first.snapshot.tree, scrolledNode() ?? scrolled.after.snapshot.tree) !== null;
        return this.ok("scroll_to", moved || this.inView(first, target, around?.moved) === null, scrolled.observed, attempts, scrolled.after);
      }
      current = scrolled.after;
      const list = scrolledNode();
      if (!list) return noListAround();
      // That list, found again for sure; one that left the window is never replaced by another, its twin or the window's middle.
      if (lost) return lost;
      direction = directionToward(this.rowIn(list, target)?.bounds, list.bounds ?? current.window.bounds);
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      current = base.session;
      const container = findScrollContainer(current.snapshot.tree);
      pins = container ? [pinList(current.snapshot.tree, container)] : [];
      direction = action.direction!;
    }

    // Each rung moves the container; scrolling to an element repeats a rung while the list moves and the element is still out of view.
    const rungs: { step: string; run: (at: ReadSession, box: AdNode | null) => ((ms: number) => Promise<unknown>) | null }[] = [
      {
        step: "scroll_container",
        run: (at, box) => (box?.ref_id ? (ms) => this.deps.reader!.actScroll(box.ref_id!, direction, amount, at.homeDir, ms) : null),
      },
      {
        // The container's own scroll bar value, which scrolls Mac KakaoTalk in the background when scroll-to-visible fails.
        step: "scrollbar_value",
        run: (at, box) => {
          const bar = findScrollbar(at.snapshot.tree, box ?? at.snapshot.tree, direction);
          const next = bar?.ref_id ? nextScrollbarValue(bar.value, direction, amount) : null;
          return bar?.ref_id && next !== null ? (ms) => this.deps.reader!.actSetValue(bar.ref_id!, next, at.homeDir, ms) : null;
        },
      },
    ];
    if (this.deps.platform === "win32" && this.deps.winFallback) {
      // Windows: a background WM_MOUSEWHEEL / WM_MOUSEHWHEEL at the container's place.
      rungs.push({
        step: "win_wheel",
        run: (at) => {
          const point = pointFor(at.window.bounds, at.snapshot.tree, pins.map((pin) => pin.node), this.unit());
          return point && this.fallbackFits()
            ? async () => {
                if (!(await this.deps.winFallback!.postWheel(at.window.id, point, direction, amount))) {
                  throw new StepFailure({ outcome: "failed", detail: "post_message_failed" });
                }
              }
            : null;
        },
      });
    }

    for (const rung of rungs) {
      let moves = 0;
      let last: Attempted | null = null;
      for (let repeat = 0; repeat < (target ? MAX_SCROLL_REPEATS : 1) && this.timeFor(); repeat += 1) {
        const box = scrolledNode();
        const run = rung.run(current, box ?? null);
        if (!run) break;
        const before = current;
        const attempted = await this.attempt(run, before.window, id, (after) => {
          follow(after);
          if (lost) return null;
          return target ? this.inView(after, target, scrolledNode()) : detectScrollChange(box ?? before.snapshot.tree, scrolledNode() ?? after.snapshot.tree);
        });
        last = attempted;
        current = attempted.after;
        if (lost) return lost;
        if (attempted.observed) {
          attempts.push({ ...attemptOf(rung.step, attempted, ""), ...(moves > 0 ? { detail: `in view after ${moves + 1} moves` } : {}) });
          return this.ok(rung.step, true, attempted.observed, attempts, current);
        }
        if (!target || attempted.error || detectScrollChange(box ?? before.snapshot.tree, scrolledNode() ?? current.snapshot.tree) === null) break;
        moves += 1;
      }
      if (last) {
        attempts.push(
          moves > 0 && !last.error
            ? { step: rung.step, outcome: "unchanged", detail: `the list moved ${moves} times and the element is still out of view` }
            : attemptOf(rung.step, last, "the read after showed no movement"),
        );
      }
    }

    const container = scrolledNode() ?? null;
    // A screen step scrolls the whole window only when no list stood there from the start (`whole` below): one that went meanwhile ended the act above.
    const asked = this.askAbout(current, "scroll", pins.map((pin) => pin.node));
    if ("refusal" in asked) return asked.refusal;
    const reason: ActPhysicalReason = attempts.length === 0 ? "no_scrollable_container" : physicalReasonFrom(attempts);
    return this.needsPhysical(
      "Background scroll did not bring the view where it was asked; physical wheel scroll is needed",
      attempts,
      {
        kind: "scroll",
        ...this.window(current),
        ...asked,
        ...(container?.ref_id ? { ref: container.ref_id } : {}),
        label: container ?? target ? this.labelOf(current, (container ?? target)!, `${direction} scroll`) : `${direction} scroll`,
        direction,
        amount,
        ...(container ? {} : { whole: true as const }),
      },
      current,
      reason,
    );
  }

  /** The one element of `target`'s role, name and description in `list` as a read has it: a row a scroll moved is followed inside its list alone. */
  private rowIn(list: AdNode, target: AdNode): AdNode | undefined {
    const found = alike(list, target);
    return found.length === 1 ? found[0] : undefined;
  }

  /** Whether `target` is in view in `after`: inside the window and inside what is scrolled for it, `list` as that read holds it, found in it for sure. */
  private inView(after: ReadSession, target: AdNode, list: AdNode | undefined): string | null {
    const matched = this.rowIn(list ?? after.snapshot.tree, target);
    if (!matched || !isNodeVisible(matched, after.window.bounds)) return null;
    if (list && (!list.bounds || !isNodeVisible(matched, list.bounds))) return null;
    return "element is in view";
  }

  // --- type ladder: headless type -> set-value append -> Windows MSAA -> needs_physical

  private async runType(text: string, ref: string | undefined, request: ActRequest): Promise<ActResult> {
    let session: ReadSession;
    let node: AdNode;
    // A write over the whole field is built on the field's own words as first read, never on their form for comparing; an editor's empty mark is no words.
    let held: BoxRead;
    if (ref) {
      const named = await this.requireLatestRef(ref, request);
      if ("refusal" in named) return named.refusal;
      const found = await this.freshBox(named, request);
      if ("refusal" in found) return found.refusal;
      ({ session, node, held } = found);
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      session = base.session;
      if (mayHideBox(session.snapshot)) {
        return refused("read_failed", "The window was read only in part, so which box a message goes in is not known", "Run `hide app read` and pass `--ref <@ref>`");
      }
      const composer = findComposer(session.snapshot.tree, session.window.bounds);
      if ("boxes" in composer) {
        if (composer.boxes.length === 0) return refused("element_not_found", "No focused or writable input field found in the window", "Run `hide app read` and pass `--ref <@ref>`");
        return refused(
          "ambiguous_target",
          "More than one box takes text here and none has the keyboard, so which one is meant is not told",
          `${askWhich(composer.boxes.map((box) => box.name?.trim() || (box.description ?? "")), "box", "click the one they mean")} Then run \`hide app read\` and pass \`--ref\` for that box: ${namedBack(composer.boxes, (box) => `${box.ref_id} (${JSON.stringify(elementLabel(box, "input field"))})`)}`,
        );
      }
      const box = await this.boxNow(session, composer.box);
      if ("refusal" in box) return box.refusal;
      ({ node, held } = box);
      this.about = node;
    }
    // Typed words go into such a box only while it is empty by its own count: what a person wrote there is theirs to have added to.
    if (held.adds) return this.writeSilent("type", session, node, held, text, "empty", request);
    const targetRef = node.ref_id!;
    if (held.secret) {
      // What a password box holds is never rebuilt, so typed text goes by typing alone.
      return this.secretWrite(session, node, request, [{ step: "type_text", fits: () => true, run: (at, box) => this.written(at, box.node, box.held, (run, ms) => run(timed(["type"], [box.node.ref_id!, text], ms))) }], "type");
    }
    const { window } = session;
    const id = request.conversationId;
    const beforeText = normalizeFieldValue(readFieldText(node));
    const typed = normalizeFieldValue(text);
    // Typed words are Hide's alone only where the box was empty or held Hide's own words.
    const owned = beforeText === "" || this.mine(request, session, node, held.text);
    // Words a person wrote there are theirs: typed words go after them only as `fill --append`, once the operator said so.
    if (!owned) return replacesText({ words: held.text });
    const attempts: ActStepAttempt[] = [];
    const typedJudge = async (after: ReadSession): Promise<string | null> => {
      const now = await this.wordsNow(after, node);
      if (now === null || now === beforeText || !now.includes(typed)) return null;
      // Hide's alone only when it is the words before with the typed ones put in: any other change is another hand's.
      if (owned && insertedInto(beforeText, typed, now)) this.keepMine(request, after, node, now);
      return "typed text verified";
    };
    const first = await this.settle(await this.attempt(this.written(session, node, held, (run, ms) => run(timed(["type"], [targetRef, text], ms))), window, id, typedJudge), node, window, id, typedJudge);
    attempts.push(attemptOf("type_text", first, "reported success but the field did not change"));
    if (first.observed) return this.ok("type_text", true, first.observed, attempts, first.after);
    if (first.error?.outcome === "failed") return writeUnknown();
    let after = first.after;

    const byHand = (): ActResult => this.physicalWrite("type", "Background typing did not update the field; physical keyboard input is needed", attempts, after, node, text);
    const combined = `${beforeText === "" ? "" : held.text}${text}`;
    const judge = async (next: ReadSession): Promise<string | null> => {
      const now = await this.wordsNow(next, node);
      if (now === null || !fieldValueMatches(now, combined)) return null;
      if (owned) this.keepMine(request, next, node, now);
      return "field value updated";
    };
    const writes: { step: string; fits: () => boolean; run: (box: { node: AdNode; held: BoxRead }) => (ms: number) => Promise<unknown>; waits?: typeof waitsIfRan }[] = [
      {
        step: "set_value",
        fits: () => this.timeFor(),
        run: (box) => this.written(after, box.node, box.held, (run, ms) => run(timed(["set-value"], [box.node.ref_id!, combined], ms))),
      },
      {
        step: "msaa_value",
        fits: () => this.deps.platform === "win32" && this.deps.winFallback !== null && this.fallbackFits(),
        run: (box) => this.msaaRun(after, box.node, box.held, combined),
        waits: waitsIfRan,
      },
    ];
    for (const write of writes) {
      // Each goes only while the box is the same, takes text, and still holds every word the write is built on, in the read right before it.
      const box = await this.untouched(after, node, held, byHand);
      if ("stop" in box) return box.stop;
      if (!write.fits()) continue;
      const ran = await this.attempt(write.run(box), window, id, judge, write.waits);
      const tried = write.step === "set_value" ? await this.settle(ran, node, window, id, judge) : ran;
      attempts.push(attemptOf(write.step, tried, "reported success but the field did not change"));
      if (tried.observed) return this.ok(write.step, true, tried.observed, attempts, tried.after);
      if (tried.error?.outcome === "failed") return writeUnknown();
      after = tried.after;
    }
    const left = await this.untouched(after, node, held, byHand);
    return "stop" in left ? left.stop : byHand();
  }

  /**
   * The box a later write goes into, while it can be written over whole: the
   * same box (`boxNow`), holding exactly the words it held before, all of
   * them read both times. Words another hand changed stop the act; words
   * that cannot be rebuilt (a link's name, a part cut from the read), or
   * that its value and its insides no longer say as they did (`sameBox`: an
   * edit one of the two does not show yet), are never written over, and the
   * keyboard would add to them instead.
   */
  private async untouched(after: ReadSession, node: AdNode, held: BoxRead, byHand: () => ActResult): Promise<{ node: AdNode; held: BoxRead } | { stop: ActResult }> {
    const box = await this.boxNow(after, node);
    if ("refusal" in box) return { stop: box.refusal };
    const now = box.held;
    const blank = normalizeFieldValue(now.text) === "" && normalizeFieldValue(held.text) === "";
    if (now.text !== held.text && !blank) {
      return { stop: refused("unconfirmed", "The box changed while Hide wrote and does not hold the text", "Run `hide app read` and check the field before writing more") };
    }
    return sameBox(box.node, node) ? { node: box.node, held: now } : { stop: byHand() };
  }

  /**
   * What a box holds in one read, told by the box alone (`readBox`: its own
   * value, or every run inside it, read whole). A read cut short elsewhere,
   * a long chat's history, takes nothing from a box found for sure (`boxAt`:
   * one box by its ref, inside the window); a box it could not find so is
   * refused before its words are asked.
   */
  private wordsOf(at: ReadSession, box: AdNode): BoxRead {
    return readBox(box, inPage(at.snapshot.tree, box));
  }

  /**
   * What a box holds, with the box itself asked when the window's read says
   * nothing of it (`saysNothing`): an empty one answers an empty text, one
   * that gives no value or fails stays unread, and one that answers words
   * the read did not have has changed since. A read cut short elsewhere (a
   * long chat) says nothing against a box it found for sure (`boxAt`: one
   * box, inside the window), so that box is asked all the same.
   */
  private async heldIn(at: ReadSession, box: AdNode): Promise<BoxRead> {
    // A password box shows nothing of what it holds: a write there goes on what is written alone, and is never read back (`secretWrite`).
    // Once a write ran, a box that is a password box now may hold it, and that is not known.
    if (inSecure(at.snapshot.tree, box)) return this.acted ? { text: "", read: false, exact: false } : { text: "", read: true, exact: true, secret: true };
    const words = this.wordsOf(at, box);
    if (words.exact || !saysNothing(box)) return words;
    // The box itself is asked now. One that does not tell is only added to at its end, before any write; once one ran it may hold what was written.
    const said = await this.wordsNow(at, box);
    if (said === null) return this.acted ? words : { text: "", read: false, exact: false, adds: true };
    // One that answers words the read did not have has changed since; an empty one is asked again with the write itself, in one turn of the reader's line (`checked`).
    if (said !== "") return words;
    return { text: "", read: true, exact: true, asks: true };
  }

  /**
   * What the box `node` names in `at` holds now, for judging a step: its
   * words read exactly, or, when the read says nothing of them, what the box
   * answers asked itself; null for a password box or one not told. In a
   * read cut short the box must stand inside the window too, where only the
   * box itself tells its words.
   */
  private async wordsNow(at: ReadSession, node: AdNode): Promise<string | null> {
    const box = findSameNode(at.snapshot.tree, node, at.snapshot.complete ? undefined : at.window.bounds);
    if (!box || inSecure(at.snapshot.tree, box)) return null;
    // A box found inside the window tells its own words (`wordsOf`); one that says nothing of them is asked itself.
    const words = this.wordsOf(at, box);
    if (words.exact) return normalizeFieldValue(words.text);
    if (!saysNothing(box) || !box.ref_id) return null;
    try {
      const value = await this.deps.reader!.actValue(box.ref_id, at.homeDir, this.stepMs());
      return value === null ? null : normalizeFieldValue(value);
    } catch (error) {
      if (isPermission(error)) throw error;
      return null;
    }
  }

  /**
   * One write as one turn of the reader's line (`ActReader.actUnit`): the
   * box's own states read live, refused when they say read-only or disabled
   * or cannot be read; its words asked when the read said nothing of them (`BoxRead.asks`), refused
   * unless it answers that it is empty; then `write`, with no other read of
   * this app between them (`Guarded` when the check stops it).
   */
  private written(at: ReadSession, box: AdNode, held: BoxRead, write: Write): (ms: number) => Promise<unknown> {
    return this.checked(at, box, { asks: held.asks === true, lock: true }, write);
  }

  /**
   * A step that writes as one turn of the reader's line, within the act's
   * time left as a whole (`ActReader.actUnit`): `node`'s own states read
   * live and refused as read-only or disabled, and, for a key, its very
   * receiver (`receiver`) refused once it no longer holds the focus; its
   * words asked
   * when the read said nothing of them (`asks`), refused unless it answers an
   * empty text; the write lock taken (`lock`) only now that the write is
   * tried; then `write`, with no other read of this app between them
   * (`Guarded` when anything stops it, nothing written). The reader gives no
   * check and write in one call, so a box that changes in the instant
   * between the two is not caught.
   */
  private checked(at: ReadSession, node: AdNode, how: { asks: boolean; lock: boolean; receiver?: AdNode }, write: Write): (ms: number) => Promise<unknown> {
    return (ms) => {
      const end = this.now() + ms;
      const left = (): number => Math.min(end - this.now(), this.left());
      return this.deps.reader!.actUnit(at.homeDir, ms, async (run) => {
        const asked = (of: AdNode, property: string): Promise<unknown> => this.askNow(run, of, property, left);
        const statesOf = async (of: AdNode): Promise<Set<string>> => {
          const states = await asked(of, "states");
          if (!Array.isArray(states)) throw new Guarded("unread");
          const said = new Set(states.map(String));
          return said;
        };
        // A key's own receiver, the very element with the focus, first: it must still have it.
        let receiver: Set<string> | null = null;
        if (how.receiver) {
          if (!how.receiver.ref_id) throw new Guarded("moved");
          receiver = await statesOf(how.receiver);
          if (!receiver.has("focused")) throw new Guarded("moved");
        }
        // The box itself goes through every check too, when it is the receiver as when it holds it.
        const said = how.receiver === node && receiver ? receiver : await statesOf(node);
        if (said.has("readonly") || said.has("disabled")) throw new Guarded("readonly");
        if (how.asks) {
          const value = await asked(node, "value");
          if (typeof value !== "string" || normalizeFieldValue(value) !== "") throw new Guarded("unread");
        }
        if (left() < MIN_STEP_MS) throw new Guarded("timed_out");
        // What is written to look something up is sent to no one.
        const full = how.lock && !searches(pathTo(at.snapshot.tree, node) ?? [node]) ? this.lockBox(this.request!, at.window, node) : null;
        if (full) throw new Guarded("refused", full);
        return write(run, left());
      });
    };
  }

  /** One property of `node` read live inside a turn of the reader's line (`ActReader.actUnit`). */
  private async askNow(run: (args: readonly string[]) => Promise<unknown>, node: AdNode, property: string, left: () => number): Promise<unknown> {
    if (left() < MIN_STEP_MS) throw new Guarded("timed_out");
    try {
      return ((await run(timed(["get", "--property", property], [node.ref_id!], left()))) as { value?: unknown } | null)?.value;
    } catch (error) {
      if (isPermission(error)) throw error;
      throw new Guarded("unread");
    }
  }

  /** How an element is named in an answer: its own name, but a password box or a part of one by what it is alone (`fallback`). */
  private labelOf(_at: ReadSession, node: AdNode, fallback: string): string {
    return elementLabel(node, fallback);
  }

  /**
   * Writes `text` into a box that does not tell what it holds
   * (`BoxRead.adds`), by what the box itself counts (`append.ts`): only when
   * it is empty (`empty`), after its last character (`end`), or over all of
   * it (`all`), never with a key. A box that holds characters and was to be
   * written only empty is refused with their count, for the operator to say
   * which. One way, tried once, through the same check as any write and its
   * lock; only the box's own count, grown by exactly the words, says it took;
   * one that may have run is never tried again; with no way, the operator
   * writes there.
   */
  private async writeSilent(kind: "fill" | "type", session: ReadSession, node: AdNode, held: BoxRead, text: string, way: AppendWay, request: ActRequest): Promise<ActResult> {
    if (text === "" && way !== "all") return refused("read_failed", "The box does not tell what it holds, so Hide empties nothing there unless told to replace what it holds", "Run the same fill with `--replace` if the operator asked for the box to be emptied");
    const appender = this.deps.appender;
    const attempts: ActStepAttempt[] = [];
    if (!appender || !node.bounds) return this.physicalWrite(kind, "The box does not tell what it holds, and no background way writes into it here; the operator writes there", attempts, session, node, text);
    const { window } = session;
    let added: Appended | null = null;
    const run = this.written(session, node, held, async (_run, ms) => {
      added = await appender.append(window, node.bounds!, text, way, ms);
      if (added.outcome === "not_run" || added.outcome === "filled") throw new StepFailure({ outcome: "unsupported", detail: added.outcome === "filled" ? "filled" : added.why });
      if (added.outcome === "unknown") throw new StepFailure({ outcome: "failed", detail: added.why });
    });
    // Judged by the box's own count, which one read after it does not change: it is read once, for what the answer shows.
    const tried = await this.attempt(run, window, request.conversationId, async () => (added && addedWhole(added, way) ? SILENT_WRITTEN[way] : null), () => [0]);
    const done = added as Appended | null;
    if (done?.outcome === "filled") return replacesText({ count: done.count });
    const step = SILENT_STEP[way];
    attempts.push(attemptOf(step, tried, "written, and the box's count does not show the words whole"));
    if (tried.observed) return this.ok(step, true, tried.observed, attempts, tried.after);
    if (tried.error?.outcome === "unsupported") return this.physicalWrite(kind, "The box does not tell what it holds, and writing into it did not run; the operator writes there", attempts, tried.after, node, text);
    return addUnknown();
  }

  /**
   * A write into a password box, which shows nothing of what it holds: each
   * way runs only while the one before it did not run at all (the app
   * refused it); one that ran ends the act, written but not read back, and
   * one whose run is not known ends it `unconfirmed`, never tried twice. With
   * no way left, the operator types it.
   */
  private async secretWrite(session: ReadSession, node: AdNode, request: ActRequest, ways: { step: string; fits: () => boolean; run: (at: ReadSession, box: { node: AdNode; held: BoxRead }) => (ms: number) => Promise<unknown> }[], kind: "fill" | "type"): Promise<ActResult> {
    const attempts: ActStepAttempt[] = [];
    let at = session;
    for (const way of ways) {
      if (!way.fits()) continue;
      // A way before it that the app refused wrote nothing: the same box, found again, goes on as a password box.
      const found = this.boxAt(at, node);
      if ("refusal" in found) return found.refusal;
      const box = { node: found.node, held: { text: "", read: true, exact: true, secret: true } as BoxRead };
      const tried = await this.attempt(way.run(at, box), at.window, request.conversationId, () => null, () => [0]);
      attempts.push(tried.error ? { step: way.step, outcome: tried.error.outcome, detail: tried.error.detail } : { step: way.step, outcome: "verified", detail: "a password box shows nothing of what it holds" });
      if (!tried.error) return this.ok(way.step, true, SECRET_WRITTEN, attempts, tried.after);
      if (tried.error.outcome === "failed") return refused("unconfirmed", "A write into a password box ran, and whether it took is not known: a password box shows nothing of what it holds", "Ask the operator to check the box; never write into it again by yourself");
      at = tried.after;
    }
    const spot = this.locate(at, node);
    if ("refusal" in spot) return spot.refusal;
    // The words meant for a password box stay out of the answer, as what it holds does.
    return this.needsPhysical("No background way could write into the password box; the operator types it", attempts, { kind, ...this.window(at), ...spot.at, label: this.labelOf(at, node, "input field") }, at);
  }

  /** What no background way could write, handed to the keyboard: the operator's own this round. */
  private physicalWrite(kind: "fill" | "type", message: string, attempts: ActStepAttempt[], after: ReadSession, node: AdNode, text: string): ActResult {
    const at = this.locate(after, node);
    if ("refusal" in at) return at.refusal;
    return this.needsPhysical(message, attempts, { kind, ...this.window(after), ...at.at, label: this.labelOf(after, node, "input field"), text }, after);
  }

  // --- press -------------------------------------------------------------------

  private async runPress(key: string, ref: string | undefined, said: boolean, request: ActRequest): Promise<ActResult> {
    // A key goes to what has the focus now, whatever ref names: the window is read now, and the focused element is the key's receiver.
    const named = ref ? await this.requireLatestRef(ref, request) : null;
    if (named && "refusal" in named) return named.refusal;
    const base = named ? { session: await this.readNow(named.window, request.conversationId) } : await this.baseline(request);
    if ("refusal" in base) return base.refusal;
    const session: ReadSession = base.session;
    const node: AdNode | undefined = session.view.focus ? session.nodesByRef.get(session.view.focus.ref) : undefined;
    this.about = node ?? null;
    if (named && !node && !isWhole(session.snapshot)) return this.readInPart();
    if (named && (!node || findSameNode(session.snapshot.tree, named.node) !== node)) {
      return refused("not_focused", "The key would go to the element that has the focus, not to the one named", "Click the element first, or press the key with no ref");
    }
    // With no focus read, the key's receiver is unknown: it is never pressed blind (principle 4).
    if (!node) return refused("not_focused", "No element with the focus could be read, so where the key would go is unknown", "Click the element the key is for first, or leave the key to the operator");
    const final = await this.final(session, { kind: "press", key }, node, said);
    if (final) return this.needsConfirm(session, final, said);
    // A Return that is not hard to undo (a search, a link with the focus) runs something and writes nothing.
    const runs = isSendKey(key);
    // A key that types into the box with the focus, or takes from it, is a write: it goes through the same check as `fill` and `type` first, and locks that box.
    const into = !runs && writesKey(key) ? (pathTo(session.snapshot.tree, node) ?? [node]).reverse().find((part) => isWritable(part)) : undefined;
    let box: { node: AdNode; held: BoxRead } | null = null;
    if (into) {
      const fresh = await this.boxNow(session, into);
      if ("refusal" in fresh) return fresh.refusal;
      if (fresh.held.adds) return keyIntoUnread();
      box = fresh;
    }
    // A key that may write goes to what has the focus as one checked turn too: refused once the focus moved, or went into a password box.
    const pressKey: Write = (run) => run(["press", "--window-id", session.window.id, "--", key]);
    const step = box
      ? this.checked(session, box.node, { asks: box.held.asks === true, lock: true, receiver: node }, pressKey)
      : writesKey(key)
        ? this.checked(session, node, { asks: false, lock: false, receiver: node }, pressKey)
        : (ms: number) => this.deps.reader!.actPress(key, session.homeDir, { windowId: session.window.id }, ms);
    const before = { tree: session.snapshot.tree, view: session.view };
    // A key into a box is judged as a write is: by what the box holds in a whole read after it.
    const words = box ? normalizeFieldValue(box.held.text) : null;
    const pressed = await this.attempt(
      step,
      session.window,
      request.conversationId,
      box
        ? async (after) => {
            const now = await this.wordsNow(after, box.node);
            return now !== null && now !== words ? "the box's text changed" : null;
          }
        : (after) => detectUiChange(before, { tree: after.snapshot.tree, view: after.view }, node),
    );
    const attempts = [attemptOf("press", pressed, "reported success but nothing the key reaches changed")];
    if (pressed.observed) return this.ok("press", true, pressed.observed, attempts, pressed.after);
    if (this.effectUnseen(pressed)) return this.readInPart();
    // A key into a password box is never read back: one that went is done, and is not pressed again.
    if (box?.held.secret && !pressed.error) return this.ok("press", true, SECRET_WRITTEN, attempts, pressed.after);
    // A key that went into a box with nothing known of what it did may have written: never handed to the keyboard to be typed again.
    if (runs && (!pressed.error || pressed.error.outcome === "failed")) {
      return refused("unconfirmed", "Return went, and nothing beside the box changed yet; what it looked up may show elsewhere in the window", "Run `hide app read` and check what changed; do not press it again before that");
    }
    if (box && (!pressed.error || pressed.error.outcome === "failed")) {
      return refused("unconfirmed", "The key went into the box, and what the box holds now is not known to have changed", "Run `hide app read` and check the box before pressing again");
    }
    const at = this.locate(pressed.after, node);
    const went = !pressed.error || pressed.error.outcome === "failed";
    return this.needsPhysical(
      went
        ? "The key went and nothing it reaches changed, so it may have run: ask the operator to look, and to press it only if it did not; never press it again yourself"
        : "Background key press did not take effect; physical keyboard input is needed",
      attempts,
      { ...(went ? { mayHaveRun: true as const } : {}), kind: "press", ...this.window(pressed.after), ...("refusal" in at ? {} : at.at), label: this.labelOf(pressed.after, node, box?.held.secret ? "input field" : key), ...(box?.held.secret ? {} : { key }) },
      pressed.after,
    );
  }
}

/**
 * The host call `hide app` reaches (`ACT_PATH`), registered on every system:
 * with no act host (no reader in this package, or a system without the
 * feature) it refuses `unsupported_os`.
 */
export function actHostCall(act: () => ActHost | null): HostCall {
  return {
    maxBodyBytes: ACT_MAX_BODY_BYTES,
    timeoutMs: ACT_SOCKET_MS,
    run: (body) => act()?.handle(body) ?? Promise.resolve(refused("unsupported_os", "App actions are supported on macOS and Windows only", "See docs/INSTALL.md for system support")),
  };
}
