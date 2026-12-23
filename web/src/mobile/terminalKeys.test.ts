import { expect, it } from "vitest";
import { DEFAULT_KEYS, keyLabel, keyRows, movedKey, typedKey, withHeld } from "./terminalKeys";

it("writes a key with its modifiers by the name the computer takes, and none for one no terminal has", () => {
  expect(withHeld(["ctrl"], "r")).toBe("ctrl+r");
  // The phone's keyboard capitalizes the first letter by itself; only ⇧ makes a capital.
  expect(withHeld(["alt"], "X")).toBe("alt+x");
  expect(withHeld(["shift", "alt"], "x")).toBe("alt+shift+x");
  expect(withHeld(["ctrl"], "left")).toBe("ctrl+left");
  // The names the first computers took stay.
  expect(withHeld(["ctrl"], "c")).toBe("ctrl_c");
  expect(withHeld(["shift"], "tab")).toBe("shift_tab");
  expect(withHeld(["alt"], "shift_tab")).toBe("alt+shift+tab");
  expect(withHeld([], "ctrl+r")).toBe("ctrl+r");
  expect([withHeld(["ctrl"], "1"), withHeld(["alt"], "é"), withHeld([], "r")]).toEqual([null, null, null]);
});

it("labels every key in as few signs as a keycap holds", () => {
  expect(["ctrl", "shift_tab", "ctrl_c", "alt+shift+x", "ctrl+left", "pageup"].map(keyLabel)).toEqual(["Ctrl", "⇧Tab", "Ctrl-C", "Alt-⇧X", "Ctrl-←", "PgUp"]);
});

it("reads the one character typed in the field, on a Korean keyboard by its place, and a new line as Enter", () => {
  expect(typedKey("", "r")).toBe("r");
  expect(typedKey("git  log", "git x log")).toBe("x");
  expect(typedKey("", "ㄱ")).toBe("r");
  expect(typedKey("a", "a\n")).toBe("enter");
  expect(typedKey("ab", "a")).toBeNull();
});

it("lays the chosen keys six to a row, and an older computer's as they were before a row could be chosen", () => {
  expect(keyRows(DEFAULT_KEYS, true)).toEqual([["ctrl", "alt", "left", "up", "down", "right"], ["escape", "tab", "shift_tab", "ctrl_c", "arrows", "enter"]]);
  expect(keyRows(DEFAULT_KEYS, false)).toEqual([["left", "up", "down", "right"], ["escape", "tab", "shift_tab", "ctrl_c", "arrows", "enter"]]);
  // None of the chosen keys is one it takes: the first ones stand rather than no key at all.
  expect(keyRows(["ctrl+r", "arrows"], false)).toEqual(keyRows(DEFAULT_KEYS, false));
});

it("moves a key one place and stops at either end", () => {
  expect(movedKey(["a", "b", "c"], "c", -1)).toEqual(["a", "c", "b"]);
  expect(movedKey(["a", "b"], "a", -1)).toEqual(["a", "b"]);
});
