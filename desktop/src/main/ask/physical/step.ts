// One screen step the operator allowed (mission-156 takeover, T2): Hide uses
// the real mouse and keyboard for the exact `PhysicalAction` an act call came
// back with, through `agent-desktop --headed` (`headed.ts`).
//
// Before anything moves it records the window in front and the pointer, and
// it puts both back on every way out, a stop and a failure included. It acts
// only on the target it was asked about: the same window with the same title
// (the same conversation), the element found again by its label at or near
// the asked point and alone there, and for typing the field holding the
// keyboard checked before every part. Anything it cannot tell apart stops the
// step with nothing more done. The operator's own mouse or keys do not stop
// it (operator decision B): before each part it reads the windows again,
// brings the target back if something else came forward, finds the target
// again and goes on. What it reports is what it read back: the characters a
// field gained, never a click's effect it could not see. Nothing that could
// repeat an effect is retried: a click, a wheel, a key and a send go once.

import type { AdNode, AdRect, AdSnapshot, AdWindow } from "../agentDesktop";
import type { PhysicalAction, PhysicalPoint } from "../act/contract";
import { elementLabel } from "../act/ladders";

/** What a screen step drives: agent-desktop's headed commands, in its own unit (points on macOS, pixels on Windows). */
export type HeadedTool = {
  windows(): Promise<AdWindow[]>;
  snapshot(windowId: string): Promise<AdSnapshot>;
  focusWindow(windowId: string): Promise<void>;
  click(point: PhysicalPoint): Promise<void>;
  wheel(point: PhysicalPoint, dx: number, dy: number): Promise<void>;
  type(ref: string, text: string): Promise<void>;
  press(key: string, windowId: string): Promise<void>;
  moveCursor(point: PhysicalPoint): Promise<void>;
};

export type StepOutcome = {
  /** `unconfirmed`: the input went, but reading the window again could not show its effect. */
  outcome: "done" | "unconfirmed" | "stopped" | "failed";
  /** What was done, in English for the agent, with counts and never the typed text. */
  did: string;
  /** Characters the field gained, as read back, for `fill` and `type`. */
  typed: number;
  /** Whether the window in front and the pointer read back as they were. */
  restored: boolean;
  /** Times the target was brought back because something else came forward. */
  refocused: number;
  /** Why a failed step failed, as a code for the log: one of `STEP_CODES` or agent-desktop's error code. */
  code?: string;
};

/** The step's own failure codes; anything else in `code` is agent-desktop's error code (`AgentDesktopError.code`) or `unknown`. */
export const STEP_CODES = ["line_break", "window_gone", "target_changed", "target_moved", "target_ambiguous", "not_front", "mini_unavailable", "stopped"] as const;

/** Characters typed by one `type` call, so a stop or a focus change is seen between them. */
export const TYPE_CHUNK = 24;
/** Times the target is brought to the front again within one step before it fails. */
export const REFOCUS_LIMIT = 4;
/** How far, in the tool's unit, a re-read target may stand from where the step was asked before it counts as gone. */
export const TARGET_DRIFT = 48;

/**
 * A stop the operator pressed: checked between the parts of a step; the part in flight is ended by the tool's owner.
 * The step sets `restoring` while it puts the window and the pointer back, which a stop then leaves to finish.
 */
export type StopSignal = { readonly stopped: boolean; restoring: boolean };

export type StepOptions = {
  cursor: () => PhysicalPoint;
  /** The system's select-all chord, which a `fill` presses before it types. */
  selectAll: string;
  /** The key that deletes the selection, for an empty `fill`. */
  erase: string;
  stop: StopSignal;
  /** Moves the mini off `point` before the pointer acts there (review S8). */
  avoid?: (point: PhysicalPoint) => Promise<void>;
};

/** Whether the real keyboard would type Return for this step's text, which sends a chat (review S1); one rule for the host and the step. */
export function typesReturn(action: PhysicalAction): boolean {
  return (action.kind === "fill" || action.kind === "type") && /[\r\n]/.test(action.text);
}

class Halt extends Error {
  constructor(readonly code: (typeof STEP_CODES)[number]) {
    super(code);
  }
}

const describe = (action: PhysicalAction): string => (action.label ? `"${action.label.slice(0, 60)}"` : action.kind);

const inside = (rect: AdRect, point: { x: number; y: number }) => point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;
const centerOf = (rect: AdRect) => ({ x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 });
const chars = (text: string) => [...text].length;

/**
 * The step's target read again (review O2, S2): the one element named `label` at or near `point`, within
 * `TARGET_DRIFT`, with its center to act at. Null when the window no longer shows it there; `ambiguous` when two such
 * elements stand there, which the step cannot tell apart.
 */
export function findTarget(tree: AdNode, label: string, point: PhysicalPoint): PhysicalPoint | "ambiguous" | null {
  const near: PhysicalPoint[] = [];
  const visit = (node: AdNode) => {
    if (node.bounds && elementLabel(node, "") === label) {
      const center = centerOf(node.bounds);
      if (inside(node.bounds, point) || Math.hypot(center.x - point.x, center.y - point.y) <= TARGET_DRIFT) near.push({ ...point, ...center });
    }
    for (const child of node.children ?? []) visit(child);
  };
  visit(tree);
  if (near.length > 1) return "ambiguous";
  return near[0] ?? null;
}

/** The element holding the keyboard in `tree`. */
function focusedNode(tree: AdNode): AdNode | null {
  let found: AdNode | null = null;
  const visit = (node: AdNode): boolean => {
    if (node.ref_id && (node.states ?? []).includes("focused")) {
      found = node;
      return true;
    }
    return (node.children ?? []).some(visit);
  };
  visit(tree);
  return found;
}

/** Splits `text` into `TYPE_CHUNK`-character parts, never inside a surrogate pair. */
export function chunks(text: string): string[] {
  const all = [...text];
  const parts: string[] = [];
  for (let at = 0; at < all.length; at += TYPE_CHUNK) parts.push(all.slice(at, at + TYPE_CHUNK).join(""));
  return parts;
}

/** Characters of the step's text a field shows as landed: for a `fill`, the text's start it holds; for a `type`, what it gained past `before`. */
export function landed(action: PhysicalAction, before: string, after: string | null): number {
  if (after === null || !("text" in action)) return 0;
  if (action.kind === "type") return after.startsWith(before) ? Math.max(0, chars(after) - chars(before)) : 0;
  const text = [...action.text];
  const held = [...after];
  let same = 0;
  while (same < text.length && same < held.length && text[same] === held[same]) same += 1;
  return same;
}

/** Runs `action` with the real mouse and keyboard and puts the front window and the pointer back. */
export async function runScreenStep(action: PhysicalAction, tool: HeadedTool, options: StepOptions): Promise<StepOutcome> {
  const { stop } = options;
  if (typesReturn(action)) return { outcome: "failed", did: "failed (line_break): nothing was done", typed: 0, restored: true, refocused: 0, code: "line_break" };
  const cursor = options.cursor();
  const before = await tool.windows();
  const front = before.find((window) => window.is_focused) ?? null;
  let typed = 0;
  let refocused = 0;
  let pressed = false;
  const total = "text" in action ? chars(action.text) : 0;
  // A window-wide scroll (no element) needs only its window; every other step needs its element found again (S9).
  const byWindow = action.kind === "scroll" && !action.ref;
  let point: PhysicalPoint | undefined = "point" in action ? action.point : undefined;

  const check = () => {
    if (stop.stopped) throw new Halt("stopped");
  };
  /** Reads the windows again: the target must still be there with the title it was asked under; brings it forward when another is in front. */
  const ensureFront = async () => {
    for (let tries = 0; ; tries += 1) {
      check();
      const target = (await tool.windows()).find((window) => window.id === action.windowId);
      if (!target) throw new Halt("window_gone");
      if (action.windowTitle && target.title !== action.windowTitle) throw new Halt("target_changed");
      if (target.is_focused) return;
      if (tries >= REFOCUS_LIMIT) throw new Halt("not_front");
      if (tries > 0 || pressed) refocused += 1;
      await tool.focusWindow(action.windowId);
    }
  };
  /** Finds the step's element again and moves the point to its center, then moves the mini off it. */
  const aim = async () => {
    if (point && !byWindow) {
      check();
      const found = findTarget((await tool.snapshot(action.windowId)).tree, action.label, point);
      if (found === "ambiguous") throw new Halt("target_ambiguous");
      if (!found) throw new Halt("target_moved");
      point = found;
    }
    if (point) await options.avoid?.(point);
    check();
  };
  /** The field holding the keyboard, when it is the target's; its value as read. */
  const targetField = async (): Promise<{ ref: string; value: string } | null> => {
    const field = focusedNode((await tool.snapshot(action.windowId)).tree);
    if (!field?.ref_id || elementLabel(field, "") !== action.label) return null;
    return { ref: field.ref_id, value: field.value ?? "" };
  };
  /** Clicks the target found again and makes sure the keyboard landed in it. */
  const focusTarget = async () => {
    await aim();
    await tool.click(point!);
    pressed = true;
    const field = await targetField();
    if (!field) throw new Halt("target_changed");
    return field;
  };

  let result: Omit<StepOutcome, "restored" | "refocused">;
  let startValue: string | null = null;
  try {
    await ensureFront();
    switch (action.kind) {
      case "click":
        await aim();
        await tool.click(point!);
        pressed = true;
        result = { outcome: "unconfirmed", did: `clicked ${describe(action)} once; Hide could not see its effect, so read the window`, typed: 0 };
        break;
      case "scroll": {
        await aim();
        const lines = action.amount;
        const dy = action.direction === "up" ? lines : action.direction === "down" ? -lines : 0;
        const dx = action.direction === "right" ? lines : action.direction === "left" ? -lines : 0;
        await tool.wheel(point!, dx, dy);
        pressed = true;
        result = { outcome: "unconfirmed", did: `scrolled ${action.direction} ${lines}${byWindow ? "" : ` at ${describe(action)}`}; read the window for where it stands`, typed: 0 };
        break;
      }
      case "press":
      case "submit": {
        const key = action.kind === "press" ? action.key : action.method === "press" ? (action.key ?? "return") : null;
        if (key === null) {
          await aim();
          await tool.click(point!);
        } else {
          // The key goes to the element holding the keyboard, which must be the one it was asked for (S2).
          const focused = focusedNode((await tool.snapshot(action.windowId)).tree);
          if (action.label && (!focused || elementLabel(focused, "") !== action.label)) throw new Halt("target_changed");
          check();
          await tool.press(key, action.windowId);
        }
        pressed = true;
        result = { outcome: "unconfirmed", did: `${action.kind === "submit" ? "sent with" : "pressed"} ${key ?? describe(action)} once; read the window for its effect, and never send again`, typed: 0 };
        break;
      }
      case "fill":
      case "type": {
        let field = await focusTarget();
        startValue = field.value;
        if (action.kind === "fill") {
          check();
          await tool.press(options.selectAll, action.windowId);
          if (action.text === "") await tool.press(options.erase, action.windowId);
        }
        for (const part of chunks(action.text)) {
          await ensureFront();
          // The keyboard left the field (the operator clicked elsewhere): find the field again and click it before typing on.
          field = (await targetField()) ?? (await focusTarget());
          check();
          await tool.type(field.ref, part);
        }
        const after = (await targetField())?.value ?? null;
        typed = landed(action, startValue, after);
        const whole = after !== null && (action.kind === "fill" ? after === action.text : after === startValue + action.text);
        result = whole
          ? { outcome: "done", did: `typed ${typed} of ${total} characters into ${describe(action)}, read back`, typed }
          : { outcome: "unconfirmed", did: `typed into ${describe(action)}, but read back ${typed} of ${total} characters`, typed };
        break;
      }
    }
  } catch (error) {
    // What the field holds now, read back, is what a stop or a failure reports (S3).
    if (startValue !== null) {
      const now = await targetField().catch(() => null);
      typed = landed(action, startValue, now?.value ?? null);
    }
    const what = startValue !== null ? `${typed} of ${total} characters read back in the field` : pressed ? `${describe(action)} was pressed once` : "nothing was done";
    const code = error instanceof Halt ? error.code : failureCode(error);
    result =
      code === "stopped" || stop.stopped
        ? { outcome: "stopped", did: `stopped by the operator: ${what}`, typed }
        : { outcome: "failed", did: `failed (${code}): ${what}`, typed, code };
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
