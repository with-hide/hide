// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { PaneConversation } from "./PaneConversation";
import type { DeskJob } from "./desk";
import type { AgentRow, AgentSleep, SessionThreadSection } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { TooltipProvider } from "./components/ui/tooltip";
import { layOutConversation, watchResizes } from "./components/desk/thread-test-layout";
import { forgetScrolls } from "./conversationScroll";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

// The conversation over a pane (the `대화` toggle) of an agent that sleeps in it: before, its box stayed and a send
// answered only that the session was asleep; now it reads as the session beside Desk does, dimmed with the sleep card
// in its middle and no box, and the card wakes the agent in its pane.

let saved: ReturnType<typeof useShellStore.getState>;
let mounted: ReturnType<typeof createRoot>[] = [];
let laidOut: () => Promise<void>;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // The conversation draws only the rows its viewport reaches: give it one that holds them all.
  ({ laidOut } = watchResizes());
  layOutConversation();
  saved = useShellStore.getState();
  useUiStore.setState({ threadLease: null, paneConversation: { paneId: "w1:p2" } as never });
});

afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  forgetScrolls();
  document.body.innerHTML = "";
});

const section: SessionThreadSection = {
  generation: 1, state: "ready", pane_id: "w1:p2", machine: "mac", failure: null, pane: "same", connected: true, has_older: false, older: "idle", input: null, queue: null, choice: {},
  tail: { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "그 e2e도 봐 줘" } }, { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "상태를 기다리게 바꾸는 중이에요" } }], parts: {}, sessions: {} },
};
const row = (sleep: AgentSleep | null) => ({ id: "row", pane_id: "w1:p2", device_id: "mac", agent_kind: "codex", sleep, state: { working: false, asking: false } }) as unknown as AgentRow;

it("draws a sleeping agent's conversation dimmed with Wake agent in its middle and no box, and the box once it is awake", async () => {
  const events: { kind: string; payload: unknown }[] = [];
  const actions = createActions((event) => {
    events.push({ kind: event.kind, payload: event.payload });
    return true;
  });
  useShellStore.setState({ connection: "live", agents: [row({ state: "sleeping", since_unix_ms: 0, progress: "e2e 기다리는 방식 바꾸는 중" })], sessionThread: section, sessionThreadHistory: { generation: 1, pages: [] } });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><PaneConversation paneId="w1:p2" actions={actions} /></TooltipProvider>));
  await laidOut();

  expect(container.textContent).toContain("상태를 기다리게 바꾸는 중이에요");
  expect(container.querySelector("[data-thread-asleep]")?.className).toContain("opacity-(--opacity-dimmed)");
  expect(container.querySelector("textarea")).toBeNull();
  expect(container.querySelector("[data-pane-sleep]")?.textContent).toContain("e2e 기다리는 방식 바꾸는 중");
  await act(async () => container.querySelector<HTMLButtonElement>('[data-agent-wake="w1:p2"]')!.click());
  expect(events.filter((event) => event.kind === "agent_wake")).toEqual([{ kind: "agent_wake", payload: { pane_id: "w1:p2", fresh: false } }]);

  await act(async () => useShellStore.setState({ agents: [row(null)] }));
  expect(container.querySelector("[data-pane-sleep]")).toBeNull();
  expect(container.querySelector("[data-thread-asleep]")).toBeNull();
  // Opening the conversation over the pane was its press: the box takes the keyboard once it stands.
  expect(document.activeElement).toBe(container.querySelector("textarea"));
});

// A name in a tab's conversation: before, a dwell on it showed nothing unless Desk was on and knew the session; now the
// core sends the cards of the sessions the open conversation names (`session_cards`), so the same card shows, Desk off.
it("shows the card of a session a letter names on a dwell in a tab's conversation, with Desk off", async () => {
  const card: DeskJob = {
    id: "pane:w1:p3", agent_id: null, pane_id: "w1:p3", title: "notes-helper", agent_kind: "codex", project: { workspace_id: "w", label: "herdr-ide" }, location: { kind: "worktree", label: "notes" },
    state: "open", activity: "working", queue_position: null, now: "노트 정리하는 중", plan: null, question: null, summary: null, pull_requests: [], outputs: [],
    joined: false, reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [],
  };
  const helper = { ...row(null), id: "helper", pane_id: "w1:p3", identity_label: "notes-helper" } as AgentRow;
  const letter = { sessionUpdate: "tool_call", toolCallId: "l1", kind: "execute", title: "hide letter send agent-7 --kind request", status: "completed", rawInput: { command: "hide letter send agent-7 --kind request" } };
  const thread: SessionThreadSection = { ...section, tail: { ...section.tail!, updates: [...section.tail!.updates, letter], parts: { l1: { kind: "letter", to: "agent-7", body: "노트 정리해 줘" } }, sessions: { "agent-7": { pane_id: "w1:p3", machine: "mac" } } } };
  useShellStore.setState({ connection: "live", agents: [row(null), helper], deskJobs: null, sessionCards: { cards: [card] }, sessionThread: thread, sessionThreadHistory: { generation: 1, pages: [] } });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><PaneConversation paneId="w1:p2" actions={createActions(() => true)} /></TooltipProvider>));
  await laidOut();

  const name = container.querySelector<HTMLElement>('[data-desk-session-chip="notes-helper"]');
  expect(name).not.toBeNull();
  await act(async () => name!.focus());
  expect(document.querySelector('[data-desk-session-card="w1:p3"]')?.textContent).toContain("노트 정리하는 중");
});
