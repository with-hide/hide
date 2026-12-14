// The app keeps running when its last window closes (D4), and a ready update
// is installed by quitting at that moment (`updater.ts`,
// `installOnWindowClose`). Which windows count: every window a person works
// in, and none of Ask with a hotkey's own while they wait hidden (the
// overlay, made while the switch is on, and the small window between picks),
// so their being alive never keeps a ready update from installing. Electron's
// `window-all-closed` counts them, so the host asks this itself whenever a
// window closes or the small window hides.

/** A window as this rule sees it. */
export type CountedWindow = { isDestroyed(): boolean };

/** Whether no window a person works in is left: `own` names Ask with a hotkey's windows that do not count now. */
export function lastWindowClosed<T extends CountedWindow>(windows: readonly T[], own: (window: T) => boolean): boolean {
  return windows.every((window) => window.isDestroyed() || own(window));
}
