// Keeps Hide's small windows (the hotkey's small window, the desk Hide, the pick's overlay, the screen mini) apart from
// Hide the app, on macOS: a press on one never brings Hide in front, and hiding Hide (⌘H) leaves them where they stand.
//
// Electron's `panel` window is an NSWindow that only asks for the non-activating style, which macOS refuses for a window
// that is no NSPanel ("NSWindow does not support nonactivating panel styleMask 0x80", Electron 44): a press on it made
// Hide the active app, and when it went AppKit handed the keyboard to Hide's main window and brought that forward. The
// window is told itself never to activate its app (`desktop/native/window-activation/window.m`), as AppKit tells a
// non-activating panel: a press on it takes the keyboard where the window takes it, Hide stays behind, and once it goes
// the keyboard is the app's the operator was in, with every window where it stood (measured 2026-12-17). It is told too
// never to hide with the app: ⌘H on Hide's main window took the small window and the desk Hide with it, and bringing Hide
// back brought them back (operator, 2026-12-18). Windows never activates the app of a window that cannot be focused, and
// minimizing Hide's main window leaves windows it does not own, so it needs none of it.

import path from "node:path";
import type { BrowserWindow } from "electron";

/** The compiled part, beside the main bundle (`scripts/build.mjs`). */
export const WINDOW_ACTIVATION_MODULE = "hide-window.node";

type Native = { standApart(handle: Buffer): boolean };
type Log = { event(name: string, fields: Record<string, string>): void };

/** Tells a window made now never to bring Hide in front when pressed, nor to hide with Hide. */
export type KeepBehind = (window: BrowserWindow) => void;

/**
 * On macOS, loads the compiled part from `dir` at the first window. One that is missing or that a window refuses is
 * logged (`window.activation_kept_failed`), and that window then brings Hide in front when pressed, and hides with it, as before.
 */
export function keepBehind(platform: NodeJS.Platform, dir: string, log: Log, load: (file: string) => unknown = require): KeepBehind {
  if (platform !== "darwin") return () => undefined;
  let native: Native | null | undefined;
  return (window) => {
    if (native === undefined) {
      try {
        native = load(path.join(dir, WINDOW_ACTIVATION_MODULE)) as Native;
      } catch (error) {
        native = null;
        log.event("window.activation_kept_failed", { reason: "load", code: error instanceof Error ? error.name : "other" });
      }
    }
    if (native && !native.standApart(window.getNativeWindowHandle())) log.event("window.activation_kept_failed", { reason: "window", code: "refused" });
  };
}
