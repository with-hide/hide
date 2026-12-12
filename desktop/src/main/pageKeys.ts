// The keys every browser answers in its page, answered in a browser display's
// page the same way: reload, take the address field, go back and forward
// (docs/browser-displays/page-behavior.md, Page keys). Each system keeps its
// own browsers' keys, so Windows and Linux take Chrome's there and macOS
// Chrome's and Safari's.

import type { Input } from "electron";
import type { KeySystem } from "../../../web/src/shortcuts";

/** What a page key does: one of its toolbar's buttons, or its address field. */
export type PageKey = "reload" | "address" | "back" | "forward";

type Mods = { meta?: true; ctrl?: true; alt?: true };
type Binding = { code: string; mods: Mods; key: PageKey };

const KEYS: Readonly<Record<KeySystem, readonly Binding[]>> = {
  mac: [
    { code: "KeyR", mods: { meta: true }, key: "reload" },
    { code: "KeyL", mods: { meta: true }, key: "address" },
    { code: "BracketLeft", mods: { meta: true }, key: "back" },
    { code: "BracketRight", mods: { meta: true }, key: "forward" },
  ],
  pc: [
    { code: "KeyR", mods: { ctrl: true }, key: "reload" },
    { code: "F5", mods: {}, key: "reload" },
    { code: "KeyL", mods: { ctrl: true }, key: "address" },
    { code: "KeyD", mods: { alt: true }, key: "address" },
    { code: "ArrowLeft", mods: { alt: true }, key: "back" },
    { code: "ArrowRight", mods: { alt: true }, key: "forward" },
  ],
};

/**
 * The page key a key press is on `system`, or null. Only a first press counts
 * (a held key reloads once), and only with exactly its modifiers, so ⇧⌘R or
 * Ctrl+Shift+L stays whatever else it is; a key composing Korean is none.
 */
export function pressedPageKey(input: Pick<Input, "type" | "code" | "meta" | "control" | "alt" | "shift" | "isAutoRepeat" | "isComposing">, system: KeySystem): PageKey | null {
  if (input.type !== "keyDown" || input.isAutoRepeat || input.isComposing || input.shift) return null;
  const found = KEYS[system].find(({ code, mods }) => code === input.code && !!mods.meta === input.meta && !!mods.ctrl === input.control && !!mods.alt === input.alt);
  return found?.key ?? null;
}
