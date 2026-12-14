// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import {
  CUSTOM_APPEARANCE_STORAGE_KEY,
  DEFAULT_CUSTOM_APPEARANCE,
  TERMINAL_LINE_HEIGHT_MAX,
  TERMINAL_LINE_HEIGHT_MIN,
  applyCustomAppearance,
  normalizeCustomAppearance,
  parseColorCode,
  readCustomAppearance,
  usableCustomColor,
  usableTerminalLineHeight,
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
  it("keeps a terminal line height in 1 to 1.6 in steps of 0.05, a color to #rrggbb, and treats anything else as not chosen", () => {
    expect(usableTerminalLineHeight(1.35)).toBe(1.35);
    expect(usableTerminalLineHeight(1.22)).toBe(1.2);
    expect(usableTerminalLineHeight(0.8)).toBe(TERMINAL_LINE_HEIGHT_MIN);
    expect(usableTerminalLineHeight(9)).toBe(TERMINAL_LINE_HEIGHT_MAX);
    expect(usableTerminalLineHeight("tall")).toBeNull();
    expect(usableTerminalLineHeight(Number.NaN)).toBeNull();

    expect(usableCustomColor("#1B1916")).toBe("#1b1916");
    expect(usableCustomColor("red")).toBeNull();
    expect(usableCustomColor("#fff")).toBeNull();
  });

  it("reads a typed color code in its three spellings and refuses the rest", () => {
    expect(parseColorCode("#1B1916")).toBe("#1b1916");
    expect(parseColorCode("1b1916")).toBe("#1b1916");
    expect(parseColorCode(" #fa0 ")).toBe("#ffaa00");
    expect(parseColorCode("nope")).toBeNull();
    expect(parseColorCode("#12345")).toBeNull();
    expect(parseColorCode("")).toBeNull();
  });

  it("stores a choice, drops a stored value it cannot use, and removes the key when nothing is chosen", () => {
    const storage = memoryStorage();
    const chosen = normalizeCustomAppearance({ terminalLineHeight: 1.25, backgroundHex: "#18191C", foregroundHex: "#EBE8E3" });
    expect(chosen).toEqual({ terminalLineHeight: 1.25, backgroundHex: "#18191c", foregroundHex: "#ebe8e3" });
    writeCustomAppearance(chosen, storage);
    expect(readCustomAppearance(storage)).toEqual(chosen);

    storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, JSON.stringify({ terminalLineHeight: "x", backgroundHex: "blue", foregroundHex: "#ebe8e3" }));
    expect(readCustomAppearance(storage)).toEqual({ terminalLineHeight: null, backgroundHex: null, foregroundHex: "#ebe8e3" });
    storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, "{not json");
    expect(readCustomAppearance(storage)).toEqual(DEFAULT_CUSTOM_APPEARANCE);

    writeCustomAppearance(DEFAULT_CUSTOM_APPEARANCE, storage);
    expect(storage.getItem(CUSTOM_APPEARANCE_STORAGE_KEY)).toBeNull();
  });

  it("sets the chosen colors on the root and leaves every other property unset, so the defaults draw as designed", () => {
    const root = document.createElement("html");
    applyCustomAppearance(DEFAULT_CUSTOM_APPEARANCE, root);
    expect(root.getAttribute("style") ?? "").toBe("");

    applyCustomAppearance({ terminalLineHeight: 1.3, backgroundHex: "#18191c", foregroundHex: "#e4e2dd" }, root);
    expect(root.style.getPropertyValue("--background")).toBe("#18191c");
    expect(root.style.getPropertyValue("--card")).toContain("#18191c");
    expect(root.style.getPropertyValue("--foreground")).toBe("#e4e2dd");
    // The paired text tokens are var(--foreground), so they are not set here; the line height is the terminals', not a property.
    expect(root.style.getPropertyValue("--card-foreground")).toBe("");
    expect(root.style.length).toBe(6);

    applyCustomAppearance({ terminalLineHeight: null, backgroundHex: null, foregroundHex: "#e4e2dd" }, root);
    expect(root.style.getPropertyValue("--background")).toBe("");
    expect(root.style.getPropertyValue("--card")).toBe("");
    expect(root.style.getPropertyValue("--foreground")).toBe("#e4e2dd");
  });
});
