// The app keeps running when its last window closes (D4), and a ready update
// is installed by quitting at that moment (`updater.ts`,
// `installOnWindowClose`). Which windows count: every window a person works
// in, and none of Ask with a hotkey's own while they wait hidden (the
// overlay, made while the switch is on, the small window between picks, and
// the arrow between background presses),
// so their being alive never keeps a ready update from installing. Electron's
// `window-all-closed` counts them, so the host asks this itself whenever a
// window closes or the small window hides.

/** A window as this rule sees it. */
export type CountedWindow = { isDestroyed(): boolean };

/** Whether no window a person works in is left: `own` names Ask with a hotkey's windows that do not count now. */
export function lastWindowClosed<T extends CountedWindow>(windows: readonly T[], own: (window: T) => boolean): boolean {
  return windows.every((window) => window.isDestroyed() || own(window));
}

/** The app's events this rule listens to (Electron's `app`). */
type AppEvents<T> = {
  on(event: "browser-window-created", listener: (event: unknown, window: T & { on(event: "closed", listener: () => void): unknown }) => void): unknown;
  on(event: "window-all-closed", listener: () => void): unknown;
};

/**
 * Listens for every window's close and for Electron's own last-window
 * event, and quits when no window a person works in is left and a ready
 * update should install (`installNow`, which says so once). Answers the
 * check itself, for what Electron does not announce: the small window
 * hiding. The check runs after the close has settled.
 */
export function watchLastWindow<T extends CountedWindow>(app: AppEvents<T>, windows: () => readonly T[], own: (window: T) => boolean, installNow: () => boolean, quit: () => void, later: (run: () => void) => void = setImmediate): () => void {
  const check = () => {
    if (lastWindowClosed(windows(), own) && installNow()) quit();
  };
  app.on("browser-window-created", (_event, window) => window.on("closed", () => later(check)));
  // Electron quits on this event unless something listens; listening keeps the app running with no window (D4).
  app.on("window-all-closed", check);
  return () => later(check);
}
