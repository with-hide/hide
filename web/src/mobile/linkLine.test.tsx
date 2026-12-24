// @vitest-environment jsdom
// What a lost connection looks like on every screen that says it (mission-177 c2): the dot beside the title alone, then one line.
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ListScreen } from "./ListScreen";
import { Detail } from "./Detail";
import { MissionsScreen } from "./MissionsScreen";
import { PrsScreen } from "./PrsScreen";
import { StartSheet } from "./StartSheet";
import { CLOSED_SHEET, patch, usePhone } from "./store";
import { PhoneLanguageBoundary } from "./language";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const initial = usePhone.getState();
let root: Root;
let container: HTMLElement;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
  patch({ screen: "app", connected: true, macName: "맥북", interfaceLanguage: "ko", groups: [], missions: [], prs: { projects: [], items: [], feedback: null, omitted: 0 },
    detail: { key: { device_id: "local", pane_id: "w1:p1" }, view: "conversation", tab: "conversation", rows: null, moreAskedAt: null, conversation: null, olderAskedAt: null, looks: null, look: null, ask: null, running: null, queue: null, leftover: null, offList: "일" } });
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  usePhone.setState(initial, true);
  vi.unstubAllGlobals();
});

it.each<[string, () => ReactNode]>([
  ["the agent list", () => <ListScreen hosted={false} />],
  ["missions", () => <MissionsScreen />],
  ["pull requests", () => <PrsScreen />],
  ["an agent", () => <Detail onBack={() => undefined} />],
])("on %s: a dot beside the title and nothing else, then one line in place of it", async (_name, screen) => {
  await act(async () => root.render(<><PhoneLanguageBoundary />{screen()}</>));
  const dots = () => container.querySelectorAll("header [data-phone-link-dot]").length;
  const line = () => container.querySelector("[data-phone-unreachable]")?.textContent ?? null;
  const controls = () => [...container.querySelectorAll<HTMLButtonElement | HTMLTextAreaElement>("button, textarea")].map((one) => one.disabled);
  const up = controls();
  expect([dots(), line()]).toEqual([0, null]);
  await act(async () => patch({ connected: false, away: "retrying" }));
  expect([dots(), line()]).toEqual([1, null]);
  expect(container.querySelector('[aria-busy="true"]')).toBeNull();
  // A field that went off for a second would drop the keyboard with it.
  expect(controls()).toEqual(up);
  await act(async () => patch({ away: "reconnecting" }));
  expect([dots(), line()]).toEqual([0, "맥북에 다시 연결하는 중"]);
  await act(async () => patch({ away: "unreachable" }));
  expect([dots(), line()]).toEqual([0, "맥북의 Hide가 꺼져 있거나 잠자고 있어요 · 다시 시도 중"]);
  await act(async () => patch({ connected: true }));
  expect([dots(), line()]).toEqual([0, null]);
});

it("the start sheet says it only once it lasts", async () => {
  patch({ startSheet: { ...CLOSED_SHEET, open: true } });
  await act(async () => root.render(<><PhoneLanguageBoundary /><StartSheet /></>));
  const line = () => document.querySelector("[data-phone-start-sheet] [data-phone-unreachable]")?.textContent ?? null;
  await act(async () => patch({ connected: false, away: "retrying" }));
  expect(line()).toBeNull();
  await act(async () => patch({ away: "reconnecting" }));
  expect(line()).toBe("맥북에 다시 연결하는 중");
});
