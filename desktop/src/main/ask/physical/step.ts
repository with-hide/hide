// One screen step the operator allowed (mission-156 takeover, T2): Hide uses
// the real mouse for the exact `PhysicalAction` an act call came back with, a
// click or a wheel scroll, through `agent-desktop --headed` (`headed.ts`).
// Real keyboard input is not done in this round (operator decision): a step
// that types or presses a key stays with the operator (`screenStep`).
//
// Before anything moves it records the window in front and the pointer, and
// it puts both back on every way out, a stop and a failure included. It acts
// only on the target it was asked about: the same window of the same app
// process with the same whole title and, for a browser, the same page, and
// the element, or the list and its pane, found again as who they were
// (`findTarget`, the act host's own rules), never another of the same name.
// Anything it cannot tell
// apart stops the step with nothing done. The operator's own mouse does not
// stop it (operator decision B): it reads the windows again, brings the
// target back if something else came forward, and finds the target again.
// It never claims an effect it could not see, and a click or a wheel goes
// once.

import type { AdRect, AdSnapshot, AdWindow } from "../agentDesktop";
import { addressOf } from "../bundle";
import { isSendControl, type PhysicalAction, type PhysicalPoint } from "../act/contract";
import { findTarget, shownWhole, type WindowHolds } from "../act/ladders";

/** What a screen step drives: agent-desktop's headed commands, in its own unit (points on macOS, pixels on Windows). */
export type HeadedTool = {
  windows(): Promise<AdWindow[]>;
  snapshot(windowId: string): Promise<AdSnapshot>;
  focusWindow(windowId: string): Promise<void>;
  click(point: PhysicalPoint): Promise<void>;
  wheel(point: PhysicalPoint, dx: number, dy: number): Promise<void>;
  moveCursor(point: PhysicalPoint): Promise<void>;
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
export const STEP_CHECKS = ["title", "address", "process"] as const;
export type StepCheck = (typeof STEP_CHECKS)[number];

/** The step's own failure codes; anything else in `code` is agent-desktop's error code (`AgentDesktopError.code`) or `unknown`. */
export const STEP_CODES = ["window_gone", "target_changed", "target_moved", "target_ambiguous", "not_front", "mini_unavailable", "draft_pending", "send_by_user", "stopped"] as const;

/** Times the target is brought to the front again within one step before it fails. */
export const REFOCUS_LIMIT = 4;
/** How far, in the tool's unit, a re-read target may stand from where the step was asked before it counts as gone. */
export const TARGET_DRIFT = 48;

/**
 * A stop the operator pressed: checked before the step acts; the command in flight is ended by the tool's owner.
 * The step sets `restoring` while it puts the window and the pointer back, which a stop then leaves to finish.
 */
export type StopSignal = { readonly stopped: boolean; restoring: boolean };

export type StepOptions = {
  cursor: () => PhysicalPoint;
  stop: StopSignal;
  /** What a click in `window` could send, by the act host's own judge (`ActHost.windowHolds`): Hide's write this turn, or a draft. */
  holds: (window: AdWindow, snapshot: AdSnapshot) => WindowHolds;
  /** Moves the mini off `point` before the pointer acts there (review S8). */
  avoid?: (point: PhysicalPoint) => Promise<void>;
};

/**
 * The step a `needs_physical` result asks for when the real mouse may run it, or null when the operator does it
 * themselves: typing and a key are not done with the real keyboard in this round (operator decision, review S2, S3:
 * keys go out whatever the draft or the conversation became while the operator was asked). Hide never sends at all.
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

const inside = (rect: AdRect, point: { x: number; y: number }) => point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;
const centerOf = (rect: AdRect) => ({ x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 });
const near = (rect: AdRect, point: { x: number; y: number }) => inside(rect, point) || Math.hypot(centerOf(rect).x - point.x, centerOf(rect).y - point.y) <= TARGET_DRIFT;

/** Runs `action` with the real mouse and puts the front window and the pointer back. */
export async function runScreenStep(action: ScreenAction, tool: HeadedTool, options: StepOptions): Promise<StepOutcome> {
  const { stop } = options;
  const cursor = options.cursor();
  const front = (await tool.windows()).find((window) => window.is_focused) ?? null;
  let refocused = 0;
  /** The click or the wheel is in flight: a stop then cannot say it did not happen (review S3). */
  let acting = false;
  // A whole-window scroll needs only its window, at its center where it stands now; every other step needs its
  // element found again (review S9).
  const whole = action.kind === "scroll" && action.whole === true;
  let point = action.point;
  let bounds: AdRect | undefined;
  /** The target window as the last list of windows had it. */
  let window: AdWindow | undefined;

  const check = () => {
    if (stop.stopped) throw new Halt("stopped");
  };
  /** Reads the windows again: the target must still be there, the same app's, with the title it was asked under; brings it forward when another is in front. */
  const ensureFront = async () => {
    for (let tries = 0; ; tries += 1) {
      check();
      const target = (await tool.windows()).find((window) => window.id === action.windowId);
      if (!target) throw new Halt("window_gone");
      // Its number may be another app's by now: told before anything is brought forward.
      if (target.pid !== action.target.pid) throw new Halt("target_moved", "process");
      if (action.windowTitle && target.title !== action.windowTitle) throw new Halt("target_changed", "title");
      bounds = target.bounds ?? bounds;
      window = target;
      if (target.is_focused) return;
      if (tries >= REFOCUS_LIMIT) throw new Halt("not_front");
      if (tries > 0) refocused += 1;
      await tool.focusWindow(action.windowId);
    }
  };
  /** Finds the step's element again on the page it was asked on and moves the point to its center, then the mini off it. */
  const aim = async () => {
    check();
    const snapshot = await tool.snapshot(action.windowId);
    const tree = snapshot.tree;
    if (action.address !== undefined && addressOf(tree) !== action.address) throw new Halt("target_changed", "address");
    if (whole) {
      if (!bounds) throw new Halt("window_gone");
      point = { ...point, ...centerOf(bounds) };
    } else {
      // What it was asked about and nothing in its place, near where it was asked; the point goes to the middle of what
      // shows of it: of a control, which must show whole, or of the list inside its pane.
      if (!window?.bounds) throw new Halt("window_gone");
      const found = findTarget(tree, window, action.target);
      if (found === "ambiguous") throw new Halt("target_ambiguous");
      const [node] = found === "moved" ? [] : found.nodes;
      if (found === "moved" || !node?.bounds || !near(found.shown, point)) throw new Halt("target_moved");
      if (action.kind === "click" && !shownWhole(node, window.bounds)) throw new Halt("target_moved");
      point = { ...point, ...centerOf(found.shown) };
      // A click goes by the act's own rules, on the window as it is right before it (review S1, round 4): never a
      // control that sends, by its words or its description, and never in a window Hide wrote into in a turn still under
      // way or while a box of it holds a draft, or that cannot be told (`holds`).
      if (action.kind === "click") {
        if (isSendControl(node.name, node.description)) throw new Halt("send_by_user");
        if (options.holds(window, snapshot) !== "empty") throw new Halt("draft_pending");
      }
    }
    await options.avoid?.(point);
    check();
  };

  let result: Omit<StepOutcome, "restored" | "refocused">;
  try {
    await ensureFront();
    await aim();
    acting = true;
    if (action.kind === "click") {
      await tool.click(point);
      result = { outcome: "unconfirmed", did: `clicked ${describe(action)} once; Hide could not see its effect, so read the window` };
    } else {
      const lines = action.amount;
      const dy = action.direction === "up" ? lines : action.direction === "down" ? -lines : 0;
      const dx = action.direction === "right" ? lines : action.direction === "left" ? -lines : 0;
      await tool.wheel(point, dx, dy);
      result = { outcome: "unconfirmed", did: `scrolled ${action.direction} ${lines}${whole ? "" : ` at ${describe(action)}`}; read the window for where it stands` };
    }
    acting = false;
  } catch (error) {
    const what = acting ? `${describe(action)} may have been ${action.kind === "click" ? "pressed" : "scrolled"}: it was cut off while it ran, so read the window` : "nothing was done";
    const code = error instanceof Halt ? error.code : failureCode(error);
    result =
      code === "stopped" || stop.stopped
        ? { outcome: "stopped", did: `stopped by the operator: ${what}` }
        : { outcome: "failed", did: `failed (${code}): ${what}`, code, ...(error instanceof Halt && error.check ? { check: error.check } : {}) };
  }
  stop.restoring = true;
  const restored = await restore(tool, front, cursor, options.cursor);
  return { ...result, restored, refocused };
}

/** A failure's code: agent-desktop's (`AgentDesktopError.code`, a fixed set) or `unknown`, never an error's free text (review M1). */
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
