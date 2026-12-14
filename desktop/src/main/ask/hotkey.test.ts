import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { AskHotkey, askAccelerator, askHotkeyFile } from "./hotkey";

const dirs: string[] = [];
afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

/** A system's global shortcuts where `held` is a chord another app holds. */
function system(held: string[] = []) {
  const registered = new Map<string, () => void>();
  return {
    registered,
    register(accelerator: string, callback: () => void) {
      if (held.includes(accelerator) || registered.has(accelerator)) return false;
      registered.set(accelerator, callback);
      return true;
    },
    unregister(accelerator: string) {
      registered.delete(accelerator);
    },
  };
}

function setup(held: string[] = [], stored?: string) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-hotkey-"));
  dirs.push(dir);
  const file = askHotkeyFile(dir);
  if (stored !== undefined) fs.writeFileSync(file, stored);
  const shortcuts = system(held);
  const events: string[] = [];
  let presses = 0;
  const hotkey = new AskHotkey(shortcuts, askAccelerator("darwin"), file, { event: (name) => events.push(name) }, () => (presses += 1));
  return { hotkey, shortcuts, file, events, presses: () => presses };
}

describe("the ask hotkey", () => {
  it("is off until turned on, and stays on across a launch", () => {
    const first = setup();
    expect(first.hotkey.start()).toBe("off");
    expect(first.shortcuts.registered.size).toBe(0);
    expect(first.hotkey.set(true)).toBe("on");
    first.shortcuts.registered.get("Command+Shift+Space")!();
    expect(first.presses()).toBe(1);

    const relaunch = new AskHotkey(system(), "Command+Shift+Space", first.file, { event: () => undefined }, () => undefined);
    expect(relaunch.start()).toBe("on");
    expect(relaunch.on).toBe(true);
  });

  it("stays off and stored off when another app holds the chord", () => {
    const { hotkey, shortcuts, file, events } = setup(["Command+Shift+Space"]);
    expect(hotkey.set(true)).toBe("taken");
    expect(hotkey.on).toBe(false);
    expect(shortcuts.registered.size).toBe(0);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: false });
    expect(events).toContain("ask.hotkey_taken");
  });

  it("releases the chord when turned off or on quit, keeping the choice for the next launch", () => {
    const { hotkey, shortcuts, file } = setup();
    hotkey.set(true);
    hotkey.stop();
    expect(shortcuts.registered.size).toBe(0);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true });
    hotkey.set(true);
    expect(hotkey.set(false)).toBe("off");
    expect(shortcuts.registered.size).toBe(0);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: false });
  });

  it("reads an unreadable choice as off and says so in the log", () => {
    const { hotkey, events } = setup([], "{not json");
    expect(hotkey.start()).toBe("off");
    expect(events).toContain("ask.hotkey_file_unreadable");
  });
});
