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
  | { kind: "region"; window: PickWindow; region: AdRect };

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
 * or the desk Hide) stay, marked `own`, so the window behind one is never taken for what the pointer is over; they are never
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

/** What is left of `rect` with `cut` taken out, as at most four rectangles that do not overlap. */
function without(rect: AdRect, cut: AdRect): AdRect[] {
  const over = intersect(rect, cut);
  if (!over) return [rect];
  const right = rect.x + rect.width, bottom = rect.y + rect.height;
  const overRight = over.x + over.width, overBottom = over.y + over.height;
  return [
    { x: rect.x, y: rect.y, width: rect.width, height: over.y - rect.y },
    { x: rect.x, y: overBottom, width: rect.width, height: bottom - overBottom },
    { x: rect.x, y: over.y, width: over.x - rect.x, height: over.height },
    { x: overRight, y: over.y, width: right - overRight, height: over.height },
  ].filter((part) => part.width > 0 && part.height > 0);
}

/**
 * A region's window: the one that shows most inside it, what windows in front of each cover taken away (operator,
 * 2026-12-17: the window under the drag's start named an app that showed little of the region, or none). Hide's own
 * windows cover what stands behind them and are never the region's; with nothing showing, a drag over the bare desktop
 * or over Hide's own, it is none. Of two that show as much, the front one.
 */
export function regionWindow(windows: readonly PickWindow[], region: AdRect): PickWindow {
  const covered: AdRect[] = [];
  let best: { window: PickWindow; area: number } | null = null;
  for (const window of windows) {
    const inside = intersect(window.bounds, region);
    if (!inside) continue;
    const shown = covered.reduce((parts, cut) => parts.flatMap((part) => without(part, cut)), [inside]);
    const area = shown.reduce((sum, part) => sum + part.width * part.height, 0);
    if (!window.own && area > 0 && (best === null || area > best.area)) best = { window, area };
    covered.push(inside);
  }
  return best?.window ?? NO_WINDOW;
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
