// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppNotesRow, HostBridge } from "../host";
import { AppNotes } from "./AppNotes";

const CHAT: AppNotesRow = { key: "app.chat", name: "Chat", tries: 12, lines: ["the + button opens a box"] };
const CALENDAR: AppNotesRow = { key: "app.calendar", name: "Calendar", tries: 0, lines: ["press tab after the title"] };
let kept: AppNotesRow[];
const forget = vi.fn((key?: string) => Promise.resolve((kept = key === undefined ? [] : kept.filter((app) => app.key !== key))));

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  kept = [CHAT, CALENDAR];
  forget.mockClear();
});
afterEach(() => {
  document.body.innerHTML = "";
  delete (window as { hideHost?: unknown }).hideHost;
  vi.unstubAllGlobals();
});

async function page(bridge = true) {
  if (bridge) (window as { hideHost?: unknown }).hideHost = { kind: "electron", appNotes: { list: () => Promise.resolve(kept), forget } } as unknown as HostBridge;
  const container = document.body.appendChild(document.createElement("div"));
  await act(async () => createRoot(container).render(<AppNotes />));
  return container;
}
const press = (container: HTMLElement, selector: string) => act(async () => {
  const button = container.querySelector<HTMLElement>(selector)!;
  button.focus();
  button.click();
});

it("is one folded line that counts the apps, and lists each with its lines and tries", async () => {
  const container = await page();
  expect(container.querySelector("summary")!.textContent).toBe("Learned about apps: 2");
  expect(container.querySelector("details")!.open).toBe(false);
  expect([...container.querySelectorAll("[data-app-notes-app]")].map((row) => row.textContent)).toEqual([
    "ChatDeletethe + button opens a box12 tries counted",
    "CalendarDeletepress tab after the title",
  ]);
});

it("draws nothing while nothing is kept, or where the app keeps none", async () => {
  expect((await page(false)).innerHTML).toBe("");
  kept = [];
  expect((await page()).innerHTML).toBe("");
});

it("forgets one app or all of them on a second press, and looking elsewhere takes the first back", async () => {
  const container = await page();
  const one = '[data-app-notes-app="app.chat"] button';
  await press(container, one);
  expect(forget).not.toHaveBeenCalled();
  await act(async () => container.querySelector<HTMLElement>(one)!.blur());
  expect(container.querySelector(one)!.textContent).toBe("Delete");
  await press(container, one);
  await press(container, one);
  expect(forget).toHaveBeenLastCalledWith("app.chat");
  expect(container.querySelector("summary")!.textContent).toBe("Learned about apps: 1");
  await press(container, "[data-app-notes-all]");
  await press(container, "[data-app-notes-all]");
  expect(forget).toHaveBeenLastCalledWith(undefined);
  expect(container.innerHTML).toBe("");
});
