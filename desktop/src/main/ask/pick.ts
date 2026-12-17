// The rules of a pick, apart from any window or screen (D2):
// which windows a press offers, which window sits under the pointer, what a drag makes and whose window it is, and which windows stood
// in front of a picked one. Every rectangle is in agent-desktop's unit (points on macOS,
// physical pixels on Windows); the window list is front to back, as
// agent-desktop reads it.

import type { AdRect, AdWindow } from "./agentDesktop";
import { holds, intersect } from "./rect";

export type Point = { x: number; y: number };
/** A window of the list as a pick sees it; `own` is one of Hide's windows, which covers what stands behind it and is never picked. */
export type PickWindow = AdWindow & { bounds: AdRect; own?: true };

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
 * The windows a pick sees: on the screen, not minimized and of a size. Of Hide's own (`ownPid`, the app's process, which
 * owns every window it shows), those a person sees as Hide (`shown`: the main window, not the overlay, the small window
 * or its pill) stay, marked `own`, so the window behind one is never taken for what the pointer is over; they are never
 * picked themselves.
 */
export function pickable(windows: readonly AdWindow[], ownPid: number, shown: ReadonlySet<string> = new Set()): PickWindow[] {
  return windows.flatMap((window): PickWindow[] => {
    const b = window.bounds;
    if (b === undefined || b.width < MIN_SIDE || b.height < MIN_SIDE || window.minimized === true || window.visible === false) return [];
    if (window.pid !== ownPid) return [{ ...window, bounds: b }];
    return shown.has(window.id) ? [{ ...window, bounds: b, own: true }] : [];
  });
}

/** The frontmost window under a point; none where that is one of Hide's own. */
export function windowAt(windows: readonly PickWindow[], point: Point): PickWindow | null {
  const hit = windows.find((window) => holds(window.bounds, point));
  return hit && !hit.own ? hit : null;
}

/** A region's window: the one the drag started on, else the frontmost it reaches into, else none (a drag over the bare desktop, or over one of Hide's own). */
export function regionWindow(windows: readonly PickWindow[], start: Point, region: AdRect): PickWindow {
  const hit = windows.find((window) => holds(window.bounds, start)) ?? windows.find((window) => intersect(window.bounds, region) !== null);
  return hit && !hit.own ? hit : NO_WINDOW;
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
