// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskOutput } from "../../desk";
import { useUiStore } from "../../ui";
import type { AskLine } from "../open-asks";
import { TooltipProvider } from "../ui/tooltip";
import { OutputShelf, outputLines, trayViews } from "./output-shelf";
import type { RunningWork } from "./running-work";
import { ThreadAsks, type TrayRunning } from "./thread-asks";

// The tray's rows reach the terminal's modules, whose colours read a canvas a test window has none of.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

// Expected answers are the Doop page `볼 것 더 잘 보이게 (12-07)`, candidate B, frames ⑤ and ⑥ (operator 2026-12-07).

const output = (id: string, seen: boolean): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/tax/2026/${id}.md`, url: null });
const ASK: AskLine = { id: "missed-1-0", text: "PR #3711을 지금 머지할지", at_unix_ms: 1_000 };
const WORK: RunningWork = { sessions: 1, subagents: 0, background: 0, since: 500, items: [] };
const RUNNING: TrayRunning = { work: WORK, onGo: () => undefined, onOpen: () => undefined, canGo: () => false };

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

function host() {
  const element = document.createElement("div");
  document.body.append(element);
  const root = createRoot(element);
  mounted.push(root);
  return { element, root };
}

/** The tray over a session's box, its Views being `outputs`, as `ThreadView` mounts it. */
async function tray(outputs: DeskOutput[], opened: string[] = []) {
  const { element, root } = host();
  const draw = (next: DeskOutput[]) => root.render(<TooltipProvider><ThreadAsks asks={[ASK]} onGo={vi.fn()} onSet={vi.fn()} views={trayViews(outputLines(next, (one) => opened.push(one.id)))} running={RUNNING} /></TooltipProvider>);
  await act(async () => draw(outputs));
  return { element, redraw: (next: DeskOutput[]) => act(async () => draw(next)) };
}

it("stands 볼 것 between 확인할 것 and 도는 중, one head row of its count and the newest name, only while a View is not looked at", async () => {
  const { element, redraw } = await tray([output("01-hometax", false), output("02-vat", false), output("notes", true)]);
  const order = Array.from(element.querySelectorAll("[data-desk-thread-ask-row], [data-tray-views-head], [data-running-head]"), (one) => (one.hasAttribute("data-desk-thread-ask-row") ? "ask" : one.hasAttribute("data-tray-views-head") ? "views" : "running"));
  expect(order).toEqual(["ask", "views", "running"]);
  const head = element.querySelector<HTMLElement>("[data-tray-views-head]")!;
  expect(head.textContent).toBe("To look at 2·01-hometax.md +1 more");
  expect(head.querySelector('[data-mark="look"]'), "the foreground dot").not.toBeNull();
  // One View left: its name alone.
  await redraw([output("01-hometax", true), output("02-vat", false)]);
  expect(element.querySelector("[data-tray-views-head]")?.textContent).toBe("To look at 1·02-vat.md");
  // All looked at: the line goes, and the rest of the tray stays.
  await redraw([output("01-hometax", true), output("02-vat", true)]);
  expect(element.querySelector("[data-tray-views]")).toBeNull();
  expect(element.querySelector("[data-running-head]")).not.toBeNull();
});

it("unfolds under the same head row the 뷰 N chip's own rows of the Views not looked at, opens one as that chip's row does, and lets it leave once looked at", async () => {
  const views = [output("01-hometax", false), output("02-vat", false), output("notes", true)];
  const opened: string[] = [];
  const { element, redraw } = await tray(views, opened);
  const head = () => element.querySelector<HTMLElement>("[data-tray-views-head]")!;
  const folded = { text: head().textContent, look: head().className };
  await act(async () => head().click());
  expect({ text: head().textContent, look: head().className }).toEqual(folded);
  expect(head().getAttribute("aria-expanded")).toBe("true");
  const rows = () => Array.from(element.querySelectorAll<HTMLElement>("[data-tray-views-list] [data-desk-view-row]"));
  expect(rows().map((row) => row.dataset.deskViewRow)).toEqual(["01-hometax", "02-vat"]);
  // The rows are the chip's: the same row, drawn from the same View, reads the same in the chip's menu.
  const chip = host();
  await act(async () => chip.root.render(<TooltipProvider><OutputShelf outputs={views} pulls={[]} onOpen={vi.fn()} onPull={vi.fn()} /></TooltipProvider>));
  await act(async () => chip.element.querySelector<HTMLElement>("[data-desk-views]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
  const menuRow = document.body.querySelector<HTMLElement>('[data-desk-views-list] [data-desk-view-row="01-hometax"]')!;
  expect(rows()[0]!.textContent).toBe(menuRow.textContent);
  await act(async () => rows()[0]!.click());
  expect(opened).toEqual(["01-hometax"]);
  await redraw([{ ...views[0]!, seen: true }, views[1]!, views[2]!]);
  expect(rows().map((row) => row.dataset.deskViewRow)).toEqual(["02-vat"]);
  // A press on the head row folds it again.
  await act(async () => head().click());
  expect(element.querySelector("[data-tray-views-list]")).toBeNull();
});

it("folds the unfolded 볼 것 line on Esc before Esc reaches what is under it", async () => {
  const under = vi.fn();
  const pop = useUiStore.getState().pushEscape(under);
  try {
    const { element } = await tray([output("01-hometax", false)]);
    await act(async () => element.querySelector<HTMLElement>("[data-tray-views-head]")!.click());
    expect(element.querySelector("[data-tray-views]")?.getAttribute("data-tray-views-open")).toBe("true");
    await act(async () => useUiStore.getState().escapeLayers.at(-1)!());
    expect(element.querySelector("[data-tray-views]")?.getAttribute("data-tray-views-open")).toBe("false");
    expect(under).not.toHaveBeenCalled();
  } finally {
    pop();
  }
});
