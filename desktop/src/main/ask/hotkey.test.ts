import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AskHotkey, AskSwitch, askAccelerator, askHotkeyFile } from "./hotkey";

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

// Operator, 2026-12-15: only a person who turned it on in Settings › Labs has any of it.
describe("the switch", () => {
  function labs(held: string[] = [], stored?: string) {
    const made = setup(held, stored);
    const done: string[] = [];
    const turn = new AskSwitch(made.hotkey, "⌘⇧Space", { on: () => done.push("on"), off: () => done.push("off"), changed: (status) => done.push(`told ${status.on} ${status.taken}`) });
    return { ...made, done, turn };
  }

  it("does nothing at launch while off: no chord, no window made ahead, nothing taken down", () => {
    const { turn, done, shortcuts, events } = labs();
    expect(turn.start()).toBe("off");
    expect([done, shortcuts.registered.size, events]).toEqual([[], 0, []]);
    expect(turn.status()).toEqual({ on: false, chord: "⌘⇧Space", taken: false, unsaved: false });
  });

  it("keeps someone who had turned it on before turned on", () => {
    const { turn, done } = labs([], '{"on":true}');
    expect(turn.start()).toBe("on");
    expect([done, turn.status().on]).toEqual([["on"], true]);
  });

  it("makes and takes down what stands with it once per change, and tells whoever shows it", () => {
    const { turn, done } = labs();
    turn.start();
    turn.set(true);
    turn.set(true);
    turn.set(false);
    expect(done).toEqual(["on", "told true false", "told true false", "off", "told false false"]);
  });

  // Review of #4017: a full disk kept the old choice, and the switch showed the new one as kept.
  it("turns off for this run and says so when the choice cannot be kept, until one can", () => {
    const { turn, shortcuts, file } = labs([], '{"on":true}');
    turn.start();
    const write = vi.spyOn(fs, "writeFileSync").mockImplementationOnce(() => {
      throw Object.assign(new Error("no space left"), { code: "ENOSPC" });
    });
    turn.set(false);
    expect([turn.status(), shortcuts.registered.size]).toEqual([{ on: false, chord: "⌘⇧Space", taken: false, unsaved: true }, 0]);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true });
    write.mockRestore();
    turn.set(false);
    expect([turn.status().unsaved, JSON.parse(fs.readFileSync(file, "utf8"))]).toEqual([false, { on: false }]);
  });

  it("goes back to off and says the chord is taken, making nothing, until it can be turned on", () => {
    const held = ["Command+Shift+Space"];
    const { turn, done } = labs(held);
    turn.start();
    turn.set(true);
    expect([turn.status(), done]).toEqual([{ on: false, chord: "⌘⇧Space", taken: true, unsaved: false }, ["told false true"]]);
    held.length = 0;
    turn.set(true);
    expect([turn.status(), done.slice(1)]).toEqual([{ on: true, chord: "⌘⇧Space", taken: false, unsaved: false }, ["on", "told true false"]]);
  });
});
