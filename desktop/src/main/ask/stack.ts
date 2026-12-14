// Which window is in front of which, on macOS. agent-desktop's `list-windows`
// names every window with its macOS window number (`w-<number>`) but does
// not list them in the order they stand on the screen, and may name no
// window as focused (seen on 2026-12-14: the frontmost window came last), so
// the pick takes the order from CoreGraphics' on-screen list itself, read by
// the system's own `osascript` (no permission: only numbers are read, never a
// title). Windows lists front to back already (`EnumWindows`), so this is
// macOS's alone.

import { ChildRunner } from "../spawn";
import type { PickWindow } from "./pick";

/** Window numbers of the normal windows on the screen (layer 0), front to back, as one JSON array. */
const STACK_SCRIPT = 'ObjC.import("CoreGraphics"); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements, 0))).filter((w) => w.kCGWindowLayer === 0).map((w) => w.kCGWindowNumber))';
const STACK_TIMEOUT_MS = 3_000;

/** The window numbers front to back, or null for an answer that is not one. */
export function parseStack(stdout: string): number[] | null {
  try {
    const value: unknown = JSON.parse(stdout.trim());
    return Array.isArray(value) && value.every((n) => Number.isInteger(n)) ? (value as number[]) : null;
  } catch {
    return null;
  }
}

/**
 * The windows in the order they stand, front first, and only those on the
 * screen; with no stack (Windows, or a read that failed) as listed.
 */
export function stackWindows(windows: readonly PickWindow[], stack: readonly number[] | null): PickWindow[] {
  if (!stack) return [...windows];
  const at = new Map(stack.map((number, index) => [number, index]));
  const place = (window: PickWindow) => at.get(Number(/^w-(\d+)$/.exec(window.id)?.[1] ?? NaN));
  return windows.filter((window) => place(window) !== undefined).sort((a, b) => place(a)! - place(b)!);
}

export class MacStack {
  private readonly runner = new ChildRunner();

  /** The stack now, or null when it could not be read (the pick then falls back to agent-desktop's order). */
  async read(): Promise<number[] | null> {
    const result = await this.runner.run("/usr/bin/osascript", ["-l", "JavaScript", "-e", STACK_SCRIPT], STACK_TIMEOUT_MS);
    return result.code === 0 ? parseStack(result.stdout) : null;
  }

  stop(): void {
    this.runner.stop();
  }
}
