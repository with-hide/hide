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
            peer_work: [{ device_id: "mini", key, needs_you: 0, done: 0, lines_needs_you: 3, lines: [
              { kind: "mission", id: "mission-1", title: "Ship it" },
              { kind: "mission", id: "mission-2", title: "Payments", place: "herdr-ide", mission: {
                id: "mission-2", status: "running", decision: "Where should refunds live?", answer: null, answer_failed: null, landing_order: [],
                created_at_unix_ms: 1, closed_at_unix_ms: null, conductor_letters: null, safety_net: null, skipped_alone: [], question: null,
                asks: [{ kind: "decision", since_unix_ms: 1 }], conductor: { present: true }, nodes: [],
              } },
              // A raise crosses under the reason the 1.5.2 app knows, its own beside it (`released_reason` in the core).
              { kind: "mission", id: "mission-3", title: "Wire", mission: {
                id: "mission-3", status: "running", decision: null, answer: null, answer_failed: null, landing_order: [],
                created_at_unix_ms: 1, closed_at_unix_ms: null, conductor_letters: null, safety_net: null, skipped_alone: [], question: null,
                asks: [{ kind: "attention", node: "api", since_unix_ms: 1 }], conductor: { present: false },
                nodes: [{ key: "api", title: "API", kind: "change", depends_on: [], status: "working", blocked: null, pr: 7, pr_state: "merged", landing: null, attention: { reason: "merged_unproven", raised_as: "work_unlinked", pr: 7, to: "operator", since_unix_ms: 1 } }],
              } },
            ] }],
            notices: { items: ["mission-1", "mission-2", "mission-3"].map((id) => ({ kind: "peer_own_line", place: { kind: "peer_line", device: "mini", line: "mission", id }, group: "needs_you", alerts: { dot: false, count: true, push: true } })), tiles: [] },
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
    expect(document.querySelector('[data-peer-line="mini:mission:mission-3"] [data-ask-line="mission"]')?.textContent).toBe("API · The new work's pull request is not linked yet");
    await act(async () => row.click());
    expect(go.mock.calls).toEqual([[{ device: "mini", key, work: { op: "open", line: { kind: "mission", id: "mission-1" } } }]]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// mission-181: what another computer's bot answered and its once automation's ended run are lines to read, with the marks and
// tones this computer's own rows of them have, and open the thread or the automation on that computer's screen.
it("draws another computer's lines to read as its own and opens them there", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const go = vi.fn();
  window.hideHost = { kind: "electron", platform: "darwin", remoteScreens: { show: vi.fn(), go, onState: () => () => {}, onWorkResult: () => () => {} } } as never;
  const key = "ab".repeat(32);
  const lines = [
    { kind: "bot", id: "desk:7", title: "#7 Fix the login", place: "Release", reply: { summary: null, preview: { kind: "text", text: "**Fixed** the login.\nMore." } }, mark: "done", changed_at_unix_ms: 1 },
    { kind: "bot", id: "desk:8", title: "#8 Review", reply: { summary: null, preview: { kind: "handed", name: "Reviewer", line: "Read the diff." } }, mark: "unread" },
    { kind: "automation", id: "migrate:1", title: "Migrate", detail: "All 12 files moved.", run: { state: "succeeded", attempt: 1, started_at_unix_ms: 1, ended_at_unix_ms: 60_001 } },
    { kind: "automation", id: "broken:2", title: "Broken", run: { state: "failed", attempt: 1, started_at_unix_ms: 1, ended_at_unix_ms: 2, reason: "automation_login_expired" } },
  ];
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        rest: { navigator: {
          devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
          peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
          peer_work: [{ device_id: "mini", key, needs_you: 0, done: 0, lines_done: 4, done_lines: lines }],
          notices: { items: lines.map(({ kind, id }) => ({ kind: "peer_done_line", place: { kind: "peer_line", device: "mini", line: kind, id }, group: "done", alerts: { dot: false, count: true, push: false } })), tiles: [] },
        } },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="done" list="sidebar" actions={createActions(() => true)} /></TooltipProvider>);
    });
    const row = (name: string) => document.querySelector(`[data-peer-line="mini:${name}"]`) as HTMLButtonElement;
    const line = (name: string) => row(name).querySelector("[data-peer-reason]")!;
    const mark = (name: string) => row(name).querySelector("[data-mark]")?.getAttribute("data-mark");
    expect(row("bot:desk:7").textContent).toContain("#7 Fix the login");
    expect(row("bot:desk:7").dataset.peerGroup).toBe("done");
    expect([mark("bot:desk:7"), mark("bot:desk:8"), mark("automation:migrate:1")]).toEqual(["done", "unread", "done"]);
    expect(line("bot:desk:7").textContent).toBe("Fixed the login.");
    expect(line("bot:desk:7").className).toContain("text-foreground");
    expect(row("bot:desk:7").querySelector("[data-peer-place]")?.textContent).toBe("Release");
    expect(line("bot:desk:8").textContent).toBe("Handed to Reviewer: Read the diff.");
    expect(line("automation:migrate:1").textContent).toBe('"All 12 files moved."');
    expect(line("automation:migrate:1").className).toContain("text-muted-foreground");
    // How each run ended is said as this computer's own row says it, a failure with no answer included.
    const ended = (name: string) => row(name).querySelector("[data-automation-look-line]")!.getAttribute("data-automation-look-line");
    expect([ended("automation:migrate:1"), ended("automation:broken:2")]).toEqual(["ok", "failed"]);
    expect(row("automation:broken:2").textContent).toMatch(/failed/i);
    expect(row("automation:broken:2").querySelector("[data-peer-reason]")).toBeNull();
    await act(async () => row("bot:desk:7").click());
    await act(async () => row("automation:migrate:1").click());
    expect(go.mock.calls.map(([call]) => call.work)).toEqual([
      { op: "open", line: { kind: "bot", id: "desk:7" } },
      { op: "open", line: { kind: "automation", id: "migrate:1" } },
    ]);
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

// Past the 64 it tells, another computer's list says how many more there are as this computer's own long lists do, and opens
// that computer's screen for them; a list that holds them all says nothing.
it("says how many more another computer has and opens its screen for them", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const key = "ab".repeat(32);
  const row = (id: string, group: string) => ({ id, group, title: id, agent_kind: "claude", mark: "turn", status_code: "question" });
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  const actions = createActions(() => true);
  const focus = vi.spyOn(actions, "focusDevice").mockImplementation(() => {});
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        rest: { navigator: {
          devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
          peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
          peer_work: [{ device_id: "mini", key, needs_you: 1, done: 3, lines_done: 7, rows: [row("w1:p1", "needs_you"), row("w1:p2", "done")] }],
        } },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="needs_you" list="tasks" actions={actions} /><PeerWorkRows group="done" list="tasks" actions={actions} /></TooltipProvider>);
    });
    const more = document.querySelectorAll<HTMLButtonElement>("[data-peer-more]");
    expect(more).toHaveLength(1);
    expect(more[0]!.textContent).toBe("More 9Mac mini");
    expect(more[0]!.hasAttribute("aria-expanded"), "it folds nothing here").toBe(false);
    await act(async () => more[0]!.click());
    expect(focus.mock.calls).toEqual([["mini"]]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});

// 1.5.2's check: a question told in its notice's words read otherwise here (`빌드 · 빌드: 하던 일이 중간에 멈췄어요`) than on its own computer's
// row. What it asks is worded by this computer's own rule over what it told, and a line of an older build keeps its notice's words.
it("words another computer's question as that computer's own row does", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const key = "ab".repeat(32);
  const lines = [
    { kind: "bot", id: "desk:5:2", title: "Add a line", detail: "Build · The work stopped partway. Should the bot go on?", ask: { bot: "Build", ask: { kind: "bot", line: "The work stopped partway. Should the bot go on?" }, lost: { at_unix_ms: 1 } } },
    { kind: "bot", id: "desk:6:2", title: "Close it", detail: "Hide", ask: { bot: "Hide", ask: { kind: "approval", card: "command" }, device_bot: { id: "b", device_id: "d", name: "Build", device: "Studio" } } },
    { kind: "bot", id: "desk:7:2", title: "Older", detail: "Build · Which day?" },
  ];
  const root = createRoot(document.body.appendChild(document.createElement("ul")));
  try {
    await act(async () => {
      useShellStore.setState({
        connection: "live",
        pairing: NOTHING_UNDER_WAY,
        rest: { navigator: {
          devices: [{ id: "mini", kind: "remote", label: "Mac mini", state: "ready", peer_key: key, agent_scope: { raised: [] } }],
          peers: [{ key, device_id: "mini", name: "Mac mini", connected: true, opens: "active" }],
          peer_work: [{ device_id: "mini", key, needs_you: 0, done: 0, lines_needs_you: 3, lines }],
          notices: { items: lines.map(({ kind, id }) => ({ kind: "peer_own_line", place: { kind: "peer_line", device: "mini", line: kind, id }, group: "needs_you", alerts: { dot: false, count: true, push: true } })), tiles: [] },
        } },
      } as never);
      root.render(<TooltipProvider><PeerWorkRows group="needs_you" list="sidebar" actions={createActions(() => true)} /></TooltipProvider>);
    });
    const drawn = (id: string) => ["[data-peer-reason]", "[data-peer-place]"].map((part) => document.querySelector(`[data-peer-line="mini:bot:${id}"] ${part}`)?.textContent ?? null);
    expect(drawn("desk:5:2")).toEqual(["Its work stopped · have it go on?", "Build"]);
    expect(drawn("desk:6:2")).toEqual(["Allow the work on Studio", "Build · Studio"]);
    expect(drawn("desk:7:2")).toEqual(["Build · Which day?", null]);
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});
