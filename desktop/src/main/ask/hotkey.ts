// Ask with a hotkey's switch (D1) and its chord: ⇧⌘Space on macOS and
// Ctrl+Shift+Space on Windows until the operator picks another in Settings ›
// Labs, registered with Electron's global shortcuts while the app runs, off
// until the operator turns it on there, both kept in `ask-hotkey.json` in the
// profile, its one owner, per computer. A chord another app already holds is
// not registered: the switch stays off, or a new chord leaves the old one
// standing, and says so (`taken`). While it is off the app has nothing of the
// feature (`AskSwitch`). Linux has no form this round (docs/INSTALL.md).

import path from "node:path";
import type { AskHotkeyStatus } from "../../../../web/src/host";
import { chordEquals, displayChord, globalChordProblem, parseGlobalChord, serializeChord, type Chord, type KeySystem } from "../../../../web/src/shortcuts";
import { readJsonFile, writeJsonFile } from "../jsonFile";
import type { LogFields } from "../log";

/** The systems Ask with a hotkey runs on this round. */
export function askSupported(platform: NodeJS.Platform): boolean {
  return platform === "darwin" || platform === "win32";
}

/** The chord until the operator picks another: ⇧⌘Space on macOS, Ctrl+Shift+Space elsewhere. */
export function askDefaultChord(system: KeySystem): Chord {
  return system === "mac" ? { code: "Space", meta: true, shift: true } : { code: "Space", ctrl: true, shift: true };
}

// Electron's name for each key a global chord may end on besides a letter and a digit (`globalChordProblem` allows no other).
const ACCELERATOR_KEYS: Readonly<Record<string, string>> = {
  Space: "Space",
  Enter: "Return",
  Tab: "Tab",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

/** The chord as Electron registers it. */
export function askAccelerator(chord: Chord): string {
  const key = /^Key[A-Z]$/.test(chord.code) ? chord.code.slice(3) : /^Digit[0-9]$/.test(chord.code) ? chord.code.slice(5) : ACCELERATOR_KEYS[chord.code];
  if (!key) throw new Error(`no accelerator for the key ${chord.code}`);
  return [chord.meta && "Command", chord.ctrl && "Control", chord.alt && "Alt", chord.shift && "Shift", key].filter(Boolean).join("+");
}

export function askHotkeyFile(userData: string): string {
  return path.join(userData, "ask-hotkey.json");
}

/** A chord's shape from another process (the page's choice): a short key name and true or absent modifiers, or null. Whether it may be the chord is `globalChordProblem`'s. */
export function readAskChord(value: unknown): Chord | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const { code, meta, alt, shift, ctrl } = value as Record<string, unknown>;
  if (typeof code !== "string" || code.length === 0 || code.length > 32) return null;
  const flags = { meta, alt, shift, ctrl };
  if (Object.values(flags).some((flag) => flag !== undefined && typeof flag !== "boolean")) return null;
  return { code, ...Object.fromEntries(Object.entries(flags).filter(([, flag]) => flag === true)) };
}

/**
 * The stored choice: on only when the file says so, and its chord when it holds one this system can take; anything else, an unreadable file
 * included, is off, and a chord that cannot be read or taken is the default, `invalid` saying why for the log.
 */
export function readAskHotkey(value: unknown, system: KeySystem): { on: boolean; chord: Chord; unreadable?: string; invalid?: string } {
  const fallback = askDefaultChord(system);
  if (value === null) return { on: false, chord: fallback };
  if (typeof value === "object" && "unreadable" in value) return { on: false, chord: fallback, unreadable: String((value as { unreadable: unknown }).unreadable) };
  const stored = typeof value === "object" ? (value as { on?: unknown; chord?: unknown }) : {};
  const on = stored.on === true;
  if (stored.chord === undefined) return { on, chord: fallback };
  const chord = typeof stored.chord === "string" && stored.chord.length <= 64 ? parseGlobalChord(stored.chord) : null;
  if (!chord) return { on, chord: fallback, invalid: "unreadable chord" };
  const problem = globalChordProblem(chord, [], system);
  return problem ? { on, chord: fallback, invalid: problem.code } : { on, chord };
}

type Shortcuts = { register(accelerator: string, callback: () => void): boolean; unregister(accelerator: string): void };
type Log = { event(name: string, fields: LogFields): void };

export class AskHotkey {
  /** The switch: on while the chord is the app's, also while it stands aside for a recording (`pause`). */
  private switched = false;
  /** The accelerator this app holds now: the chosen one while on, none while off or paused. */
  private registered: string | null = null;
  /** Settings records a chord: the chosen one is let go until the recording ends, so the key pressed reaches the page. */
  private paused = false;
  private chosen: Chord;

  constructor(
    private readonly shortcuts: Shortcuts,
    private readonly system: KeySystem,
    private readonly file: string,
    private readonly log: Log,
    private readonly pressed: () => void,
  ) {
    this.chosen = askDefaultChord(system);
  }

  get on(): boolean {
    return this.switched;
  }

  /** The chord the switch uses, registered or not. */
  get chord(): Chord {
    return this.chosen;
  }

  /** The chord as this system writes it, as the menu, a notice and Settings show it. */
  get shown(): string {
    return displayChord(this.chosen, this.system);
  }

  /** Whether the chord is the operator's own rather than the default. */
  get custom(): boolean {
    return !chordEquals(this.chosen, askDefaultChord(this.system));
  }

  /** At launch: the stored chord, and registers it when the stored choice is on; `taken` when another app holds it. */
  start(): "on" | "off" | "taken" {
    const stored = readAskHotkey(readJsonFile(this.file), this.system);
    if (stored.unreadable) this.log.event("ask.hotkey_file_unreadable", { detail: stored.unreadable });
    if (stored.invalid) this.log.event("ask.hotkey_chord_invalid", { detail: stored.invalid });
    this.chosen = stored.chord;
    return stored.on ? this.set(true) : "off";
  }

  /** The operator's choice. A chord another app holds leaves the switch off, stored off, and says `taken`; while paused the chord waits for `resume`. */
  set(on: boolean): "on" | "off" | "taken" {
    if (on && !this.switched) {
      if (!this.paused && !this.register(this.chosen)) {
        this.store(false);
        return "taken";
      }
      this.switched = true;
    } else if (!on && this.switched) {
      this.release();
      this.switched = false;
    }
    this.store(on);
    this.log.event("ask.hotkey", { on });
    return on ? "on" : "off";
  }

  /**
   * The operator's chord. One the rules refuse changes nothing (`refused`; the page checks first, so this is a hand-made call). While the switch
   * is on, the new chord is registered before the old one is let go, so one another app holds leaves the old one registered and chosen
   * (`taken`); while paused the new one is only tried and let go again, for `resume` to take; while off the chord is only kept, and registered
   * when the switch is turned on.
   */
  choose(chord: Chord): "chosen" | "taken" | "refused" {
    const problem = globalChordProblem(chord, [], this.system);
    if (problem) {
      this.log.event("ask.hotkey_choice_refused", { reason: problem.code });
      return "refused";
    }
    if (chordEquals(chord, this.chosen)) return "chosen";
    const before = this.registered;
    if (this.switched) {
      if (!this.register(chord)) return "taken";
      // Paused, the new chord was only tried: `resume` takes it.
      if (before) this.shortcuts.unregister(before);
      else this.release();
    }
    this.chosen = chord;
    this.store(this.switched);
    this.log.event("ask.hotkey_chord", { custom: this.custom });
    return "chosen";
  }

  /** Settings started recording a chord: the chosen one stands aside, so pressing it there records it instead of opening a pick. */
  pause(): void {
    if (this.paused) return;
    this.paused = true;
    this.release();
    this.log.event("ask.hotkey_paused", { on: this.switched });
  }

  /** The recording ended, however it ended: the chosen chord is the app's again; another app that took it meanwhile leaves the switch off (`taken`). */
  resume(): "on" | "off" | "taken" {
    if (!this.paused) return this.switched ? "on" : "off";
    this.paused = false;
    this.log.event("ask.hotkey_resumed", { on: this.switched });
    if (!this.switched) return "off";
    if (this.register(this.chosen)) return "on";
    this.switched = false;
    this.store(false);
    return "taken";
  }

  /** On quit: the chord is released; the stored choice stays for the next launch. */
  stop(): void {
    this.release();
  }

  private register(chord: Chord): boolean {
    const accelerator = askAccelerator(chord);
    if (!this.shortcuts.register(accelerator, () => this.pressed())) {
      this.log.event("ask.hotkey_taken", { accelerator });
      return false;
    }
    this.registered = accelerator;
    return true;
  }

  private release(): void {
    if (this.registered) this.shortcuts.unregister(this.registered);
    this.registered = null;
  }

  private store(on: boolean): void {
    try {
      writeJsonFile(this.file, this.custom ? { on, chord: serializeChord(this.chosen) } : { on });
    } catch (error) {
      this.log.event("ask.hotkey_store_failed", { detail: String(error) });
    }
  }
}

/**
 * What stands only while the switch is on: the chord's windows made ahead (`warm`), the switch's item in the app menu and
 * the tray, the tray itself, and the app staying with no window (`../resident.ts`). `on` and `off` put each where the
 * switch says; `changed` is for what shows the switch.
 */
export type SwitchEffects = { on(): void; off(): void; changed(status: AskHotkeyStatus): void };

/** The operator's one switch and chord: Settings › Labs, the app menu and the tray all read and turn this. */
export class AskSwitch {
  /** The chord another app held at the last turn on or change of chord, as this system writes it. */
  private taken: string | null = null;

  constructor(private readonly hotkey: AskHotkey, private readonly system: KeySystem, private readonly effects: SwitchEffects) {}

  get on(): boolean {
    return this.hotkey.on;
  }

  /** The chord as this system writes it, for the menu and a notice. */
  get chord(): string {
    return this.hotkey.shown;
  }

  status(): AskHotkeyStatus {
    return { on: this.hotkey.on, chord: this.hotkey.shown, keys: this.hotkey.chord, custom: this.hotkey.custom, taken: this.taken };
  }

  /** At launch: the stored choice. Off, nothing follows at all. */
  start(): "on" | "off" | "taken" {
    const outcome = this.hotkey.start();
    this.taken = outcome === "taken" ? this.hotkey.shown : null;
    if (outcome === "on") this.effects.on();
    return outcome;
  }

  set(on: boolean): void {
    const before = this.hotkey.on;
    this.taken = this.hotkey.set(on) === "taken" ? this.hotkey.shown : null;
    if (this.hotkey.on !== before) {
      if (this.hotkey.on) this.effects.on();
      else this.effects.off();
    }
    this.effects.changed(this.status());
  }

  /** Settings records a chord (`paused` true) or stopped recording; a chord another app took meanwhile turns the switch off and says so. */
  pause(paused: boolean): void {
    if (paused) {
      this.hotkey.pause();
      return;
    }
    if (this.hotkey.resume() !== "taken") return;
    this.taken = this.hotkey.shown;
    this.effects.off();
    this.effects.changed(this.status());
  }

  /** The operator's chord, or null for the default; whoever shows the switch is told what came of it. */
  choose(chord: Chord | null): void {
    const wanted = chord ?? askDefaultChord(this.system);
    const outcome = this.hotkey.choose(wanted);
    if (outcome !== "refused") this.taken = outcome === "taken" ? displayChord(wanted, this.system) : null;
    this.effects.changed(this.status());
  }
}
