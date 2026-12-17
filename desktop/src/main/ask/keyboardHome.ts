// Where the keyboard goes when one of Ask with a hotkey's small windows goes away, on macOS.
//
// Electron's `panel` window is an NSWindow that only reports the non-activating style, which macOS refuses for a window
// that is no NSPanel ("NSWindow does not support nonactivating panel styleMask 0x80", Electron 44): shown and focused it
// takes the keyboard without making Hide the active app, but a press on it, on the pill or on the pick's overlay does make
// Hide the front app, without Electron's `did-become-active` (measured 2026-12-17). Hide then stays in front, and when that
// window goes AppKit hands the keyboard to Hide's main window and brings it in front of the app the operator was in, at
// once for the pill, which cannot take the keyboard itself.
//
// `away` takes a small window away so that this never happens: after a press on one of the hotkey's windows (`pressed`,
// which the host hears from each of them), unless the operator was in one of Hide's other windows before, those windows
// cannot take the keyboard for a moment, and Hide hides and comes back without becoming active (`unhideWithoutActivation`),
// which gives the keyboard back to the app the operator was in and leaves every Hide window where it stood. Once no Hide
// window has the keyboard any more, the operator went to another app and nothing needs giving back.
// Windows never activates the app of a window pressed that cannot be focused, and a window put away there hands the
// foreground to the window under it, so `away` only runs `take`.

import type { BrowserWindow } from "electron";

export type KeyboardHomeDeps = {
  platform: NodeJS.Platform;
  /** Electron's `app`: its windows' focus events, and its hide. */
  app: {
    on(event: "browser-window-focus" | "browser-window-blur", listener: (event: unknown, window: BrowserWindow) => void): unknown;
    hide(): void;
  };
  windows: () => BrowserWindow[];
  focused: () => BrowserWindow | null;
  /** Whether a window is one of the hotkey's own: the small window, its pill, an overlay. */
  ours: (window: BrowserWindow) => boolean;
  /** Whether the pointer stands on one of the hotkey's windows that takes the mouse now: a pick's overlay, the small window, the pill. */
  pointerOnOurs: () => boolean;
  /** The app's hidden windows back where they stood, without making it active (`unhideWithoutActivation`). */
  unhide: () => void;
  /** After the hide, or a blur, took effect. */
  later: (run: () => void) => void;
  log: { event(name: string, fields: Record<string, string | number | boolean>): void };
};

export class KeyboardHome {
  /** A press on one of the hotkey's windows brought Hide in front, and the keyboard has not left Hide since. */
  private pressedOurs = false;
  /** The operator was in one of Hide's other windows, and the keyboard has not left Hide since. */
  private inHide = false;

  constructor(private readonly deps: KeyboardHomeDeps) {
    if (deps.platform !== "darwin") return;
    deps.app.on("browser-window-focus", (_event, window) => {
      // A press on the overlay hands the main window the keyboard a moment before the small window takes it back.
      if (!deps.ours(window) && !deps.pointerOnOurs()) this.inHide = true;
    });
    deps.app.on("browser-window-blur", () => {
      deps.later(() => {
        if (deps.focused()) return;
        this.pressedOurs = false;
        this.inHide = false;
      });
    });
  }

  /** A press landed on one of the hotkey's windows: on macOS it brought Hide in front. */
  pressed(): void {
    if (this.deps.platform === "darwin") this.pressedOurs = true;
  }

  /** Hide's own window was opened (`↗`): the operator is in Hide now, and a small window going leaves the keyboard there. */
  openedHide(): void {
    this.pressedOurs = false;
    this.inHide = true;
  }

  /** Whether taking a small window away now would hand the keyboard to Hide's own window. */
  get handsToHide(): boolean {
    return this.pressedOurs && !this.inHide;
  }

  /**
   * Runs `take`, which takes a small window away (and may show the pill), with the keyboard going back to the app the
   * operator was in once `settled` (asked after `take`), which holds what is still going away on its own (a pick's overlay being put away):
   * Hide's other windows cannot take the keyboard from now until then.
   */
  away(take: () => void, settled: () => Promise<unknown> = () => Promise.resolve()): void {
    if (!this.handsToHide) return take();
    this.pressedOurs = false;
    this.deps.log.event("ask.keyboard_back", {});
    const others = this.deps.windows().filter((window) => !window.isDestroyed() && !this.deps.ours(window) && window.isFocusable());
    for (const window of others) window.setFocusable(false);
    const back = () => {
      this.deps.app.hide();
      this.deps.later(() => {
        for (const window of others) if (!window.isDestroyed()) window.setFocusable(true);
        this.deps.unhide();
      });
    };
    try {
      take();
    } finally {
      void settled().then(back, back);
    }
  }
}
