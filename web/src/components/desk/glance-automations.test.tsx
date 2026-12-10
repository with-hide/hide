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

it("stands with no automation, saying what one does, and `＋ 새 자동화` opens the new automation's form in a dialog", async () => {
  const made = vi.fn((close: () => void) => <button type="button" onClick={close} data-test-form="true">form</button>);
  await render(<GlanceAutomations automations={[]} desk={null} onOpen={vi.fn()} newForm={made} onAction={vi.fn()} />);
  expect(document.querySelector("[data-desk-glance-part='automations'] h3")?.textContent).toBe("AutomationsNew automation");
  expect(document.querySelector("[data-desk-glance-automations-empty]")?.textContent).toBe("Hand this bot work on a schedule");
  expect(made).not.toHaveBeenCalled();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-glance-automation-new]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog] [data-test-form]")).not.toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-test-form]")!.click());
  expect(document.querySelector("[data-desk-glance-automation-dialog]")).toBeNull();
});

it("holds 편집, 지금 실행, 멈춤 or 다시 켜기 and 삭제 in a row's ⋯, and 삭제 acts only once confirmed", async () => {
  const acted: [string, string][] = [];
  const onAction = (id: string, action: string) => acted.push([id, action]);
  await render(<GlanceAutomations automations={[automation()]} desk={null} onOpen={vi.fn()} newForm={null} onAction={onAction} />);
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
  await render(<GlanceAutomations automations={[automation({ paused: { reason: "operator", at_unix_ms: 0 } })]} desk={null} onOpen={vi.fn()} newForm={null} onAction={onAction} />);
  await press(document.querySelector("[data-desk-glance-automation-more]")!);
  expect(items()).toEqual(["Edit", "Run now", "Turn on again", "Delete"]);
});

// Operator 2026-12-06 (Doop `YGr_N3Z_iL` A, `tpdLtpGW1w`): the part's name carries the automation icon once and no row
// repeats it; a once automation not yet run is a booking, `Scheduled` by its name and its date under it; one whose time
// was taken folds behind `Ended n` at the part's foot and opens dimmed with its result's mark, when it ran and its thread;
// a run still going stays with the others.
const HOUR = 3_600_000;
const ran = (started: number, thread: number) => ({ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: started, ended_at_unix_ms: started + 60_000, state: "succeeded", attempt: 1, opened: false, resumable: false, thread: { number: thread, state: "done" } });

it("names the part once with the automation icon, books a once automation not yet run and folds the ones already run behind `Ended n`", async () => {
  const now = Date.now();
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  yesterday.setHours(12, 0, 0, 0);
  const once = (date: string) => ({ kind: "once", date, time: "15:00" }) as Automation["schedule"];
  await render(
    <GlanceAutomations
      automations={[
        automation({ id: "ended", name: "Release notes", schedule: once("2026-12-05"), reads_as: once("2026-12-05"), records: [ran(yesterday.getTime(), 57)] as Automation["records"] }),
        automation({ id: "daily", next_run_at_unix_ms: now + HOUR }),
        automation({ id: "booked", name: "Pre-release checklist", schedule: once("2099-12-08"), reads_as: once("2099-12-08"), next_run_at_unix_ms: now + 48 * HOUR }),
        automation({ id: "going", name: "Running once", schedule: once("2026-12-06"), reads_as: once("2026-12-06"), running: true }),
      ]}
      desk={null}
      onOpen={vi.fn()}
      newForm={null}
      onAction={vi.fn()}
    />,
  );
  const head = document.querySelector("[data-desk-glance-part='automations'] h3")!;
  expect(head.querySelector(".lucide-repeat")).not.toBeNull();
  expect(head.querySelector("[data-desk-glance-count]")?.textContent).toBe("4");
  const rows = () => [...document.querySelectorAll<HTMLElement>("[data-desk-glance-automation]")];
  // No row draws the kind's icon; the ended one is behind `Ended 1`, the running once automation stays up.
  expect(document.querySelector("[data-desk-glance-automation] .lucide-repeat")).toBeNull();
  expect(rows().map((row) => row.dataset.deskGlanceAutomation)).toEqual(["daily", "booked", "going"]);
  const booked = document.querySelector<HTMLElement>("[data-desk-glance-automation='booked']")!;
  expect(booked.dataset.deskGlanceAutomationOnce).toBe("booked");
  expect(booked.querySelector("[data-desk-glance-automation-booked]")?.textContent).toBe("Scheduled");
  expect(booked.textContent).toContain("Once · Tue 12-08 15:00");
  for (const id of ["daily", "going"]) expect(document.querySelector(`[data-desk-glance-automation='${id}'] [data-desk-glance-automation-booked]`)).toBeNull();
  const more = document.querySelector<HTMLElement>("[data-desk-glance-more='automations']")!;
  expect(more.textContent).toBe("Ended 1");
  await act(async () => more.click());
  expect(rows().map((row) => row.dataset.deskGlanceAutomation)).toEqual(["daily", "booked", "going", "ended"]);
  const ended = document.querySelector<HTMLElement>("[data-desk-glance-automation='ended']")!;
  expect(ended.dataset.deskGlanceAutomationOnce).toBe("ended");
  expect(ended.className).toContain("opacity-(--opacity-dimmed)");
  expect(ended.querySelector("[data-desk-glance-slot] .lucide-check")).not.toBeNull();
  expect(ended.textContent).toContain("Once · #57");
  expect(ended.textContent).toContain("Yesterday 12:00");
});

it("opens a row's ⋯ menu on a right-click on the row, and each item acts as it does there", async () => {
  const acted: [string, string][] = [];
  await render(<GlanceAutomations automations={[automation()]} desk={null} onOpen={vi.fn()} newForm={null} onAction={(id, action) => acted.push([id, action])} />);
  const row = document.querySelector("[data-desk-glance-automation='a1']")!;
  await act(async () => { row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(items()).toEqual(["Edit", "Run now", "Pause", "Delete"]);
  await act(async () => [...document.querySelectorAll<HTMLElement>("[role='menuitem']")].find((item) => item.textContent === "Run now")!.click());
  expect(acted).toEqual([["a1", "run"]]);
});
