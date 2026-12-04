// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { legacyAgentRow } from "../test/legacyAgentRow";
import type { SessionChipSource } from "./components/desk/session-chip";
import { useSessionChipSource } from "./sessionChipSource";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";

// Operator 2026-12-04: a session's card names the model and effort Hide launched it with, and neither where Hide
// knows no launch.
it("gives a listed session the model and effort of its pane's launch alone", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const agents = ["w1:p1", "w1:p2"].map((pane_id) => legacyAgentRow({ pane_id, identity_label: pane_id }));
  const launch = { device_id: "mac", pane_id: "w1:p1", session_digest: "d", launch_model: "opus", launch_effort: "high" };
  useShellStore.setState({ agents, rest: { overview_graph: { sessions: [launch] } } as unknown as SnapshotRest });
  let source: SessionChipSource | null = null;
  function Probe() {
    source = useSessionChipSource(() => undefined);
    return null;
  }
  const root = createRoot(document.createElement("div"));
  try {
    await act(async () => root.render(<Probe />));
    const run = (pane_id: string) => source!.facts({ name: pane_id, mark: null, agent_kind: "claude", pane_id })?.run;
    expect(run("w1:p1")).toEqual({ model: "opus", effort: "high" });
    expect(run("w1:p2")).toBeUndefined();
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
    vi.unstubAllGlobals();
  }
});
