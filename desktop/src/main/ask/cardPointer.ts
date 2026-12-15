// Which window the mouse reaches where a small window stands: the system
// window is larger than the card its page draws, by the room its shadow takes
// (`CARD_SHADOW`), and a click in that room belongs to what lies under it. So
// the window takes the mouse only while the pointer is over the card; else the
// system hands every mouse event to the window below. The small ask window's
// and the screen mini's.
//
// The host reads where the pointer is, for as long as the window shows: the
// page cannot tell it, since macOS tells the page of a window without the
// keyboard nothing of the pointer but where it came into the window (measured
// 2026-12-15), and the operator comes back to the card from another app.

import type { BrowserWindow, Point } from "electron";
import type { CardBox } from "../../../../web/src/hostAsk";
import { cardOf } from "./askWindow";

/** How often the pointer is read: well under the time a hand takes from reaching the card to pressing it. */
export const POINTER_READ_MS = 40;

export class CardPointer {
  private over = true;
  private box: CardBox | null = null;
  private timer: NodeJS.Timeout | null = null;

  constructor(private readonly window: Pick<BrowserWindow, "setIgnoreMouseEvents" | "getBounds" | "isDestroyed">, private readonly cursor: () => Point) {}

  /** The window is about to show: decided at once, for a card that comes under a pointer that stands still, and from then on until `pass` or `rest`. */
  follow(): void {
    this.timer ??= setInterval(() => this.look(), POINTER_READ_MS);
    this.look();
  }

  /** The window shows but draws nothing: every mouse event is the window's below, wherever the pointer is. */
  pass(): void {
    this.stop();
    if (!this.window.isDestroyed()) this.take(false);
  }

  /** The window hid: nothing follows the pointer for it. */
  rest(): void {
    this.stop();
    if (!this.window.isDestroyed()) this.take(true);
  }

  /** The page: where its card stands in the window now, and whether a press on it is still held. */
  card(box: CardBox): void {
    this.box = box;
    if (this.timer) this.look();
  }

  private look(): void {
    if (this.window.isDestroyed()) return this.stop();
    // A selection dragged out of the card stays the card's until it is let go.
    if (this.box?.held) return;
    const window = this.window.getBounds(), at = this.cursor();
    const card = this.box ? { ...this.box, x: window.x + this.box.x, y: window.y + this.box.y } : cardOf(window);
    this.take(at.x >= card.x && at.x < card.x + card.width && at.y >= card.y && at.y < card.y + card.height);
  }

  private take(over: boolean): void {
    if (over === this.over) return;
    this.over = over;
    // `forward` lets a page that has the keyboard see the pointer leave what it stood on.
    if (over) this.window.setIgnoreMouseEvents(false);
    else this.window.setIgnoreMouseEvents(true, { forward: true });
  }

  private stop(): void {
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
  }
}
