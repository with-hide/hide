// Where and at which address the small window opens (`web/src/hostAsk.ts`):
// the shell's own page on the daemon origin with `?ask=1`, the token kept in
// the hash as the main window has it, where the operator picked.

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
/** Where the card's corner opens from the pointer over a window: where Hide's face stood (`desktop/static/pick.js`, `FACE_OFFSET`), which unfolds into it. */
const FROM_POINTER = { x: 16, y: 18 };
/** The height a card with its picture in it takes: a side is chosen by whether this much fits there, so the card never changes sides as its picture comes in. */
const ROOM = 260;

const SHADOW = CARD_SHADOW;

/** The system window of a card: the card with the room its page draws the shadow in around it. */
export function windowOf(card: Rectangle): Rectangle {
  return { x: card.x - SHADOW.side, y: card.y - SHADOW.top, width: card.width + SHADOW.side * 2, height: card.height + SHADOW.top + SHADOW.bottom };
}

/** The card inside a system window. */
export function cardOf(window: Rectangle): Rectangle {
  return { x: window.x + SHADOW.side, y: window.y + SHADOW.top, width: window.width - SHADOW.side * 2, height: window.height - SHADOW.top - SHADOW.bottom };
}

const within = (value: number, least: number, most: number): number => Math.min(Math.max(value, least), Math.max(least, most));

/** Where a pick was made: the pointer as it was let go, and the region or the element picked; none for a window, whose card opens over it. */
export type AskPlace = { pointer: { x: number; y: number }; beside: Rectangle | null };

/**
 * Where the small window opens for a pick (screen DIPs): its card clear of the region or element picked, on the side
 * with room for it that is nearest the pointer, else where Hide's face stood beside the pointer, on the side of it with
 * room; kept within the screen's work area, which only the room for the shadow may reach past.
 */
export function askWindowBounds({ pointer, beside }: AskPlace, workArea: Rectangle, height: number = ASK_WINDOW.initialHeight): Rectangle {
  const width = Math.min(ASK_WINDOW.width, workArea.width);
  const tall = Math.min(Math.max(height, ASK_WINDOW.minHeight), ASK_WINDOW.maxHeight, workArea.height);
  const room = Math.max(tall, ROOM);
  const right = workArea.x + workArea.width, bottom = workArea.y + workArea.height;
  const at = (x: number, y: number): Rectangle => windowOf({ x: Math.round(within(x, workArea.x, right - width)), y: Math.round(within(y, workArea.y, bottom - tall)), width, height: tall });
  if (beside) {
    const along = { x: within(pointer.x, beside.x, beside.x + beside.width - width), y: within(pointer.y, beside.y, beside.y + beside.height - room) };
    const below = beside.y + beside.height + GAP, after = beside.x + beside.width + GAP;
    // Each side: whether the card fits there, how far it is from the pointer, and the card's corner.
    const sides = [
      { fits: below + room <= bottom, far: below - pointer.y, x: along.x, y: below },
      { fits: after + width <= right, far: after - pointer.x, x: after, y: along.y },
      { fits: beside.y - GAP - room >= workArea.y, far: pointer.y - (beside.y - GAP), x: along.x, y: beside.y - GAP - tall },
      { fits: beside.x - GAP - width >= workArea.x, far: pointer.x - (beside.x - GAP), x: beside.x - GAP - width, y: along.y },
    ].filter((side) => side.fits);
    if (sides.length > 0) {
      const nearest = sides.reduce((best, side) => (side.far < best.far ? side : best));
      return at(nearest.x, nearest.y);
    }
  }
  return at(
    pointer.x + FROM_POINTER.x + width <= right ? pointer.x + FROM_POINTER.x : pointer.x - FROM_POINTER.x - width,
    pointer.y + FROM_POINTER.y + room <= bottom ? pointer.y + FROM_POINTER.y : pointer.y - FROM_POINTER.y - tall,
  );
}

/** The room between the small window's card and the desk Hide, which the card's tail crosses. */
const TAIL_GAP = 14;

/**
 * Where the small window unfolds beside the desk Hide (Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)`): its card
 * over Hide's body with their right edges together, or under it where the work area has no room above, kept whole on the
 * work area; only the room for the shadow may reach past it.
 */
export function askWindowBeside(body: Rectangle, workArea: Rectangle, height: number = ASK_WINDOW.initialHeight, chosen: StandingSize | null = null): Rectangle {
  const { width, height: tall } = standingCard(height, workArea, chosen);
  const right = workArea.x + workArea.width, bottom = workArea.y + workArea.height;
  const x = within(body.x + body.width - width, workArea.x, right - width);
  const above = body.y - TAIL_GAP - tall;
  const y = above >= workArea.y ? above : within(body.y + body.height + TAIL_GAP, workArea.y, bottom - tall);
  return windowOf({ x: Math.round(x), y: Math.round(y), width, height: tall });
}

/**
 * The size the operator chose by its edges as it stands now (`AskHost.standing`): its height is null while the window
 * holds no conversation yet, which then fits what it holds at the chosen width.
 */
export type StandingSize = { width: number; height: number | null };

/** The card's width and height: the chosen size where there is one, else the default width and the height the page asked for. */
function standingCard(height: number, workArea: Rectangle, chosen: StandingSize | null): { width: number; height: number } {
  const fitted = Math.round(Math.min(Math.max(height, ASK_WINDOW.minHeight), ASK_WINDOW.maxHeight, workArea.height));
  if (!chosen) return { width: Math.min(ASK_WINDOW.width, workArea.width), height: fitted };
  const sized = askCardSize({ width: chosen.width, height: chosen.height ?? fitted }, workArea);
  return { width: sized.width, height: chosen.height === null ? fitted : sized.height };
}

/**
 * A card size the operator chose by its edges, kept within the widths the small window takes (`ASK_WINDOW.minWidth` to
 * `maxWidth`, no wider than the work area) and from its least height to the work area's.
 */
export function askCardSize(size: { width: number; height: number }, workArea: Rectangle): { width: number; height: number } {
  const width = Math.round(Math.min(Math.max(size.width, ASK_WINDOW.minWidth), ASK_WINDOW.maxWidth, workArea.width));
  const height = Math.round(Math.min(Math.max(size.height, ASK_WINDOW.minChosenHeight), workArea.height));
  return { width, height };
}

/** Where the desk Hide stands from a card: under it or over it, its middle from the card's left; null beside it. */
export function tailToward(card: Rectangle, body: Rectangle): { side: "down" | "up"; x: number } | null {
  const x = Math.round(body.x + body.width / 2 - card.x);
  if (body.y >= card.y + card.height) return { side: "down", x };
  if (body.y + body.height <= card.y) return { side: "up", x };
  return null;
}

/** Whether the small window at `window` stands above the region or element it opened beside, whose name then goes below. */
export function cardAbove(window: Rectangle, beside: Rectangle | null): boolean {
  const card = cardOf(window);
  return beside !== null && card.y + card.height <= beside.y;
}

/**
 * The small window with its card grown or shrunk to the height its page asked
 * for, keeping the card's top where it is unless the bottom would leave the
 * screen. Only the window's place is read from `current`: its size is always
 * the contract's, since a scaled display rounds what `getBounds` answers and a
 * size read back and set again would grow by that rounding on every resize.
 */
export function askWindowResized(current: Rectangle, height: unknown, workArea: Rectangle, chosen: StandingSize | null = null): Rectangle | null {
  if (typeof height !== "number" || !Number.isFinite(height)) return null;
  const { width, height: tall } = standingCard(height, workArea, chosen);
  const card = cardOf(current);
  const y = Math.min(card.y, workArea.y + workArea.height - tall);
  return windowOf({ x: card.x, y: Math.max(workArea.y, y), width, height: tall });
}
