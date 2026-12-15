// Whether the app keeps running when its last window closes: always on macOS,
// as a Mac app does; on Windows and Linux only while Ask with a hotkey is on,
// whose chord answers with no window open, and quitting there otherwise, as
// before that switch existed (operator decision, 2026-12-15). A ready update is
// installed by quitting at that moment (`updater.ts`,
// `installOnWindowClose`). Which windows count: every window a person works
// in, and none of Ask with a hotkey's own while they wait hidden (the
// overlay, made while the switch is on, the small window between picks, and
// the arrow between background presses),
// so their being alive never keeps a ready update from installing. Electron's
// `window-all-closed` counts them, so the host asks this itself whenever a
// window closes or the small window hides.

/** Whether the app stays with no window a person works in: always on macOS; elsewhere while the hotkey's chord is on. */
export function staysWithoutWindow(platform: NodeJS.Platform, hotkeyOn: boolean): boolean {
  return platform === "darwin" || hotkeyOn;
}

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
 * event, and once no window a person works in is left quits when the app
 * does not stay (`stays`), or when a ready update should install
 * (`installNow`, which says so once). Answers the check itself, for what
 * Electron does not announce: the small window hiding, or the hotkey going
 * off. The check runs after the close has settled.
 */
export function watchLastWindow<T extends CountedWindow>(app: AppEvents<T>, windows: () => readonly T[], own: (window: T) => boolean, stays: () => boolean, installNow: () => boolean, quit: () => void, later: (run: () => void) => void = setImmediate): () => void {
  const check = () => {
    if (lastWindowClosed(windows(), own) && (!stays() || installNow())) quit();
  };
  app.on("browser-window-created", (_event, window) => window.on("closed", () => later(check)));
  // Electron quits on this event unless something listens; listening leaves the choice to `check` (D4).
  app.on("window-all-closed", check);
  return () => later(check);
}
