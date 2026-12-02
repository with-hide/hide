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

const row = (id: string, ago?: number): OpenedView => ({ pane_id: "a1", view_id: id, kind: "file", label: `${id}.md`, path: `/repo/${id}.md`, comments: 0, ...(ago === undefined ? {} : { opened_unix_ms: NOW - ago }) });

it("shows each row's last-open time in the sidebar's short form, and none for a View without a stamp", async () => {
  const opened = [row("now", 5_000), row("minutes", 3 * 60_000), row("hours", 2 * 3_600_000), row("days", 61 * 86_400_000), row("old")];
  useShellStore.setState({ rest: { workspace_view: { feedback: { comments: [], groups: [], opened } } } as unknown as SnapshotRest });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneViews paneId="a1" name="Agent" actions={createActions(() => true)} /></TooltipProvider>));
  // jsdom has no PointerEvent; Radix reads only the button and the modifier keys.
  const trigger = container.querySelector<HTMLElement>("[data-pane-views]")!;
  await act(async () => trigger.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
  const times = (id: string) => document.querySelector(`[data-pane-view-opened="${id}"]`)?.textContent ?? null;
  expect(["now", "minutes", "hours", "days", "old"].map(times)).toEqual(["now", "3m", "2h", "61d", null]);
  await act(async () => root.unmount());
});
