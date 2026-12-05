// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Automation } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { GlanceAutomations } from "./glance-automations";

// mission-134 decision 3 (Doop `2MhprVVwTe`, 줄에 올리면 ⋯): the automations part stands with no automation, one line
// and `＋ 새 자동화`; a row's `⋯` holds the automation screen's own actions, 편집 · 지금 실행 · 멈춤 (다시 켜기 once
// paused) · 삭제, the last only after its confirm.

const automation = (extra: Partial<Automation> = {}): Automation => ({
  id: "a1", name: "아침 PR 정리", task: "PR을 정리해 줘", schedule: { kind: "weekdays", time: "09:00" }, reads_as: { kind: "weekdays", time: "09:00" },
  next_run_at_unix_ms: null, agent: { kind: "claude" }, folder: { path: "/w", default: true, worktree: false }, running: false, done: false, unseen: 0, records: [],
  bot: { id: "b1" }, ...extra,
}) as Automation;

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});
async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
}
const press = (target: Element) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
const items = () => [...document.querySelectorAll<HTMLElement>("[role='menuitem']")].map((item) => item.textContent);

it("stands with no automation, saying what one does, and `＋ 새 자동화` makes one", async () => {
  const made = vi.fn();
  await render(<GlanceAutomations automations={[]} desk={null} onOpen={vi.fn()} onNew={made} onAction={vi.fn()} />);
  expect(document.querySelector("[data-desk-glance-part='automations'] h3")?.textContent).toBe("AutomationsNew automation");
  expect(document.querySelector("[data-desk-glance-automations-empty]")?.textContent).toBe("Hand this bot work on a schedule");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-automation-new]")!.click());
  expect(made).toHaveBeenCalledTimes(1);
});

it("holds 편집, 지금 실행, 멈춤 or 다시 켜기 and 삭제 in a row's ⋯, and 삭제 acts only once confirmed", async () => {
  const acted: [string, string][] = [];
  const onAction = (id: string, action: string) => acted.push([id, action]);
  await render(<GlanceAutomations automations={[automation()]} desk={null} onOpen={vi.fn()} onNew={vi.fn()} onAction={onAction} />);
  await press(document.querySelector("[data-desk-glance-automation-more]")!);
  expect(items()).toEqual(["Edit", "Run now", "Pause", "Delete"]);
  for (const name of ["Edit", "Run now", "Pause"]) {
    if (!items().length) await press(document.querySelector("[data-desk-glance-automation-more]")!);
    await press([...document.querySelectorAll("[role='menuitem']")].find((item) => item.textContent === name)!);
  }
  await press(document.querySelector("[data-desk-glance-automation-more]")!);
  await press([...document.querySelectorAll("[role='menuitem']")].find((item) => item.textContent === "Delete")!);
  expect(acted).toEqual([["a1", "edit"], ["a1", "run"], ["a1", "pause"]]);
  await act(async () => document.querySelector<HTMLElement>("[data-automation-remove-yes]")!.click());
  expect(acted.at(-1)).toEqual(["a1", "remove"]);

  document.body.innerHTML = "";
  await render(<GlanceAutomations automations={[automation({ paused: { reason: "operator", at_unix_ms: 0 } })]} desk={null} onOpen={vi.fn()} onNew={vi.fn()} onAction={onAction} />);
  await press(document.querySelector("[data-desk-glance-automation-more]")!);
  expect(items()).toEqual(["Edit", "Run now", "Turn on again", "Delete"]);
});
