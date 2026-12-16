// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AskHotkeyStatus, HostBridge } from "../host";
import { settingsGroups } from "../settings";

// Operator, 2026-12-15: Ask with a hotkey is turned on in Settings › Labs alone, which only a desktop app that has it shows.
const app: { tell: (status: AskHotkeyStatus) => void; set: ReturnType<typeof vi.fn> } = { tell: () => undefined, set: vi.fn() };
const tabs = (labs: boolean) => settingsGroups(labs).map((group) => [group.id, group.tabs.at(-1)]);

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  app.set.mockReset();
});
afterEach(() => {
  document.body.innerHTML = "";
  delete (window as { hideHost?: unknown }).hideHost;
  vi.unstubAllGlobals();
});

/** The page as an app with this bridge draws it; `status` null is an app without the feature, which never answers. */
async function page(bridge: boolean, status: AskHotkeyStatus | null) {
  if (bridge) (window as { hideHost?: unknown }).hideHost = { kind: "electron", askHotkey: { onStatus: (listener: typeof app.tell) => { app.tell = listener; if (status) listener(status); return () => undefined; }, set: app.set }, appNotes: { onList: (listener: (apps: unknown[]) => void) => { listener([{ key: "app.chat", name: "Chat", tries: 3, lines: [] }]); return () => undefined; }, forget: () => Promise.resolve(true) } } as unknown as HostBridge;
  const { LabsTab } = await import("./LabsTab");
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  await act(async () => root.render(<LabsTab />));
  return container;
}

it("is the App group's last page where the app has something in it, and nowhere else", () => {
  expect(tabs(true)).toEqual([["app", "labs"], ["machine", "github"]]);
  expect(tabs(false)).toEqual([["app", "shortcuts"], ["machine", "github"]]);
});

it("draws nothing in a browser tab or an app without the feature", async () => {
  expect((await page(false, null)).innerHTML).toBe("");
  expect((await page(true, null)).innerHTML).toBe("");
});

it("shows the app's own switch, turns it, and follows the app wherever it was turned", async () => {
  const container = await page(true, { on: false, chord: "⌘⇧Space", taken: false });
  const toggle = container.querySelector<HTMLElement>('[role="switch"]')!;
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  await act(async () => toggle.click());
  expect(app.set).toHaveBeenCalledExactlyOnceWith(true);
  // The switch is the app's: it moves when the app says so.
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  await act(async () => app.tell({ on: true, chord: "⌘⇧Space", taken: false }));
  expect(toggle.getAttribute("aria-checked")).toBe("true");
});

it("names the feature Hide & Peek and its note says which chord to press", async () => {
  const container = await page(true, { on: false, chord: "⌘⇧Space", taken: false });
  expect(container.textContent).toContain("Hide & Peek");
  expect(container.textContent).toContain("In any app, press ⌘⇧Space, pick what's on the screen and ask Hide.");
  expect(container.textContent).not.toContain("Ask with a hotkey");
  // The chord stands once on the row, in the note (the approved mockup), not again as a keycap beside the title.
  expect(container.textContent!.split("⌘⇧Space").length - 1).toBe(1);
  expect(container.querySelector("kbd")).toBeNull();
});

it("says on its row why it stayed off when another app holds the chord", async () => {
  const container = await page(true, { on: false, chord: "Ctrl+Shift+Space", taken: true });
  expect(container.querySelector("[data-ask-hotkey-taken]")!.textContent).toBe("Another app uses Ctrl+Shift+Space, so this stays off.");
  await act(async () => app.tell({ on: false, chord: "Ctrl+Shift+Space", taken: false }));
  expect(container.querySelector("[data-ask-hotkey-taken]")).toBeNull();
});

it("has what was learned about apps under the switch only while it is on", async () => {
  const container = await page(true, { on: false, chord: "⌘⇧Space", taken: false });
  expect(container.querySelector("[data-app-notes]")).toBeNull();
  await act(async () => app.tell({ on: true, chord: "⌘⇧Space", taken: false }));
  expect(container.querySelector("[data-app-notes] summary")!.textContent).toBe("Learned about apps: 1");
  await act(async () => app.tell({ on: false, chord: "⌘⇧Space", taken: false }));
  expect(container.querySelector("[data-app-notes]")).toBeNull();
});
