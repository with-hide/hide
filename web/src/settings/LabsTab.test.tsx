// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AskHotkeyStatus, HostBridge } from "../host";
import { SETTINGS_GROUPS } from "../settings";
import type { Actions } from "../actions";

// Operator, 2026-12-15: Ask with a hotkey is turned on in Settings › Labs alone, which only a desktop app that has it shows.
const app: { tell: (status: AskHotkeyStatus) => void; set: ReturnType<typeof vi.fn>; choose: ReturnType<typeof vi.fn>; pause: ReturnType<typeof vi.fn> } = { tell: () => undefined, set: vi.fn(), choose: vi.fn(), pause: vi.fn() };
const MAC = { code: "Space", meta: true, shift: true };
const PC = { code: "Space", ctrl: true, shift: true };
/** The app's status: off, the default chord on macOS unless told otherwise. */
const told = (status: Partial<AskHotkeyStatus> = {}): AskHotkeyStatus => ({ on: false, chord: "⇧⌘Space", keys: MAC, custom: false, taken: null, ...status });
const roots: ReturnType<typeof createRoot>[] = [];
const setTaskBoard = vi.fn<Actions["setTaskBoard"]>();

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  app.set.mockReset();
  app.choose.mockReset();
  app.pause.mockReset();
});
afterEach(() => {
  document.body.innerHTML = "";
  delete (window as { hideHost?: unknown }).hideHost;
  vi.unstubAllGlobals();
});

/** The page as an app with this bridge draws it; `status` null is an app without the feature, which never answers. */
async function page(bridge: boolean, status: AskHotkeyStatus | null, platform = "darwin") {
  if (bridge) (window as { hideHost?: unknown }).hideHost = { kind: "electron", platform, askHotkey: { onStatus: (listener: typeof app.tell) => { app.tell = listener; if (status) listener(status); return () => undefined; }, set: app.set, choose: app.choose, pause: app.pause }, appNotes: { onList: (listener: (apps: unknown[]) => void) => { listener([{ key: "app.chat", name: "Chat", tries: 3, lines: [] }]); return () => undefined; }, forget: () => Promise.resolve(true) } } as unknown as HostBridge;
  const { LabsTab } = await import("./LabsTab");
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  await act(async () => root.render(<LabsTab actions={{ setTaskBoard }} />));
  roots.push(root);
  return container;
}

it("is the App group's last page on every window, with the task board's switch even where there is no Hide & Peek", async () => {
  expect(SETTINGS_GROUPS.map((group) => [group.id, group.tabs.at(-1)])).toEqual([["app", "labs"], ["machine", "github"]]);
  for (const container of [await page(false, null), await page(true, null)]) {
    expect([...container.querySelectorAll('[role="switch"]')].map((row) => row.getAttribute("aria-label"))).toEqual(["Task board"]);
    expect(container.querySelector("[data-ask-hotkey-switch]")).toBeNull();
  }
});

it("turns the task board through the core, whose answer moves the switch", async () => {
  const { useShellStore } = await import("../store");
  useShellStore.setState({ connection: "live", rest: { ui_state: { task_board: false } } as never });
  const container = await page(false, null);
  const toggle = container.querySelector<HTMLElement>("[data-task-board-switch]")!;
  await act(async () => toggle.click());
  expect(setTaskBoard).toHaveBeenCalledExactlyOnceWith(true);
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  await act(async () => useShellStore.setState({ rest: { ui_state: { task_board: true } } as never }));
  expect(toggle.getAttribute("aria-checked")).toBe("true");
});

it("shows the app's own switch, turns it, and follows the app wherever it was turned", async () => {
  const container = await page(true, told());
  const toggle = container.querySelector<HTMLElement>("[data-ask-hotkey-switch]")!;
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  await act(async () => toggle.click());
  expect(app.set).toHaveBeenCalledExactlyOnceWith(true);
  // The switch is the app's: it moves when the app says so.
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  await act(async () => app.tell(told({ on: true })));
  expect(toggle.getAttribute("aria-checked")).toBe("true");
});

it("names the feature Hide & Peek and its note says which chord to press", async () => {
  const container = await page(true, told());
  expect(container.textContent).toContain("Hide & Peek");
  expect(container.textContent).toContain("In any app, press ⇧⌘Space, pick what's on the screen and ask Hide.");
  expect(container.textContent).not.toContain("Ask with a hotkey");
  // Under the note, the chord is its own control (operator-approved mockup peek-key, 2026-12-16).
  expect(container.querySelector("[data-ask-hotkey-key]")!.textContent).toBe("Key⇧⌘SpaceRestore default");
});

/** Presses the chord's control, then `keys` on it as the recorder hears them. */
async function press(container: HTMLElement, keys: KeyboardEventInit & { key: string; code: string }) {
  const chip = container.querySelector<HTMLElement>("[data-ask-hotkey-record]")!;
  await act(async () => chip.click());
  await act(async () => chip.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...keys })));
}

// Operator, 2026-12-16 (mockup peek-key): the person picks the key on the Labs row, checked as Settings › Shortcuts checks a chord.
it("records the next chord and hands it to the app, which the row then shows", async () => {
  const container = await page(true, told({ on: true }));
  const chip = container.querySelector<HTMLElement>("[data-ask-hotkey-record]")!;
  await act(async () => chip.click());
  expect(chip.textContent).toBe("Press a chord…");
  expect(container.textContent).toContain("Press Escape to keep it as it is.");
  expect(container.querySelector("[data-ask-hotkey-reset]")).toBeNull();
  await act(async () => chip.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: " ", code: "Space", ctrlKey: true, altKey: true })));
  expect(app.choose).toHaveBeenCalledExactlyOnceWith({ code: "Space", meta: false, alt: true, shift: false, ctrl: true });
  await act(async () => app.tell(told({ on: true, chord: "⌃⌥Space", keys: { code: "Space", ctrl: true, alt: true }, custom: true })));
  expect(chip.textContent).toBe("⌃⌥Space");
  expect(container.textContent).toContain("In any app, press ⌃⌥Space");
});

it("keeps the old chord on Escape", async () => {
  const container = await page(true, told());
  await press(container, { key: "Escape", code: "Escape" });
  expect(app.choose).not.toHaveBeenCalled();
  expect(container.querySelector("[data-ask-hotkey-record]")!.textContent).toBe("⇧⌘Space");
});

const ALTGR = { key: "@", code: "KeyQ", ctrlKey: true, altKey: true, modifierAltGraph: true } as KeyboardEventInit & { key: string; code: string };

it.each([
  ["a chord macOS keeps", "darwin", { key: " ", code: "Space", metaKey: true }, "⌘Space is kept by macOS or the app menu."],
  ["a key with no ⌘, ⌃ or ⌥", "darwin", { key: "K", code: "KeyK", shiftKey: true }, "Include ⌘, ⌥ or ⌃ so typing in a terminal stays typing."],
  ["a key alone", "darwin", { key: "k", code: "KeyK" }, "Include ⌘, ⌥ or ⌃ so typing in a terminal stays typing."],
  ["a chord the window runs", "darwin", { key: "k", code: "KeyK", metaKey: true }, "⌘K is already Search."],
  ["the Windows key", "win32", { key: " ", code: "Space", metaKey: true }, "Leave out the Windows or Super key; the system keeps it."],
  ["the window menu's chord", "win32", { key: " ", code: "Space", altKey: true }, "Alt+Space is kept by the system."],
  ["the input method's switch", "win32", { key: " ", code: "Space", ctrlKey: true }, "Ctrl+Space is kept by the system."],
  ["AltGr", "win32", ALTGR, "AltGr types a character, so it cannot start a chord."],
])("refuses %s in Settings › Shortcuts' words and keeps the old chord", async (_name, platform, keys, words) => {
  const container = await page(true, told(platform === "win32" ? { chord: "Ctrl+Shift+Space", keys: PC } : {}), platform);
  await press(container, keys);
  expect(app.choose).not.toHaveBeenCalled();
  expect(container.querySelector("[data-ask-hotkey-refused]")!.textContent).toBe(words);
  // The next recording starts clean.
  await act(async () => container.querySelector<HTMLElement>("[data-ask-hotkey-record]")!.click());
  expect(container.querySelector("[data-ask-hotkey-refused]")).toBeNull();
});

it("goes back to the default only from a chord of the person's own", async () => {
  const container = await page(true, told());
  const reset = container.querySelector<HTMLButtonElement>("[data-ask-hotkey-reset]")!;
  expect(reset.disabled).toBe(true);
  await act(async () => app.tell(told({ chord: "⌃⌥Space", keys: { code: "Space", ctrl: true, alt: true }, custom: true })));
  expect(reset.disabled).toBe(false);
  await act(async () => reset.click());
  expect(app.choose).toHaveBeenCalledExactlyOnceWith(null);
});

it("says on its row which chord another app holds, until the app says otherwise", async () => {
  const container = await page(true, told({ chord: "Ctrl+Shift+Space", keys: PC, taken: "Ctrl+Shift+Space" }), "win32");
  expect(container.querySelector("[data-ask-hotkey-taken]")!.textContent).toBe("Another app uses Ctrl+Shift+Space, so it cannot be turned on. Pick another key.");
  // A new chord another app holds leaves the old one on the chip and names the new one.
  await act(async () => app.tell(told({ on: true, chord: "Ctrl+Shift+Space", keys: PC, taken: "Ctrl+Alt+K" })));
  expect(container.querySelector("[data-ask-hotkey-record]")!.textContent).toBe("Ctrl+Shift+Space");
  expect(container.querySelector("[data-ask-hotkey-taken]")!.textContent).toBe("Another app uses Ctrl+Alt+K, so it cannot be turned on. Pick another key.");
  await act(async () => app.tell(told({ on: true, chord: "Ctrl+Shift+Space", keys: PC })));
  expect(container.querySelector("[data-ask-hotkey-taken]")).toBeNull();
});

it("has what was learned about apps under the switch only while it is on", async () => {
  const container = await page(true, told());
  expect(container.querySelector("[data-app-notes]")).toBeNull();
  await act(async () => app.tell(told({ on: true })));
  expect(container.querySelector("[data-app-notes] summary")!.textContent).toBe("Learned about apps: 1");
  await act(async () => app.tell(told()));
  expect(container.querySelector("[data-app-notes]")).toBeNull();
});

// Conductor, 2026-12-17: while the chip records, the app's own chord stands aside, so pressing it (or a near one) is recorded rather than
// opening a pick; every way a recording ends takes it back.
describe("the app's chord while the chip records", () => {
  const calls = () => app.pause.mock.calls.map(([paused]) => paused);
  const chip = (container: HTMLElement) => container.querySelector<HTMLElement>("[data-ask-hotkey-record]")!;

  it("stands aside from the press on the chip, and is taken back after the chord is handed over", async () => {
    const container = await page(true, told({ on: true }));
    await act(async () => chip(container).click());
    expect(calls()).toEqual([true]);
    await act(async () => chip(container).dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: " ", code: "Space", metaKey: true, shiftKey: true })));
    expect(calls()).toEqual([true, false]);
    // The chord reaches the app before it takes its chord back, so a chord another app holds is found while nothing of Hide's stands.
    expect(app.choose.mock.invocationCallOrder[0]!).toBeLessThan(app.pause.mock.invocationCallOrder[1]!);
  });

  // Windows CI, PR 4083: the refusal showed about 12 ms before the app had its chord back, so a check that followed the refusal found none.
  it("is taken back before the row says a chord was refused", async () => {
    const container = await page(true, told({ on: true }));
    await act(async () => chip(container).focus());
    await act(async () => chip(container).click());
    const shown: boolean[] = [];
    app.pause.mockImplementation((paused: boolean) => {
      if (!paused) shown.push(container.querySelector("[data-ask-hotkey-refused]") !== null);
    });
    await act(async () => chip(container).dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "k", code: "KeyK" })));
    expect(container.querySelector("[data-ask-hotkey-refused]")).not.toBeNull();
    expect(shown).toEqual([false]);
  });

  it.each([
    ["Escape", async (container: HTMLElement) => chip(container).dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "Escape", code: "Escape" }))],
    ["a refused chord", async (container: HTMLElement) => chip(container).dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "k", code: "KeyK" }))],
    ["the keyboard leaving the chip", async (container: HTMLElement) => chip(container).blur()],
    ["the page closing", async () => roots.at(-1)!.unmount()],
  ])("is taken back on %s", async (_end, end) => {
    const container = await page(true, told({ on: true }));
    await act(async () => chip(container).focus());
    await act(async () => chip(container).click());
    await act(async () => end(container));
    expect(calls()).toEqual([true, false]);
  });
});
