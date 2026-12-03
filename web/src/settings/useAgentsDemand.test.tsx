// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { useAgentsDemand } from "./useAgentsDemand";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

function Reader({ actions }: { actions: ReturnType<typeof createActions> }) {
  useAgentsDemand(actions, false);
  return null;
}

// The demand is one value on the page's connection: a second part that reads the probe must not take it back from the first.
it("declares the demand once while any part reads the probe, and takes it back when the last one goes", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const sent: unknown[] = [];
  const actions = createActions((event: Parameters<DispatchFn>[0]) => { if (event.kind === "ai_settings") sent.push(event.payload); return true; });
  const saved = useShellStore.getState();
  useShellStore.setState({ connection: "live" } as never);
  const tab = createRoot(document.body.appendChild(document.createElement("div")));
  const dialog = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () => tab.render(<Reader actions={actions} />));
  await act(async () => dialog.render(<Reader actions={actions} />));
  expect(sent).toEqual([{ observing: true }]);
  // The dialog over the tab closes: the tab still reads.
  await act(async () => dialog.unmount());
  expect(sent).toEqual([{ observing: true }]);
  await act(async () => tab.unmount());
  expect(sent).toEqual([{ observing: true }, { observing: false }]);
  useShellStore.setState(saved, true);
});
