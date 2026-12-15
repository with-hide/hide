// Ask with a hotkey's switch (D1): ⌘⇧Space on macOS, Ctrl+Shift+Space on
// Windows, registered with Electron's global shortcuts while the app runs,
// off until the operator turns it on in the app menu (or, on Windows, the
// tray), the choice kept in `ask-hotkey.json` in the profile. A chord another
// app already holds is not registered: the switch stays off and the caller
// says so (`taken`). Linux has no form this round (docs/INSTALL.md).

import path from "node:path";
import { readJsonFile, writeJsonFile } from "../jsonFile";
import type { LogFields } from "../log";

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
    } catch (error) {
      this.log.event("ask.hotkey_store_failed", { detail: String(error) });
    }
  }
}
