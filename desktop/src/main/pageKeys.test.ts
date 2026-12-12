import { describe, expect, it } from "vitest";
import { pressedPageKey } from "./pageKeys";

// The keys each system's browsers answer in a page (docs/browser-displays/page-behavior.md, Page keys).

const press = (code: string, mods: { meta?: boolean; control?: boolean; alt?: boolean; shift?: boolean } = {}, extra: { type?: string; isAutoRepeat?: boolean; isComposing?: boolean } = {}) =>
  ({ type: "keyDown", code, meta: false, control: false, alt: false, shift: false, isAutoRepeat: false, isComposing: false, ...mods, ...extra });

describe("pressedPageKey", () => {
  it("reads macOS's ⌘R, ⌘L, ⌘[ and ⌘]", () => {
    expect(pressedPageKey(press("KeyR", { meta: true }), "mac")).toBe("reload");
    expect(pressedPageKey(press("KeyL", { meta: true }), "mac")).toBe("address");
    expect(pressedPageKey(press("BracketLeft", { meta: true }), "mac")).toBe("back");
    expect(pressedPageKey(press("BracketRight", { meta: true }), "mac")).toBe("forward");
    // Ctrl is a terminal's there, and F5 no browser's.
    expect(pressedPageKey(press("KeyR", { control: true }), "mac")).toBeNull();
    expect(pressedPageKey(press("F5"), "mac")).toBeNull();
  });

  it("reads Windows' and Linux's Ctrl+R or F5, Ctrl+L or Alt+D, Alt+← and Alt+→", () => {
    expect(pressedPageKey(press("KeyR", { control: true }), "pc")).toBe("reload");
    expect(pressedPageKey(press("F5"), "pc")).toBe("reload");
    expect(pressedPageKey(press("KeyL", { control: true }), "pc")).toBe("address");
    expect(pressedPageKey(press("KeyD", { alt: true }), "pc")).toBe("address");
    expect(pressedPageKey(press("ArrowLeft", { alt: true }), "pc")).toBe("back");
    expect(pressedPageKey(press("ArrowRight", { alt: true }), "pc")).toBe("forward");
    expect(pressedPageKey(press("KeyR", { meta: true }), "pc")).toBeNull();
  });

  it("is none for another modifier, a held key, a key composing Korean or a release", () => {
    expect(pressedPageKey(press("KeyR", { meta: true, shift: true }), "mac")).toBeNull();
    expect(pressedPageKey(press("KeyL", { meta: true, alt: true }), "mac")).toBeNull();
    expect(pressedPageKey(press("KeyL", { control: true, shift: true }), "pc")).toBeNull();
    expect(pressedPageKey(press("KeyR", { meta: true }, { isAutoRepeat: true }), "mac")).toBeNull();
    expect(pressedPageKey(press("KeyR", { meta: true }, { isComposing: true }), "mac")).toBeNull();
    expect(pressedPageKey(press("KeyR", { meta: true }, { type: "keyUp" }), "mac")).toBeNull();
  });
});
