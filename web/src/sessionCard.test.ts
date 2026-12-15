import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createActions } from "./actions";
import { keyboardSession, paneInShownTab, sessionItemOf } from "./sessionCard";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";

// A session pressed inside another (operator decision 2026-12-15): it opens as a tab of that one's desk, unless the pane is
// in a tab on screen already, since one pane has one terminal.

const tab = (id: string, ...panes: string[]) => ({ id, panes: panes.map((pane) => ({ id: pane, device_id: "local", terminal_id: `term-${pane}` })) });
const session = (pane: string) => ({ kind: "session", device_id: "local", terminal_id: `term-${pane}`, session: { device_id: "local", agent: "claude", session_id: `s-${pane}` } });
const agents = ["main", "beside", "worker"].map((pane) => ({ pane_id: pane, device_id: "local", agent_kind: "claude", session_id: `s-${pane}`, identity_label: pane }));

/** t1 holds the main session with another beside it, t2 the worker the main one started; `areas` names the tabs on screen. */
function rest({ areas = ["t1"], pair = null, card = null }: { areas?: string[]; pair?: string | null; card?: string | null } = {}): SnapshotRest {
  const area = (id: string, active: string) => ({ area: { id, active, displays: [{ id: active }] } });
  const displays = card ? [{ id: "d1", kind: "card", card: session(card) }] : [];
  return {
    navigator: {
      focused_device_id: "local", focused_checkout_id: "c", focused_workspace_id: "p", agents,
      devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
      workspaces: [{ id: "p", label: "app", device_id: "local", checkouts: [{ id: "c", workspace_id: "p", path: "/p", label: "main", active_tab_id: "t1", strip: [], tabs: [tab("t1", "main", "beside"), tab("t2", "worker")] }] }],
    },
    workspace_view: {
      device_id: "local", path: "/p", open: true,
      tray: { tab_id: "t1", shown: true, count: displays.length, ...(pair ? { pair: { tab_id: "t1", pane_id: pair, alone: false } } : {}) },
      layout: { root: { area: { id: "v1", active: displays[0]?.id ?? null, displays } }, active_area: "v1", display_count: displays.length },
      agent_layout: { root: areas.length === 1 ? area("a1", areas[0]!) : { split: { first: area("a1", areas[0]!), second: area("a2", areas[1]!) } }, active_area: "a1", canvases: {}, display_count: areas.length },
    },
  } as unknown as SnapshotRest;
}

describe("a session pressed inside another", () => {
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  let sent: Parameters<DispatchFn>[0][];
  beforeEach(() => { sent = []; });
  afterEach(() => {
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
  });
  const press = (world: SnapshotRest, target: string) => {
    useShellStore.setState({ rest: world, agents: agents as never, connection: "live" });
    useUiStore.setState({ screen: { kind: "workspace" }, overviewOpen: false });
    createActions((event) => { sent.push(event); return true; }).openSessionBeside("main", target);
    return sent.map((event) => [event.kind, event.payload]);
  };

  it("opens as a tab of the desk of the one it was pressed in, in one event", () => {
    expect(press(rest(), "worker")).toEqual([["detail_open", expect.objectContaining({ item: session("worker"), at: { pane: "main" } })]]);
  });

  it("is gone to instead where a tab on screen already shows it", () => {
    expect(press(rest(), "beside").map(([kind, payload]) => [kind, (payload as { pane_id: string }).pane_id])).toEqual([["focus_pane", "beside"]]);
    sent = [];
    expect(press(rest({ areas: ["t1", "t2"] }), "worker").map(([kind]) => kind)).toEqual(["focus_pane"]);
  });

  it("opens beside the pane focus mode draws, which took the rest of its tab out of sight", () => {
    const focus = rest({ pair: "main" });
    expect([paneInShownTab(focus, "main"), paneInShownTab(focus, "beside")]).toEqual([true, false]);
    expect(press(focus, "beside").map(([kind]) => kind)).toEqual(["detail_open"]);
  });

  it("gives its chords to the session while the keyboard is in its tab", () => {
    const view = { kind: "view", workspace: "c", areaId: "v1" } as const;
    expect(keyboardSession(rest({ card: "worker" }), view)).toBe("worker");
    expect(keyboardSession(rest({ card: "worker" }), { kind: "pane", workspace: "c", paneId: "main" })).toBeNull();
    expect(keyboardSession(rest(), view)).toBeNull();
    // Hide Bot's room numbers its own areas alike, and is no place of this desk's.
    expect(keyboardSession(rest({ card: "worker" }), { ...view, workspace: "desk" })).toBeNull();
    expect(sessionItemOf(rest(), agents as never, "gone")).toBeNull();
  });
});
