import { describe, expect, it } from "vitest";
import { lastWindowClosed, staysWithoutWindow, watchLastWindow } from "./resident";

type Fake = { name: string; destroyed: boolean; hidden?: boolean; overlay?: boolean; isDestroyed(): boolean };
const window = (name: string, extra: Partial<Fake> = {}): Fake => ({ name, destroyed: false, ...extra, isDestroyed() { return this.destroyed; } });
// As `AskHost.owns`: an overlay always, the small window while it is hidden.
const own = (w: Fake) => w.overlay === true || (w.name === "ask" && w.hidden === true);

describe("the app's last window", () => {
  it("closes when the main window closes, however many of the pick's windows wait hidden", () => {
    const main = window("main");
    const windows = [main, window("overlay-1", { overlay: true }), window("overlay-2", { overlay: true }), window("ask", { hidden: true })];
    expect(lastWindowClosed(windows, own)).toBe(false);
    main.destroyed = true;
    expect(lastWindowClosed(windows, own)).toBe(true);
  });

  it("is not closed while the small window shows an answer, and is once it hides", () => {
    const ask = window("ask", { hidden: false });
    const windows = [window("main", { destroyed: true }), window("overlay-1", { overlay: true }), ask];
    expect(lastWindowClosed(windows, own)).toBe(false);
    ask.hidden = true;
    expect(lastWindowClosed(windows, own)).toBe(true);
  });
});

describe("the last window's wiring", () => {
  type Win = { name: string; destroyed: boolean; hidden?: boolean; overlay?: boolean; isDestroyed(): boolean; on(event: "closed", listener: () => void): void; close(): void };
  function setup(updateReady: boolean, stays = true) {
    const listeners = new Map<string, (...args: unknown[]) => void>();
    const app = { on: (event: string, listener: (...args: unknown[]) => void) => listeners.set(event, listener) };
    const windows: Win[] = [];
    const make = (name: string, extra: Partial<Win> = {}): Win => {
      let closed = () => undefined as void;
      const made: Win = { name, destroyed: false, ...extra, isDestroyed() { return this.destroyed; }, on: (_event, listener) => (closed = listener), close() { this.destroyed = true; closed(); } };
      windows.push(made);
      listeners.get("browser-window-created")!({}, made);
      return made;
    };
    const quits: string[] = [];
    const owns = (w: Win) => w.overlay === true || (w.name === "ask" && w.hidden === true);
    const stay = { now: stays };
    const check = watchLastWindow(app as never, () => windows, owns, () => stay.now, () => updateReady, () => quits.push("quit"), (run) => run());
    return { make, quits, check, listeners, stay };
  }

  it("quits to install a ready update when the main window closes while the pick's hidden windows are alive", () => {
    const { make, quits } = setup(true);
    const main = make("main");
    make("overlay", { overlay: true });
    make("ask", { hidden: true });
    main.close();
    expect(quits).toEqual(["quit"]);
  });

  it("waits while the small window shows an answer, and quits once it hides", () => {
    const { make, quits, check } = setup(true);
    const main = make("main");
    const ask = make("ask", { hidden: false });
    main.close();
    expect(quits).toEqual([]);
    ask.hidden = true;
    check();
    expect(quits).toEqual(["quit"]);
  });

  it("keeps the app running with no window and no ready update, and listens to Electron's last-window event so it does not quit by itself", () => {
    const { make, quits, listeners } = setup(false);
    make("main").close();
    expect(quits).toEqual([]);
    expect(listeners.has("window-all-closed")).toBe(true);
  });

  // Operator, 2026-12-15: only the hotkey keeps the app on Windows and Linux.
  it("quits when the last window closes where the app does not stay, and at once when the hotkey goes off with no window open", () => {
    const { make, quits } = setup(false, false);
    const main = make("main");
    make("overlay", { overlay: true });
    main.close();
    expect(quits).toEqual(["quit"]);
    const on = setup(false, true);
    on.make("main").close();
    expect(on.quits).toEqual([]);
    on.stay.now = false;
    on.check();
    expect(on.quits).toEqual(["quit"]);
  });
});

describe("whether the app stays with no window", () => {
  it("stays on macOS always, and on Windows and Linux only while the hotkey is on", () => {
    expect([staysWithoutWindow("darwin", false), staysWithoutWindow("win32", false), staysWithoutWindow("linux", false), staysWithoutWindow("win32", true), staysWithoutWindow("linux", true)]).toEqual([true, false, false, true, true]);
  });
});
