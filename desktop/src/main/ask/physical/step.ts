// One screen step the operator allowed (mission-156 takeover, T2): Hide uses
// the real mouse and keyboard for the exact `PhysicalAction` an act call came
// back with, through `agent-desktop --headed` (`headed.ts`).
//
// Before anything moves it records the window in front and the pointer, and
// it puts both back on every way out, a stop and a failure included. The
// operator's own mouse or keys do not stop it (operator decision B): before
// each part of the step it reads the windows again, brings the target back
// to the front if something else came forward, follows the target if it
// moved, and goes on. A stop ends the part in flight at once and reports
// what was done. Nothing is retried that could repeat an effect: a click, a
// wheel, a key and a send each go once.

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
  outcome: "done" | "stopped" | "failed";
  /** What was done, in English for the agent, with counts and never the typed text. */
  did: string;
  /** Characters typed, for `fill` and `type`. */
  typed: number;
  /** Whether the window in front and the pointer were put back as they were. */
  restored: boolean;
  /** Times the target was brought back because something else came forward. */
  refocused: number;
  /** Why a failed step failed, as a code for the log (agent-desktop's error code or the step's own). */
  code?: string;
};

/** Characters typed by one `type` call, so a stop or a focus change is seen between them. */
export const TYPE_CHUNK = 24;
/** Times the target is brought to the front again within one step before it fails. */
export const REFOCUS_LIMIT = 4;

/**
 * A stop the operator pressed: checked between the parts of a step; the part in flight is ended by the tool's owner.
 * The step sets `restoring` while it puts the window and the pointer back, which a stop then leaves to finish.
 */
export type StopSignal = { readonly stopped: boolean; restoring: boolean };

/** How far, in the tool's unit, a re-read target may stand from where the step was asked before it counts as gone. */
export const TARGET_DRIFT = 48;

class Stopped extends Error {}

const describe = (action: PhysicalAction): string => (action.label ? `"${action.label.slice(0, 60)}"` : action.kind);

function focusedNode(node: AdNode, point: PhysicalPoint | undefined): AdNode | null {
  const editable = (n: AdNode) => /text|field|edit|combo|search/i.test(n.role) || (n.available_actions ?? []).some((a) => /setvalue|set_value|type/i.test(a));
  let best: AdNode | null = null;
  const visit = (n: AdNode) => {
    if (n.ref_id && editable(n)) {
      if ((n.states ?? []).includes("focused")) {
        best = n;
        return true;
      }
      if (!best && point && n.bounds && inside(n.bounds, point)) best = n;
    }
    for (const child of n.children ?? []) if (visit(child)) return true;
    return false;
  };
  visit(node);
  return best;
}

/**
 * The step's target read again (review O2): the element named `label` at or nearest `point`, within `TARGET_DRIFT`,
 * with its center to act at; null when the window no longer shows it there, so a late answer never presses
 * whatever moved under the old point.
 */
export function findTarget(tree: AdNode, label: string, point: PhysicalPoint): PhysicalPoint | null {
  let best: { at: PhysicalPoint; distance: number } | null = null;
  const visit = (node: AdNode) => {
    if (node.bounds && elementLabel(node, "") === label) {
      const center = { x: node.bounds.x + node.bounds.width / 2, y: node.bounds.y + node.bounds.height / 2 };
      const distance = inside(node.bounds, point) ? 0 : Math.hypot(center.x - point.x, center.y - point.y);
      if (distance <= TARGET_DRIFT && (!best || distance < best.distance)) best = { at: { ...point, ...center }, distance };
    }
    for (const child of node.children ?? []) visit(child);
  };
  visit(tree);
  return (best as { at: PhysicalPoint } | null)?.at ?? null;
}

const inside = (rect: AdRect, point: { x: number; y: number }) => point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;

/** Splits `text` into `TYPE_CHUNK`-character parts, never inside a surrogate pair. */
export function chunks(text: string): string[] {
  const chars = [...text];
  const parts: string[] = [];
  for (let at = 0; at < chars.length; at += TYPE_CHUNK) parts.push(chars.slice(at, at + TYPE_CHUNK).join(""));
  return parts;
}

/**
 * Runs `action` with the real mouse and keyboard and puts the front window and
 * the pointer back. `cursor` reads the pointer in the tool's unit; `selectAll`
 * is the system's select-all chord, which `fill` presses before typing.
 */
export async function runScreenStep(action: PhysicalAction, tool: HeadedTool, options: { cursor: () => PhysicalPoint; selectAll: string; stop: StopSignal }): Promise<StepOutcome> {
  const { stop } = options;
  // Return would send a chat: a line break is never typed with the real keyboard (review S1).
  if ((action.kind === "fill" || action.kind === "type") && /[\r\n]/.test(action.text)) {
    return { outcome: "failed", did: "failed (line_break): nothing was done", typed: 0, restored: true, refocused: 0, code: "line_break" };
  }
  const cursor = options.cursor();
  const before = await tool.windows();
  const front = before.find((window) => window.is_focused) ?? null;
  let bounds = before.find((window) => window.id === action.windowId)?.bounds ?? null;
  let typed = 0;
  let refocused = 0;
  let clicked = false;
  const total = "text" in action ? [...action.text].length : 0;

  const check = () => {
    if (stop.stopped) throw new Stopped();
  };
  /** The point, moved with the window if the window moved since the step began. */
  const at = (point: PhysicalPoint, now: AdRect | null): PhysicalPoint => (bounds && now ? { ...point, x: point.x + (now.x - bounds.x), y: point.y + (now.y - bounds.y) } : point);
  let point: PhysicalPoint | undefined = "point" in action ? action.point : undefined;

  /** Reads the windows again and brings the target forward when another is in front. */
  const ensureFront = async (first: boolean) => {
    for (let tries = 0; ; tries += 1) {
      check();
      const windows = await tool.windows();
      const target = windows.find((window) => window.id === action.windowId);
      if (!target) throw new Error("window_gone");
      if (target.bounds && point) {
        point = at(point, target.bounds);
        bounds = target.bounds;
      }
      if (target.is_focused) return;
      if (tries >= REFOCUS_LIMIT) throw new Error("not_front");
      if (!first || tries > 0) refocused += 1;
      await tool.focusWindow(action.windowId);
    }
  };

  const typeText = async (text: string) => {
    let ref: string | null = null;
    for (const part of chunks(text)) {
      const lost = await ensureFrontLost();
      if (lost && point) {
        check();
        await tool.click(point);
        ref = null;
      }
      check();
      if (!ref) {
        const node = focusedNode((await tool.snapshot(action.windowId)).tree, point);
        if (!node?.ref_id) throw new Error("no_field");
        ref = node.ref_id;
      }
      check();
      await tool.type(ref, part);
      typed += [...part].length;
    }
  };
  /** As `ensureFront`, answering whether the target had lost the front. */
  const ensureFrontLost = async () => {
    const before = refocused;
    await ensureFront(false);
    return refocused > before;
  };

  /** Reads the window again and moves the point to the target where it stands now, or fails `target_moved`. */
  const resolve = async () => {
    if (!point || !action.label) return;
    check();
    const found = findTarget((await tool.snapshot(action.windowId)).tree, action.label, point);
    if (!found) throw new Error("target_moved");
    point = found;
  };

  let result: Omit<StepOutcome, "restored" | "refocused">;
  try {
    await ensureFront(true);
    if (action.kind !== "press" && !(action.kind === "submit" && action.method === "press")) await resolve();
    check();
    switch (action.kind) {
      case "click":
        await tool.click(point!);
        clicked = true;
        result = { outcome: "done", did: `clicked ${describe(action)}`, typed: 0 };
        break;
      case "scroll": {
        const lines = action.amount;
        const dy = action.direction === "up" ? lines : action.direction === "down" ? -lines : 0;
        const dx = action.direction === "right" ? lines : action.direction === "left" ? -lines : 0;
        await tool.wheel(point!, dx, dy);
        result = { outcome: "done", did: `scrolled ${action.direction} ${lines} at ${describe(action)}`, typed: 0 };
        break;
      }
      case "press":
        // The key goes to the window in front; a click to focus could press what is under the point.
        await tool.press(action.key, action.windowId);
        result = { outcome: "done", did: `pressed ${action.key}`, typed: 0 };
        break;
      case "submit":
        if (action.method === "click") await tool.click(point!);
        else await tool.press(action.key ?? "return", action.windowId);
        result = { outcome: "done", did: `sent with ${action.method === "click" ? describe(action) : (action.key ?? "return")}`, typed: 0 };
        break;
      case "fill":
      case "type":
        await tool.click(point!);
        clicked = true;
        check();
        if (action.kind === "fill") await tool.press(options.selectAll, action.windowId);
        await typeText(action.text);
        result = { outcome: "done", did: `typed ${typed} of ${total} characters into ${describe(action)}`, typed };
        break;
    }
  } catch (error) {
    const what = typed > 0 || total > 0 ? `typed ${typed} of ${total} characters` : clicked ? `clicked ${describe(action)}` : "nothing was done";
    result =
      error instanceof Stopped || stop.stopped
        ? { outcome: "stopped", did: `stopped by the operator: ${what}`, typed }
        : { outcome: "failed", did: `failed (${failureCode(error)}): ${what}`, typed, code: failureCode(error) };
  }
  stop.restoring = true;
  const restored = await restore(tool, front, action.windowId, cursor);
  return { ...result, restored, refocused };
}

/** A failure's code: agent-desktop's (`AgentDesktopError.code`) or the step's own message. */
function failureCode(error: unknown): string {
  if (error && typeof error === "object" && "code" in error && typeof (error as { code: unknown }).code === "string") return (error as { code: string }).code;
  return error instanceof Error ? error.message : "unknown";
}

/** The window that was in front comes forward again and the pointer goes back; whether both held. */
async function restore(tool: HeadedTool, front: AdWindow | null, target: string, cursor: PhysicalPoint): Promise<boolean> {
  let held = true;
  try {
    if (front && front.id !== target) {
      const still = (await tool.windows()).some((window) => window.id === front.id);
      if (still) await tool.focusWindow(front.id);
    }
  } catch {
    held = false;
  }
  try {
    await tool.moveCursor(cursor);
  } catch {
    held = false;
  }
  return held;
}
