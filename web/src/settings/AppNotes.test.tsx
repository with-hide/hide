// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppNotesRow, HostBridge } from "../host";
import { AppNotes } from "./AppNotes";

const CHAT: AppNotesRow = { key: "app.chat", name: "Chat", tries: 12, lines: ["the + button opens a box"] };
const CALENDAR: AppNotesRow = { key: "app.calendar", name: "Calendar", tries: 0, lines: ["press tab after the title"] };
let kept: AppNotesRow[];
/** The app: it deletes, tells the page what is left, then answers; `stuck` is a file that cannot be written. */
let tell: (apps: AppNotesRow[]) => void = () => undefined;
let stuck: boolean;
const forget = vi.fn((key?: string) => {
  if (stuck) return Promise.resolve(false);
  tell((kept = key === undefined ? [] : kept.filter((app) => app.key !== key)));
  return Promise.resolve(true);
});

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  kept = [CHAT, CALENDAR];
  forget.mockClear();
  stuck = false;
});
afterEach(() => {
  document.body.innerHTML = "";
  delete (window as { hideHost?: unknown }).hideHost;
  vi.unstubAllGlobals();
});

async function page(bridge = true) {
  if (bridge) (window as { hideHost?: unknown }).hideHost = { kind: "electron", appNotes: { onList: (listener: typeof tell) => { tell = listener; listener(kept); return () => void (tell = () => undefined); }, forget } } as unknown as HostBridge;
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
    "ChatDeletethe + button opens a box12 tries did not go through in the background",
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

it("follows what the app learns while it is open, so a delete of all takes nothing unseen", async () => {
  kept = [];
  const container = await page();
  expect(container.innerHTML).toBe("");
  await act(async () => tell([CHAT]));
  await act(async () => tell([CALENDAR, CHAT]));
  expect([...container.querySelectorAll("[data-app-notes-app]")].map((row) => row.getAttribute("data-app-notes-app"))).toEqual(["app.calendar", "app.chat"]);
});

it("says on the place pressed when a delete did not go through, and keeps the list", async () => {
  stuck = true;
  const container = await page();
  const one = '[data-app-notes-app="app.chat"]';
  await press(container, `${one} button`);
  await press(container, `${one} button`);
  expect(container.querySelector(`${one} [data-app-notes-failed]`)!.textContent).toBe("Could not delete it. Try again.");
  expect(container.querySelectorAll("[data-app-notes-failed]")).toHaveLength(1);
  expect(container.querySelector("summary")!.textContent).toBe("Learned about apps: 2");
  stuck = false;
  await press(container, "[data-app-notes-all]");
  await press(container, "[data-app-notes-all]");
  expect(container.innerHTML).toBe("");
});
