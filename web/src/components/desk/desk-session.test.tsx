// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "../../actions";
import type { DeskJob, DeskOutput } from "../../desk";
import type { AgentRow, MissionNode, SessionPull, SnapshotRest } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { SessionHead, SessionTabHead } from "./desk-session";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

// The session head beside Desk.

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});

afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

describe("the session panel's head (Doop H 다, operator decision 2026-11-25)", () => {
  const job = (activity: DeskJob["activity"]): DeskJob => ({
    id: "pane:w1:p2", agent_id: null, pane_id: "w1:p2", title: "끊긴 뒤 로그인 고치기", agent_kind: "claude", project: { workspace_id: "w", label: "repo" }, location: { kind: "checkout", label: "main" },
    state: "open", activity, queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
    mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: true, mission: null, workers: [],
  });

  async function head(machine: string | null, disconnected = false, row: AgentRow | null = null, agentId: string | null = null) {
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    mounted.push(root);
    const noop = () => undefined;
    const actions = createActions(() => true);
    await act(async () => root.render(
      <TooltipProvider>
        <SessionHead paneId="w1:p2" title="끊긴 뒤 로그인 고치기" job={{ ...job("working"), agent_id: agentId }} row={row} pane={null} machine={machine} disconnected={disconnected} sleeping={false} explorerOpen={false} filesChord="⇧⌘E" terminalChord="⌘J" deskActions={actions} onFiles={noop} onTerminal={noop} onOwnTab={noop} />
      </TooltipProvider>,
    ));
    return container;
  }

  it("is one title line with files and terminal as icons when there is nothing more to know", async () => {
    const container = await head(null);
    expect(container.querySelector("[data-desk-session-meta]")).toBeNull();
    expect(container.querySelector("[data-desk-session-files]")?.textContent).toBe("");
    expect(container.querySelector("[data-desk-session-terminal]")?.textContent).toBe("");
  });

  it("adds a quiet second line naming another device, and that it is not connected", async () => {
    const container = await head("Windows 노트북", true);
    const meta = container.querySelector("[data-desk-session-meta]");
    expect(meta?.querySelector("[data-device-chip]")?.textContent).toBe("Windows 노트북");
    expect(meta?.querySelector("[data-desk-session-disconnected]")).not.toBeNull();
  });

  it("names the mission a worker's session works, by its number and name, and settles", async () => {
    const saved = useShellStore.getState();
    const worker = { status: "working", agent_id: "agent-7", pane_id: "w1:p2", machine: null } as Partial<MissionNode>;
    const missions = { items: [{ id: "mission-101", title: "Desk 2차", device_id: "mac", status: "running", nodes: [worker] }] };
    useShellStore.setState({ rest: { missions } as unknown as SnapshotRest });
    try {
      const container = await head(null, false, { id: "row-1", pane_id: "w1:p2", device_id: "mac" } as AgentRow, "agent-7");
      const named = container.querySelector('[data-desk-session-meta] [data-desk-session-mission="mission-101"]');
      expect(named?.textContent).toContain("101");
      expect(named?.textContent).toContain("Desk 2차");
    } finally {
      useShellStore.setState(saved, true);
    }
  });

  it("draws the mission it conducts as the two-line chip with the pane's hover card, which a press still opens as the map", async () => {
    const saved = useShellStore.getState();
    const mission = { id: "mission-101", title: "Desk 2차", device_id: "mac", status: "running", nodes: [], conductor: { pane_id: "w1:p2", present: true, session: null }, decision: null, question: null, delay: null, closed_at_unix_ms: null, created_at_unix_ms: 1 };
    useShellStore.setState({ rest: { missions: { items: [mission] } } as unknown as SnapshotRest, agents: [{ pane_id: "w1:p2", device_id: "mac" } as AgentRow] });
    try {
      const container = await head(null);
      const chip = container.querySelector<HTMLElement>("[data-desk-session-meta] [data-mission-chip]")!;
      expect([chip.dataset.missionChipCard, chip.textContent]).toEqual(["true", "M101Desk 2차0/0"]);
      expect(document.body.querySelector("[data-pane-mission]")).toBeNull();
      await act(async () => chip.dispatchEvent(new MouseEvent("pointerover", { bubbles: true, relatedTarget: null })));
      const card = document.body.querySelector<HTMLElement>("[data-pane-mission='mission-101']")!;
      // Radix keeps a card with no anchor above the screen (`translate(0, -200%)`).
      await vi.waitFor(() => expect(card.parentElement!.style.transform).toMatch(/^translate\([^%]*\)$/));
    } finally {
      useShellStore.setState(saved, true);
    }
  });
});

// Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦: a thread's session tab is one row of the pane head's own parts, in
// the pane head's order (뷰, 미션, PR at the left; the machine, the children and the tools at the right), leaving out
// what the tab already shows.
describe("a Hide Bot thread's session tab head", () => {
  const job = (outputs: DeskOutput[]): DeskJob => ({
    id: "pane:w1:p2", agent_id: null, pane_id: "w1:p2", title: "세션 식별 이슈", agent_kind: "claude", project: { workspace_id: "w", label: "repo" }, location: { kind: "checkout", label: "main" },
    state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs, joined: false, reason: null, failure: null, ask: null,
    mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: true, mission: null, workers: [],
  });
  const view: DeskOutput = { id: "plan.md", kind: "doc", label: "plan.md", thumb: null, seen: false, pr_state: null, device_id: "mac", checkout: "/repo", path: "/repo/plan.md", url: null };
  const pull: SessionPull = { url: "https://github.com/o/r/pull/3520", number: 3520, title: "keep a head", state: "mergeable", own: true, holders: [], stale: false, last_read_at_unix_ms: null };
  const mission = { id: "mission-129", title: "세션 식별", device_id: "mac", status: "running", nodes: [], conductor: { pane_id: "w1:p2", present: true, session: null }, decision: null, question: null, delay: null, closed_at_unix_ms: null, created_at_unix_ms: 1 };
  const row = { id: "row-1", pane_id: "w1:p2", device_id: "mac", identity_label: "세션 식별 이슈", pulls: { pulls: [pull] } } as unknown as AgentRow;
  const parts = "[data-desk-views], [data-pane-mission-chip], [data-desk-pulls], [data-device-chip], [data-desk-session-own-tab], [data-desk-session-files], [data-desk-session-terminal], [data-desk-session-ended]";
  const name = (element: Element) => [...element.attributes].find((one) => parts.includes(`[${one.name}]`))!.name;

  async function tabHead(props: { job: DeskJob | null; row: AgentRow | null; machine?: string | null; disconnected?: boolean; ended?: { pulls: { number: number; state: "merged" }[] } }) {
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    mounted.push(root);
    const noop = () => undefined;
    const actions = createActions(() => true);
    await act(async () => root.render(
      <TooltipProvider>
        <SessionTabHead paneId="w1:p2" title="세션 식별 이슈" pane={null} sleeping={false} explorerOpen={false} filesChord={null} terminalChord={null} deskActions={actions} onFiles={noop} onTerminal={noop} onOwnTab={noop} onOutput={noop} onPull={noop} machine={props.machine ?? null} disconnected={props.disconnected ?? false} job={props.job} row={props.row} ended={props.ended ?? null} />
      </TooltipProvider>,
    ));
    return container;
  }

  it("is one row: 뷰 N, the mission chip and the PR mark, then the tools, and no title, status or agent of its own", async () => {
    const saved = useShellStore.getState();
    useShellStore.setState({ rest: { missions: { items: [mission] } } as unknown as SnapshotRest, agents: [row] });
    try {
      const container = await tabHead({ job: job([view]), row });
      const head = container.querySelector("[data-desk-session-tab-head]")!;
      expect([...head.querySelectorAll(parts)].map(name)).toEqual(["data-desk-views", "data-pane-mission-chip", "data-desk-pulls", "data-desk-session-own-tab", "data-desk-session-files", "data-desk-session-terminal"]);
      expect(head.querySelector("[data-pane-mission-chip]")?.textContent).toContain("M129");
      expect(head.querySelector("[data-desk-pulls]")?.textContent).toContain(`#${pull.number}`);
      // The tab names the session: the row draws no title or agent, and a mark only for a View still to look at.
      expect(head.querySelector("[data-desk-session-title], [data-agent-mark]")).toBeNull();
      expect([...head.querySelectorAll("[data-mark]")].map((mark) => mark.closest("[data-desk-views]") !== null)).toEqual([true]);
      expect(document.querySelectorAll("[data-desk-session-meta], [data-desk-shelf]")).toHaveLength(0);
    } finally {
      useShellStore.setState(saved, true);
    }
  });

  it("stands with its tools alone when the session made nothing yet, as a pane head does", async () => {
    const container = await tabHead({ job: job([]), row: null });
    expect([...container.querySelectorAll(parts)].map(name)).toEqual(["data-desk-session-own-tab", "data-desk-session-files", "data-desk-session-terminal"]);
  });

  it("names another device at the row's right, saying so while it is not connected", async () => {
    const container = await tabHead({ job: job([view]), row: null, machine: "Mac mini", disconnected: true });
    expect([...container.querySelectorAll(parts)].map(name)).toEqual(["data-desk-views", "data-device-chip", "data-desk-session-own-tab", "data-desk-session-files", "data-desk-session-terminal"]);
    expect(container.querySelector("[data-device-chip]")?.textContent).toBe("Mac mini · Not connected");
    const here = await tabHead({ job: job([]), row: null, machine: "Mac mini" });
    expect(here.querySelector("[data-device-chip]")?.textContent).toBe("Mac mini");
  });

  it("keeps an ended session's pull requests and 끝남, with no tools", async () => {
    const container = await tabHead({ job: null, row: null, ended: { pulls: [{ number: 3519, state: "merged" }] } });
    const head = container.querySelector("[data-desk-session-tab-head]")!;
    expect(head.getAttribute("data-desk-session-head")).toBe("ended");
    expect(head.querySelector("[data-desk-session-pr='3519']")?.textContent).toContain("3519");
    expect([...head.querySelectorAll(parts)].map(name)).toEqual(["data-desk-session-ended"]);
  });
});
