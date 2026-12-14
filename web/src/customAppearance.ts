// The reader's own colors, markdown font and terminal line height for this
// browser, in two sections that the settings draw as two groups: `ui` (the
// app's background and text color, the markdown views' font) and `terminal`
// (its line height and colors). They live in localStorage, not in the core's
// ui_state: they change how this window draws, not anything another device
// or an agent should see. The terminal's font and size are the core's, as
// they were (`ui_state.terminal_font_family`, `terminal_font_size`); only
// what the core never had is kept here. `App.tsx` applies the colors and the
// font as CSS custom properties on the document root and the line height to
// the terminals; with none chosen nothing is set and everything draws as it
// always did.

import { useSyncExternalStore } from "react";

export const CUSTOM_APPEARANCE_STORAGE_KEY = "hide.custom_appearance.v1";

/** The markdown views' font choices, each a stack that ends in the families the app already ships. */
export type MarkdownFontId = "default" | "pretendard" | "inter" | "sf-pro" | "apple-sd-gothic";

export const MARKDOWN_FONT_CHOICES: readonly MarkdownFontId[] = ["default", "pretendard", "inter", "sf-pro", "apple-sd-gothic"];

/** `default` is no stack: the views keep `--font-sans`. */
export const MARKDOWN_FONT_STACKS: Record<MarkdownFontId, string | null> = {
  default: null,
  pretendard: 'Pretendard, Inter, "Apple SD Gothic Neo", -apple-system, system-ui, sans-serif',
  inter: 'Inter, Pretendard, "Apple SD Gothic Neo", -apple-system, system-ui, sans-serif',
  "sf-pro": '-apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "Apple SD Gothic Neo", Pretendard, sans-serif',
  "apple-sd-gothic": '"Apple SD Gothic Neo", "AppleSDGothicNeo-Regular", -apple-system, Pretendard, sans-serif',
};

/** What the app draws with. A color is `#rrggbb`; null leaves the theme's own. */
export type UiAppearance = {
  backgroundHex: string | null;
  foregroundHex: string | null;
  markdownFont: MarkdownFontId;
};

/** What the terminals draw with. A color null follows the app's (`ui`), then the theme's. */
export type TerminalAppearance = {
  /** A multiple of the character box, or null for 1. */
  lineHeight: number | null;
  backgroundHex: string | null;
  foregroundHex: string | null;
};

export type CustomAppearance = {
  ui: UiAppearance;
  terminal: TerminalAppearance;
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
  ui: { backgroundHex: null, foregroundHex: null, markdownFont: "default" },
  terminal: { lineHeight: null, backgroundHex: null, foregroundHex: null },
};

const HEX_COLOR = /^#[0-9a-f]{6}$/i;

/** A chosen terminal line height kept inside the slider's range, in steps of 0.05, or null for none. */
export function usableTerminalLineHeight(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value)) return null;
  const clamped = Math.min(TERMINAL_LINE_HEIGHT_MAX, Math.max(TERMINAL_LINE_HEIGHT_MIN, value));
  return Math.round(clamped * 20) / 20;
}

export function usableMarkdownFont(value: unknown): MarkdownFontId {
  return typeof value === "string" && MARKDOWN_FONT_CHOICES.includes(value as MarkdownFontId) ? (value as MarkdownFontId) : "default";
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

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" ? (value as Record<string, unknown>) : {};
}

/**
 * The stored value as the two sections. Anything unusable is "not chosen". The
 * first shape of this record kept its fields flat (`backgroundHex`,
 * `foregroundHex`, `terminalLineHeight`); those are read as the app's colors
 * and the terminal's line height, so a choice made then is not lost.
 */
export function normalizeCustomAppearance(raw: unknown): CustomAppearance {
  const top = record(raw);
  const ui = record(top.ui);
  const terminal = record(top.terminal);
  return {
    ui: {
      backgroundHex: usableCustomColor(ui.backgroundHex ?? top.backgroundHex),
      foregroundHex: usableCustomColor(ui.foregroundHex ?? top.foregroundHex),
      markdownFont: usableMarkdownFont(ui.markdownFont),
    },
    terminal: {
      lineHeight: usableTerminalLineHeight(terminal.lineHeight ?? top.terminalLineHeight),
      backgroundHex: usableCustomColor(terminal.backgroundHex),
      foregroundHex: usableCustomColor(terminal.foregroundHex),
    },
  };
}

export function hasCustomAppearanceOverride(prefs: CustomAppearance): boolean {
  const { ui, terminal } = prefs;
  return ui.backgroundHex !== null || ui.foregroundHex !== null || ui.markdownFont !== "default"
    || terminal.lineHeight !== null || terminal.backgroundHex !== null || terminal.foregroundHex !== null;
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
 * Sets what is chosen as inline custom properties on `root`, which outrank the
 * theme classes' tokens, and removes the ones that are not chosen so the
 * tokens draw again. Terminals and editors read the same properties when
 * `applyTerminalTheme` and `applyEditorTheme` run after this.
 *
 * The app's text color sets `--foreground` alone: `--card-foreground` and the
 * other paired text tokens are `var(--foreground)` and follow it. The terminal's
 * colors are their own properties (`--terminal-ground`, `--terminal-text`),
 * read ahead of `--background` and `--foreground`, so a terminal follows the
 * app's colors until its own are chosen. The terminal's line height is not a
 * property: `applyTerminalLineHeight` takes it.
 */
export function applyCustomAppearance(prefs: CustomAppearance, root: HTMLElement = document.documentElement): void {
  const style = root.style;
  const { ui, terminal } = prefs;

  if (ui.backgroundHex) {
    style.setProperty("--background", ui.backgroundHex);
    for (const [name, share] of SURFACE_MIX) {
      style.setProperty(name, `color-mix(in oklab, ${ui.backgroundHex} ${100 - share}%, var(--foreground))`);
    }
  } else {
    style.removeProperty("--background");
    for (const [name] of SURFACE_MIX) style.removeProperty(name);
  }

  if (ui.foregroundHex) style.setProperty("--foreground", ui.foregroundHex);
  else style.removeProperty("--foreground");

  const stack = MARKDOWN_FONT_STACKS[ui.markdownFont];
  if (stack) style.setProperty("--markdown-font", stack);
  else style.removeProperty("--markdown-font");

  if (terminal.backgroundHex) style.setProperty("--terminal-ground", terminal.backgroundHex);
  else style.removeProperty("--terminal-ground");
  if (terminal.foregroundHex) style.setProperty("--terminal-text", terminal.foregroundHex);
  else style.removeProperty("--terminal-text");
}

/** `#rrggbb` for 8-bit channels. */
export function rgbHex(red: number, green: number, blue: number): string {
  return `#${[red, green, blue].map((channel) => Math.round(channel).toString(16).padStart(2, "0")).join("")}`;
}

/**
 * The `#rrggbb` a color token draws now, for a picker to start from or a
 * swatch to take. A token
 * that does not compute to a hex is read back from an element painted with
 * it; black when nothing can be read, the color input's own empty value.
 */
export function computedCssHex(variable: string): string {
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

// Text tone: a 0–100 number for how light the text color is, measured as
// OKLCH lightness so equal steps look like equal steps. Changing the tone keeps
// the color's own hue and warmth (soft cream stays cream) and moves only its
// lightness; chroma is reduced only as far as sRGB needs to show it.
export const TEXT_TONE_MIN = 0;
export const TEXT_TONE_MAX = 100;

function srgbToLinear(channel: number): number {
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

function linearToSrgb(channel: number): number {
  return channel <= 0.0031308 ? channel * 12.92 : 1.055 * channel ** (1 / 2.4) - 0.055;
}

function hexToLinearRgb(hex: string): [number, number, number] {
  const value = hex.replace("#", "");
  return [0, 2, 4].map((at) => srgbToLinear(parseInt(value.slice(at, at + 2), 16) / 255)) as [number, number, number];
}

function linearRgbToOklab([r, g, b]: [number, number, number]): [number, number, number] {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function oklabToLinearRgb([lightness, a, b]: [number, number, number]): [number, number, number] {
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

function inGamut(rgb: [number, number, number]): boolean {
  return rgb.every((channel) => channel >= -1e-6 && channel <= 1 + 1e-6);
}

function linearRgbToHex(rgb: [number, number, number]): string {
  const byte = (channel: number) => Math.round(linearToSrgb(Math.min(1, Math.max(0, channel))) * 255);
  return `#${rgb.map((channel) => byte(channel).toString(16).padStart(2, "0")).join("")}`;
}

/** The 0–100 tone of a `#rrggbb` color (OKLCH lightness × 100, rounded). */
export function textToneOf(hex: string): number {
  return Math.round(linearRgbToOklab(hexToLinearRgb(hex))[0] * 100);
}

function hexAtLightness(a: number, b: number, lightness: number): string {
  const at = (scale: number) => oklabToLinearRgb([lightness, a * scale, b * scale]);
  if (inGamut(at(1))) return linearRgbToHex(at(1));
  let low = 0;
  let high = 1;
  for (let step = 0; step < 24; step += 1) {
    const mid = (low + high) / 2;
    if (inGamut(at(mid))) low = mid;
    else high = mid;
  }
  return linearRgbToHex(at(low));
}

/**
 * `hex` with its lightness set to `tone` (0–100), keeping its hue; chroma
 * shrinks only to stay inside sRGB. Near black one 8-bit step spans more than
 * a tone, so nearby lightnesses are tried until the result reads back as the
 * asked tone.
 */
export function withTextTone(hex: string, tone: number): string {
  const target = Math.min(TEXT_TONE_MAX, Math.max(TEXT_TONE_MIN, Math.round(tone)));
  const [, a, b] = linearRgbToOklab(hexToLinearRgb(hex));
  const first = hexAtLightness(a, b, target / 100);
  if (textToneOf(first) === target) return first;
  for (let offset = 1; offset <= 6; offset += 1) {
    for (const sign of [1, -1]) {
      const lightness = Math.min(1, Math.max(0, (target + (sign * offset) / 10) / 100));
      const candidate = hexAtLightness(a, b, lightness);
      if (textToneOf(candidate) === target) return candidate;
    }
  }
  return first;
}

const listeners = new Set<() => void>();
let snapshot: CustomAppearance = readCustomAppearance();
let storageListening = false;

function sameAppearance(a: CustomAppearance, b: CustomAppearance): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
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

function commit(next: CustomAppearance) {
  const normalized = normalizeCustomAppearance(next);
  if (sameAppearance(snapshot, normalized)) return;
  snapshot = normalized;
  writeCustomAppearance(normalized);
  notify();
}

function setUi(patch: Partial<UiAppearance>) {
  commit({ ...snapshot, ui: { ...snapshot.ui, ...patch } });
}

function setTerminal(patch: Partial<TerminalAppearance>) {
  commit({ ...snapshot, terminal: { ...snapshot.terminal, ...patch } });
}

/** The app's background color; null leaves the theme's. */
export function setUiBackground(backgroundHex: string | null): void {
  setUi({ backgroundHex });
}

/** The app's text color; null leaves the theme's. */
export function setUiForeground(foregroundHex: string | null): void {
  setUi({ foregroundHex });
}

export function setMarkdownFont(markdownFont: MarkdownFontId): void {
  setUi({ markdownFont });
}

/** `null` returns the terminals' line height to 1. */
export function setTerminalLineHeight(lineHeight: number | null): void {
  setTerminal({ lineHeight });
}

export function setTerminalBackground(backgroundHex: string | null): void {
  setTerminal({ backgroundHex });
}

export function setTerminalForeground(foregroundHex: string | null): void {
  setTerminal({ foregroundHex });
}

export function resetUiAppearance(): void {
  commit({ ...snapshot, ui: DEFAULT_CUSTOM_APPEARANCE.ui });
}

export function resetTerminalAppearance(): void {
  commit({ ...snapshot, terminal: DEFAULT_CUSTOM_APPEARANCE.terminal });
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
