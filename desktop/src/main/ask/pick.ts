// The rules of a pick, apart from any window or screen (D2):
// which windows a press offers, which window sits under the pointer, what a drag makes and whose window it is, and which windows stood
// in front of a picked one. Every rectangle is in agent-desktop's unit (points on macOS,
// physical pixels on Windows); the window list is front to back, as
// agent-desktop reads it.

import type { AdRect, AdWindow } from "./agentDesktop";
import { holds, intersect } from "./rect";

export type Point = { x: number; y: number };
export type PickWindow = AdWindow & { bounds: AdRect };

/** What a pick has picked: a whole window (its app), or a region of the screen over a window. */
export type PickTargetState =
  | { kind: "window"; window: PickWindow }
  | { kind: "region"; window: PickWindow; region: AdRect; /** Where the drag began, which names its window. */ from: Point };

/** The target's own rectangle on the screen. */
export function targetRect(target: PickTargetState): AdRect {
  return target.kind === "region" ? target.region : target.window.bounds;
}

/**
 * What stands for a region's window when it lies over none, and until the press's window list says which one it is: no
 * app, no id, nothing an agent could act on.
 */
export const NO_WINDOW: PickWindow = { id: "", title: "", app_name: "", pid: 0, is_focused: false, bounds: { x: 0, y: 0, width: 0, height: 0 } };

/** Below this a window is a sliver (a status item, a hidden helper), not something a person picks. */
const MIN_SIDE = 40;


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

/** The frontmost window under a point. */
export function windowAt(windows: readonly PickWindow[], point: Point): PickWindow | null {
  return windows.find((window) => holds(window.bounds, point)) ?? null;
}

/** A region's window: the one the drag started on, else the frontmost it reaches into, else none (a drag over the bare desktop). */
export function regionWindow(windows: readonly PickWindow[], start: Point, region: AdRect): PickWindow {
  return windowAt(windows, start) ?? windows.find((window) => intersect(window.bounds, region) !== null) ?? NO_WINDOW;
}

/** The windows in front of `id` at the press, whose area hid part of it. */
export function inFrontOf(windows: readonly PickWindow[], id: string): AdRect[] {
  const at = windows.findIndex((window) => window.id === id);
  return at < 0 ? [] : windows.slice(0, at).map((window) => window.bounds);
}

/**
 * The rectangle a drag from `from` to `to` makes. Whether the pointer moved
 * far enough to be a drag is the overlay page's call (`static/pick.js`,
 * `DRAG_THRESHOLD`, in the DIPs it sees), so it is decided once.
 */
export function dragRegion(from: Point, to: Point): AdRect {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.max(Math.abs(to.x - from.x), 1), height: Math.max(Math.abs(to.y - from.y), 1) };
}
