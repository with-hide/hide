// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { DeskOutOfSight } from "./deskFront";
import { SessionCard } from "./SessionPaneCard";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
vi.mock("./terminals", async (original) => ({ ...await original<typeof import("./terminals")>(), attachTerminal: () => () => {}, setTextScale: () => {}, requestView: () => {} }));

const saved = useShellStore.getState();
afterEach(() => {
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

// A session shown on a desk is read and kept awake there, so the core hears it shows only while it can be seen: a tool
// stacked in front of the desk leaves the desk laid out under it.
it("says its session shows only while the desk is in sight", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const pane = { id: "worker", device_id: "local", device_pane_id: "worker", terminal_id: "term-worker", cwd: "/p", engine_label: null, terminal_title: "claude", identity_label: "worker", status_code: "waiting" };
  useShellStore.setState({ agents: [], rest: { navigator: { focused_device_id: "local", devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }], workspaces: [{ id: "p", device_id: "local", checkouts: [{ id: "c", path: "/p", tabs: [{ id: "t2", panes: [pane] }] }] }] } } as unknown as SnapshotRest });
  const viewing: boolean[] = [];
  const actions = createActions((event) => {
    if (event.kind === "pane_viewing") viewing.push((event.payload as { on: boolean }).on);
    return true;
  });
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  const draw = (hidden: boolean) => act(async () => root.render(
    <TooltipProvider><DeskOutOfSight value={hidden}><SessionCard item={{ kind: "session", device_id: "local", terminal_id: "term-worker" }} actions={actions} /></DeskOutOfSight></TooltipProvider>,
  ));
  await draw(true);
  expect(viewing).toEqual([]);
  await draw(false);
  expect(viewing).toEqual([true]);
  expect(document.querySelector('[data-session-card="worker"] [data-pane-view="worker"]')).not.toBeNull();
  await draw(true);
  expect(viewing).toEqual([true, false]);
  await act(async () => root.unmount());
});
