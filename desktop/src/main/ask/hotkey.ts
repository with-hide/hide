// Ask with a hotkey's switch (D1): ⌘⇧Space on macOS, Ctrl+Shift+Space on
// Windows, registered with Electron's global shortcuts while the app runs,
// off until the operator turns it on in Settings › Labs, the choice kept in
// `ask-hotkey.json` in the profile, its one owner. A chord another app already
// holds is not registered: the switch stays off and says so (`taken`). While
// it is off the app has nothing of the feature (`AskSwitch`). Linux has no
// form this round (docs/INSTALL.md).

import path from "node:path";
import type { AskHotkeyStatus } from "../../../../web/src/host";
import { readJsonFile, writeJsonFile } from "../jsonFile";
import type { LogFields } from "../log";
import type { ActResult } from "./act/contract";

/** The systems Ask with a hotkey runs on this round. */
export function askSupported(platform: NodeJS.Platform): boolean {
  return platform === "darwin" || platform === "win32";
}

/** The chord as Electron registers it. */
export function askAccelerator(platform: NodeJS.Platform): string {
  return platform === "darwin" ? "Command+Shift+Space" : "Control+Shift+Space";
}

/** The chord as the menu and a notice write it. */
export function askChord(platform: NodeJS.Platform): string {
  return platform === "darwin" ? "⌘⇧Space" : "Ctrl+Shift+Space";
}

export function askHotkeyFile(userData: string): string {
  return path.join(userData, "ask-hotkey.json");
}

/** The stored choice: on only when the file says so; anything else, an unreadable file included, is off. */
export function readAskHotkey(value: unknown): { on: boolean; unreadable?: string } {
  if (value === null) return { on: false };
  if (typeof value === "object" && "unreadable" in value) return { on: false, unreadable: String((value as { unreadable: unknown }).unreadable) };
  return { on: typeof value === "object" && (value as { on?: unknown }).on === true };
}

type Shortcuts = { register(accelerator: string, callback: () => void): boolean; unregister(accelerator: string): void };
type Log = { event(name: string, fields: LogFields): void };

export class AskHotkey {
  private registered = false;
  private kept = true;

  constructor(
    private readonly shortcuts: Shortcuts,
    private readonly accelerator: string,
    private readonly file: string,
    private readonly log: Log,
    private readonly pressed: () => void,
  ) {}

  get on(): boolean {
    return this.registered;
  }

  /** Whether the last choice is in the file; one that is not (a full disk) holds for this run only. */
  get saved(): boolean {
    return this.kept;
  }

  /** At launch: registers the chord when the stored choice is on; `taken` when another app holds it. */
  start(): "on" | "off" | "taken" {
    const stored = readAskHotkey(readJsonFile(this.file));
    if (stored.unreadable) this.log.event("ask.hotkey_file_unreadable", { detail: stored.unreadable });
    return stored.on ? this.set(true) : "off";
  }

  /** The operator's choice. A chord another app holds leaves the switch off, stored off, and says `taken`. */
  set(on: boolean): "on" | "off" | "taken" {
    if (on && !this.registered) {
      this.registered = this.shortcuts.register(this.accelerator, () => this.pressed());
      if (!this.registered) {
        this.log.event("ask.hotkey_taken", { accelerator: this.accelerator });
        this.store(false);
        return "taken";
      }
    } else if (!on && this.registered) {
      this.shortcuts.unregister(this.accelerator);
      this.registered = false;
    }
    this.store(on);
    this.log.event("ask.hotkey", { on });
    return on ? "on" : "off";
  }

  /** On quit: the chord is released; the stored choice stays for the next launch. */
  stop(): void {
    if (this.registered) this.shortcuts.unregister(this.accelerator);
    this.registered = false;
  }

  private store(on: boolean): void {
    try {
      writeJsonFile(this.file, { on });
      this.kept = true;
    } catch (error) {
      this.kept = false;
      this.log.event("ask.hotkey_store_failed", { detail: String(error) });
    }
  }
}

/** What `hide app` answers while the switch is off: the app then reads no window and runs no reader, whoever asks. */
export const ASK_OFF: ActResult = {
  status: "refused",
  changed: false,
  code: "host_unavailable",
  message: "Ask with a hotkey is off on this computer, and app actions are part of it",
  nextAction: "Tell the operator it is turned on in Settings › Labs; do not retry until then",
};

/**
 * What stands only while the switch is on: the chord's windows made ahead (`warm`), the switch's item in the app menu and
 * the tray, the tray itself, and the app staying with no window (`../resident.ts`). `on` and `off` put each where the
 * switch says; `changed` is for what shows the switch.
 */
export type SwitchEffects = { on(): void; off(): void; changed(status: AskHotkeyStatus): void };

/** The operator's one switch: Settings › Labs, the app menu and the tray all read and turn this. */
export class AskSwitch {
  private taken = false;

  constructor(private readonly hotkey: AskHotkey, private readonly chord: string, private readonly effects: SwitchEffects) {}

  get on(): boolean {
    return this.hotkey.on;
  }

  status(): AskHotkeyStatus {
    return { on: this.hotkey.on, chord: this.chord, taken: this.taken, unsaved: !this.hotkey.saved };
  }

  /** At launch: the stored choice. Off, nothing follows at all. */
  start(): "on" | "off" | "taken" {
    const outcome = this.hotkey.start();
    this.taken = outcome === "taken";
    if (outcome === "on") this.effects.on();
    return outcome;
  }

  set(on: boolean): void {
    const before = this.hotkey.on;
    this.taken = this.hotkey.set(on) === "taken";
    if (this.hotkey.on !== before) {
      if (this.hotkey.on) this.effects.on();
      else this.effects.off();
    }
    this.effects.changed(this.status());
  }
}
