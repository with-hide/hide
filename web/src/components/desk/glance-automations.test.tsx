// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Automation } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { AutomationsTab, NextAutomationPart, type AutomationPresses } from "./glance-automations";

// mission-168 (Doop frames 8 and 17): the 자동화 tab draws one card per automation under `자동화 N` and `＋ 새 자동화`,
// which opens the automation screen's own form; a card's switch pauses or turns it on again, `지금 실행` runs it, its last
// run's thread opens in the 스레드 tab, a press opens its detail, and its `⋯` and right-click hold 편집 and 삭제, the last
// only after its confirm. 개요's `다음 자동화` is the soonest of them as the same card.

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

const presses = (acted: [string, string | number][] = []): AutomationPresses => ({
  onOpen: (id) => acted.push([id, "open"]),
  onAction: (id, action) => acted.push([id, action]),
  onThread: (thread, bot) => acted.push([bot, thread]),
});

it("stands with no automation, saying what one does, and `＋ 새 자동화` opens the new automation's form in a dialog", async () => {
  const made = vi.fn((close: () => void) => <button type="button" onClick={close} data-test-form="true">form</button>);
  await render(<AutomationsTab automations={[]} desk={null} newForm={made} presses={presses()} />);
  expect(document.querySelector("[data-desk-automations-tab] h2")?.textContent).toBe("Automations");
  expect(document.querySelector("[data-desk-automations-tab] p")?.textContent).toBe("Hand this bot work on a schedule");
  expect(made).not.toHaveBeenCalled();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-automation-new]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog] [data-test-form]")).not.toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-test-form]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog]")).toBeNull();
});

const HOUR = 3_600_000;
const ran = (started: number, thread: number) => ({ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: started, ended_at_unix_ms: started + 60_000, state: "succeeded", attempt: 1, opened: false, resumable: false, thread: { number: thread, bot: "b1", state: "done" } });

it("draws a card per automation: its switch, schedule and agent, last run with its thread, next time and 지금 실행 (frame 8)", async () => {
  const now = Date.now();
  const acted: [string, string | number][] = [];
  await render(
    <AutomationsTab
      automations={[
        automation({ id: "daily", name: "새 댓글 확인", next_run_at_unix_ms: now + HOUR, records: [ran(now - 2 * HOUR, 129)] as Automation["records"] }),
        automation({ id: "paused", name: "경쟁 채널 보기", paused: { reason: "operator", at_unix_ms: 0 } }),
        automation({ id: "going", name: "주간 정리", running: true }),
      ]}
      desk={null}
      newForm={null}
      presses={presses(acted)}
    />,
  );
  expect(document.querySelector("[data-desk-automations-tab] h2 [data-desk-glance-count]")?.textContent).toBe("3");
  const card = (id: string) => document.querySelector<HTMLElement>(`[data-desk-glance-automation='${id}']`)!;
  expect(card("daily").textContent).toContain("Weekdays 09:00 · Bot's setting");
  expect(card("daily").querySelector("[data-desk-glance-automation-thread]")?.getAttribute("data-desk-glance-automation-thread")).toBe("129");
  expect(card("paused").className, "a paused one is dimmed").toContain("opacity-(--opacity-dimmed)");
  expect(card("paused").querySelector("[data-desk-glance-automation-next]")?.textContent).toBe("Paused");
  expect(card("going").querySelector("[data-desk-glance-automation-running]")?.textContent).toBe("Running");
  expect(card("going").querySelector<HTMLButtonElement>("[data-desk-glance-automation-run]")!.disabled, "a run going refuses another").toBe(true);
  await act(async () => card("daily").querySelector<HTMLElement>("[data-desk-glance-automation-switch]")!.click());
  await act(async () => card("paused").querySelector<HTMLElement>("[data-desk-glance-automation-switch]")!.click());
  await act(async () => card("daily").querySelector<HTMLElement>("[data-desk-glance-automation-run]")!.click());
  await act(async () => card("daily").querySelector<HTMLElement>("[data-desk-glance-automation-thread]")!.click());
  await act(async () => card("daily").querySelector<HTMLElement>("[aria-label='새 댓글 확인']")!.click());
  expect(acted).toEqual([["daily", "pause"], ["paused", "resume"], ["daily", "run"], ["b1", 129], ["daily", "open"]]);
});

it("holds 편집 and 삭제 in a card's ⋯ and its right-click, and 삭제 acts only once confirmed", async () => {
  const acted: [string, string | number][] = [];
  await render(<AutomationsTab automations={[automation()]} desk={null} newForm={null} presses={presses(acted)} />);
  await press(document.querySelector("[data-desk-glance-automation-more]")!);
  expect(items()).toEqual(["Edit", "Delete"]);
  await press([...document.querySelectorAll("[role='menuitem']")].find((item) => item.textContent === "Edit")!);
  const card = document.querySelector("[data-desk-glance-automation='a1']")!;
  await act(async () => { card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(items()).toEqual(["Edit", "Delete"]);
  await act(async () => [...document.querySelectorAll<HTMLElement>("[role='menuitem']")].find((item) => item.textContent === "Delete")!.click());
  expect(acted).toEqual([["a1", "edit"]]);
  await act(async () => document.querySelector<HTMLElement>("[data-automation-remove-yes]")!.click());
  expect(acted.at(-1)).toEqual(["a1", "remove"]);
});

// Operator 2026-12-06 (Doop `tpdLtpGW1w`): a once automation not yet run is a booking, `Scheduled` by its name and its date
// under it; one whose time was taken folds behind `Ended n` at the foot, dimmed, with no switch; a run still going stays.
it("books a once automation not yet run and folds the ones already run behind `Ended n`", async () => {
  const now = Date.now();
  const once = (date: string) => ({ kind: "once", date, time: "15:00" }) as Automation["schedule"];
  await render(
    <AutomationsTab
      automations={[
        automation({ id: "ended", name: "Release notes", schedule: once("2026-12-05"), reads_as: once("2026-12-05"), records: [ran(now - 30 * HOUR, 57)] as Automation["records"] }),
        automation({ id: "daily", next_run_at_unix_ms: now + HOUR }),
        automation({ id: "booked", name: "Pre-release checklist", schedule: once("2099-12-08"), reads_as: once("2099-12-08"), next_run_at_unix_ms: now + 48 * HOUR }),
        automation({ id: "going", name: "Running once", schedule: once("2026-12-06"), reads_as: once("2026-12-06"), running: true }),
      ]}
      desk={null}
      newForm={null}
      presses={presses()}
    />,
  );
  const cards = () => [...document.querySelectorAll<HTMLElement>("[data-desk-glance-automation]")];
  expect(cards().map((one) => one.dataset.deskGlanceAutomation)).toEqual(["daily", "booked", "going"]);
  const booked = document.querySelector<HTMLElement>("[data-desk-glance-automation='booked']")!;
  expect(booked.querySelector("[data-desk-glance-automation-booked]")?.textContent).toBe("Scheduled");
  expect(booked.textContent).toContain("Once · Tue 12-08 15:00");
  const more = document.querySelector<HTMLElement>("[data-desk-glance-more='automations']")!;
  expect(more.textContent).toBe("Ended 1");
  await act(async () => more.click());
  const ended = document.querySelector<HTMLElement>("[data-desk-glance-automation='ended']")!;
  expect(ended.className).toContain("opacity-(--opacity-dimmed)");
  expect(ended.querySelector("[data-desk-glance-automation-switch]"), "nothing is left to turn on").toBeNull();
});

it("names the soonest automation that runs on its own in 개요, else what automations do and `＋ 새 자동화`, whose form opens over the bot (frame 17)", async () => {
  const now = Date.now();
  const onAll = vi.fn();
  const made = vi.fn((close: () => void) => <button type="button" onClick={close} data-test-form="true">form</button>);
  await render(<NextAutomationPart automations={[automation({ id: "later", next_run_at_unix_ms: now + 5 * HOUR }), automation({ id: "paused", paused: { reason: "operator", at_unix_ms: 0 } }), automation({ id: "soon", next_run_at_unix_ms: now + HOUR })]} desk={null} presses={presses()} onAll={onAll} newForm={made} />);
  expect([...document.querySelectorAll<HTMLElement>("[data-desk-glance-automation]")].map((one) => one.dataset.deskGlanceAutomation)).toEqual(["soon"]);
  expect(document.querySelector("[data-desk-glance-automations-all]")?.textContent).toBe("Automations 3");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-automations-all]")!.click());
  expect(onAll).toHaveBeenCalledTimes(1);
  document.body.innerHTML = "";
  await render(<NextAutomationPart automations={[automation({ paused: { reason: "operator", at_unix_ms: 0 } })]} desk={null} presses={presses()} onAll={onAll} newForm={made} />);
  expect(document.querySelector("[data-desk-glance-automations-empty]")?.textContent).toBe("Hand this bot work on a scheduleNew automation");
  // The verify of mission-168: the press opens the new automation's form over the bot, as the 자동화 tab's does, not the tab.
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-automation-new]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog] [data-test-form]")).not.toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-test-form]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog]")).toBeNull();
  expect(onAll).toHaveBeenCalledTimes(1);
});
