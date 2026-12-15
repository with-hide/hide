// Where and at which address the small window opens (`web/src/hostAsk.ts`):
// the shell's own page on the daemon origin with `?ask=1`, the token kept in
// the hash as the main window has it, beside the picked target.

import type { Rectangle } from "electron";
import { ASK_PARAM, ASK_WINDOW, CARD_SHADOW } from "../../../../web/src/hostAsk";
import { isInterfaceLanguage } from "../../../../web/src/i18n/locale";

/**
 * The small window's address: the daemon URL the main window loads (its
 * token in the hash), with `ask=1`, the interface language, the host and the
 * OS in the query, as the practice window's address names them. Null for a
 * language that is not one of the four, which leaves the window shut.
 */
export function askWindowUrl(daemonUrl: string, language: unknown, platform: string): string | null {
  if (!isInterfaceLanguage(language)) return null;
  const url = new URL(daemonUrl);
  url.search = new URLSearchParams({ [ASK_PARAM]: "1", lang: language, host: "electron", platform }).toString();
  return url.href;
}

/** The gap between the target and the small window's card. */
const GAP = 12;

const SHADOW = CARD_SHADOW;

/** The system window of a card: the card with the room its page draws the shadow in around it. */
export function windowOf(card: Rectangle): Rectangle {
  return { x: card.x - SHADOW.side, y: card.y - SHADOW.top, width: card.width + SHADOW.side * 2, height: card.height + SHADOW.top + SHADOW.bottom };
}

/** The card inside a system window. */
export function cardOf(window: Rectangle): Rectangle {
  return { x: window.x + SHADOW.side, y: window.y + SHADOW.top, width: window.width - SHADOW.side * 2, height: window.height - SHADOW.top - SHADOW.bottom };
}

/**
 * Where the small window opens for a target (a window or a region, in the
 * screen's DIPs): its card to the right of it when the screen has the room,
 * else to its left, else just inside its right edge, top-aligned with it and
 * kept within the screen's work area (Doop ①); the room for the shadow may
 * reach past it.
 */
export function askWindowBounds(target: Rectangle, workArea: Rectangle, height: number = ASK_WINDOW.initialHeight): Rectangle {
  const width = Math.min(ASK_WINDOW.width, workArea.width);
  const tall = Math.min(Math.max(height, ASK_WINDOW.minHeight), ASK_WINDOW.maxHeight, workArea.height);
  const right = target.x + target.width + GAP;
  const left = target.x - GAP - width;
  const x = right + width <= workArea.x + workArea.width ? right : left >= workArea.x ? left : target.x + target.width - width - GAP;
  const y = Math.min(Math.max(target.y, workArea.y), workArea.y + workArea.height - tall);
  return windowOf({ x: Math.round(Math.max(workArea.x, Math.min(x, workArea.x + workArea.width - width))), y: Math.round(y), width, height: tall });
}

/**
 * The small window with its card grown or shrunk to the height its page asked
 * for, keeping the card's top where it is unless the bottom would leave the
 * screen. Only the window's place is read from `current`: its size is always
 * the contract's, since a scaled display rounds what `getBounds` answers and a
 * size read back and set again would grow by that rounding on every resize.
 */
export function askWindowResized(current: Rectangle, height: unknown, workArea: Rectangle): Rectangle | null {
  if (typeof height !== "number" || !Number.isFinite(height)) return null;
  const tall = Math.round(Math.min(Math.max(height, ASK_WINDOW.minHeight), ASK_WINDOW.maxHeight, workArea.height));
  const card = cardOf(current);
  const y = Math.min(card.y, workArea.y + workArea.height - tall);
  return windowOf({ x: card.x, y: Math.max(workArea.y, y), width: Math.min(ASK_WINDOW.width, workArea.width), height: tall });
}
