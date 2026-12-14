// One screen step the operator allowed (mission-156 takeover, T2): Hide uses
// the real mouse and keyboard for the exact `PhysicalAction` an act call came
// back with, through `agent-desktop --headed` (`headed.ts`).
//
// Before anything moves it records the window in front and the pointer, and
// it puts both back on every way out, a stop and a failure included. It acts
// only on the target it was asked about: the same window with the same title
// (the same conversation), the element found again by its label at or near
// the asked point and alone there, and for typing the field near that point
// holding the keyboard and still holding what it held when the step was
// asked, then exactly what was typed so far, checked before every part.
// Anything it cannot tell apart stops the step with nothing more done. The
// operator's own mouse or keys do not stop it (operator decision B): before
// each part it reads the windows again, brings the target back if something
// else came forward, finds the target again and goes on. What it reports is
// what it read back: the characters a field gained, never a click's effect it
// could not see. Nothing that could repeat an effect is retried: a click, a
// wheel and a key go once, and it never sends (`stepRefusal`).

import type { AdNode, AdRect, AdSnapshot, AdWindow } from "../agentDesktop";
import { addressOf } from "../bundle";
import { hasLineBreak, valueMark, type PhysicalAction, type PhysicalPoint } from "../act/contract";
import { elementLabel, readFieldText } from "../act/ladders";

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
  /** Characters of the step's text the field shows as typed, as read back, for `fill` and `type`. */
  typed: number;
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
export const STEP_CHECKS = ["title", "address", "field_none", "field_label", "field_far", "field_value", "field_progress", "key_target"] as const;
export type StepCheck = (typeof STEP_CHECKS)[number];

/** The step's own failure codes; anything else in `code` is agent-desktop's error code (`AgentDesktopError.code`) or `unknown`. */
export const STEP_CODES = ["line_break", "send", "value_unreadable", "window_gone", "target_changed", "target_moved", "target_ambiguous", "not_front", "mini_unavailable", "stopped"] as const;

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

/** A step the real mouse and keyboard may run: never a send (`stepRefusal`). */
export type ScreenAction = Exclude<PhysicalAction, { kind: "submit" }>;

/**
 * Why a step is never run with the real mouse and keyboard, or null: text with a line break, which the keyboard would
 * type as Return and could send (review S1), and a send, which the operator makes themselves (review S2, S3). One rule
 * for the host, before anything is asked, and for the step.
 */
export function stepRefusal(action: PhysicalAction): "line_break" | "send" | "value_unreadable" | null {
  if (action.kind === "submit") return "send";
  if (action.kind !== "fill" && action.kind !== "type") return null;
  if (hasLineBreak(action.text)) return "line_break";
  // A field whose value could not be read cannot be told apart from another's, nor its typing read back (review S2).
  return action.valueMark === undefined ? "value_unreadable" : null;
}

class Halt extends Error {
  constructor(
    readonly code: (typeof STEP_CODES)[number],
    readonly check?: StepCheck,
  ) {
    super(code);
  }
}

const describe = (action: PhysicalAction): string => (action.label ? `"${action.label.slice(0, 60)}"` : action.kind);

const inside = (rect: AdRect, point: { x: number; y: number }) => point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;
const centerOf = (rect: AdRect) => ({ x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 });
const near = (rect: AdRect, point: { x: number; y: number }) => {
  const center = centerOf(rect);
  return inside(rect, point) || Math.hypot(center.x - point.x, center.y - point.y) <= TARGET_DRIFT;
};
const chars = (text: string) => [...text].length;

/**
 * The step's target read again (review O2, S2): the one element named `label` at or near `point`, within
 * `TARGET_DRIFT`, with its center to act at. Null when the window no longer shows it there; `ambiguous` when two such
 * elements stand there, which the step cannot tell apart.
 */
export function findTarget(tree: AdNode, label: string, point: PhysicalPoint): PhysicalPoint | "ambiguous" | null {
  const found = targetOf(tree, label, point);
  return found === "ambiguous" || found === null ? found : found.point;
}

function targetOf(tree: AdNode, label: string, point: PhysicalPoint): { point: PhysicalPoint; rect: AdRect; node: AdNode } | "ambiguous" | null {
  const found: { point: PhysicalPoint; rect: AdRect; node: AdNode }[] = [];
  const visit = (node: AdNode) => {
    if (node.bounds && elementLabel(node, "") === label && near(node.bounds, point)) found.push({ point: { ...point, ...centerOf(node.bounds) }, rect: node.bounds, node });
    for (const child of node.children ?? []) visit(child);
  };
  visit(tree);
  if (found.length > 1) return "ambiguous";
  return found[0] ?? null;
}

/**
 * Whether two places are one element seen as two nodes (the field and its inner edit): either's center inside the
 * other, and neither more than twice the other's size, so the page or a pane around the field never counts as it.
 */
const sameSpot = (a: AdRect, b: AdRect) =>
  (inside(a, centerOf(b)) || inside(b, centerOf(a))) && a.width <= b.width * 2 && b.width <= a.width * 2 && a.height <= b.height * 2 && b.height <= a.height * 2;

/**
 * A field's text as the act reads it (`readFieldText`: its value, or a rich editor's text in its children), or none
 * when it shows neither, which agent-desktop does for an empty field and for one it cannot read alike (review S2, S3).
 */
function fieldTextOf(node: AdNode): string | undefined {
  const text = readFieldText(node);
  if (text !== "") return text;
  return typeof node.value === "string" ? "" : undefined;
}

/** Whether `node` takes typing: a text field, an editor or a combo box, as opposed to a page, a document or a group around one. */
const editable = (node: AdNode) => /text(field|area)|edit|combo|search|entry/i.test(node.role) && !/statictext/i.test(node.role);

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

/** How many characters `held` and `text` share from their start. */
function shared(text: string, held: string): number {
  const want = [...text];
  const has = [...held];
  let same = 0;
  while (same < want.length && same < has.length && want[same] === has[same]) same += 1;
  return same;
}

/**
 * Characters of the step's text a field shows as typed (review S3): for a `fill`, the text's start it holds; for a
 * `type`, the text's start it holds past `before`, which it must still begin with. Other characters never count.
 */
export function landed(action: PhysicalAction, before: string, after: string | null): number {
  if (after === null || !("text" in action)) return 0;
  if (action.kind === "type") return after.startsWith(before) ? shared(action.text, after.slice(before.length)) : 0;
  return shared(action.text, after);
}

/** Runs `action` with the real mouse and keyboard and puts the front window and the pointer back. */
export async function runScreenStep(action: PhysicalAction, tool: HeadedTool, options: StepOptions): Promise<StepOutcome> {
  const { stop } = options;
  const refusal = stepRefusal(action);
  if (refusal) return { outcome: "failed", did: `failed (${refusal}): nothing was done`, typed: 0, restored: true, refocused: 0, code: refusal };
  const cursor = options.cursor();
  const before = await tool.windows();
  const front = before.find((window) => window.is_focused) ?? null;
  let typed = 0;
  let refocused = 0;
  /** A command that moves something is in flight: a stop then cannot say it did not happen (review S3). */
  let acting = false;
  let pressed = false;
  const total = "text" in action ? chars(action.text) : 0;
  // A whole-window scroll needs only its window, at its center where it stands now; every other step needs its
  // element found again (review S9).
  const whole = action.kind === "scroll" && action.whole === true;
  let point: PhysicalPoint | undefined = "point" in action ? action.point : undefined;
  let bounds: AdRect | undefined;

  const check = () => {
    if (stop.stopped) throw new Halt("stopped");
  };
  const act = async (move: () => Promise<void>) => {
    check();
    acting = true;
    await move();
    acting = false;
    pressed = true;
  };
  /** Reads the windows again: the target must still be there with the title it was asked under; brings it forward when another is in front. */
  const ensureFront = async () => {
    for (let tries = 0; ; tries += 1) {
      check();
      const target = (await tool.windows()).find((window) => window.id === action.windowId);
      if (!target) throw new Halt("window_gone");
      if (action.windowTitle && target.title !== action.windowTitle) throw new Halt("target_changed", "title");
      bounds = target.bounds ?? bounds;
      if (target.is_focused) return;
      if (tries >= REFOCUS_LIMIT) throw new Halt("not_front");
      if (tries > 0 || pressed) refocused += 1;
      await tool.focusWindow(action.windowId);
    }
  };
  /** The target window read again: a browser's must still show the page the step was asked on (review S2). */
  const read = async (): Promise<AdNode> => {
    const tree = (await tool.snapshot(action.windowId)).tree;
    if (action.address !== undefined && addressOf(tree) !== action.address) throw new Halt("target_changed", "address");
    return tree;
  };
  /** Finds the step's element again and moves the point to its center, then moves the mini off it. */
  const aim = async () => {
    check();
    if (whole) {
      if (!bounds) throw new Halt("window_gone");
      // The window must still show the page it was asked on (S9).
      await read();
      point = { ...point!, ...centerOf(bounds) };
    } else if (point) {
      const found = targetOf(await read(), action.label, point);
      if (found === "ambiguous") throw new Halt("target_ambiguous");
      if (!found) throw new Halt("target_moved");
      point = found.point;
    }
    if (point) await options.avoid?.(point);
    check();
  };
  /**
   * The target field found again by its label at the point, while the keyboard is in it: the focused node is that
   * field, the same spot under another name (an edit inside it), or a node around it (Windows' agent-desktop marks the
   * page focused, not the edit in it, verify round 4: there the read-back of every part is what holds the typing to
   * the field). Its ref and its value as read, none when the read leaves it out, as agent-desktop does for an empty
   * field. Null, with `missed` set, when the keyboard is elsewhere or the field is gone.
   */
  let missed: StepCheck = "field_none";
  const targetField = async (): Promise<{ ref: string; value: string | undefined } | null> => {
    const tree = await read();
    const found = point ? targetOf(tree, action.label, point) : null;
    if (found === "ambiguous") throw new Halt("target_ambiguous");
    if (!found?.node.ref_id) return ((missed = "field_far"), null);
    const focused = focusedNode(tree);
    if (!focused?.bounds) return ((missed = "field_none"), null);
    // The keyboard is in the field when the read marks the field itself, its spot under no other field's name (an
    // edit inside it), or, where the system marks only the page or a document focused (Windows), a node around it
    // that takes no typing; never another field, however close (verify round 4: two fields stand one under the other).
    const field = editable(focused);
    const holds =
      focused === found.node ||
      // An unnamed edit at the spot is the field's own inside; a named one is another field.
      (sameSpot(focused.bounds, found.rect) && !(field && !!focused.name?.trim() && elementLabel(focused, "") !== action.label)) ||
      (!field && inside(focused.bounds, centerOf(found.rect)));
    if (!holds) return ((missed = "field_label"), null);
    return { ref: found.node.ref_id, value: fieldTextOf(found.node) };
  };
  /** Clicks the target found again, so the keyboard is in it, and reads it back. */
  const clickTarget = async () => {
    await aim();
    await act(() => tool.click(point!));
    return targetField();
  };
  /**
   * The target field, clicked again when the keyboard left it, holding exactly `expected` (S2): else nothing is typed.
   * A field that reads no value holds the empty text; once something was typed, one that still reads none cannot be
   * read back at all, and the step stops there (review S2: an unread value is never taken for a typed one).
   */
  const fieldHolding = async (expected: string) => {
    const field = (await targetField()) ?? (await clickTarget());
    if (field && field.value === undefined && expected !== "") throw new Halt("value_unreadable");
    if (!field) throw new Halt("target_changed", missed);
    if ((field.value ?? "") !== expected) throw new Halt("target_changed", "field_progress");
    return { ref: field.ref, value: field.value ?? "" };
  };

  /** The target field, clicked first so the keyboard is in it, holding what it held when the step was asked (its `valueMark`). */
  const fieldHoldingMark = async (mark: string | undefined) => {
    const field = await clickTarget();
    if (!field) throw new Halt("target_changed", missed);
    if (valueMark(field.value ?? "") !== mark) throw new Halt("target_changed", "field_value");
    return { ref: field.ref, value: field.value ?? "" };
  };

  let result: Omit<StepOutcome, "restored" | "refocused">;
  let startValue: string | null = null;
  try {
    await ensureFront();
    switch (action.kind) {
      case "click":
        await aim();
        await act(() => tool.click(point!));
        result = { outcome: "unconfirmed", did: `clicked ${describe(action)} once; Hide could not see its effect, so read the window`, typed: 0 };
        break;
      case "scroll": {
        await aim();
        const lines = action.amount;
        const dy = action.direction === "up" ? lines : action.direction === "down" ? -lines : 0;
        const dx = action.direction === "right" ? lines : action.direction === "left" ? -lines : 0;
        await act(() => tool.wheel(point!, dx, dy));
        result = { outcome: "unconfirmed", did: `scrolled ${action.direction} ${lines}${whole ? "" : ` at ${describe(action)}`}; read the window for where it stands`, typed: 0 };
        break;
      }
      case "press": {
        // The key goes to the element holding the keyboard, which must be the one it was asked for (S2).
        const tree = await read();
        const focused = focusedNode(tree);
        // The element its label names, or the same spot under another name (Windows, as for typing).
        const named = (node: AdNode) => {
          if (elementLabel(node, "") === action.label) return true;
          const target = action.point ? targetOf(tree, action.label, action.point) : null;
          return !!node.bounds && target !== null && target !== "ambiguous" && sameSpot(node.bounds, target.rect);
        };
        if (action.label && (!focused || !named(focused))) throw new Halt("target_changed", "key_target");
        await act(() => tool.press(action.key, action.windowId));
        result = { outcome: "unconfirmed", did: `pressed ${action.key} once; read the window for its effect`, typed: 0 };
        break;
      }
      case "fill":
      case "type": {
        // The field must still hold what it held when the step was asked: a draft changed while the operator was
        // asked, or another conversation's field, takes nothing (S2).
        await aim();
        const field = await fieldHoldingMark(action.valueMark);
        startValue = field.value;
        if (action.kind === "fill") {
          await act(() => tool.press(options.selectAll, action.windowId));
          if (action.text === "") await act(() => tool.press(options.erase, action.windowId));
        }
        const parts = chunks(action.text);
        let so = "";
        for (const [at, part] of parts.entries()) {
          await ensureFront();
          // Before each part the field holds what was there and exactly what was typed so far (a fill's first part
          // replaces the selection); else it is another field, or the operator typed into it, and nothing more goes.
          const expected = action.kind === "type" ? startValue + so : at === 0 ? startValue : so;
          const now = await fieldHolding(expected);
          await act(() => tool.type(now.ref, part));
          so += part;
        }
        // What the field reads back is what counts: text that shows nothing, an emptied field among it, is not confirmed (S3).
        const after = (await targetField())?.value ?? null;
        typed = landed(action, startValue, after);
        const whole = after !== null && (action.kind === "fill" ? after === action.text : after === startValue + action.text);
        result = whole
          ? { outcome: "done", did: `typed ${typed} of ${total} characters into ${describe(action)}, read back`, typed }
          : { outcome: "unconfirmed", did: `typed into ${describe(action)}, but read back ${typed} of ${total} characters`, typed };
        break;
      }
      case "submit":
        throw new Halt("send");
    }
  } catch (error) {
    // What the field holds now, read back, is what a stop or a failure reports (S3).
    if (startValue !== null) {
      const now = await targetField().catch(() => null);
      typed = landed(action, startValue, now?.value ?? null);
    }
    const what =
      startValue !== null
        ? `${typed} of ${total} characters read back in the field`
        : acting
          ? `${describe(action)} may have been pressed: it was cut off while it ran, so read the window`
          : pressed
            ? `${describe(action)} was pressed once`
            : "nothing was done";
    const code = error instanceof Halt ? error.code : failureCode(error);
    result =
      code === "stopped" || stop.stopped
        ? { outcome: "stopped", did: `stopped by the operator: ${what}`, typed }
        : { outcome: "failed", did: `failed (${code}): ${what}`, typed, code, ...(error instanceof Halt && error.check ? { check: error.check } : {}) };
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
