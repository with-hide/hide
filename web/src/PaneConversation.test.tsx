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
  tail: { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "그 e2e도 봐 줘" } }, { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "상태를 기다리게 바꾸는 중이에요" } }], parts: {}, sessions: {} }, newer: "loading", leftover: null,
};
const row = (sleep: AgentSleep | null) => ({ id: "row", pane_id: "w1:p2", device_id: "mac", agent_kind: "codex", sleep, state: { working: false, asking: false } }) as unknown as AgentRow;

it("draws a sleeping agent's conversation dimmed with Wake agent in its middle and no box, and the box once it is awake", async () => {
  const events: { kind: string; payload: unknown }[] = [];
  const actions = createActions((event) => {
    events.push({ kind: event.kind, payload: event.payload });
    return true;
  });
  useShellStore.setState({ connection: "live", agents: [row({ state: "sleeping", since_unix_ms: 0, progress: "e2e 기다리는 방식 바꾸는 중", reason: null })], sessionThread: section, sessionThreadHistory: { generation: 1, pages: [] } });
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
    joined: false, reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [], outputs_more: false, thread: null, bot: null,
  };
  const helper = { ...row(null), id: "helper", pane_id: "w1:p3", identity_label: "notes-helper" } as AgentRow;
  const letter = { sessionUpdate: "tool_call", toolCallId: "l1", kind: "execute", title: "hide letter send agent-7 --kind request", status: "completed", rawInput: { command: "hide letter send agent-7 --kind request" } };
  const thread: SessionThreadSection = { ...section, tail: { ...section.tail!, updates: [...section.tail!.updates, letter], parts: { l1: { kind: "letter", to: "agent-7", body: "노트 정리해 줘", letter_kind: null, reply_to: null } }, sessions: { "agent-7": { pane_id: "w1:p3", machine: "mac" } } } };
  useShellStore.setState({ connection: "live", agents: [row(null), helper], deskJobs: null, sessionCards: { cards: [card] }, sessionThread: thread, sessionThreadHistory: { generation: 1, pages: [] } });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><PaneConversation paneId="w1:p2" actions={createActions(() => true)} /></TooltipProvider>));
  await laidOut();
  // The finished turn's steps stand folded in one line over its answer (frame dqk_SRhC8M ③); opened, the letter is one.
  await act(async () => container.querySelector<HTMLElement>('[data-conversation-turn-trail="folded"] button')!.click());
  await laidOut();

  const name = container.querySelector<HTMLElement>('[data-desk-session-chip="notes-helper"]');
  expect(name).not.toBeNull();
  // The pane's conversation draws its letter with the shared rail letter (operator 2026-12-05), the same part as beside Desk
  // and in a bot's thread: the name bright, no arrow, a step apart.
  const node = name!.closest<HTMLElement>("[data-conversation-letter]")!;
  expect(node.dataset.railApart).toBe("true");
  expect(node.querySelector("[data-letter-peer]")?.className).toContain("text-subtle-foreground");
  expect(node.textContent).toBe("notes-helper·Letter노트 정리해 줘");
  await act(async () => name!.focus());
  expect(document.querySelector('[data-desk-session-card="w1:p3"]')?.textContent).toContain("노트 정리하는 중");
});

// Review of mission-124 polish rounds 2 and 3: over its pane, a session a bot's thread started reads that bot as the
// writer of the task it handed past the snapshot's cards and thread rows, by the thread the core names on the open
// session's card; an ordinary session's first words stay mine.
it("writes the task a bot's thread handed a session as that bot's past every cap, by the thread the core names on its card, and an ordinary session's as mine", async () => {
  const bots = [{ id: "b2", name: "배포 점검", default: false, look: { animal: "penguin", color: "teal" }, photo: null }];
  // The thread's request as the session reader writes a doorbell's line, `🦉 hide:thread:15 요청: …` (hide-session).
  const bell = { sessionUpdate: "user_message_chunk", messageId: "bell", content: { type: "text", text: "🦉 hide:thread:15 요청: 첫 줄을 한 번 더 알려 줘" }, _meta: { hide: { origin: "letter", from: "hide:thread:15", kind: "request", summary: "첫 줄을 한 번 더 알려 줘" } } };
  const tail = { ...section.tail!, updates: [...section.tail!.updates, bell, { sessionUpdate: "agent_message_chunk", messageId: "a2", content: { type: "text", text: "알려 드릴게요" } }] };
  const named = (thread: number | null, bot: string | null) => ({ id: "pane:w1:p2", pane_id: "w1:p2", thread, bot, title: "readme", agent_kind: "codex" }) as unknown as DeskJob;
  const draw = async (card: DeskJob) => {
    // Neither the newest cards nor the thread rows hold it: only the open session's card names its thread.
    useShellStore.setState({
      connection: "live", agents: [row(null)], deskJobs: { jobs: [], workers: [], named: [card], records: [], moved: [], glance: { sessions: [], views: [] } } as never,
      sessionThread: { ...section, tail }, sessionThreadHistory: { generation: 1, pages: [] },
      desk: { bots } as never, deskThreads: { rows: [], live_rows: [] } as never,
    });
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    mounted.push(root);
    await act(async () => root.render(<TooltipProvider><PaneConversation paneId="w1:p2" actions={createActions(() => true)} /></TooltipProvider>));
    await laidOut();
    return Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]")).filter((one) => !one.dataset.deskMessageGrouped)
      .map((one) => [one.dataset.deskMessage, one.querySelector("[data-desk-message-head] b")?.textContent]);
  };
  // The handed task is the bot's, and so is the thread's later request, by the thread its card names.
  expect(await draw(named(15, "b2"))).toEqual([["bot", "배포 점검"], ["agent", "Codex"], ["bot", "배포 점검"], ["agent", "Codex"]]);
  document.body.innerHTML = "";
  // An ordinary session's card names no thread: its first words are mine.
  expect((await draw(named(null, null)))[0]![0]).toBe("me");
});
