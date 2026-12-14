import { describe, expect, it } from "vitest";
import { lastWindowClosed } from "./resident";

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
