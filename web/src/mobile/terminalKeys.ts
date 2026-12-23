// The keys over the phone's terminal (with-hide/hide issue 3978): what a key is, which ones stand on the rows and in what order.
// One choice for every terminal this phone opens, of every computer, kept in this browser.
//
// A key is written as the computer takes it: one of the names `terminal_keys` stands for (`pane::engine_key` in hided), or a key with its modifiers first (`ctrl+r`, `alt+shift+x`,
// `home`; `chord_bytes` in hide-core/src/engine/keys.rs). `ctrl`, `alt` and `shift` alone hold for the next key, and `arrows` is ✥.

import type { TFunction } from "i18next";
import { create } from "zustand";
import type { MessageKey } from "../i18n/catalogs";

export const MODIFIERS = ["ctrl", "alt", "shift"] as const;
export type Modifier = (typeof MODIFIERS)[number];

/** What a computer before `terminal_keys` takes, and what one before `terminal_chords` does. */
export const FIRST_KEYS: readonly string[] = ["enter", "escape", "up", "down", "ctrl_c"];
const QUICK_KEYS: ReadonlySet<string> = new Set([...FIRST_KEYS, "tab", "shift_tab", "left", "right"]);

/** ✥, which folds every row but its own. */
export const ARROWS = "arrows";
export const ROW = 6;
/** Three rows: more would leave a small phone no terminal to read. */
export const MAX_KEYS = 3 * ROW;
export const DEFAULT_KEYS: readonly string[] = ["ctrl", "alt", "left", "up", "down", "right", "escape", "tab", "shift_tab", "ctrl_c", ARROWS, "enter"];
/** The keys the choice offers by name beside the ones it starts with. */
export const OFFERED_KEYS: readonly string[] = [...DEFAULT_KEYS, "shift", "home", "end", "pageup", "pagedown", "delete"];

const LABEL: Readonly<Record<string, string>> = {
  ctrl: "Ctrl", alt: "Alt", shift: "⇧", enter: "Enter", escape: "Esc", tab: "Tab", up: "↑", down: "↓", left: "←", right: "→", home: "Home", end: "End", pageup: "PgUp", pagedown: "PgDn", delete: "Del",
};
const HELD: Readonly<Record<Modifier, string>> = { ctrl: "Ctrl-", alt: "Alt-", shift: "⇧" };
/** The names the first computers took for two keys with a modifier. */
const FIRST_NAMES: Readonly<Record<string, string>> = { "ctrl+c": "ctrl_c", "shift+tab": "shift_tab" };
const LONG_NAMES: Readonly<Record<string, string>> = Object.fromEntries(Object.entries(FIRST_NAMES).map(([long, first]) => [first, long]));

type Chord = { held: ReadonlySet<Modifier>; base: string };

function chordOf(key: string): Chord {
  let base = LONG_NAMES[key] ?? key;
  const held = new Set<Modifier>();
  for (let next: Modifier | undefined; (next = MODIFIERS.find((one) => base.startsWith(`${one}+`))) !== undefined;) {
    held.add(next);
    base = base.slice(next.length + 1);
  }
  return { held, base };
}

/** Whether the computer has bytes for the key: Ctrl goes with a letter and a few signs, the rest with any (`chord_bytes`). */
function takes({ held, base }: Chord): boolean {
  if (base.length !== 1) return base in LABEL && !(MODIFIERS as readonly string[]).includes(base);
  return held.size > 0 && (held.has("ctrl") ? /^[a-z@[\\\]^_ ]$/ : /^[ -~]$/).test(base);
}

/**
 * `key` with `held` pressed too, by the name the computer takes; null where a terminal has no such key, such as Ctrl with a digit.
 * A letter is told apart from its capital by ⇧ alone, whatever the phone's keyboard capitalized by itself.
 */
export function withHeld(held: readonly Modifier[], key: string): string | null {
  const one = chordOf(key.length === 1 ? key.toLowerCase() : key);
  const chord: Chord = { held: new Set([...one.held, ...held]), base: one.base };
  if (!takes(chord)) return null;
  const name = [...MODIFIERS.filter((modifier) => chord.held.has(modifier)), chord.base].join("+");
  return FIRST_NAMES[name] ?? name;
}

export function keyLabel(key: string): string {
  const { held, base } = chordOf(key);
  return MODIFIERS.filter((modifier) => held.has(modifier)).map((modifier) => HELD[modifier]).join("") + (LABEL[base] ?? base.toUpperCase());
}

const NAME: Readonly<Record<string, MessageKey>> = {
  ctrl: "mobile.key.ctrl", alt: "mobile.key.alt", shift: "mobile.key.shift", ctrl_c: "mobile.key.ctrlC", shift_tab: "mobile.key.shiftTab", [ARROWS]: "mobile.key.arrows",
  enter: "mobile.key.enter", escape: "mobile.key.escape", tab: "mobile.key.tab", up: "mobile.key.up", down: "mobile.key.down", left: "mobile.key.left", right: "mobile.key.right",
  home: "mobile.key.home", end: "mobile.key.end", pageup: "mobile.key.pageUp", pagedown: "mobile.key.pageDown", delete: "mobile.key.delete",
};

/** The words a key is said by: its own, or its modifiers' and its base's (`Ctrl+R`). */
export function keyName(key: string, t: TFunction<"translation">): string {
  const own = NAME[key];
  if (own) return t(own);
  const { held, base } = chordOf(key);
  return [...MODIFIERS.filter((modifier) => held.has(modifier)), base].map((part) => (NAME[part] ? t(NAME[part]) : part.toUpperCase())).join("+");
}

/** The Latin letter of the key a Korean keyboard typed `jamo` with, so a chord needs no change of keyboard (두벌식). */
const JAMO: Readonly<Record<string, string>> = Object.fromEntries([..."ㅂqㅃqㅈwㅉwㄷeㄸeㄱrㄲrㅅtㅆtㅛyㅕuㅑiㅐoㅒoㅔpㅖpㅁaㄴsㅇdㄹfㅎgㅗhㅓjㅏkㅣlㅋzㅌxㅊcㅍvㅠbㅜnㅡm"].flatMap((char, at, all) => (at % 2 === 0 ? [[char, all[at + 1]!]] : [])));

/** The key that turned the field's words `before` into `after`: the character typed, a new line's Enter, or null when words only went. */
export function typedKey(before: string, after: string): string | null {
  if (after.length <= before.length) return null;
  let at = 0;
  while (at < before.length && before[at] === after[at]) at += 1;
  const typed = after[at + after.length - before.length - 1]!;
  return typed === "\n" ? "enter" : (JAMO[typed] ?? typed);
}

export const KEYS_KEY = "hide.phone.terminal-keys";

const known = (key: unknown): key is string => typeof key === "string" && (OFFERED_KEYS.includes(key) || withHeld([], key) === key);

/** What this phone keeps, or the keys it starts with where it keeps none it can read. */
function keptKeys(): readonly string[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(KEYS_KEY) ?? "null");
    const keys = Array.isArray(kept) ? [...new Set(kept.filter(known))].slice(0, MAX_KEYS) : [];
    return keys.length > 0 ? keys : DEFAULT_KEYS;
  } catch {
    return DEFAULT_KEYS;
  }
}

/** The keys of the rows in their order, and the modifiers that hold for the next key. */
export const useTerminalKeys = create<{ keys: readonly string[]; held: readonly Modifier[] }>(() => ({ keys: keptKeys(), held: [] }));

/** Puts `keys` on the rows; null puts the first ones back. */
export function chooseKeys(keys: readonly string[] | null): void {
  useTerminalKeys.setState({ keys: keys ?? DEFAULT_KEYS });
  try {
    if (keys) localStorage.setItem(KEYS_KEY, JSON.stringify(keys));
    else localStorage.removeItem(KEYS_KEY);
  } catch { /* the choice is kept for this page only */ }
}

/** `key` moved one place, or as it is at either end. */
export function movedKey(keys: readonly string[], key: string, by: -1 | 1): readonly string[] {
  const at = keys.indexOf(key);
  const to = at + by;
  if (at < 0 || to < 0 || to >= keys.length) return keys;
  const next = [...keys];
  [next[at], next[to]] = [next[to]!, next[at]!];
  return next;
}

export function holdKey(modifier: Modifier): void {
  useTerminalKeys.setState(({ held }) => ({ held: held.includes(modifier) ? held.filter((one) => one !== modifier) : MODIFIERS.filter((one) => one === modifier || held.includes(one)) }));
}

export function letGo(): void {
  if (useTerminalKeys.getState().held.length > 0) useTerminalKeys.setState({ held: [] });
}

/**
 * The rows a computer's terminal shows: the chosen keys in rows of six, of each only what the computer takes. One that takes no
 * chords keeps the arrows' row of four over the rest, as before; where it takes none of the chosen keys, the first ones stand.
 */
export function keyRows(keys: readonly string[], chords: boolean): readonly (readonly string[])[] {
  const rows = (of: readonly string[]) => Array.from({ length: Math.ceil(of.length / ROW) }, (_, at) => of.slice(at * ROW, (at + 1) * ROW).filter((key) => chords || QUICK_KEYS.has(key) || key === ARROWS)).filter((row) => row.length > 0);
  const shown = rows(keys);
  return shown.some((row) => row.some((key) => key !== ARROWS)) ? shown : rows(DEFAULT_KEYS);
}
