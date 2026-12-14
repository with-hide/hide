// The rules of a pick, apart from any window or screen (D2): which window is
// picked when the hotkey is pressed, which one a click lands on, what a drag
// makes, and which windows stood in front of a picked one. Every rectangle
// is in agent-desktop's unit (points on macOS, pixels on Windows); the window
// list is front to back, as agent-desktop reads it.

import type { AdRect, AdWindow } from "./agentDesktop";

export type Point = { x: number; y: number };
export type PickWindow = AdWindow & { bounds: AdRect };

/** Below this a window is a sliver (a status item, a hidden helper), not something a person picks. */
const MIN_SIDE = 40;
/** A press that moves less than this is a click, not a drag. */
export const DRAG_THRESHOLD = 4;

const inside = (rect: AdRect, point: Point) => point.x >= rect.x && point.y >= rect.y && point.x < rect.x + rect.width && point.y < rect.y + rect.height;

/**
 * The windows a person can pick: on the screen, not minimized, of a size, and
 * none of Hide's own (`ownPid`, the app's process, which owns every window it
 * shows: the main window, the overlay, the small window), so a pick is always
 * of something else on the screen.
 */
export function pickable(windows: readonly AdWindow[], ownPid: number): PickWindow[] {
  return windows.filter((window): window is PickWindow => {
    const b = window.bounds;
    return b !== undefined && b.width >= MIN_SIDE && b.height >= MIN_SIDE && window.minimized !== true && window.visible !== false && window.pid !== ownPid;
  });
}

/**
 * The window picked at the press: the frontmost when the list is in the
 * screen's order (`stacked`, macOS's read of it, Windows' own list), else the
 * one agent-desktop names as having the keyboard, else the first.
 */
export function frontWindow(windows: readonly PickWindow[], stacked = true): PickWindow | null {
  if (stacked) return windows[0] ?? null;
  return windows.find((window) => window.is_focused) ?? windows[0] ?? null;
}

/** The frontmost window under a point. */
export function windowAt(windows: readonly PickWindow[], point: Point): PickWindow | null {
  return windows.find((window) => inside(window.bounds, point)) ?? null;
}

/** The windows in front of `id` at the press, whose area hid part of it. */
export function inFrontOf(windows: readonly PickWindow[], id: string): AdRect[] {
  const at = windows.findIndex((window) => window.id === id);
  return at < 0 ? [] : windows.slice(0, at).map((window) => window.bounds);
}

/** The rectangle a drag from `from` to `to` makes, or null for a press that barely moved. */
export function dragRegion(from: Point, to: Point): AdRect | null {
  const width = Math.abs(to.x - from.x);
  const height = Math.abs(to.y - from.y);
  if (width < DRAG_THRESHOLD && height < DRAG_THRESHOLD) return null;
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.max(width, 1), height: Math.max(height, 1) };
}
