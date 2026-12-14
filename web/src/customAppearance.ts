// The reader's own background color, text color and terminal line height for
// this browser. They live in localStorage, not in the core's ui_state: they
// change how this window draws, not anything another device or an agent
// should see. `App.tsx` applies the colors as CSS custom properties on the
// document root and the line height to the terminals; with none chosen
// nothing is set and everything draws as it always did.

import { useSyncExternalStore } from "react";

export const CUSTOM_APPEARANCE_STORAGE_KEY = "hide.custom_appearance.v1";

export type CustomAppearance = {
  /** The terminals' line height as a multiple of the character box, or null for 1. */
  terminalLineHeight: number | null;
  backgroundHex: string | null;
  foregroundHex: string | null;
};

/**
 * The terminal line height range. 1 is the cell xterm draws by default and
 * what `cellBox` takes as its own; xterm does not draw below it, since a
 * shorter cell cuts glyphs. 1.6 is as loose as a terminal stays readable,
 * and 0.05 is one to two device pixels of cell height at the usual sizes, so
 * each step shows.
 */
export const TERMINAL_LINE_HEIGHT_MIN = 1;
export const TERMINAL_LINE_HEIGHT_MAX = 1.6;
export const TERMINAL_LINE_HEIGHT_STEP = 0.05;
export const TERMINAL_LINE_HEIGHT_DEFAULT = 1;

export const DEFAULT_CUSTOM_APPEARANCE: CustomAppearance = {
  terminalLineHeight: null,
  backgroundHex: null,
  foregroundHex: null,
};

const HEX_COLOR = /^#[0-9a-f]{6}$/i;

/** A chosen terminal line height kept inside the slider's range, in steps of 0.05, or null for none. */
export function usableTerminalLineHeight(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value)) return null;
  const clamped = Math.min(TERMINAL_LINE_HEIGHT_MAX, Math.max(TERMINAL_LINE_HEIGHT_MIN, value));
  return Math.round(clamped * 20) / 20;
}

/** A stored `#rrggbb`, lower-cased, or null for anything else. */
export function usableCustomColor(value: unknown): string | null {
  return typeof value === "string" && HEX_COLOR.test(value.trim()) ? value.trim().toLowerCase() : null;
}

/**
 * A color typed as a code: `#rrggbb`, `rrggbb` or the short `#rgb`. It saves
 * on Enter or on leaving the field; anything else returns to the color in use.
 */
export function parseColorCode(text: string): string | null {
  const value = text.trim().replace(/^#/, "").toLowerCase();
  if (/^[0-9a-f]{6}$/.test(value)) return `#${value}`;
  if (/^[0-9a-f]{3}$/.test(value)) return `#${[...value].map((digit) => digit + digit).join("")}`;
  return null;
}

export function normalizeCustomAppearance(raw: unknown): CustomAppearance {
  if (!raw || typeof raw !== "object") return DEFAULT_CUSTOM_APPEARANCE;
  const record = raw as Record<string, unknown>;
  return {
    terminalLineHeight: usableTerminalLineHeight(record.terminalLineHeight),
    backgroundHex: usableCustomColor(record.backgroundHex),
    foregroundHex: usableCustomColor(record.foregroundHex),
  };
}

export function hasCustomAppearanceOverride(prefs: CustomAppearance): boolean {
  return prefs.terminalLineHeight !== null || prefs.backgroundHex !== null || prefs.foregroundHex !== null;
}

function browserStorage(): Storage | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

export function readCustomAppearance(storage: Storage | null = browserStorage()): CustomAppearance {
  if (!storage) return DEFAULT_CUSTOM_APPEARANCE;
  try {
    const raw = storage.getItem(CUSTOM_APPEARANCE_STORAGE_KEY);
    return raw ? normalizeCustomAppearance(JSON.parse(raw)) : DEFAULT_CUSTOM_APPEARANCE;
  } catch {
    return DEFAULT_CUSTOM_APPEARANCE;
  }
}

export function writeCustomAppearance(next: CustomAppearance, storage: Storage | null = browserStorage()): void {
  if (!storage) return;
  try {
    if (!hasCustomAppearanceOverride(next)) storage.removeItem(CUSTOM_APPEARANCE_STORAGE_KEY);
    else storage.setItem(CUSTOM_APPEARANCE_STORAGE_KEY, JSON.stringify(next));
  } catch {
    // The choice stays in memory when storage is unavailable or full.
  }
}

/**
 * The surfaces a custom background lifts into, each the background mixed
 * toward the text color by the share the Neutral and Hide dark and light
 * steps are apart (`design/tokens.json`), so a custom ground keeps the same
 * layering. Floating surfaces (menus, popovers) keep the theme's own.
 */
const SURFACE_MIX: readonly (readonly [string, number])[] = [
  ["--sidebar", 4],
  ["--card", 7],
  ["--dialog", 7],
  ["--muted", 7],
];

/**
 * Sets the chosen colors as inline custom properties on `root`, which outrank
 * the theme classes' tokens, and removes the ones that are not chosen so the
 * tokens draw again. Terminals and editors read the same properties when
 * `applyTerminalTheme` and `applyEditorTheme` run after this.
 *
 * A text color sets `--foreground` alone: `--card-foreground` and the other
 * paired text tokens are `var(--foreground)` and follow it.
 */
export function applyCustomAppearance(prefs: CustomAppearance, root: HTMLElement = document.documentElement): void {
  const style = root.style;

  if (prefs.backgroundHex) {
    style.setProperty("--background", prefs.backgroundHex);
    for (const [name, share] of SURFACE_MIX) {
      style.setProperty(name, `color-mix(in oklab, ${prefs.backgroundHex} ${100 - share}%, var(--foreground))`);
    }
  } else {
    style.removeProperty("--background");
    for (const [name] of SURFACE_MIX) style.removeProperty(name);
  }

  if (prefs.foregroundHex) style.setProperty("--foreground", prefs.foregroundHex);
  else style.removeProperty("--foreground");
}

/** `#rrggbb` for 8-bit channels. */
export function rgbHex(red: number, green: number, blue: number): string {
  return `#${[red, green, blue].map((channel) => Math.round(channel).toString(16).padStart(2, "0")).join("")}`;
}

/**
 * The `#rrggbb` a color token draws now, for a picker to start from. A token
 * that does not compute to a hex is read back from an element painted with
 * it; black when nothing can be read, the color input's own empty value.
 */
export function computedCssHex(variable: "--background" | "--foreground"): string {
  if (typeof window === "undefined") return rgbHex(0, 0, 0);
  const value = getComputedStyle(document.documentElement).getPropertyValue(variable).trim();
  if (HEX_COLOR.test(value)) return value.toLowerCase();
  const probe = document.createElement("span");
  probe.style.color = `var(${variable})`;
  document.documentElement.appendChild(probe);
  const painted = getComputedStyle(probe).color;
  probe.remove();
  const channels = /^rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(painted);
  return channels ? rgbHex(Number(channels[1]), Number(channels[2]), Number(channels[3])) : rgbHex(0, 0, 0);
}

const listeners = new Set<() => void>();
let snapshot: CustomAppearance = readCustomAppearance();
let storageListening = false;

function sameAppearance(a: CustomAppearance, b: CustomAppearance): boolean {
  return a.terminalLineHeight === b.terminalLineHeight && a.backgroundHex === b.backgroundHex && a.foregroundHex === b.foregroundHex;
}

function notify() {
  for (const listener of listeners) listener();
}

/** Another window of this browser changed the choice: follow it. */
function ensureStorageListener() {
  if (storageListening || typeof window === "undefined") return;
  storageListening = true;
  window.addEventListener("storage", (event) => {
    if (event.key !== null && event.key !== CUSTOM_APPEARANCE_STORAGE_KEY) return;
    const next = readCustomAppearance();
    if (sameAppearance(snapshot, next)) return;
    snapshot = next;
    notify();
  });
}

function commit(patch: Partial<CustomAppearance>) {
  const next = normalizeCustomAppearance({ ...snapshot, ...patch });
  if (sameAppearance(snapshot, next)) return;
  snapshot = next;
  writeCustomAppearance(next);
  notify();
}

/** `null` returns the terminals' line height to 1. */
export function setCustomTerminalLineHeight(terminalLineHeight: number | null): void {
  commit({ terminalLineHeight });
}

export function setCustomBackground(backgroundHex: string | null): void {
  commit({ backgroundHex });
}

export function setCustomForeground(foregroundHex: string | null): void {
  commit({ foregroundHex });
}

export function resetCustomAppearance(): void {
  commit(DEFAULT_CUSTOM_APPEARANCE);
}

export function useCustomAppearance(): CustomAppearance {
  ensureStorageListener();
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => snapshot,
    () => DEFAULT_CUSTOM_APPEARANCE,
  );
}
