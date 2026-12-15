// Which window an act goes to: the one named, else the one its conversation
// was asked over; refused, never guessed, when neither is told for sure.

import type { PickWindow } from "../pick";
import type { ActTargetSelector } from "./contract";

export type PickedTarget = {
  app: string;
  pid: number;
  windowId: string;
  title: string;
};

/** A window a target could not be told from: what `ambiguous_target` lists so the agent can pass `--window <id>`. */
export type TargetCandidate = { id: string; app: string; title: string };

/** At most this many apps are named back when the one named is not open. */
const NAMED_BACK = 12;

export type TargetResolution =
  | { window: PickWindow }
  | { code: "no_target" | "window_not_found" }
  | { code: "app_not_found"; apps: string[] }
  | { code: "ambiguous_target"; candidates: TargetCandidate[] };

/** Whether `win` is of the app of exactly that name (case and outer spaces ignored). */
const namedSo = (win: PickWindow, app: string): boolean => app.trim() !== "" && win.app_name.trim().toLowerCase() === app.trim().toLowerCase();

const candidate = (win: PickWindow): TargetCandidate => ({ id: win.id, app: win.app_name, title: win.title });

/**
 * Resolves the window to act on from the pickable windows, front to back
 * when `ordered`. An explicit `windowId` must be open, and the named app's
 * when an `app` is given with it; a named `app` must be
 * one app's exact name (case and outer spaces ignored), and its front window
 * is taken only when the order is known or it has one window; the picked
 * window must still be open with the same app (its id and pid). Anything
 * else is refused, never guessed: a wrong window is where a send would land.
 */
export function resolveTargetWindow(
  windows: readonly PickWindow[],
  ordered: boolean,
  selector: ActTargetSelector | undefined,
  picked: PickedTarget | null,
): TargetResolution {
  if (selector?.windowId) {
    const exact = windows.find((win) => win.id === selector.windowId && (selector.app === undefined || namedSo(win, selector.app)));
    return exact ? { window: exact } : { code: "window_not_found" };
  }
  if (selector?.app !== undefined) {
    const { app } = selector;
    const matches = windows.filter((win) => namedSo(win, app));
    if (matches.length === 0) {
      return { code: "app_not_found", apps: [...new Set(windows.map((win) => win.app_name.trim()).filter(Boolean))].slice(0, NAMED_BACK) };
    }
    const apps = new Set(matches.map((win) => win.pid));
    if (apps.size > 1 || (matches.length > 1 && !ordered)) {
      return { code: "ambiguous_target", candidates: matches.map(candidate) };
    }
    return { window: matches[0]! };
  }
  if (!picked) return { code: "no_target" };
  const same = windows.find((win) => win.id === picked.windowId && win.pid === picked.pid);
  return same ? { window: same } : { code: "window_not_found" };
}
