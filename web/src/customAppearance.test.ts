// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import {
  CUSTOM_APPEARANCE_STORAGE_KEY,
  DEFAULT_CUSTOM_APPEARANCE,
  MARKDOWN_FONT_STACKS,
  TERMINAL_LINE_HEIGHT_MAX,
  TERMINAL_LINE_HEIGHT_MIN,
  applyCustomAppearance,
  hasCustomAppearanceOverride,
  normalizeCustomAppearance,
  parseColorCode,
  readCustomAppearance,
  textToneOf,
  usableCustomColor,
  usableMarkdownFont,
  usableTerminalLineHeight,
  withTextTone,
  writeCustomAppearance,
} from "./customAppearance";

function memoryStorage(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (key) => map.get(key) ?? null,
    key: (index) => [...map.keys()][index] ?? null,
    removeItem: (key) => void map.delete(key),
    setItem: (key, value) => void map.set(key, value),
  };
}

describe("customAppearance", () => {
  it("keeps a terminal line height in 1 to 1.6 in steps of 0.05, a color to #rrggbb, a font to the list, and treats anything else as not chosen", () => {
    expect(usableTerminalLineHeight(1.35)).toBe(1.35);
    expect(usableTerminalLineHeight(1.22)).toBe(1.2);
    expect(usableTerminalLineHeight(0.8)).toBe(TERMINAL_LINE_HEIGHT_MIN);
    expect(usableTerminalLineHeight(9)).toBe(TERMINAL_LINE_HEIGHT_MAX);
    expect(usableTerminalLineHeight("tall")).toBeNull();
    expect(usableTerminalLineHeight(Number.NaN)).toBeNull();

    expect(usableCustomColor("#1B1916")).toBe("#1b1916");
    expect(usableCustomColor("red")).toBeNull();
    expect(usableCustomColor("#fff")).toBeNull();

    expect(usableMarkdownFont("pretendard")).toBe("pretendard");
    expect(usableMarkdownFont("comic")).toBe("default");
  });

  it("reads a typed color code in its three spellings and refuses the rest", () => {
    expect(parseColorCode("#1B1916")).toBe("#1b1916");
    expect(parseColorCode("1b1916")).toBe("#1b1916");
    expect(parseColorCode(" #fa0 ")).toBe("#ffaa00");
    expect(parseColorCode("nope")).toBeNull();
    expect(parseColorCode("#12345")).toBeNull();
    expect(parseColorCode("")).toBeNull();
  });

  it("stores the two sections under their own names, drops a stored value it cannot use, and removes the key when nothing is chosen", () => {
    const storage = memoryStorage();
    const chosen = normalizeCustomAppearance({
      ui: { backgroundHex: "#18191C", foregroundHex: "#EBE8E3", markdownFont: "inter" },
      terminal: { lineHeight: 1.25, backgroundHex: "#000000", foregroundHex: "#DDDDDD" },
    });
    expect(chosen).toEqual({
      ui: { backgroundHex: "#18191c", foregroundHex: "#ebe8e3", markdownFont: "inter" },
      terminal: { lineHeight: 1.25, backgroundHex: "#000000", foregroundHex: "#dddddd" },
    });
    writeCustomAppearance(chosen, storage);
    expect(Object.keys(JSON.parse(storage.getItem(CUSTOM_APPEARANCE_STORAGE_KEY)!))).toEqual(["ui", "terminal"]);
    expect(readCustomAppearance(storage)).toEqual(chosen);

    storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, JSON.stringify({ ui: { backgroundHex: "blue", foregroundHex: "#ebe8e3" }, terminal: { lineHeight: "x" } }));
    expect(readCustomAppearance(storage).ui).toEqual({ backgroundHex: null, foregroundHex: "#ebe8e3", markdownFont: "default" });
    expect(readCustomAppearance(storage).terminal.lineHeight).toBeNull();
    storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, "{not json");
    expect(readCustomAppearance(storage)).toEqual(DEFAULT_CUSTOM_APPEARANCE);

    writeCustomAppearance(DEFAULT_CUSTOM_APPEARANCE, storage);
    expect(storage.getItem(CUSTOM_APPEARANCE_STORAGE_KEY)).toBeNull();
    expect(hasCustomAppearanceOverride(DEFAULT_CUSTOM_APPEARANCE)).toBe(false);
  });

  it("reads the first, flat shape of the record as the app's colors and the terminal's line height, so a choice made then is kept", () => {
    const storage = memoryStorage();
    storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, JSON.stringify({ terminalLineHeight: 1.3, backgroundHex: "#101010", foregroundHex: "#efefef" }));
    expect(readCustomAppearance(storage)).toEqual({
      ui: { backgroundHex: "#101010", foregroundHex: "#efefef", markdownFont: "default" },
      terminal: { lineHeight: 1.3, backgroundHex: null, foregroundHex: null },
    });
  });

  it("sets what is chosen on the root and leaves every other property unset, so the defaults draw as designed", () => {
    const root = document.createElement("html");
    applyCustomAppearance(DEFAULT_CUSTOM_APPEARANCE, root);
    expect(root.getAttribute("style") ?? "").toBe("");

    applyCustomAppearance({
      ui: { backgroundHex: "#18191c", foregroundHex: "#e4e2dd", markdownFont: "pretendard" },
      terminal: { lineHeight: 1.3, backgroundHex: "#000000", foregroundHex: "#cccccc" },
    }, root);
    expect(root.style.getPropertyValue("--background")).toBe("#18191c");
    expect(root.style.getPropertyValue("--card")).toContain("#18191c");
    expect(root.style.getPropertyValue("--foreground")).toBe("#e4e2dd");
    expect(root.style.getPropertyValue("--markdown-font")).toBe(MARKDOWN_FONT_STACKS.pretendard);
    expect(root.style.getPropertyValue("--terminal-ground")).toBe("#000000");
    expect(root.style.getPropertyValue("--terminal-text")).toBe("#cccccc");
    // The paired text tokens are var(--foreground), so they are not set here; the line height is the terminals', not a property.
    expect(root.style.getPropertyValue("--card-foreground")).toBe("");
    expect(root.style.length).toBe(9);

    applyCustomAppearance({
      ui: { backgroundHex: null, foregroundHex: "#e4e2dd", markdownFont: "default" },
      terminal: { lineHeight: 1.3, backgroundHex: null, foregroundHex: null },
    }, root);
    expect(root.style.getPropertyValue("--background")).toBe("");
    expect(root.style.getPropertyValue("--card")).toBe("");
    expect(root.style.getPropertyValue("--markdown-font")).toBe("");
    expect(root.style.getPropertyValue("--terminal-ground")).toBe("");
    expect(root.style.getPropertyValue("--terminal-text")).toBe("");
    expect(root.style.getPropertyValue("--foreground")).toBe("#e4e2dd");
  });
});

describe("text tone", () => {
  // Below about tone 7 sRGB has no 8-bit color but black, so the exact round
  // trip is checked over the range text uses.
  it("reads a tone and sets it back to the same number over the range text uses", () => {
    for (const hex of ["#f3f3f5", "#e7e4df", "#12171b", "#8a8f98"]) {
      for (let tone = 10; tone <= 99; tone += 1) expect(textToneOf(withTextTone(hex, tone))).toBe(tone);
    }
  });

  it("keeps the color's hue: a warm cream stays warmer (more red than blue) when it is darkened", () => {
    const darker = withTextTone("#e7e4df", 60);
    const [r, , b] = [1, 3, 5].map((at) => parseInt(darker.slice(at, at + 2), 16)) as [number, number, number];
    expect(r).toBeGreaterThan(b);
  });

  it("keeps a tone in 0 to 100", () => {
    expect(textToneOf(withTextTone("#e7e4df", 250))).toBe(100);
    expect(textToneOf(withTextTone("#e7e4df", -5))).toBeLessThanOrEqual(1);
  });
});
