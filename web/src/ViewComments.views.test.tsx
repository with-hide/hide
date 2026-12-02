// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { OpenedView, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { PaneViews } from "./ViewComments";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const savedShell = useShellStore.getState();
const NOW = Date.parse("2026-12-02T12:00:00Z");

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
});
afterEach(() => {
  useShellStore.setState(savedShell, true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const row = (id: string, extra: Partial<OpenedView> = {}): OpenedView => ({ pane_id: "a1", view_id: id, kind: "file", label: `${id}.md`, path: `/repo/${id}.md`, comments: 0, ...extra });
const ago = (ms: number) => ({ opened_unix_ms: NOW - ms });

/** Mounts `a1`'s views chip over `opened`, runs `check` and unmounts however it ends. */
async function withChip(opened: OpenedView[], check: (container: HTMLElement, open: () => Promise<void>) => Promise<void>) {
  useShellStore.setState({ rest: { workspace_view: { feedback: { comments: [], groups: [], opened } } } as unknown as SnapshotRest });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () => root.render(<TooltipProvider><PaneViews paneId="a1" name="Agent" actions={createActions(() => true)} /></TooltipProvider>));
    // jsdom has no PointerEvent; Radix reads only the button and the modifier keys.
    const open = () => act(async () => { container.querySelector<HTMLElement>("[data-pane-views]")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })); });
    await check(container, open);
  } finally {
    await act(async () => root.unmount());
  }
}
const times = (...ids: string[]) => ids.map((id) => document.querySelector(`[data-pane-view-opened="${id}"]`)?.textContent ?? null);
const grid = () => document.querySelector("[data-pane-views-list]")!.className;

it("shows each row's last-open time in the sidebar's short form, and none for a View without a stamp", async () => {
  await withChip([row("now", ago(5_000)), row("minutes", ago(3 * 60_000)), row("hours", ago(2 * 3_600_000)), row("days", ago(61 * 86_400_000)), row("old")], async (_, open) => {
    await open();
    expect(times("now", "minutes", "hours", "days", "old")).toEqual(["now", "3m", "2h", "61d", null]);
  });
});

it("reads the clock when the list opens, not when the snapshot last arrived", async () => {
  await withChip([row("a", ago(5_000))], async (_, open) => {
    vi.setSystemTime(NOW + 20 * 60_000);
    await open();
    expect(times("a")).toEqual(["20m"]);
  });
});

it("draws a right-hand column only when some row fills it, so an empty one leaves no gap", async () => {
  await withChip([row("a"), row("b")], async (_, open) => {
    await open();
    expect(grid()).toContain("grid-cols-[auto_minmax(0,1fr)]");
  });
  document.body.innerHTML = "";
  await withChip([row("a", { ...ago(60_000), comments: 2 }), row("b", { unseen: true })], async (_, open) => {
    await open();
    expect(grid()).toContain("grid-cols-[auto_minmax(0,1fr)_auto_auto_auto]");
    expect(document.querySelectorAll("[data-pane-view-unseen]")).toHaveLength(1);
  });
});
