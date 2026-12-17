import { describe, expect, it } from "vitest";
import type { BrowserWindow } from "electron";
import { KeyboardHome } from "./keyboardHome";

// macOS, measured 2026-12-17 with Electron 44: a press on the small window, the pill or the pick's overlay brings Hide in
// front, and the window going then hands the keyboard to Hide's main window and brings it forward. `away` gives the
// keyboard back to the app the operator was in, with Hide's own windows left where they stood.

type Win = { name: string; focusable: boolean; destroyed: boolean };
function world(platform: NodeJS.Platform = "darwin") {
  const steps: string[] = [];
  const events = new Map<string, (...args: unknown[]) => void>();
  const main: Win = { name: "main", focusable: true, destroyed: false };
  const small: Win = { name: "small", focusable: true, destroyed: false };
  const pill: Win = { name: "pill", focusable: true, destroyed: false };
  let pointer: Win | null = null;
  let focused: Win | null = null;
  const later: (() => void)[] = [];
  const as = (one: Win) => ({ isDestroyed: () => one.destroyed, isFocusable: () => one.focusable, setFocusable: (on: boolean) => { one.focusable = on; steps.push(`${one.name}:${on ? "focusable" : "unfocusable"}`); }, _: one }) as unknown as BrowserWindow;
  const views = new Map([main, small, pill].map((one) => [one, as(one)]));
  const home = new KeyboardHome({
    platform,
    app: { on: (event: string, run: (...args: unknown[]) => void) => events.set(event, run), hide: () => steps.push("hide") } as never,
    windows: () => [...views.values()],
    focused: () => (focused ? views.get(focused)! : null),
    ours: (window) => (window as unknown as { _: Win })._ !== main,
    pointerOnOurs: () => pointer !== null && pointer !== main,
    unhide: () => steps.push("unhide"),
    later: (run) => later.push(run),
    log: { event: () => undefined },
  });
  const settle = () => later.splice(0).forEach((run) => run());
  /** `window` takes the keyboard with the pointer on `at`. */
  const focus = (window: Win, at: Win | null = window) => {
    pointer = at;
    if (focused) events.get("browser-window-blur")?.({}, views.get(focused));
    focused = window;
    events.get("browser-window-focus")?.({}, views.get(window));
    settle();
  };
  /** The keyboard went to another app. */
  const leave = () => {
    if (focused) events.get("browser-window-blur")?.({}, views.get(focused));
    focused = null;
    settle();
  };
  return { home, steps, focus, leave, settle, main, small, pill };
}

describe("KeyboardHome", () => {
  it("gives the keyboard back to the app the operator was in after a press on a small window, once what goes away on its own went, its main window unable to take it meanwhile", async () => {
    const { home, steps, focus, settle, main, small } = world();
    focus(small);
    home.pressed();
    expect(home.handsToHide).toBe(true);
    let parked: () => void = () => undefined;
    const pending = new Promise<void>((resolve) => (parked = resolve));
    home.away(() => steps.push("take"), () => pending);
    await Promise.resolve();
    expect(steps).toEqual(["main:unfocusable", "take"]);
    parked();
    await new Promise((resolve) => setImmediate(resolve));
    expect(steps).toEqual(["main:unfocusable", "take", "hide"]);
    settle();
    expect(steps.slice(3)).toEqual(["main:focusable", "unhide"]);
    expect([main.focusable, small.focusable, home.handsToHide]).toEqual([true, true, false]);
  });

  it("keeps to the press on the pick's overlay, which hands the main window the keyboard a moment", () => {
    const { home, focus, main, small, pill } = world();
    focus(small);
    home.pressed();
    // The overlay's press: the main window has the keyboard while the pointer is on the overlay, then the small window.
    focus(main, pill);
    focus(small);
    expect(home.handsToHide).toBe(true);
  });

  it("just takes the window away with no press, when the operator was in Hide's own window, once the keyboard left Hide, and off macOS", () => {
    const unpressed = world();
    unpressed.focus(unpressed.small);
    unpressed.home.away(() => unpressed.steps.push("take"));
    expect(unpressed.steps).toEqual(["take"]);

    // In Hide's window, the operator pressed the chord and clicked the small window: the keyboard goes back to Hide's window.
    const inHide = world();
    inHide.focus(inHide.main, null);
    inHide.focus(inHide.small);
    inHide.home.pressed();
    expect(inHide.home.handsToHide).toBe(false);

    // The operator went to another app after the press on the pill.
    const left = world();
    left.focus(left.pill);
    left.home.pressed();
    left.leave();
    expect(left.home.handsToHide).toBe(false);

    const windows = world("win32");
    windows.focus(windows.small);
    windows.home.pressed();
    windows.home.away(() => windows.steps.push("take"));
    expect(windows.steps).toEqual(["take"]);
  });

  it("comes back when what it takes away throws, and leaves a window that went meanwhile alone", async () => {
    const { home, steps, focus, settle, main, pill } = world();
    focus(pill);
    home.pressed();
    expect(() => home.away(() => { throw new Error("gone"); })).toThrow("gone");
    await new Promise((resolve) => setImmediate(resolve));
    main.destroyed = true;
    settle();
    expect(steps).toEqual(["main:unfocusable", "hide", "unhide"]);
  });
});
