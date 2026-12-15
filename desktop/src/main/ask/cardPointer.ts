// Which window the mouse reaches where a small window stands: the system
// window is larger than the card its page draws, by the room its shadow takes
// (`CARD_SHADOW`), and a click in that room belongs to what lies under it. So
// the window takes the mouse only while the pointer is over the card, which
// the page tells (`WindowCard`); else the system hands every mouse event to
// the window below, and the page still hears the pointer move. The small ask
// window's and the screen mini's.

import type { BrowserWindow, Point, Rectangle } from "electron";
import { cardOf } from "./askWindow";

export class CardPointer {
  private over = true;

  constructor(private readonly window: Pick<BrowserWindow, "setIgnoreMouseEvents" | "getBounds" | "isDestroyed">) {}

  /** The host showed or moved the window: by where the pointer stands, until the page tells. */
  placed(at: Point): void {
    const card: Rectangle = cardOf(this.window.getBounds());
    this.set(at.x >= card.x && at.x < card.x + card.width && at.y >= card.y && at.y < card.y + card.height);
  }

  /** The page: the pointer came over the card, or left it. */
  set(over: boolean): void {
    if (over === this.over || this.window.isDestroyed()) return;
    this.over = over;
    if (over) this.window.setIgnoreMouseEvents(false);
    else this.window.setIgnoreMouseEvents(true, { forward: true });
  }

  /** The window hid: the system follows the pointer for it no longer. */
  hidden(): void {
    this.set(true);
  }
}
