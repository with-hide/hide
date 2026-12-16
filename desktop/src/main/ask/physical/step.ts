// One screen step the operator allowed: Hide uses
// the real mouse for the exact `PhysicalAction` an act call came back with, a
// click or a wheel scroll, through `agent-desktop --headed` (`headed.ts`).
// Real keyboard input is not done in this round (operator decision): a step
// that types or presses a key stays with the operator (`screenStep`).
//
// Before anything moves it records the window in front and the pointer, and
// it puts both back on every way out, a stop and a failure included. The
// operator allowed one exact action on one exact screen, so it acts only on
// that screen: the mini moves off the point, the target window comes to the
// front, and the window is read again and its fingerprint taken the way the
// act host took it when it asked (`sceneOf`). Any difference (the window's
// process, title, page or frame, what the step is for, anything around it,
// anything that stands at the point) ends the step with nothing done, and
// the agent asks again; nothing is ever looked for elsewhere. Right before
// the mouse acts the windows are read once more: the target must still be in
// front with no window over the point. The operator's own mouse does not
// stop it (operator decision B): the target is brought back and read again
// from the start. It never claims an effect it could not see, and a click or
// a wheel goes once.

import { isDeepStrictEqual } from "node:util";
import type { AdNode, AdSnapshot, AdWindow } from "../agentDesktop";
import { pageAddress } from "../act/box";
import type { PhysicalAction, PhysicalPoint, PlaceHeld } from "../act/contract";
import type { AskBox } from "../act/reach";
import { changedPart, lineTo, SCENE_PARTS, sceneOf } from "../act/scene";
import { holds } from "../rect";

/** What a screen step drives: agent-desktop's headed commands, in its own unit (points on macOS, pixels on Windows). */
export type HeadedTool = {
  /** Every window, front to back. */
  windows(): Promise<AdWindow[]>;
  snapshot(windowId: string): Promise<AdSnapshot>;
  focusWindow(windowId: string): Promise<void>;
  click(point: PhysicalPoint): Promise<void>;
  wheel(point: PhysicalPoint, dx: number, dy: number): Promise<void>;
  moveCursor(point: PhysicalPoint): Promise<void>;
  /** What one box of the latest snapshot says it holds when asked itself; null when it says nothing. */
  value(ref: string): Promise<string | null>;
};

/** A step the real mouse runs: a click or a wheel scroll. */
export type ScreenAction = Extract<PhysicalAction, { kind: "click" | "scroll" }>;

export type StepOutcome = {
  /** `unconfirmed`: the click or the wheel went, but Hide cannot see its effect; the agent reads the window. */
  outcome: "unconfirmed" | "stopped" | "failed";
  /** What was done, in English for the agent. */
  did: string;
  /** Whether the window in front and the pointer read back as they were. */
  restored: boolean;
  /** Times the target was brought back because something else came forward. */
  refocused: number;
  /** Why a failed step failed, as a code for the log: one of `STEP_CODES` or agent-desktop's error code. */
  code?: string;
  /** Which check before acting stopped it, for the log: one of `STEP_CHECKS`, never what it read. */
  check?: StepCheck;
};

/** The checks a step makes before it acts; a halt names the one that did not hold, so a system where one never holds shows which. */
export const STEP_CHECKS = ["title", "address", "process", "frame", "shown", "covered", "point", "picture", ...SCENE_PARTS] as const;
export type StepCheck = (typeof STEP_CHECKS)[number];

/** The step's own failure codes; anything else in `code` is agent-desktop's error code (`AgentDesktopError.code`) or `unknown`. */
export const STEP_CODES = ["window_gone", "target_changed", "target_moved", "target_ambiguous", "not_front", "mini_unavailable", "send_by_user", "stopped"] as const;

/** Times the target is brought to the front again within one step before it fails. */
export const REFOCUS_LIMIT = 4;

/**
 * A stop the operator pressed: checked before the step acts; the command in flight is ended by the tool's owner.
 * The step sets `restoring` while it puts the window and the pointer back, which a stop then leaves to finish.
 */
export type StopSignal = { readonly stopped: boolean; restoring: boolean };

export type StepOptions = {
  cursor: () => PhysicalPoint;
  stop: StopSignal;
  /** Whether a click on `target` of `window` at `point` is hard to undo, by the act host's own judge (`ActHost.hardToUndo`): the real mouse never makes such a step. */
  hardToUndo: (window: AdWindow, snapshot: AdSnapshot, target: AdNode, point: PhysicalPoint, ask: AskBox) => Promise<boolean>;
  /** Whether the part of the screen a click named in a picture is held to still shows what the picture did (`ActHost.pictured`): the real mouse never clicks a place that changed since. */
  pictured: (held: PlaceHeld) => Promise<boolean>;
  /** Moves the mini off `point` before anything else. */
  avoid?: (point: PhysicalPoint) => Promise<void>;
};

/**
 * The step a `needs_physical` result asks for when the real mouse may run it, or null when the operator does it
 * themselves: typing and a key are not done with the real keyboard in this round (operator decision), and a step that is hard to undo never with the real mouse.
 */
export function screenStep(action: PhysicalAction): ScreenAction | null {
  return action.kind === "click" || action.kind === "scroll" ? action : null;
}

class Halt extends Error {
  constructor(
    readonly code: (typeof STEP_CODES)[number],
    readonly check?: StepCheck,
  ) {
    super(code);
  }
}

const describe = (action: ScreenAction): string => (action.label ? `"${action.label.slice(0, 60)}"` : action.kind);

/** What an agent does once the screen is not the one the operator allowed. */
const ASK_AGAIN = "; the screen is not the one the operator was asked about, so read the window again and, if the step is still needed, run it again on a fresh read (a fresh ref, or a new picture for a place), which asks them anew unless they already let Hide use the real mouse in this app in this conversation. If this step ended this way twice in a row, do not ask again: tell the operator the screen keeps changing and ask them to press or scroll it themselves";
const COVERED = "; another window, perhaps Hide's own, stands over the place, so ask the operator to move it or to do this step themselves";
const CHANGED: ReadonlySet<string> = new Set(["target_changed", "target_moved", "target_ambiguous"]);

/** Whether a window in front of `target`, in a list front to back, stands over `point`; one whose place is not known may. */
function coveredBy(windows: readonly AdWindow[], target: AdWindow, point: PhysicalPoint): boolean {
  return windows.slice(0, windows.indexOf(target)).some((window) => window.minimized !== true && window.visible !== false && (!window.bounds || holds(window.bounds, point)));
}

/** Runs `action` with the real mouse and puts the front window and the pointer back. */
export async function runScreenStep(action: ScreenAction, tool: HeadedTool, options: StepOptions): Promise<StepOutcome> {
  const { stop } = options;
  const cursor = options.cursor();
  const front = (await tool.windows()).find((window) => window.is_focused) ?? null;
  let refocused = 0;
  /** The click or the wheel is in flight: a stop then cannot say it did not happen. */
  let acting = false;
  const { point, target: asked } = action;
  const check = () => {
    if (stop.stopped) throw new Halt("stopped");
  };
  /** Whether the target window, still the one asked about, is in front with nothing over the point. */
  const inFront = async (): Promise<{ window: AdWindow; ready: boolean; covered: boolean }> => {
    check();
    const windows = await tool.windows();
    const window = windows.find((one) => one.id === action.windowId);
    if (!window) throw new Halt("window_gone");
    // Its number may be another app's by now: told before anything is brought forward.
    if (window.pid !== asked.pid) throw new Halt("target_moved", "process");
    if (window.title !== action.windowTitle) throw new Halt("target_changed", "title");
    if (!isDeepStrictEqual(window.bounds, asked.frame)) throw new Halt("target_moved", "frame");
    // Said to have the front but not drawn on the screen (another space), it cannot be clicked.
    const front = window.is_focused && window.visible !== false;
    const covered = front && coveredBy(windows, window, point);
    return { window, ready: front && !covered, covered };
  };
  /** Reads the window and holds it against what the operator was asked about, part by part. */
  const unchanged = async (window: AdWindow) => {
    check();
    const snapshot = await tool.snapshot(action.windowId);
    if (pageAddress(snapshot.tree) !== (action.address ?? null)) throw new Halt("target_changed", "address");
    // A click goes by the act's own rule too: never one that is hard to undo, as the window is now (`hardToUndo`); with
    // nothing where it was asked about, the screen is another.
    const target = lineTo(snapshot.tree, asked.at[0] ?? [])?.at(-1);
    const ask: AskBox = (box) => (box.ref_id ? tool.value(box.ref_id).catch(() => null) : Promise.resolve(null));
    if (action.kind === "click" && target && (await options.hardToUndo(window, snapshot, target, point, ask))) throw new Halt("send_by_user");
    const now = sceneOf({ window, snapshot }, action.kind, asked.at, point.unit, action.kind === "click" && action.pointed ? point : undefined);
    if (now === "sends") throw new Halt("send_by_user");
    if (now === "ambiguous") throw new Halt("target_ambiguous");
    if (now === "moved" || now === "covered") throw new Halt("target_moved", now === "covered" ? "covered" : "shown");
    // The point last looked at is the point pressed: what stands over another says nothing of it.
    // A click named in a picture is held to the part of the picture it goes to, in place of all that shows of the page: a clock in the page's corner is no matter, and a read alike says nothing of what is drawn there.
    const changed = changedPart(asked, now.target, asked.held ? ["around"] : []) ?? (isDeepStrictEqual(now.point, point) ? null : "point");
    if (changed) throw new Halt("target_moved", changed);
    if (asked.held && !(await options.pictured(asked.held))) throw new Halt("target_changed", "picture");
  };
  /**
   * Ends once the target window, in front, read as it was asked about and
   * was still in front right after that read: nothing is awaited between its
   * last look at the windows and the mouse.
   */
  const settle = async () => {
    let read = false;
    for (let tries = 0; ; ) {
      const { window, ready, covered } = await inFront();
      if (ready && read) return check();
      if (ready) {
        await unchanged(window);
        read = true;
        continue;
      }
      if (tries >= REFOCUS_LIMIT) throw covered ? new Halt("not_front", "covered") : new Halt("not_front");
      if (tries > 0 || read) refocused += 1;
      tries += 1;
      read = false;
      await tool.focusWindow(action.windowId);
    }
  };

  let result: Omit<StepOutcome, "restored" | "refocused">;
  try {
    // Moving the mini may take the front or give it to another window: it goes first, and the front is settled after it.
    check();
    await options.avoid?.(point);
    await settle();
    if (action.kind === "click") {
      // On Windows a click alone can reach the control without a mousemove to activate hover.
      await tool.moveCursor(point);
      // The move takes time: a window that came over the point meanwhile (a popup, a notice) would take the click, so the front is looked at once more.
      const after = await inFront();
      if (!after.ready) throw after.covered ? new Halt("not_front", "covered") : new Halt("not_front");
      check();
      acting = true;
      await tool.click(point);
      result = { outcome: "unconfirmed", did: `clicked ${describe(action)} once; Hide could not see its effect, so read the window` };
    } else {
      const lines = action.amount;
      const dy = action.direction === "up" ? lines : action.direction === "down" ? -lines : 0;
      const dx = action.direction === "right" ? lines : action.direction === "left" ? -lines : 0;
      acting = true;
      await tool.wheel(point, dx, dy);
      result = { outcome: "unconfirmed", did: `scrolled ${action.direction} ${lines}${action.whole ? "" : ` at ${describe(action)}`}; read the window for where it stands` };
    }
    acting = false;
  } catch (error) {
    const what = acting ? `${describe(action)} may have been ${action.kind === "click" ? "pressed" : "scrolled"}: it was cut off while it ran, so read the window` : "nothing was done";
    const code = error instanceof Halt ? error.code : failureCode(error);
    const next = CHANGED.has(code) ? ASK_AGAIN : code === "not_front" && error instanceof Halt && error.check === "covered" ? COVERED : "";
    result =
      code === "stopped" || stop.stopped
        ? { outcome: "stopped", did: `stopped by the operator: ${what}` }
        : { outcome: "failed", did: `failed (${code}): ${what}${next}`, code, ...(error instanceof Halt && error.check ? { check: error.check } : {}) };
  }
  stop.restoring = true;
  const restored = await restore(tool, front, cursor, options.cursor);
  return { ...result, restored, refocused };
}

/** A failure's code: agent-desktop's (`AgentDesktopError.code`, a fixed set) or `unknown`, never an error's free text. */
function failureCode(error: unknown): string {
  if (error && typeof error === "object" && "code" in error && typeof (error as { code: unknown }).code === "string") return (error as { code: string }).code;
  return error instanceof Error && error.message === "stopped" ? "stopped" : "unknown";
}

/**
 * The window that was in front comes forward again, whatever came up meanwhile, and the pointer goes back; both are
 * read back (S4): restored only when the front window and the pointer read as they were. With no window in front
 * before, or one that went, nothing can be put back.
 */
async function restore(tool: HeadedTool, front: AdWindow | null, cursor: PhysicalPoint, readCursor: () => PhysicalPoint): Promise<boolean> {
  let frontBack = false;
  try {
    const windows = await tool.windows();
    const was = front ? windows.find((window) => window.id === front.id) : undefined;
    if (was) {
      if (!was.is_focused) await tool.focusWindow(was.id);
      frontBack = (await tool.windows()).find((window) => window.id === was.id)?.is_focused === true;
    }
  } catch {
    frontBack = false;
  }
  let pointerBack = false;
  try {
    await tool.moveCursor(cursor);
    const now = readCursor();
    pointerBack = Math.abs(now.x - cursor.x) <= 1 && Math.abs(now.y - cursor.y) <= 1;
  } catch {
    pointerBack = false;
  }
  return frontBack && pointerBack;
}
