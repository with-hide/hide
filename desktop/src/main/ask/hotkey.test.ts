import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AskHotkey, AskSwitch, askAccelerator, askDefaultChord, askHotkeyFile, readAskChord } from "./hotkey";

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

function setup(held: string[] = [], stored?: string, keys: "mac" | "pc" = "mac") {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-hotkey-"));
  dirs.push(dir);
  const file = askHotkeyFile(dir);
  if (stored !== undefined) fs.writeFileSync(file, stored);
  const shortcuts = system(held);
  const events: string[] = [];
  let presses = 0;
  const hotkey = new AskHotkey(shortcuts, keys, file, { event: (name) => events.push(name) }, () => (presses += 1));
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

    const relaunch = new AskHotkey(system(), "mac", first.file, { event: () => undefined }, () => undefined);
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
    const turn = new AskSwitch(made.hotkey, "mac", { on: () => done.push("on"), off: () => done.push("off"), changed: (status) => done.push(`told ${status.on} ${status.taken}`) });
    return { ...made, done, turn };
  }

  it("does nothing at launch while off: no chord, no window made ahead, nothing taken down", () => {
    const { turn, done, shortcuts, events } = labs();
    expect(turn.start()).toBe("off");
    expect([done, shortcuts.registered.size, events]).toEqual([[], 0, []]);
    expect(turn.status()).toEqual({ on: false, chord: "⇧⌘Space", keys: askDefaultChord("mac"), custom: false, taken: null });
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
    expect(done).toEqual(["on", "told true null", "told true null", "off", "told false null"]);
  });

  it("turns off for this run and leaves the failure in the log when the choice cannot be kept", () => {
    const { turn, shortcuts, events } = labs([], '{"on":true}');
    turn.start();
    const write = vi.spyOn(fs, "writeFileSync").mockImplementationOnce(() => {
      throw Object.assign(new Error("no space left"), { code: "ENOSPC" });
    });
    turn.set(false);
    write.mockRestore();
    expect([turn.status().on, shortcuts.registered.size, events.includes("ask.hotkey_store_failed")]).toEqual([false, 0, true]);
  });

  it("goes back to off and says the chord is taken, making nothing, until it can be turned on", () => {
    const held = ["Command+Shift+Space"];
    const { turn, done } = labs(held);
    turn.start();
    turn.set(true);
    expect([turn.status(), done]).toEqual([{ on: false, chord: "⇧⌘Space", keys: askDefaultChord("mac"), custom: false, taken: "⇧⌘Space" }, ["told false ⇧⌘Space"]]);
    held.length = 0;
    turn.set(true);
    expect([turn.status(), done.slice(1)]).toEqual([{ on: true, chord: "⇧⌘Space", keys: askDefaultChord("mac"), custom: false, taken: null }, ["on", "told true null"]]);
  });
});

// Operator, 2026-12-16 (mockup peek-key): the person picks the chord; it is kept per computer beside the switch.
describe("the chord", () => {
  const CTRL_ALT_SPACE = { code: "Space", ctrl: true, alt: true };

  it("is written for Electron as the system presses it", () => {
    expect([askAccelerator(askDefaultChord("mac")), askAccelerator(askDefaultChord("pc")), askAccelerator({ code: "KeyK", ctrl: true, alt: true }), askAccelerator({ code: "Backslash", meta: true, shift: true })]).toEqual([
      "Command+Shift+Space",
      "Control+Shift+Space",
      "Control+Alt+K",
      "Command+Shift+\\",
    ]);
  });

  it("takes effect at once while on: the new chord registered, the old one let go, both kept for the next launch", () => {
    const { hotkey, shortcuts, file, presses } = setup();
    hotkey.set(true);
    expect(hotkey.choose(CTRL_ALT_SPACE)).toBe("chosen");
    expect([...shortcuts.registered.keys()]).toEqual(["Control+Alt+Space"]);
    shortcuts.registered.get("Control+Alt+Space")!();
    expect(presses()).toBe(1);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true, chord: "ctrl+alt+Space" });

    const relaunch = system();
    const again = new AskHotkey(relaunch, "mac", file, { event: () => undefined }, () => undefined);
    expect(again.start()).toBe("on");
    expect([[...relaunch.registered.keys()], again.shown, again.custom]).toEqual([["Control+Alt+Space"], "⌃⌥Space", true]);
  });

  it("is only kept while off, and registered when turned on", () => {
    const { hotkey, shortcuts } = setup();
    hotkey.choose(CTRL_ALT_SPACE);
    expect(shortcuts.registered.size).toBe(0);
    hotkey.set(true);
    expect([...shortcuts.registered.keys()]).toEqual(["Control+Alt+Space"]);
    hotkey.set(false);
    expect(shortcuts.registered.size).toBe(0);
  });

  it("leaves the old chord registered and chosen when another app holds the new one", () => {
    const { hotkey, shortcuts, file, events } = setup(["Control+Alt+Space"]);
    hotkey.set(true);
    expect(hotkey.choose(CTRL_ALT_SPACE)).toBe("taken");
    expect([[...shortcuts.registered.keys()], hotkey.shown, hotkey.on]).toEqual([["Command+Shift+Space"], "⇧⌘Space", true]);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true });
    expect(events).toContain("ask.hotkey_taken");
  });

  it("refuses a chord the rules refuse, changing nothing", () => {
    const { hotkey, shortcuts, events } = setup();
    hotkey.set(true);
    expect(hotkey.choose({ code: "Space", meta: true })).toBe("refused");
    expect(hotkey.choose({ code: "KeyK" })).toBe("refused");
    expect([...shortcuts.registered.keys()]).toEqual(["Command+Shift+Space"]);
    expect(events.filter((name) => name === "ask.hotkey_choice_refused")).toHaveLength(2);
  });

  it("goes back to the default, which is stored as no chord at all", () => {
    const { hotkey, shortcuts, file } = setup();
    hotkey.set(true);
    hotkey.choose(CTRL_ALT_SPACE);
    expect(hotkey.choose(askDefaultChord("mac"))).toBe("chosen");
    expect([[...shortcuts.registered.keys()], hotkey.custom]).toEqual([["Command+Shift+Space"], false]);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true });
  });

  it.each([
    ["unreadable", '{"on":true,"chord":"ctrl+alt+Nope"}', "unreadable chord"],
    ["not text", '{"on":true,"chord":7}', "unreadable chord"],
    ["one the system keeps", '{"on":true,"chord":"meta+Space"}', "mac_reserved"],
  ])("falls back to the default from a stored chord that is %s, saying so in the log only", (_name, stored, reason) => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-hotkey-"));
    dirs.push(dir);
    fs.writeFileSync(askHotkeyFile(dir), stored);
    const shortcuts = system();
    const logged: [string, unknown][] = [];
    const hotkey = new AskHotkey(shortcuts, "mac", askHotkeyFile(dir), { event: (name, fields) => logged.push([name, fields]) }, () => undefined);
    expect(hotkey.start()).toBe("on");
    expect([[...shortcuts.registered.keys()], hotkey.custom]).toEqual([["Command+Shift+Space"], false]);
    expect(logged).toContainEqual(["ask.hotkey_chord_invalid", { detail: reason }]);
  });

  it("is per system: Windows' default, and its Windows key refused", () => {
    const { hotkey, shortcuts } = setup([], undefined, "pc");
    hotkey.set(true);
    expect([...shortcuts.registered.keys()]).toEqual(["Control+Shift+Space"]);
    expect(hotkey.choose({ code: "Space", meta: true, shift: true })).toBe("refused");
    expect(hotkey.choose({ code: "KeyK", ctrl: true, alt: true })).toBe("chosen");
    expect([...shortcuts.registered.keys()]).toEqual(["Control+Alt+K"]);
  });

  it("takes only a chord's shape from the page", () => {
    expect(readAskChord({ code: "Space", ctrl: true, alt: false, shift: undefined })).toEqual({ code: "Space", ctrl: true });
    expect([readAskChord("ctrl+Space"), readAskChord({ code: "Space", ctrl: "yes" }), readAskChord({ code: "x".repeat(33) }), readAskChord(null)]).toEqual([null, null, null, null]);
  });

  it("tells whoever shows the switch which chord another app holds, and lets the next good choice clear it", () => {
    const shown = setup(["Control+Alt+Space"]);
    const told: (string | null)[] = [];
    const turn = new AskSwitch(shown.hotkey, "mac", { on: () => undefined, off: () => undefined, changed: (status) => told.push(status.taken) });
    turn.start();
    turn.set(true);
    turn.choose(CTRL_ALT_SPACE);
    expect([turn.status().chord, told.at(-1)]).toEqual(["⇧⌘Space", "⌃⌥Space"]);
    turn.choose({ code: "KeyK", ctrl: true, alt: true });
    expect([turn.status().chord, turn.status().custom, told.at(-1)]).toEqual(["⌃⌥K", true, null]);
    turn.choose(null);
    expect([turn.status().chord, turn.status().custom]).toEqual(["⇧⌘Space", false]);
  });
});

// Conductor, 2026-12-17: while Settings records a chord the app's own stands aside, and every end of the recording takes it back.
describe("a pause for a recording", () => {
  const CTRL_ALT_SPACE = { code: "Space", ctrl: true, alt: true };

  it("lets the chord go and takes it back, the switch reading on all the while", () => {
    const { hotkey, shortcuts, file } = setup();
    hotkey.set(true);
    hotkey.pause();
    expect([shortcuts.registered.size, hotkey.on]).toEqual([0, true]);
    expect(hotkey.resume()).toBe("on");
    expect([...shortcuts.registered.keys()]).toEqual(["Command+Shift+Space"]);
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toEqual({ on: true });
  });

  it("takes a chord chosen while paused at the end of the pause, and only tries it before", () => {
    const { hotkey, shortcuts } = setup();
    hotkey.set(true);
    hotkey.pause();
    expect(hotkey.choose(CTRL_ALT_SPACE)).toBe("chosen");
    expect(shortcuts.registered.size).toBe(0);
    hotkey.resume();
    expect([...shortcuts.registered.keys()]).toEqual(["Control+Alt+Space"]);
  });

  it("refuses a chord another app holds while paused, and gives back the old one", () => {
    const { hotkey, shortcuts } = setup(["Control+Alt+Space"]);
    hotkey.set(true);
    hotkey.pause();
    expect(hotkey.choose(CTRL_ALT_SPACE)).toBe("taken");
    hotkey.resume();
    expect([...shortcuts.registered.keys()]).toEqual(["Command+Shift+Space"]);
  });

  it("leaves nothing registered when the switch was off, and a second pause or resume changes nothing", () => {
    const { hotkey, shortcuts } = setup();
    hotkey.pause();
    hotkey.pause();
    expect(hotkey.resume()).toBe("off");
    expect(hotkey.resume()).toBe("off");
    expect(shortcuts.registered.size).toBe(0);
  });

  it("turns the switch off and says so when another app took the chord during the pause", () => {
    const held: string[] = [];
    const made = setup(held);
    const told: (string | null)[] = [];
    const done: string[] = [];
    const turn = new AskSwitch(made.hotkey, "mac", { on: () => done.push("on"), off: () => done.push("off"), changed: (status) => told.push(status.taken) });
    turn.set(true);
    turn.pause(true);
    held.push("Command+Shift+Space");
    turn.pause(false);
    expect([turn.on, told.at(-1), done, JSON.parse(fs.readFileSync(made.file, "utf8"))]).toEqual([false, "⇧⌘Space", ["on", "off"], { on: false }]);
  });

  it("releases the chord on quit while paused", () => {
    const { hotkey, shortcuts } = setup();
    hotkey.set(true);
    hotkey.pause();
    hotkey.stop();
    expect(shortcuts.registered.size).toBe(0);
  });
});
