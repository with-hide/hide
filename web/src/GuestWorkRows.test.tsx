// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { PeerWorkRows } from "./GuestWorkRows";
import { NOTHING_UNDER_WAY } from "./pairing";
import { useShellStore } from "./store";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

afterEach(() => {
  document.body.innerHTML = "";
  delete window.hideHost;
});

// The row hands the same show its machine's notice hands (agentNotices.test.tsx): both carry the root agent's pane id there.
// Its second line is what that computer's own row draws, by the same rule over the line it told (mission-135 peer); a row
// from a build that told none says its status's words, as before.
it("opens another computer's row on that computer's screen with the agent's pane chosen (D-78)", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const go = vi.fn();
  window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: () => () => {} } } as never;
  const events: unknown[] = [];
  const actions = createActions((event) => (events.push(event), true));
  const key = "ab".repeat(32);
  // A blocked row whose request line it told, with a question behind it.
  const deploy = { id: "w1:p3", group: "needs_you", title: "Deploy", agent_kind: "claude", mark: "turn", status_code: "blocked", asks_behind: 1,
    line: { text: "Run the migration?", mode: "request", tone: "warning" } };
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        rest: {
          navigator: {
            devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
            peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
            peer_work: [{ device_id: "mini", key, needs_you: 4, done: 0, rows: [
              { id: "w1:p2", group: "needs_you", title: "Fix login", agent_kind: "claude", mark: "turn", status_code: "question" },
              deploy,
              { id: "w1:p5", group: "needs_you", title: "Ship", agent_kind: "claude", mark: "turn", status_code: "idle", ask: { verb: "approval", what: null, more: 0 } },
              { id: "w1:p4", group: "needs_you", title: "Refactor", agent_kind: "claude", mark: "turn", status_code: "working", turn: { phase: "working", left: { background: 0, children: 0, subagents: 0 } },
                line: { text: "Reading files", mode: "quiet", tone: "subtle" } },
            ] }],
          },
        },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="needs_you" list="sidebar" actions={actions} /></TooltipProvider>);
    });
    const reason = (id: string) => document.querySelector(`[data-peer-row="mini:${id}"] [data-peer-reason]`)?.textContent ?? null;
    expect(reason("w1:p2")).toBe("Waiting for an answer");
    expect(reason("w1:p3")).toBe("Run the migration? · +1 more");
    expect(reason("w1:p4")).toBeNull();
    expect(reason("w1:p5")).toBe("Stopped at a permission request");
    await act(async () => (document.querySelector('[data-peer-row="mini:w1:p2"]') as HTMLButtonElement).click());
    expect(go.mock.calls).toEqual([[{ device: "mini", key, work: { op: "show", pane: "w1:p2" } }]]);
    expect(events).toEqual([]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// mission-135 peer: another computer's mission line opens there as its notice does (`openComputerLine`), and says what
// it asks in this computer's mission row words, read from the mission it carried, with its project before the chip.
it("opens another computer's own line on that computer's screen as its notice does", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const go = vi.fn();
  window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: () => () => {} } } as never;
  const actions = createActions(() => true);
  const key = "ab".repeat(32);
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        rest: {
          navigator: {
            devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
            peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
            peer_work: [{ device_id: "mini", key, needs_you: 0, done: 0, lines_needs_you: 2, lines: [
              { kind: "mission", id: "mission-1", title: "Ship it" },
              { kind: "mission", id: "mission-2", title: "Payments", place: "herdr-ide", mission: {
                id: "mission-2", status: "running", decision: "Where should refunds live?", answer: null, answer_failed: null, landing_order: [],
                created_at_unix_ms: 1, closed_at_unix_ms: null, conductor_letters: null, safety_net: null, skipped_alone: [], question: null,
                asks: [{ kind: "decision", since_unix_ms: 1 }], conductor: { present: true }, nodes: [],
              } },
            ] }],
            notices: { items: ["mission-1", "mission-2"].map((id) => ({ kind: "peer_own_line", place: { kind: "peer_line", device: "mini", line: "mission", id }, group: "needs_you", alerts: { dot: false, count: true, push: true } })), tiles: [] },
          },
        },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="needs_you" list="sidebar" actions={actions} /></TooltipProvider>);
    });
    const row = document.querySelector('[data-peer-line="mini:mission:mission-1"]') as HTMLButtonElement;
    expect(row.textContent).toContain("Ship it");
    // A line from a build that carries no mission says its kind.
    expect(row.querySelector("[data-peer-reason]")?.textContent).toBe("Mission");
    const carried = document.querySelector('[data-peer-line="mini:mission:mission-2"]')!;
    expect(carried.querySelector('[data-ask-line="mission"]')?.textContent).toBe("Where should refunds live?");
    expect(carried.querySelector("[data-peer-place]")?.textContent).toBe("herdr-ide");
    await act(async () => row.click());
    expect(go.mock.calls).toEqual([[{ device: "mini", key, work: { op: "open", line: { kind: "mission", id: "mission-1" } } }]]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// A paired machine's row takes the line colour of the list it stands in, as this computer's own rows there do: a Done row's
// news line is quiet in the task list (`taskLineTone`) and bright in the sidebar (`TOLD_LINE_TONE`, the rule `lineTone` draws).
it("colours another computer's line by the rule of the list it stands in", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const key = "ab".repeat(32);
  const done = { id: "w1:p6", group: "done", title: "Ship docs", agent_kind: "claude", mark: "unread", status_code: "done",
    line: { text: "Docs are live", mode: "news", tone: "news" } };
  const tone = async (list: "tasks" | "sidebar") => {
    const root = createRoot(document.body.appendChild(document.createElement("ul")));
    try {
      await act(async () => {
        useShellStore.setState({
          connection: "live",
          pairing: NOTHING_UNDER_WAY,
          rest: { navigator: {
            devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
            peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
            peer_work: [{ device_id: "mini", key, needs_you: 0, done: 1, rows: [done] }],
          } },
        } as never);
        root.render(<TooltipProvider><PeerWorkRows group="done" list={list} actions={createActions(() => true)} /></TooltipProvider>);
      });
      const reason = document.querySelector('[data-peer-row="mini:w1:p6"] [data-peer-reason]')!;
      expect(reason.textContent).toBe("Done · Docs are live");
      return [...reason.classList].filter((name) => name.startsWith("text-"));
    } finally {
      await act(async () => root.unmount());
      document.body.innerHTML = "";
    }
  };
  try {
    expect(await tone("tasks")).toEqual(["text-muted-foreground"]);
    expect(await tone("sidebar")).toEqual(["text-foreground"]);
  } finally {
    useShellStore.setState(saved, true);
  }
});

// What a row and a line carry past their words is shaped by the phone frames of the machine that told them (`told.rs`), so a
// later build may tell a shape this one does not know: the row is still drawn, worded as a build that told none (mission-135 peer).
it("draws another computer's row and line whose told shapes this build does not know", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.spyOn(console, "error").mockImplementation(() => {});
  const saved = useShellStore.getState();
  const key = "ab".repeat(32);
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        diagnostics: [],
        rest: { navigator: {
          devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
          peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
          peer_work: [{ device_id: "mini", key, needs_you: 2, done: 0, lines_needs_you: 1, rows: [
            { id: "w1:p7", group: "needs_you", title: "Odd line", agent_kind: "claude", mark: "turn", status_code: "question", detail: "Which branch?",
              line: { words: ["a"], mode: 7 }, turn: { stage: "later" } },
            { id: "w1:p8", group: "needs_you", title: "Odd ask", agent_kind: "claude", mark: "turn", status_code: "question", ask: { kind: "poll", options: 3 } },
          ], lines: [
            { kind: "mission", id: "mission-3", title: "Odd mission", mission: { id: "mission-3", asks: "later", nodes: { one: 1 } } },
          ] }],
          notices: { items: [{ kind: "peer_own_line", place: { kind: "peer_line", device: "mini", line: "mission", id: "mission-3" }, group: "needs_you", alerts: { dot: false, count: true, push: true } }], tiles: [] },
        } },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="needs_you" list="sidebar" actions={createActions(() => true)} /></TooltipProvider>);
    });
    const reason = (selector: string) => document.querySelector(`${selector} [data-peer-reason]`)?.textContent ?? null;
    expect(reason('[data-peer-row="mini:w1:p7"]')).toBe("Which branch?");
    expect(reason('[data-peer-row="mini:w1:p8"]')).toBe("Waiting for an answer");
    expect(reason('[data-peer-line="mini:mission:mission-3"]')).toBe("Mission");
    // What could not be drawn goes to the diagnostic log, not the screen.
    expect(useShellStore.getState().diagnostics.some((line) => line.startsWith("render_failed region=peer_row"))).toBe(true);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
    vi.restoreAllMocks();
  }
});
