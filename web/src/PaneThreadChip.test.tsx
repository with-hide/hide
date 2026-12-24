// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { PaneHeaderBand } from "./PaneHeaderBand";
import { PaneThreadChip } from "./PaneThreadChip";
import type { DeskJob, DeskJobsSection, DeskSection, DeskThreadRow, PaneHeader, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { paneThread } from "./threadTabs";
import { useUiStore } from "./ui";

// Expected answers are final.html ⑤ (operator 2026-12-05): the head of a session a Hide Bot thread started has no
// `나도 참여 중` and no `Hide Bot으로`; its turn row starts with `#n`, which opens that thread, the way back the thread's
// head's `작업공간 ↗` points the other way along. A session on a connected device has it too, and one no thread
// started, or any while Hide Bot is off, has none.

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

const DEVICE = "mini";
const DEVICE_PANE = `remote:${DEVICE}:pane:w2:p7`;
const card = (pane: string, thread: number | null): DeskJob => ({ id: `job-${pane}`, pane_id: pane, thread, bot: null, title: "세금 정리", agent_kind: "claude" }) as unknown as DeskJob;
const jobs = (one: DeskJob[]): DeskJobsSection => ({ jobs: one, workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } });
const row = (number: number): DeskThreadRow => ({ number, title: "나 세금떄문에..", bot: undefined }) as unknown as DeskThreadRow;
const desk = (enabled: boolean) => ({ settings: { enabled }, bots: [] }) as unknown as DeskSection;
/** A device's checkout whose bot group keeps thread 9's tab, holding the device's pane. */
const rest = (mode: "one_line" | "off" = "one_line"): SnapshotRest => ({
  status: {
    pane_focus_request: null,
    remote: [{ session: { workspaces: [{ id: "w-mini", device_id: DEVICE, checkouts: [{ id: "c-mini", path: "/m", tabs: [{ id: "t9", panes: [{ id: DEVICE_PANE }] }], agent_groups: { groups: [{ id: "g", role: "desk", bot: null, tabs: ["t9"], threads: [{ thread: 9, tab_id: "t9" }] }] } }] }] } }],
  },
  navigator: { siblings_shown: 5, workspaces: [] },
  ui_state: { pane_turn_row_mode: mode },
}) as unknown as SnapshotRest;
const quiet: PaneHeader = { working: false, notice: null, band: null } as PaneHeader;

async function mount(paneId: string) {
  const actions = createActions(() => true);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><header data-head="true"><PaneThreadChip paneId={paneId} actions={actions} turnRow={false} /></header><PaneHeaderBand paneId={paneId} header={quiet} actions={actions} /></TooltipProvider>));
  return host;
}

it("starts the turn row of a session a thread started with #n, which opens that thread", async () => {
  useShellStore.setState({ desk: desk(true), rest: rest(), deskJobs: jobs([card("w1:p5", 17)]), deskThreads: { rows: [row(17)], live_rows: [] } as never, agents: [] });
  const host = await mount("w1:p5");
  const turn = host.querySelector<HTMLElement>("[data-pane-turn-part='request']")!;
  const chip = turn.firstElementChild as HTMLElement;
  expect(chip.dataset.paneThread).toBe("17");
  expect(chip.textContent).toBe("#17");
  expect(chip.getAttribute("aria-label")).toBe("Back to thread #17 나 세금떄문에..");
  // One place at a time: the head holds none while the turn row draws it.
  expect(host.querySelector("[data-head] [data-pane-thread]")).toBeNull();
  await act(async () => chip.click());
  expect(useUiStore.getState().deskRoom.thread).toBe(17);
  expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
});

it("finds the thread of a session on a connected device by the thread tab it stands in", async () => {
  useShellStore.setState({ desk: desk(true), rest: rest(), deskJobs: jobs([]), deskThreads: { rows: [], live_rows: [] } as never, agents: [] });
  const host = await mount(DEVICE_PANE);
  expect(host.querySelector("[data-pane-turn-part='request'] [data-pane-thread]")?.getAttribute("data-pane-thread")).toBe("9");
});

it("stands on the head itself while the View menu turns the turn row off", async () => {
  useShellStore.setState({ desk: desk(true), rest: rest("off"), deskJobs: jobs([card("w1:p5", 17)]), deskThreads: { rows: [row(17)], live_rows: [] } as never, agents: [] });
  const host = await mount("w1:p5");
  expect(host.querySelector("[data-head] [data-pane-thread]")?.getAttribute("data-pane-thread")).toBe("17");
  expect(host.querySelector("[data-pane-header-band]")).toBeNull();
});

it("draws none for a session no thread started, and none while Hide Bot is off", async () => {
  useShellStore.setState({ desk: desk(true), rest: rest(), deskJobs: jobs([card("w1:p5", null)]), deskThreads: { rows: [], live_rows: [] } as never, agents: [] });
  const plain = await mount("w1:p5");
  expect(plain.querySelector("[data-pane-thread]")).toBeNull();
  expect(plain.querySelector("[data-pane-header-band]")).toBeNull();
  useShellStore.setState({ desk: desk(false), deskJobs: jobs([card("w1:p6", 17)]) });
  const off = await mount("w1:p6");
  expect(off.querySelector("[data-pane-thread]")).toBeNull();
});

it("reads a pane's thread from its card before its tab, and none for a pane in no thread's tab", () => {
  expect(paneThread(rest(), jobs([card(DEVICE_PANE, 4)]), DEVICE_PANE)).toBe(4);
  expect(paneThread(rest(), jobs([]), DEVICE_PANE)).toBe(9);
  expect(paneThread(rest(), jobs([]), "w1:p1")).toBeNull();
});
