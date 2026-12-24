// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "../../actions";
import type { DeskJob } from "../../desk";
import type { AgentRow, MissionNode, SnapshotRest } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { SessionHead } from "./desk-session";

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
    mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: true, mission: null, workers: [], outputs_more: false, thread: null, bot: null,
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

  it("is the pane head's one row, files as an icon and the conversation toggle pressed while the conversation shows", async () => {
    const container = await head(null);
    const header = container.querySelector<HTMLElement>("header[data-desk-session-head]")!;
    expect(header.querySelector("[data-pane-move-row] [data-desk-session-title]")?.textContent).toBe("끊긴 뒤 로그인 고치기");
    expect(container.querySelectorAll("header")).toHaveLength(1);
    expect(header.querySelector("[data-desk-session-files]")?.textContent).toBe("");
    const toggle = header.querySelector("[data-desk-session-terminal]")!;
    expect([toggle.textContent, toggle.getAttribute("aria-label"), toggle.getAttribute("aria-pressed")]).toEqual(["", "View conversation", "true"]);
  });

  it("names another device, and that it is not connected, on the same row", async () => {
    const container = await head("Windows 노트북", true);
    const row = container.querySelector("header [data-pane-move-row]");
    expect(row?.querySelector("[data-device-chip]")?.textContent).toBe("Windows 노트북");
    expect(row?.querySelector("[data-desk-session-disconnected]")).not.toBeNull();
  });

  it("names the mission a worker's session works by the pane head's chip, with no Conductor mark, and settles", async () => {
    const saved = useShellStore.getState();
    const worker = { key: "n1", title: "head", status: "working", depends_on: [], agent_id: "agent-7", pane_id: "w1:p2", machine: null } as Partial<MissionNode>;
    const missions = { items: [{ id: "mission-101", title: "Desk 2차", device_id: "mac", status: "running", nodes: [worker], conductor: { pane_id: "w1:p1", present: true, session: null }, decision: null, question: null, delay: null, closed_at_unix_ms: null, created_at_unix_ms: 1 }] };
    useShellStore.setState({ rest: { missions } as unknown as SnapshotRest });
    try {
      const container = await head(null, false, { id: "row-1", pane_id: "w1:p2", device_id: "mac" } as AgentRow, "agent-7");
      const chip = container.querySelector('header [data-desk-session-mission="mission-101"] [data-pane-mission-chip="mission-101"]');
      expect(chip?.textContent).toContain("M101");
      expect(chip?.getAttribute("aria-label")).toContain("Desk 2차");
      expect(container.querySelector("[data-desk-session-conductor]")).toBeNull();
    } finally {
      useShellStore.setState(saved, true);
    }
  });

  it("marks a Conductor and draws the mission it conducts as the pane head's chip, whose hover card is the pane's", async () => {
    const saved = useShellStore.getState();
    const mission = { id: "mission-101", title: "Desk 2차", device_id: "mac", status: "running", nodes: [], conductor: { pane_id: "w1:p2", present: true, session: null }, decision: null, question: null, delay: null, closed_at_unix_ms: null, created_at_unix_ms: 1 };
    useShellStore.setState({ rest: { missions: { items: [mission] } } as unknown as SnapshotRest, agents: [{ pane_id: "w1:p2", device_id: "mac" } as AgentRow] });
    try {
      const container = await head(null);
      expect(container.querySelector("header [data-desk-session-title] ~ [data-desk-session-conductor]")?.textContent).toBe("Conductor");
      const work = container.querySelector('header [data-desk-session-mission="mission-101"]')!;
      const chip = work.querySelector<HTMLElement>('[data-pane-mission-chip="mission-101"]')!;
      expect(chip.textContent).toContain("M101");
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
