// Where the screen mini stands and at which address it loads (mission-156
// takeover, Doop ③); `miniWindow.ts` makes the window.

import type { Rectangle } from "electron";
import { MINI_PARAM, MINI_WINDOW } from "../../../../../web/src/ask/hostMini";
import { isInterfaceLanguage } from "../../../../../web/src/i18n/locale";
import { windowOf } from "../askWindow";

/** The mini's system window on a display's work area, its card top right on macOS, bottom right above the taskbar elsewhere; the room for its shadow may reach past it. `tall`: it asks about a step that is hard to undo. */
export function miniBounds(platform: NodeJS.Platform, workArea: Rectangle, tall = false): Rectangle {
  const width = Math.min(MINI_WINDOW.width, workArea.width);
  const height = Math.min(tall ? MINI_WINDOW.confirmHeight : MINI_WINDOW.height, workArea.height);
  const x = workArea.x + workArea.width - width - MINI_WINDOW.margin;
  const y = platform === "darwin" ? workArea.y + MINI_WINDOW.margin : workArea.y + workArea.height - height - MINI_WINDOW.margin;
  return windowOf({ x: Math.round(Math.max(workArea.x, x)), y: Math.round(Math.max(workArea.y, y)), width, height });
}

/** The room between the mini's card and what it pops out of. */
const OVER = 10;

/**
 * The mini popping out over the desk Hide, or over the small window beside it (`anchor`; Doop page `Hide & Peek 책상 위
 * Hide · 시나리오 (12-17)` ④⑤⑥): its card's bottom right over the anchor's top right, growing up and left from there, or
 * under it where the work area has no room above, kept on `workArea`; the room for its shadow may reach past it.
 */
export function miniAbove(anchor: Rectangle, workArea: Rectangle, tall = false): Rectangle {
  const width = Math.min(MINI_WINDOW.width, workArea.width);
  const height = Math.min(tall ? MINI_WINDOW.confirmHeight : MINI_WINDOW.height, workArea.height);
  const x = Math.min(Math.max(anchor.x + anchor.width - width, workArea.x), workArea.x + workArea.width - width);
  const over = anchor.y - OVER - height;
  const y = over >= workArea.y ? over : Math.min(anchor.y + anchor.height + OVER, workArea.y + workArea.height - height);
  return windowOf({ x: Math.round(x), y: Math.round(y), width, height });
}

/** The mini's address: the daemon URL with its token kept in the hash, `mini=1`, the language and the OS; null for a language that is not one of the four. */
export function miniUrl(daemonUrl: string, language: unknown, platform: string): string | null {
  if (!isInterfaceLanguage(language)) return null;
  const url = new URL(daemonUrl);
  url.search = new URLSearchParams({ [MINI_PARAM]: "1", lang: language, host: "electron", platform }).toString();
  return url.href;
}


/** Where the mini stands, or on the work area's other edge (bottom on macOS, top on Windows) when a step acts under it. */
export function miniOtherEdge(platform: NodeJS.Platform, workArea: Rectangle, flipped: boolean): Rectangle {
  if (!flipped) return miniBounds(platform, workArea);
  return miniBounds(platform === "darwin" ? "win32" : "darwin", workArea);
}

/**
 * Whether a step's point lies under the mini's window, the room for its shadow included: a click there would reach what is
 * below, but only once the window has let the mouse through, so the mini moves away first all the same.
 */
export function miniUnder(window: Rectangle, at: { x: number; y: number }): boolean {
  return at.x >= window.x && at.x <= window.x + window.width && at.y >= window.y && at.y <= window.y + window.height;
}
