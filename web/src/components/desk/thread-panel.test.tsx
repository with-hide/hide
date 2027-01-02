// @vitest-environment jsdom
import { installKeyboard } from "../../keyboard";
import { createActions } from "../../actions";
import { Blob as NodeBlob } from "node:buffer";
import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { configureAttachments } from "../../attachments";
import { clearPending, configureFileBytes, receiveBytes, receiveBytesRefusal } from "../../fileBytes";
import { forgetSentPictures } from "../../sentPictures";
import { keepSent, letGoTrays } from "../../deskComposer";
import type { CopyText } from "../human-turn-copy";
import type { AskLine } from "../open-asks";
import type { DeskJob, DeskSessionRef } from "../../desk";
import type { AgentRow, AgentSleep, DeskMentions, DeskSection, DeskThreadRow, DeskThreadsSection, SessionThreadSection, SleepingSession, SnapshotRest, ThreadPage } from "../../snapshot";
import { SCENE_BOTS } from "../../gallery/botFixtures";
import { useShellStore } from "../../store";
import { receiveThreadInputResult } from "../../sessionDraftSends";
import { useUiStore } from "../../ui";
import { configureVoice, receiveVoiceFrame, useVoiceStore } from "../../voice/dictation";
import { NO_SESSION_DRAFTS, SESSION_DRAFT_BYTES } from "../../sessionDrafts";
import { TooltipProvider } from "../ui/tooltip";
import { setAgentCopies } from "../../agentAdapters";
import { forgetCatalogs } from "../../agentPicker";
import { ThreadPanel } from "./thread-panel";
import { ROW_FACE, ThreadAsks } from "./thread-asks";
import type { TrayViews } from "./output-shelf";
import { threadRunningWork } from "./running-work";
import { forgetScrolls } from "../../conversationScroll";
import { drawnRows, layOutConversation, scrollConversation, watchResizes } from "./thread-test-layout";
import { clearPreviews } from "../../filePreview";
import { drawPreview } from "../../previewDraw";

// A test window has no image decoder: a tile's picture is stood in once the file's bytes arrived.
vi.mock("../../previewDraw", () => ({ drawPreview: vi.fn(async () => ({ state: "picture", picture: "data:image/jpeg;drawn", pages: null, seconds: null })) }));

// The microphone is the window's, which a test has none of (docs/ui-behavior/voice-input.md).
vi.mock("../../voice/microphone", async (load) => ({
  ...(await load<typeof import("../../voice/microphone")>()),
  microphoneSupported: () => microphone.supported,
  openMicrophone: async () => ({ finish: async () => undefined, close: () => undefined }),
}));
const microphone = vi.hoisted(() => ({ supported: false }));

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });


/** Unfolds every finished turn's one line, whose steps the test reads (Doop frame dqk_SRhC8M ③). */
async function unfold(host: ParentNode): Promise<void> {
  for (let line = host.querySelector<HTMLButtonElement>('[data-conversation-turn-trail="folded"] button'); line; line = host.querySelector<HTMLButtonElement>('[data-conversation-turn-trail="folded"] button')) {
    await act(async () => line!.click());
  }
}

const job: DeskJob = {
  id: "gallery", agent_id: "agent-7", pane_id: "w1:p2", title: "갤러리 캡처 비교", agent_kind: "claude", project: { workspace_id: "w", label: "herdr-ide" }, location: { kind: "worktree", label: "desk-threads" },
  state: "open", activity: "working", queue_position: null, now: "캡처 중", plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [], outputs_more: false, thread: null, bot: null,
};

const said = (text: string) => ({ sessionUpdate: "agent_message_chunk", content: { type: "text", text } });

function section(extra: Partial<SessionThreadSection> = {}): SessionThreadSection {
  return { generation: 4, state: "ready", pane_id: "w1:p2", machine: "mac", failure: null, pane: "same", connected: true, has_older: false, older: "idle", input: null, queue: null, choice: {},
    tail: { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "다크도 찍어줘" } }, said("라이트는 끝났어요")], parts: {}, sessions: {} }, newer: "loading", leftover: null, ...extra };
}

// Display snapshots and request completions are separate wire messages.
function completeInput(next: SessionThreadSection) {
  useShellStore.setState({ sessionThread: next });
  if (next.input) receiveThreadInputResult(next.input);
}

/** The rows each turn draws, oldest first: a turn is the rows it draws, not one element. */
function turnsIn(container: HTMLElement): HTMLElement[][] {
  const turns = new Map<string, HTMLElement[]>();
  for (const row of container.querySelectorAll<HTMLElement>("[data-desk-thread-turn]")) turns.set(row.dataset.deskThreadTurn!, [...(turns.get(row.dataset.deskThreadTurn!) ?? []), row]);
  return [...turns.values()];
}
const within = (rows: readonly HTMLElement[], selector: string) => rows.flatMap((row) => Array.from(row.querySelectorAll<HTMLElement>(selector)));
const wordsOf = (rows: readonly HTMLElement[]) => rows.map((row) => row.textContent).join("");
const drawnWords = (container: HTMLElement) => drawnRows(container).map((row) => row.textContent ?? "");
const layOut = layOutConversation;
let laidOut: () => Promise<void>;

let saved: ReturnType<typeof useShellStore.getState>;
let events: { kind: string; payload: Record<string, unknown> }[];
let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // The input box holds the corner's notices above it by its measured box (`noticeFloor.ts`).
  ({ laidOut } = watchResizes());
  layOut();
  saved = useShellStore.getState();
  useUiStore.setState({ threadLease: null, paneConversation: null });
  useShellStore.setState({ connection: "live", threadInputResult: null });
  useUiStore.setState({ sessionDrafts: NO_SESSION_DRAFTS });
  events = [];
  configureAttachments({ dispatch: (event) => events.push({ kind: event.kind, payload: event.payload as Record<string, unknown> }), sendBinary: () => undefined });
});

afterEach(async () => {
  clearPreviews();
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  // The kept trays are the module's, which every test shares.
  letGoTrays(() => true);
  // Pictures read back and reads still out are the module's, which every test shares.
  clearPending("test_cleanup");
  forgetSentPictures();
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  // A conversation left above its foot is remembered by its pane, which every test shares.
  forgetScrolls();
  document.body.innerHTML = "";
});

async function mount(card: DeskJob | null = job, foot: ReactNode = null, { handedBy = null, asks = [], onCopy = () => Promise.resolve(true), onAsk = () => undefined, pane = "w1:p2", answer = false, asleep = null, paneConversation = false, onSessionWake, onSession = () => undefined, views = null }: { views?: TrayViews | null; handedBy?: Pick<DeskJob, "bot"> | null; asks?: AskLine[]; onCopy?: CopyText; onAsk?: (id: string, status: "open" | "dismissed") => void; pane?: string; answer?: boolean; asleep?: SleepingSession | null; paneConversation?: boolean; onSessionWake?: () => void; onSession?: (session: DeskSessionRef) => void } = {}) {
  const actions = { openThread: vi.fn(), openDeskThread: vi.fn(), closeThread: vi.fn(), readOlderThread: vi.fn(), readNewerThread: vi.fn(), readLatestThread: vi.fn(), switchThread: vi.fn(() => "switch-1"), observeCatalog: vi.fn(() => noop), requestFileIndex: vi.fn(), deskCommandsCheck: vi.fn(), inputQueue: vi.fn(), interruptThread: vi.fn(() => "stop-1"), wakeAgent: vi.fn(), wakeSleepingSession: vi.fn(), askPane: vi.fn(), answerPane: vi.fn(() => "answer-1"), deskTerminal: vi.fn(), copyText: vi.fn() };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  mounted.push(root);
  const noop = () => undefined;
  const answered = vi.fn();
  const draw = (asked: boolean, shownCard: DeskJob | null = card) => root.render(
    <TooltipProvider>
      <ThreadPanel paneConversation={paneConversation} job={shownCard} paneId={pane} handedBy={handedBy} answer={asked} onAnswered={answered} actions={actions} foot={foot} asleep={asleep} onSessionWake={onSessionWake} asks={asks} onAsk={onAsk} views={views} onTerminal={noop} onMission={noop} outputOf={(output) => output} onOutput={noop} onSession={onSession} onCopy={onCopy} />
    </TooltipProvider>,
  );
  await act(async () => draw(answer));
  const redraw = (asked: boolean, shownCard: DeskJob | null = card) => act(async () => draw(asked, shownCard));
  const box = () => container.querySelector("textarea")!;
  const type = async (value: string) => {
    const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
    await act(async () => {
      setter.call(box(), value);
      box().dispatchEvent(new Event("input", { bubbles: true }));
    });
  };
  const enter = (composing = false) => act(async () => { box().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, isComposing: composing })); });
  return { actions, container, root, box, type, enter, redraw, answered };
}

it("names a copy a definition file starts by its own name under the box, with the models of its own account (mission-187)", async () => {
  setAgentCopies([{ id: "mine", name: "Mine", based_on: "pi", start: "starts" }]);
  try {
    const profiles = { version: 1, support: "listed", defaults: {}, profiles: [{ id: "file-mine", kind: "mine", name: "Mine", version: 7 }] };
    useShellStore.setState({
      rest: {
        navigator: { devices: [{ id: "mac", kind: "local", kit: { profiles } }] },
        status: { background_ai: { providers: [{ agent: "pi", state: "ready", models: ["base"], profile_models: [{ profile: "file-mine", version: 7, models: ["own-model"] }] }] } },
      } as unknown as SnapshotRest,
    });
    const { container } = await mount();
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [{ pane_id: "w1:p2", device_id: "mac", agent_kind: "mine", state: { working: false, asking: false } } as AgentRow] }));
    expect(container.querySelector('[data-session-bar="agent"]')!.textContent).toBe("Mine");
    await act(async () => container.querySelector<HTMLElement>('[data-session-bar="model"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    expect(document.body.textContent).toContain("own-model");
    expect(document.body.textContent).not.toContain("base");
  } finally {
    setAgentCopies(undefined);
  }
});

it("opens its pane's thread while shown, draws what the core read, and closes it after", async () => {
  const { actions, container, root } = await mount();
  expect(actions.openThread).toHaveBeenCalledWith("w1:p2");
  // Before the core holds this pane's thread, the record is still being read.
  expect(container.querySelector('[data-desk-thread-reading="true"]')).not.toBeNull();
  await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(container.querySelector('[data-desk-thread-reading="true"]')).toBeNull();
  expect(container.textContent).toContain("다크도 찍어줘");
  expect(container.textContent).toContain("라이트는 끝났어요");
  await act(async () => root.unmount());
  mounted = [];
  expect(actions.closeThread).toHaveBeenCalledTimes(1);
});

// Operator 2026-12-04: a message is written by whoever its input came from, beside Desk and over the pane alike.
it("writes the task a bot handed and its thread's letters as that bot's, another session's letter into the agent's message, and only typed words as mine", async () => {
  useShellStore.setState({ desk: { bots: SCENE_BOTS } as DeskSection, deskThreads: null });
  const letter = (from: string, text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text }, _meta: { hide: { origin: "letter", from, kind: "request" } } });
  const typed = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });
  const updates = [
    typed("README 첫 줄을 읽고 편지로 알려 줘"), said("첫 줄은 shop이에요"),
    letter("hide:thread:2", "고마워, 이제 끝내도 돼"), said("끝낼게요"),
    letter("리뷰어", "테스트도 봐 줘"), { sessionUpdate: "tool_call", toolCallId: "sent", title: "", kind: "execute", status: "completed" }, said("볼게요"),
    letter("hide:thread:9", "이 스레드는 이 창이 몰라요"), said("네"),
    letter("Hide", "🦉 Hide 진행: Node activity-rail can start"), said("시작할게요"),
    typed("다크도 찍어줘"), said("찍을게요"),
  ];
  const { container } = await mount({ ...job, thread: 2, bot: "b2" }, null, { handedBy: { bot: "b2" } });
  const parts = { sent: { kind: "letter" as const, to: "리뷰어", body: "지금 볼게요", letter_kind: "reply", reply_to: "letter-7" } };
  const sessions = { "hide:thread:2": { pane_id: "", machine: "mac", name: "배포 점검" } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates, parts, sessions } }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const heads = Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]")).filter((message) => !message.dataset.deskMessageGrouped)
    .map((message) => [message.dataset.deskMessage, message.querySelector("[data-desk-message-head] b")?.textContent]);
  expect(heads).toEqual([
    ["bot", "배포 점검"], ["agent", "Claude Code"],
    ["bot", "배포 점검"],
    // Option A (operator 2026-12-04): another session is no speaker; its letter is a node of the agent's message, which
    // the answer it sent joins.
    ["agent", "Claude Code"],
    // A thread this window cannot place is no one's band, as a letter with no sender is.
    ["agent", "Claude Code"],
    // Hide's own notice is no one's message but Hide's log line (operator 2026-12-06), so the answer after it heads anew.
    ["agent", "Claude Code"],
    ["me", "Me"], ["agent", "Claude Code"],
  ]);
  // The bot's own face stands beside what it wrote, and the thread's identity is never drawn.
  expect(Array.from(container.querySelectorAll('[data-desk-message="bot"] [data-bot-face]'), (face) => face.getAttribute("data-bot-face"))).toEqual([expect.not.stringMatching(/^hide$/), expect.not.stringMatching(/^hide$/)]);
  // The notice is one log line: its kind's dot, `Hide` and its kind's word, its line; no face, no head, no envelope.
  const notice = container.querySelector<HTMLElement>("[data-conversation-notice]")!;
  expect(notice.dataset.conversationNotice).toBe("request");
  expect(notice.querySelector("[data-notice-dot]")?.className).toContain("bg-warning");
  expect(notice.querySelector("[data-notice-from]")?.textContent).toBe("Hide Request");
  expect(notice.querySelector("[data-notice-text]")?.textContent).toBe("🦉 Hide 진행: Node activity-rail can start");
  expect(notice.closest("[data-desk-message]")).toBeNull();
  expect(notice.querySelector("[data-bot-face], [data-rail-mark]")).toBeNull();
  expect(container.textContent).not.toContain("hide:thread:2");
  expect(container.querySelectorAll('[data-desk-message="me"]')).toHaveLength(1);
  await unfold(container);
  // A bot's letter, in the bot's message, says its kind and line without the bot's name again; another session's letter
  // reads ← its sender and the letter the session sent → whom it went to, both nodes of the agent's message.
  const band = (message: string) => Array.from(container.querySelectorAll<HTMLElement>(`[data-desk-message="${message}"] [data-conversation-letter]`))
    .map((one) => `${one.dataset.conversationLetter}:${one.querySelector("[data-letter-peer]")?.textContent ?? ""}`);
  expect(band("bot")).toEqual(["received:"]);
  expect(container.querySelector('[data-desk-message="agent"] [data-conversation-letter="sent"]')?.textContent).toContain("지금 볼게요");
  expect(band("agent")).toEqual(["received:리뷰어", "sent:리뷰어"]);
  // Every letter here is the shared rail letter (operator 2026-12-05), standing a step apart, as in a pane and a bot's thread.
  expect(Array.from(container.querySelectorAll<HTMLElement>("[data-conversation-letter]"), (one) => one.dataset.railApart)).toEqual(["true", "true", "true", "true"]);
  expect(container.querySelector('[data-desk-message="session"]')).toBeNull();
});

// A session a bot started writes to its parent, the bot's thread, whose registration runs in no pane (verify round 1):
// the line names that bot where the window knows it, else says 누군가, never the registration's id.
it("names a letter sent to a bot's thread by that bot, and one to a thread this window cannot place as someone", async () => {
  useShellStore.setState({ desk: { bots: SCENE_BOTS } as DeskSection, deskThreads: null });
  const call = (id: string) => ({ sessionUpdate: "tool_call", toolCallId: id, title: "", kind: "execute", status: "completed" });
  const updates = [said("보고할게요"), call("known"), call("unknown")];
  const { container } = await mount({ ...job, thread: 2, bot: "b2" }, null);
  const parts = {
    known: { kind: "letter" as const, to: "agent-9", body: "끝났어요", letter_kind: "request", reply_to: null },
    unknown: { kind: "letter" as const, to: "agent-10", body: "끝났어요", letter_kind: "request", reply_to: null },
  };
  const sessions = { "agent-9": { pane_id: "", machine: "mac", name: "배포 점검" }, "agent-10": { pane_id: "hide:thread:9", machine: "mac" } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates, parts, sessions } }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await unfold(container);
  const lines = Array.from(container.querySelectorAll('[data-conversation-letter="sent"]'), (one) => one.querySelector("[data-letter-peer]")?.textContent ?? "");
  expect(lines).toEqual(["배포 점검", "someone"]);
  expect(container.textContent).not.toMatch(/agent-(9|10)|hide:thread/);
});

it.each(["one page", "two pages"])("distinguishes Hide's notices from a session also called Hide across %s", async (pages) => {
  const letter = (from: string, kind: string, summary: string) => ({
    sessionUpdate: "user_message_chunk",
    content: { type: "text", text: `🦉 ${from} ${kind}: ${summary}` },
    _meta: { hide: { origin: "letter", from, kind, summary } },
  });
  const notice = letter("Hide", "progress", "Child worker stopped on an API error");
  const oldNotice = letter("hide", "progress", "A worker is ready");
  const request = letter("agent-5", "request", "Please review");
  const place = { pane_id: "w1:p5", machine: "mac" };
  const sessions = { Hide: place, hide: place, "agent-5": place };
  const onSession = vi.fn();
  const { container } = await mount(job, null, { onSession });
  const history = { record: "r1", start: 0, updates: [notice, oldNotice], parts: {}, sessions: {} };
  const tail = { record: "r1", start: 2, updates: [request], parts: {}, sessions };
  const split = pages === "two pages";
  const page = split ? tail : { ...tail, start: 0, updates: [...history.updates, request] };
  await act(async () => useShellStore.setState({
    agents: [{ ...claudeRow, pane_id: "w1:p5", identity_label: "Hide" }],
    sessionThread: section({ tail: page }),
    sessionThreadHistory: { generation: 4, pages: split ? [history] : [] },
  }));
  const messageFor = (text: string) => Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]"))
    .find((message) => message.textContent?.includes(text));
  // Hide's two notices, one after another, fold into one log line, whichever page each came on; neither is a message.
  expect(messageFor("Child worker stopped on an API error")).toBeUndefined();
  expect(messageFor("A worker is ready")).toBeUndefined();
  expect(container.querySelector("[data-bot-face]")).toBeNull();
  const run = container.querySelector<HTMLElement>("[data-conversation-notices]")!;
  expect(run.dataset.conversationNotices).toBe("2");
  expect(run.querySelector("[data-notices-texts]")?.textContent).toBe("Child worker stopped on an API error · A worker is ready");
  expect(messageFor("Please review")?.dataset.deskMessage).toBe("agent");
  const open = messageFor("Please review")?.querySelector<HTMLButtonElement>('[data-conversation-letter] [aria-label="Open Hide"]');
  expect(open).not.toBeNull();
  await act(async () => open?.click());
  expect(onSession).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ pane_id: "w1:p5" }));
});

it("opens the received letter's sender by its name on the letter's node in the agent's message", async () => {
  const onSession = vi.fn();
  const updates = [{
    sessionUpdate: "user_message_chunk",
    content: { type: "text", text: "🦉 Review session request: Check the tests" },
    _meta: { hide: { origin: "letter", from: "Review session", kind: "request", summary: "Check the tests" } },
  }];
  const sessions = { "Review session": { pane_id: "w1:p5", machine: "mac" } };
  const { container } = await mount(job, null, { onSession });
  await act(async () => useShellStore.setState({
    sessionThread: section({ tail: { record: "r1", start: 0, updates, parts: {}, sessions } }),
    sessionThreadHistory: { generation: 4, pages: [] },
  }));
  const node = container.querySelector('[data-desk-message="agent"] [data-conversation-letter="received"]');
  expect(node?.closest("[data-desk-message]")?.querySelector("[data-desk-message-head] b")?.textContent).toBe("Claude Code");
  const sender = node?.querySelector<HTMLButtonElement>('[data-letter-peer] button[aria-label="Open Review session"]');
  expect(sender?.textContent).toBe("Review session");
  await act(async () => sender!.click());
  expect(onSession).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ name: "Review session", pane_id: "w1:p5" }));
});

// Review of mission-124 polish: a writer is told apart by who it is, and a held window is read for what it holds.
it("keeps two bots of one name apart, joins one writer's next letter with a grouped post's room, and reads a window past the record's start as typed", async () => {
  const twin = { ...SCENE_BOTS[2]!, id: "b7", look: { animal: "otter" as const, color: "coral" as const } };
  useShellStore.setState({ desk: { bots: [...SCENE_BOTS, twin] } as DeskSection, deskThreads: { rows: [{ number: 5, bot: "b7" } as DeskThreadRow], live_rows: [] } as unknown as DeskThreadsSection });
  const letter = (from: string, text: string, messageId: string) => ({ sessionUpdate: "user_message_chunk", messageId, content: { type: "text", text }, _meta: { hide: { origin: "letter", from, kind: "request" } } });
  const typed = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });
  const updates = [
    typed("README 첫 줄을 읽고 편지로 알려 줘"), said("네"),
    letter("리뷰어", "테스트도 봐 줘", "m1"), letter("리뷰어", "다크도 봐 줘", "m2"), said("볼게요"),
    letter("hide:thread:2", "고마워", "m3"), letter("hide:thread:5", "나도 고마워", "m4"), said("끝낼게요"),
  ];
  const { container } = await mount({ ...job, thread: 2, bot: "b2" }, null, { handedBy: { bot: "b2" } });
  const shown = (extra: Partial<SessionThreadSection>, start: number) => act(async () => useShellStore.setState({ sessionThread: section({ ...extra, tail: { record: "r1", start, updates, parts: {}, sessions: {} } }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const heads = () => Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]")).filter((message) => !message.dataset.deskMessageGrouped)
    .map((message) => [message.dataset.deskMessage, message.querySelector("[data-desk-message-head] b")?.textContent]);
  await shown({}, 0);
  // Two bots named alike each head what they wrote, each by its own face.
  expect(heads()).toEqual([["bot", "배포 점검"], ["agent", "Claude Code"], ["bot", "배포 점검"], ["bot", "배포 점검"], ["agent", "Claude Code"]]);
  // Another session's two letters join the agent's message on its rail (option A), the second on the same rail as the
  // first, the rail keeping the room between the two so its line runs on unbroken.
  const letters = Array.from(container.querySelectorAll<HTMLElement>('[data-desk-message="agent"] [data-conversation-letter="received"]'));
  expect(letters.map((one) => one.getAttribute("data-rail-link"))).toEqual(["down", "up"]);
  const joined = letters[1]!.closest<HTMLElement>("[data-desk-message]")!;
  expect(joined.dataset.deskMessageGrouped).toBe("true");
  expect(joined.classList.contains("pt-sm")).toBe(false);
  expect(joined.classList.contains("pt-lg")).toBe(false);
  // The pointer over the joined letter lights its whole message, its head too, and nothing else (operator 2026-12-04).
  await act(async () => { joined.dispatchEvent(new MouseEvent("pointerover", { bubbles: true })); });
  expect(Array.from(container.querySelectorAll<HTMLElement>('[data-desk-message][data-lit="true"]')).map((one) => [one.dataset.deskMessage, one.dataset.deskMessageGrouped ?? null])).toEqual([["agent", null], ["agent", "true"], ["agent", "true"], ["agent", "true"]]);
  // The record's newest page, or one a find opened, begins after the handed task: its first typed words are mine.
  await shown({ has_older: true }, 40);
  expect(heads()[0]).toEqual(["me", "Me"]);
});

// Review of mission-124 polish round 2: an answer is one message across a letter it sent and the minutes it took.
it("keeps one answer one message across a letter it sent and the minutes after it, with no time of its own in the face column and one light", async () => {
  const at = new Date(2026, 11, 4, 8, 30).getTime();
  const theirs = (text: string, id: string, ms: number) => ({ ...said(text), messageId: id, _meta: { hide: { at_ms: ms } } });
  const updates = [
    { sessionUpdate: "user_message_chunk", content: { type: "text", text: "README 읽어 줘" } },
    theirs("읽을게요", "m1", at), { sessionUpdate: "tool_call", toolCallId: "sent", title: "", kind: "execute", status: "completed" },
    theirs("보냈어요", "m2", at + 60_000), theirs("다 끝났어요", "m3", at + 7 * 60_000),
  ];
  const parts = { sent: { kind: "letter" as const, to: "리뷰어", body: "봐 줘", letter_kind: "reply", reply_to: "letter-7" } };
  const { container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates, parts, sessions: {} } }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await unfold(container);
  const answer = Array.from(container.querySelectorAll<HTMLElement>('[data-desk-message="agent"]'));
  expect(answer.length).toBeGreaterThan(2);
  // One head over the words, the letter band and the words a minute and seven minutes on.
  expect(answer.filter((one) => !one.dataset.deskMessageGrouped)).toHaveLength(1);
  expect(answer.some((one) => one.querySelector("[data-conversation-letter]"))).toBe(true);
  // No row of the answer shows a time of its own in the face column.
  expect(answer.filter((one) => one.dataset.deskMessageGrouped).map((one) => one.firstElementChild?.textContent ?? "")).toEqual(answer.slice(1).map(() => ""));
  await act(async () => { answer.at(-1)!.dispatchEvent(new MouseEvent("pointerover", { bubbles: true })); });
  expect(container.querySelectorAll('[data-desk-message][data-lit="true"]')).toHaveLength(answer.length);
});

it("keeps an ended session's record above the foot that stands in its box's place", async () => {
  const { container } = await mount(null, <p data-foot="true">이어서 하기</p>);
  await act(async () => useShellStore.setState({ sessionThread: section({ pane: "gone" }), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(container.textContent).toContain("다크도 찍어줘");
  expect(container.textContent).toContain("라이트는 끝났어요");
  // The foot stands in the input box's place, after the conversation.
  const conversation = container.querySelector('[data-desk-thread-conversation="true"]')!;
  expect(conversation.compareDocumentPosition(container.querySelector('[data-foot="true"]')!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(container.querySelector("textarea")).toBeNull();
});

// A sleeping session's conversation (operator decision 2026-11-28, A-1): readable and dimmed, the sleep card in its
// middle, and no box until the agent is awake, beside Desk and over its pane alike.
describe("a sleeping session", () => {
  const asleepRow = (sleep: AgentSleep | null) => ({ pane_id: "w1:p2", agent_kind: "claude", sleep, state: { working: false, asking: false } }) as AgentRow;
  const dimmed = (container: HTMLElement) => container.querySelector<HTMLElement>("[data-thread-taken]")!;

  it("dims its conversation, keeps it readable, and offers Wake agent in its middle in place of the box", async () => {
    const { container, actions } = await mount(job, null, { answer: true });
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [asleepRow({ state: "sleeping", since_unix_ms: 0, progress: "다크 캡처 중", reason: null })] }));
    expect(container.textContent).toContain("라이트는 끝났어요");
    expect(dimmed(container).className).toContain("opacity-(--opacity-dimmed)");
    expect(dimmed(container).hasAttribute("inert")).toBe(false);
    expect(container.querySelector("textarea")).toBeNull();
    expect(container.querySelector("[data-desk-composer]")).toBeNull();
    const card = container.querySelector("[data-thread-sleep-card] [data-pane-sleep]")!;
    expect(card.getAttribute("data-pane-sleep")).toBe("sleeping");
    expect(card.textContent).toContain("다크 캡처 중");
    // The card is not dimmed with the conversation, and stands after it for Tab.
    expect(dimmed(container).contains(card)).toBe(false);
    expect(container.querySelector('[data-desk-thread-conversation="true"]')!.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await act(async () => container.querySelector<HTMLButtonElement>('[data-agent-wake="w1:p2"]')!.click());
    expect(actions.wakeAgent).toHaveBeenCalledWith("w1:p2");
  });

  it("brings the box back once the agent is awake, and the press that opened it gives the box the keyboard then", async () => {
    useShellStore.setState({ sessionThread: section(), agents: [asleepRow({ state: "waking", since_unix_ms: 0, reason: null, progress: null })] });
    const { container, answered } = await mount(job, null, { answer: true });
    expect(container.querySelector("[data-pane-sleep]")?.getAttribute("data-pane-sleep")).toBe("waking");
    expect(container.querySelector("textarea")).toBeNull();
    expect(answered).not.toHaveBeenCalled();
    await act(async () => useShellStore.setState({ agents: [asleepRow(null)] }));
    expect(container.querySelector("[data-pane-sleep]")).toBeNull();
    expect(dimmed(container).className).not.toContain("opacity-(--opacity-dimmed)");
    expect(document.activeElement).toBe(container.querySelector("textarea"));
    expect(answered).toHaveBeenCalledTimes(1);
  });

  it("offers Retry and a new session after a failed wake, each dispatched for its pane", async () => {
    const { container, actions } = await mount();
    await act(async () => useShellStore.setState({ sessionThread: section(), agents: [asleepRow({ state: "failed", since_unix_ms: 0, reason: "The conversation file is gone", progress: null })] }));
    expect(container.querySelector('[role="alert"]')?.textContent).toBe("The conversation file is gone");
    await act(async () => container.querySelector<HTMLButtonElement>("[data-agent-wake-retry]")!.click());
    await act(async () => container.querySelector<HTMLButtonElement>("[data-agent-wake-fresh]")!.click());
    expect(actions.wakeAgent.mock.calls).toEqual([["w1:p2"], ["w1:p2", true]]);
  });

  it("wakes a session whose sleep closed its pane from its sleeping session, its record kept to read", async () => {
    const asleep: SleepingSession = { sleep_id: "sleep-1", node_id: "mac", checkout_path: "/repo", kind: "pi", identity_label: "갤러리 캡처 비교", group: "seen", phase: "sleeping", since_unix_ms: 0, reason: null, wake_available: true, checking: false, session_id: "" };
    const follow = vi.fn();
    const { container, actions } = await mount(null, null, { asleep, onSessionWake: follow });
    await act(async () => useShellStore.setState({ sessionThread: section({ pane: "gone" }), agents: [] }));
    expect(container.textContent).toContain("다크도 찍어줘");
    expect(container.querySelector("textarea")).toBeNull();
    await act(async () => container.querySelector<HTMLButtonElement>("[data-agent-wake]")!.click());
    expect(actions.wakeSleepingSession).toHaveBeenCalledWith("sleep-1");
    expect(follow).toHaveBeenCalledTimes(1);
  });
});

it("sends the box's words on Enter, takes them out of the box at once, and never sends mid-composition", async () => {
  const { box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("다크도 부탁해");
  await enter(true);
  expect(events).toEqual([]);
  await enter();
  expect(events).toHaveLength(1);
  expect(events[0]).toMatchObject({ kind: "thread_input", payload: { generation: 4, pane_id: "w1:p2", text: "다크도 부탁해", stages: [] } });
  const request = events[0]!.payload.request_id as string;
  expect(box().value).toBe("");
  await act(async () => useShellStore.setState({ sessionThread: section({ input: { request_id: request, state: "sending" } }) }));
  await act(async () => completeInput(section({ input: { request_id: request, state: "sent" } })));
  expect(box().value).toBe("");
});

// Review round 1 F1 (mission-109): a send the pane took while its panel was closed never comes back as a draft to go twice.
it("brings no sent words back when the panel closed before the pane took them", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("accepted once");
  await first.enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => first.root.unmount());
  await act(async () => completeInput(section({ input: { request_id: request, state: "sent" } })));
  const back = await mount();
  expect(back.box().value).toBe("");
});

// Review round 1 F2, round 3: an edit that would make the words longer past one send is not taken, and the line
// says so; the words already in the box stay whole.
it("does not take an edit that makes the words longer past one send, keeping the words it holds, and says so", async () => {
  const { container, box, type } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("hello");
  await type("x".repeat(SESSION_DRAFT_BYTES + 10));
  expect(box().value).toBe("hello");
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("Too long to send in one go");
});

it("puts refused words back before any words written since, so neither is lost", async () => {
  const { box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("계속");
  await enter();
  const request = events[0]!.payload.request_id as string;
  await type("다른 말");
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "asleep" } })));
  expect(box().value).toBe("계속\n다른 말");
});

// Review round 2 F1 (mission-109): words the pane refused after their panel closed come back when it opens again.
it("gives words refused while its panel was closed back to the box when the session opens again", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("not delivered, must not vanish");
  await first.enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => first.root.unmount());
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "closed" } })));
  const back = await mount();
  expect(back.box().value).toBe("not delivered, must not vanish");
});

// Review round 3 F1: the core's own order when another session opened while the words were on their way: the
// closed thread and the new one carry no answer, then the late answer lands on the new one by its request id.
it("frees the box and gives refused words back when the answer lands on a thread opened after the send", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("늦은 답");
  await first.enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => first.root.unmount());
  await act(async () => useShellStore.setState({ sessionThread: section({ state: "closed", pane_id: null }) }));
  const back = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ generation: 5 }) }));
  expect(back.container.querySelector<HTMLButtonElement>('[data-desk-composer-send="true"]')?.disabled).toBe(true);
  await act(async () => completeInput(section({ generation: 5, input: { request_id: request, state: "refused", reason: "closed" } })));
  expect(back.box().value).toBe("늦은 답");
  await back.enter();
  expect(events.filter((event) => event.kind === "thread_input")).toHaveLength(2);
});

// Review round 3 F7: words refused at the cap and words written since both come back, nothing cut.
it("gives back refused words at the cap together with every word written since", async () => {
  const { box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  const full = "x".repeat(SESSION_DRAFT_BYTES);
  await type(full);
  await enter();
  const request = events[0]!.payload.request_id as string;
  await type("new words");
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "asleep" } })));
  expect(box().value).toBe(`${full}\nnew words`);
});

// Conductor's round 3 check: typing into a box that a restore left past one send never cuts its tail.
it("keeps a restored box past one send whole while typing would lengthen it, and takes an edit that shortens it", async () => {
  const { container, box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  const full = "x".repeat(SESSION_DRAFT_BYTES);
  await type(full);
  await enter();
  const request = events[0]!.payload.request_id as string;
  await type("new words");
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "asleep" } })));
  const restored = `${full}\nnew words`;
  expect(box().value).toBe(restored);
  await type(`${restored}!`);
  expect(box().value).toBe(restored);
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("Too long to send in one go");
  await type(restored.slice(1));
  expect(box().value).toBe(restored.slice(1));
});

it("holds the next send while one the closed panel sent is still unanswered", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("first");
  await first.enter();
  await act(async () => first.root.unmount());
  const back = await mount();
  await back.type("second");
  await back.enter();
  expect(events.filter((event) => event.kind === "thread_input")).toHaveLength(1);
  expect(back.box().value).toBe("second");
});

it("keeps the words and says why when the pane refused them, and holds send while the pane runs another session", async () => {
  const { container, box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("계속");
  await enter();
  const request = events[0]!.payload.request_id as string;
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "asleep" } })));
  expect(box().value).toBe("계속");
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("The session is asleep: wake it to send");

  await act(async () => useShellStore.setState({ sessionThread: section({ pane: "changed" }) }));
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("This terminal runs another session now: nothing is sent there from here");
  expect(container.querySelector<HTMLButtonElement>('[data-desk-composer-send="true"]')?.disabled).toBe(true);
  await enter();
  expect(events).toHaveLength(1);
});

// Words left in the terminal's input (docs/delivery.md, Words left in the terminal's input): a send the core held back
// for them keeps the box's words, the strip over the box shows the terminal's, and `그대로 보내기` sends those as they
// are, with Enter where the terminal holds them, leaving the box alone.
it("keeps the box's words when the terminal holds words, shows those in the strip and sends them as they are", async () => {
  const { container, box, type, enter } = await mount();
  const strip = () => container.querySelector<HTMLElement>("[data-leftover-strip]");
  await act(async () => useShellStore.setState({ sessionThread: section({ leftover: { text: "로그인 버그 고쳐줘", refused: false } }) }));
  expect(strip()?.dataset.leftoverStrip).toBe("held");
  expect(strip()?.textContent).toContain("Left in the terminal input · 로그인 버그 고쳐줘");

  await type("회원가입도 봐줘");
  await enter();
  const request = events[0]!.payload.request_id as string;
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "terminal_holds" }, leftover: { text: "로그인 버그 고쳐줘", refused: true } })));
  expect(box().value).toBe("회원가입도 봐줘");
  expect(strip()?.dataset.leftoverStrip).toBe("refused");
  expect(strip()?.textContent).toContain("Not sent: words are left in the terminal input · 로그인 버그 고쳐줘");
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent ?? "").toBe("");

  await act(async () => container.querySelector<HTMLButtonElement>("[data-leftover-send]")!.click());
  expect(events[1]).toEqual({ kind: "thread_input", payload: expect.objectContaining({ generation: 4, pane_id: "w1:p2", text: "로그인 버그 고쳐줘", stages: [], leftover: true }) });
  expect(box().value).toBe("회원가입도 봐줘");
  expect(container.querySelector("[data-leftover-terminal]")).not.toBeNull();

  await act(async () => completeInput(section({ input: { request_id: events[1]!.payload.request_id as string, state: "sent" }, leftover: null })));
  expect(strip()).toBeNull();
  expect(box().value).toBe("회원가입도 봐줘");

  // A press the core could not check against the terminal's input now says so in its own words.
  await act(async () => useShellStore.setState({ sessionThread: section({ leftover: { text: "로그인 버그 고쳐줘", refused: false } }) }));
  await act(async () => container.querySelector<HTMLButtonElement>("[data-leftover-send]")!.click());
  await act(async () => completeInput(section({ input: { request_id: events.at(-1)!.payload.request_id as string, state: "refused", reason: "composer_unreadable" }, leftover: { text: "로그인 버그 고쳐줘", refused: false } })));
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("Hide can't read the terminal input right now. Check it in the terminal");

  // A connection that drops before `그대로 보내기` is answered ends its wait as any send's: the box says so and frees.
  await act(async () => useShellStore.setState({ sessionThread: section({ leftover: { text: "로그인 버그 고쳐줘", refused: false } }) }));
  await act(async () => container.querySelector<HTMLButtonElement>("[data-leftover-send]")!.click());
  expect(container.querySelector<HTMLButtonElement>("[data-leftover-send]")!.disabled).toBe(true);
  await act(async () => useShellStore.setState({ connection: "reconnecting" }));
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).not.toBe("");
  expect(box().value).toBe("회원가입도 봐줘");
});

it("gets its words back when the core answers them as closed on another pane's thread", async () => {
  const { container, box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("계속");
  await enter();
  const request = events[0]!.payload.request_id as string;
  // Another window opened another pane's thread before the core took the words.
  await act(async () => completeInput(section({ generation: 5, pane_id: "w1:p9", input: { request_id: request, state: "refused", reason: "closed" } })));
  expect(box().value).toBe("계속");
  expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe("This session is not open");
});

it("asks for the page before once per state the core shows, a failed read included", async () => {
  const { actions, container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, older: "failed" }) }));
  const conversation = container.querySelector('[data-desk-thread-conversation="true"]')!;
  const reachTop = () => act(async () => { conversation.dispatchEvent(new Event("scroll")); });
  await reachTop();
  await reachTop();
  await reachTop();
  expect(actions.readOlderThread).toHaveBeenCalledTimes(1);
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, older: "loading" }) }));
  await reachTop();
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, older: "failed" }) }));
  await reachTop();
  await reachTop();
  expect(actions.readOlderThread).toHaveBeenCalledTimes(2);
  expect(actions.readOlderThread).toHaveBeenLastCalledWith(4);
});

// A page with nothing to draw (pictures the reader passed over, output folded into a gray line on another page) moves
// no scroll, so no scroll event would ask for the one after it: the list asks again while it is still at the edge the
// reader went to. A list no taller than its box cannot scroll at all, so a wheel at its edge asks.
it("goes on reading the way the reader went while pages leave the conversation at that edge, but not after a failed read", async () => {
  const { actions, container } = await mount();
  const empty = (start: number) => ({ record: "r1", start, updates: [], parts: {}, sessions: {} });
  const conversation = container.querySelector('[data-desk-thread-conversation="true"]')!;
  const wheel = (deltaY: number) => act(async () => { conversation.dispatchEvent(new WheelEvent("wheel", { deltaY, bubbles: true })); });
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true }), sessionThreadHistory: { generation: 4, pages: [empty(300)] } }));
  // Opened at its end, it reads nothing older by itself.
  expect(actions.readOlderThread).not.toHaveBeenCalled();
  await wheel(-100);
  expect(actions.readOlderThread).toHaveBeenCalledTimes(1);
  // Still one ask while the core has not moved.
  await wheel(-100);
  expect(actions.readOlderThread).toHaveBeenCalledTimes(1);
  // The core's `loading` and the page came in one burst: the screen saw `idle` throughout.
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true }), sessionThreadHistory: { generation: 4, pages: [empty(200), empty(300)] } }));
  expect(actions.readOlderThread).toHaveBeenCalledTimes(2);
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, older: "loading" }) }));
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, older: "failed" }) }));
  expect(actions.readOlderThread).toHaveBeenCalledTimes(2);
  // At the record's start, past four pages: the reader turns down, and the pages after are read the same way.
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: false, detached: true, newer: "idle", tail: null }), sessionThreadHistory: { generation: 4, pages: [empty(0), empty(100), empty(200), empty(300)] } }));
  expect(actions.readOlderThread).toHaveBeenCalledTimes(2);
  await wheel(100);
  expect(actions.readNewerThread).toHaveBeenCalledTimes(1);
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [empty(100), empty(200), empty(300), empty(400)] } }));
  expect(actions.readNewerThread).toHaveBeenCalledTimes(2);
  expect(actions.readOlderThread).toHaveBeenCalledTimes(2);
});

// A find's jump replaces the held pages with its hit's, whose list may fit its box at its end: no page joined, so
// nothing is read on, and the hit stays held until the reader turns down.
it("reads nothing on when a find's jump replaces the pages, until the reader scrolls down", async () => {
  const { actions, container } = await mount();
  const page = (start: number, words: string[]) => ({ record: "r1", start, updates: words.map(said), parts: {}, sessions: {} });
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, tail: null }), sessionThreadHistory: { generation: 4, pages: [page(9000, ["최근 답"])] } }));
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, tail: null, detached: true, newer: "idle" }), sessionThreadHistory: { generation: 4, pages: [page(100, ["찾은 말"])] } }));
  expect(actions.readNewerThread).not.toHaveBeenCalled();
  expect(actions.readOlderThread).not.toHaveBeenCalled();
  const conversation = container.querySelector('[data-desk-thread-conversation="true"]')!;
  await act(async () => { conversation.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, bubbles: true })); });
  expect(actions.readNewerThread).toHaveBeenCalledTimes(1);
  // The page after it drew nothing: the read goes on down.
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [page(100, ["찾은 말"]), page(200, [])] } }));
  expect(actions.readNewerThread).toHaveBeenCalledTimes(2);
});

// A find's step to a hit on the page right after the held ones reads that page as a newer one, which joins below: the
// reader who was reading down before the step reads nothing more on until they scroll down again.
it("reads nothing on after a find's step joins the page after, even after the reader read down, until they scroll down again", async () => {
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = () => undefined;
  const { actions, container } = await mount();
  const page = (start: number, words: string[]) => ({ record: "r1", start, updates: words.map((text, index) => ({ ...said(text), messageId: `m${start}-${index}` })), parts: {}, sessions: {} });
  const detached = section({ has_older: true, tail: null, detached: true, newer: "idle" });
  await act(async () => useShellStore.setState({ sessionThread: detached, sessionThreadHistory: { generation: 4, pages: [page(100, ["앞 말"])] }, sessionThreadFind: null }));
  const conversation = container.querySelector('[data-desk-thread-conversation="true"]')!;
  const wheel = (deltaY: number) => act(async () => { conversation.dispatchEvent(new WheelEvent("wheel", { deltaY, bubbles: true })); });
  await wheel(100);
  expect(actions.readNewerThread).toHaveBeenCalledTimes(1);
  await act(async () => useShellStore.setState({
    sessionThreadHistory: { generation: 4, pages: [page(100, ["앞 말"]), page(200, ["포트를 찾은 말"])] },
    sessionThreadFind: { generation: 4, term: "포트", index: 1, total: 1, truncated: false, searching: false, current: { record: "r1", start: 200, update: 0 } },
  }));
  expect(actions.readNewerThread).toHaveBeenCalledTimes(1);
  await wheel(100);
  expect(actions.readNewerThread).toHaveBeenCalledTimes(2);
  // Read down again, a page after that draws nothing reads on.
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [page(100, ["앞 말"]), page(200, ["포트를 찾은 말"]), page(300, [])] } }));
  expect(actions.readNewerThread).toHaveBeenCalledTimes(3);
});

it("keeps the message a find over the record shows drawn, lit and brought into view, the operator's words too, wherever it stands", async () => {
  layOut({ viewport: 400, row: 100 });
  const scrolled: string[] = [];
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const { container } = await mount();
  // Each its own message, so each is its own line.
  const message = (text: string, index: number) => ({ ...said(text), messageId: `m${index}` });
  const page = { record: "r1", start: 0, updates: [message("포트는 8080이에요", 0), ...Array.from({ length: 30 }, (_, index) => message(`줄 ${index}`, index + 1)), { sessionUpdate: "user_message_chunk", content: { type: "text", text: "포트 바꿔 줘" } }], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: null }), sessionThreadHistory: { generation: 4, pages: [page] }, sessionThreadFind: null }));
  await laidOut();
  // The conversation stands at its end, far from the first message.
  expect(drawnWords(container).some((words) => words.includes("포트는"))).toBe(false);
  await act(async () => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 2, total: 2, truncated: false, searching: false, current: { record: "r1", start: 0, update: 0 } } }));
  await laidOut();
  expect(container.querySelector('[data-desk-thread-message="ur1@0:0"]')?.getAttribute("data-desk-thread-lit")).toBe("true");
  expect(scrolled.some((words) => words.includes("포트"))).toBe(true);
  await act(async () => useShellStore.setState({ sessionThreadFind: { generation: 4, term: "포트", index: 1, total: 2, truncated: false, searching: false, current: { record: "r1", start: 0, update: 31 } } }));
  const user = container.querySelector<HTMLElement>('[data-desk-thread-message="ur1@0:31"]')!;
  expect(user.dataset.deskThreadFound).toBe("true");
  expect(user.querySelector("[data-markdown-lit]")?.textContent).toBe("포트");
  expect(scrolled.at(-1)).toBe("포트");
  expect(container.querySelector('[data-desk-thread-message="ur1@0:0"]')?.getAttribute("data-desk-thread-lit") ?? null).toBeNull();
});

it("reads the pages after a detached conversation at its end, once per state, and offers its newest page", async () => {
  const { actions, container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(container.querySelector("[data-thread-latest]")).toBeNull();
  await scrollConversation(container, "end");
  expect(actions.readNewerThread).not.toHaveBeenCalled();
  await act(async () => useShellStore.setState({ sessionThread: section({ detached: true, newer: "idle" }) }));
  await scrollConversation(container, "end");
  await scrollConversation(container, "end");
  expect(actions.readNewerThread).toHaveBeenCalledTimes(1);
  expect(actions.readNewerThread).toHaveBeenLastCalledWith(4);
  await act(async () => useShellStore.setState({ sessionThread: section({ detached: true, newer: "failed" }) }));
  await scrollConversation(container, "end");
  expect(actions.readNewerThread).toHaveBeenCalledTimes(2);
  // A page read in below, after the oldest kept one: the next end asks for the one after it.
  const kept = { record: "r1", start: 0, updates: [said("앞")], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ detached: true, newer: "idle" }), sessionThreadHistory: { generation: 4, pages: [kept] } }));
  await scrollConversation(container, "end");
  expect(actions.readNewerThread).toHaveBeenCalledTimes(3);
  await act(async () => useShellStore.setState({ sessionThread: section({ detached: true, newer: "loading" }) }));
  await act(async () => useShellStore.setState({ sessionThread: section({ detached: true, newer: "idle" }), sessionThreadHistory: { generation: 4, pages: [kept, { ...kept, start: 500 }] } }));
  await scrollConversation(container, "end");
  expect(actions.readNewerThread).toHaveBeenCalledTimes(4);
  await act(async () => container.querySelector<HTMLButtonElement>("[data-thread-latest]")!.click());
  expect(actions.readLatestThread).toHaveBeenCalledWith(4);
});

/** A file whose bytes the tray reads in, as a browser's File gives them (jsdom's has no `stream`). */
function readable(name: string, bytes: Uint8Array<ArrayBuffer>): File {
  const file = new File([bytes], name);
  file.stream = () => new NodeBlob([bytes]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
  return file;
}

/** A file the tray must never read: past the cap, its bytes stay where they are (desk-2-ui B42). */
function unreadable(name: string, size: number): File {
  const file = new File([], name);
  Object.defineProperty(file, "size", { value: size });
  file.stream = () => { throw new Error(`${name} was read`); };
  file.arrayBuffer = () => Promise.reject(new Error(`${name} was read`));
  return file;
}

async function drop(target: Element, files: File[]) {
  const transfer = { types: ["Files"], files, dropEffect: "none" };
  for (const kind of ["dragenter", "dragover", "drop"]) {
    const event = new Event(kind, { bubbles: true, cancelable: true });
    Object.defineProperty(event, "dataTransfer", { value: transfer });
    await act(async () => { target.dispatchEvent(event); });
  }
}

it("takes dropped files above the box, holds send while one is past 20 MB without reading it, and sends the rest once it is out (desk-2-ui B41, B42)", async () => {
  const { container, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("이 로그도 같이 봐 줘");
  const frame = container.querySelector("[data-desk-composer-frame]")!;
  await drop(frame, [readable("install.log", new Uint8Array([7, 8, 9])), unreadable("all-logs.zip", 20 * 1024 * 1024 + 1)]);
  await vi.waitFor(() => expect(container.querySelector('[data-desk-attachment="ready"]')).not.toBeNull());

  const big = container.querySelector('[data-desk-attachment="too_large"]');
  expect(big?.textContent).toContain("Over 20 MB");
  expect(container.querySelector<HTMLButtonElement>('[data-desk-composer-send="true"]')?.disabled).toBe(true);
  await enter();
  expect(events).toEqual([]);

  await act(async () => container.querySelector<HTMLButtonElement>('[data-desk-attachment-remove="all-logs.zip"]')!.click());
  expect(container.querySelectorAll("[data-desk-attachment]")).toHaveLength(1);
  expect(container.querySelector<HTMLButtonElement>('[data-desk-composer-send="true"]')?.disabled).toBe(false);
  await enter();
  expect(events.map((event) => event.kind)).toEqual(["attachment_stage", "thread_input"]);
  expect(events[0]!.payload).toMatchObject({ name: "install.log", size: 3 });
  expect(events[1]!.payload).toMatchObject({ text: "이 로그도 같이 봐 줘", stages: [events[0]!.payload.request_id] });
});

// Operator report 2026-12-02: an image attached in a session's box was gone after ⌘J to the terminal and back, while
// its words stayed. The files are the pane's, kept as the words are (`keptTrays`).
const attached = (container: HTMLElement) => [...container.querySelectorAll("[data-desk-attachment]")].map((tile) => tile.querySelector('[role="img"]')?.getAttribute("aria-label") ?? tile.textContent);

async function attach(panel: Awaited<ReturnType<typeof mount>>, name: string) {
  await drop(panel.container.querySelector("[data-desk-composer-frame]")!, [readable(name, new Uint8Array([1, 2, 3]))]);
  await vi.waitFor(() => expect(panel.container.querySelector('[data-desk-attachment="ready"]')).not.toBeNull());
}

it("keeps a session's attached files while the panel is away, for the terminal or another session, and sends them from the box it comes back to", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("이 로그 봐 줘");
  await attach(first, "install.log");
  await act(async () => first.root.unmount());
  const other = await mount({ ...job, pane_id: "w1:p3" }, null, { pane: "w1:p3" });
  expect(attached(other.container)).toEqual([]);
  await act(async () => other.root.unmount());
  const back = await mount();
  expect(back.box().value).toBe("이 로그 봐 줘");
  expect(attached(back.container)).toHaveLength(1);
  expect(back.container.textContent).toContain("install.log");
  await back.enter();
  expect(events.map((event) => event.kind)).toEqual(["attachment_stage", "thread_input"]);
  expect(events[0]!.payload).toMatchObject({ name: "install.log", size: 3 });
});

it("lets the files go once the pane took the send, wherever its panel was, and gives them back when it refused", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await attach(first, "a.log");
  await first.enter();
  const refused = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  // The panel is away when the pane refuses: the words and the files are both in the box when it opens again.
  await act(async () => first.root.unmount());
  await act(async () => completeInput(section({ input: { request_id: refused, state: "refused", reason: "asleep" } })));
  const second = await mount();
  expect(attached(second.container)).toHaveLength(1);
  await second.enter();
  const taken = events.filter((event) => event.kind === "thread_input")[1]!.payload.request_id as string;
  await act(async () => second.root.unmount());
  await act(async () => completeInput(section({ input: { request_id: taken, state: "sent" } })));
  expect(attached(( await mount()).container)).toEqual([]);
});

it("takes the files out of a box that is shown when the pane takes the send, and keeps one dropped meanwhile", async () => {
  const panel = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await attach(panel, "a.log");
  await panel.enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await drop(panel.container.querySelector("[data-desk-composer-frame]")!, [readable("b.log", new Uint8Array([4]))]);
  await vi.waitFor(() => expect(attached(panel.container)).toHaveLength(2));
  await act(async () => completeInput(section({ input: { request_id: request, state: "sent" } })));
  expect(attached(panel.container)).toHaveLength(1);
  expect(panel.container.textContent).toContain("b.log");
});

it("lets a pane's files go with the pane, though the box held no words", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow] }));
  await attach(first, "a.log");
  await act(async () => first.root.unmount());
  await act(async () => useShellStore.setState({ agents: [] }));
  expect(attached((await mount()).container)).toEqual([]);
});

it("takes a file dragged anywhere over the panel into its box, lighting only the box's border, and none while the wake line stands in its place (Doop L 나)", async () => {
  const { container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  const frame = () => container.querySelector("[data-desk-composer-frame]")!.getAttribute("data-desk-composer-frame");
  const conversation = container.querySelector("[data-desk-thread-conversation]")!;
  await drag(conversation, "dragenter");
  expect(frame()).toBe("drop");
  // Nothing else is drawn over the panel or the box while the files are over it.
  expect(container.querySelector("[data-desk-composer-drop]")).toBeNull();
  await drag(conversation, "dragleave");
  expect(frame()).toBe("rest");
  await drop(conversation, [readable("mini-login.log", new Uint8Array([1, 2]))]);
  await vi.waitFor(() => expect(container.querySelector('[data-desk-attachment="ready"]')?.textContent).toContain("mini-login.log"));

  const asleep = await mount(job, <p data-wake="true">wake</p>);
  const panel = asleep.container.querySelector("[data-desk-thread-panel]")!;
  const refused = new Event("dragover", { bubbles: true, cancelable: true });
  Object.defineProperty(refused, "dataTransfer", { value: { types: ["Files"], files: [], dropEffect: "none" } });
  await act(async () => { panel.dispatchEvent(refused); });
  expect(refused.defaultPrevented).toBe(false);
});

/** A drag of files from the system over `target`, leaving to nothing when it is `dragleave`. */
async function drag(target: Element, kind: "dragenter" | "dragleave") {
  const event = new Event(kind, { bubbles: true, cancelable: true });
  Object.defineProperty(event, "dataTransfer", { value: { types: ["Files"], files: [], dropEffect: "none" } });
  Object.defineProperty(event, "relatedTarget", { value: null });
  await act(async () => { target.dispatchEvent(event); });
}

it("draws the files a sent message typed before its words over its bubble, by the names they were sent under (desk-2-ui B41)", async () => {
  const { container } = await mount();
  const stage = "0b7a3c52-9a1e-4f7d-8c2b-1a2b3c4d5e6f";
  const typed = `"/Users/me/.hide/state/attachments/${stage}-0-화면 1.png" "C:/Users/me/.hide/state/terminal-attachments/hide-${stage}-1.log" 이것 좀 봐 줘`;
  keepSent(`${stage}-1`, "install.log", null);
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: typed } }], parts: {}, sessions: {} } }) }));
  const sent = container.querySelector("[data-desk-sent-attachments]");
  expect([...sent!.querySelectorAll("[data-desk-attachment]")].map((tile) => tile.querySelector('[role="img"]')?.getAttribute("aria-label"))).toEqual(["화면 1.png", "install.log"]);
  expect(container.querySelector('[data-desk-thread-line="user"] p')?.textContent).toBe("이것 좀 봐 줘");
});

/** A sent picture this window keeps a thumbnail of, as the composer keeps one on send; a test window makes no object addresses, so `address` stands in. */
function keepSentPicture(stage: string, name: string, address: string) {
  const made = URL.createObjectURL;
  URL.createObjectURL = () => address;
  try {
    keepSent(stage, name, new Blob([new Uint8Array([1])], { type: "image/png" }));
  } finally {
    URL.createObjectURL = made;
  }
}

const preview = () => document.body.querySelector<HTMLElement>("[data-image-preview]");
const shownPicture = () => ({
  at: preview()?.dataset.imagePreview,
  name: preview()?.querySelector("h2")?.textContent,
  src: preview()?.querySelector("img")?.getAttribute("src"),
  count: preview()?.querySelector("[data-image-preview-count]")?.textContent,
});
/** A press that starts on `down` and ends on `up`, as a pointer makes one. */
const pressOn = (down: Element, up: Element = down) => act(async () => {
  down.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
  up.dispatchEvent(new MouseEvent("click", { bubbles: true }));
});

it("opens a message's pictures large in the order it draws them, goes round them, and hands the keyboard back on close", async () => {
  const stage = "5d0c1b2a-3e4f-4a5b-8c6d-7e8f9a0b1c2d";
  keepSentPicture(`${stage}-0`, "화면 1.png", "blob:화면-1");
  const { container } = await mount();
  // A picture the composer sent, a log it sent with no picture, the words, then an image the record holds.
  const said = { sessionUpdate: "user_message_chunk", content: { type: "text", text: `"/Users/me/.hide/state/attachments/${stage}-0-화면 1.png" "/Users/me/.hide/state/attachments/${stage}-1-install.log" 이거 봐 줘` } };
  const pasted = { sessionUpdate: "user_message_chunk", content: { type: "image", mimeType: "image/png", data: "iVBORw0KGgo=" } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [said, pasted], parts: {}, sessions: {} } }) }));
  const key = (name: string) => act(async () => { preview()!.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true })); });

  expect(preview()).toBeNull();
  // The log is its name and opens nothing; the picture is a press.
  expect(container.querySelectorAll("[data-desk-attachment-open]")).toHaveLength(1);
  const tile = container.querySelector<HTMLButtonElement>('[data-desk-attachment-open="화면 1.png"]')!;
  expect(tile.getAttribute("aria-label")).toBe("View 화면 1.png larger");
  tile.focus();
  await act(async () => tile.click());
  expect(shownPicture()).toEqual({ at: "0", name: "화면 1.png", src: "blob:화면-1", count: "1 / 2" });

  // The image the record holds comes after the file the composer sent, and the arrows go round the two.
  await key("ArrowRight");
  expect(shownPicture()).toEqual({ at: "1", name: "Image", src: "data:image/png;base64,iVBORw0KGgo=", count: "2 / 2" });
  await key("ArrowRight");
  expect(shownPicture().at).toBe("0");
  await key("ArrowLeft");
  expect(shownPicture().at).toBe("1");

  await key("Escape");
  expect(preview()).toBeNull();
  // The dialog hands the keyboard back on Radix's timer after it closes.
  await vi.waitFor(() => expect(document.activeElement).toBe(tile));
});

it("closes a picture on a press beside it, never on a press on it or one that starts on it", async () => {
  const { container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "image", mimeType: "image/png", data: "iVBORw0KGgo=" } }], parts: {}, sessions: {} } }) }));
  await act(async () => container.querySelector<HTMLButtonElement>("[data-desk-thread-image-open]")!.click());
  expect(shownPicture()).toEqual({ at: "0", name: "Image", src: "data:image/png;base64,iVBORw0KGgo=", count: undefined });
  const picture = () => preview()!.querySelector("img")!;
  // Beside the picture is the box that holds it, which in a window covers the whole room, and the room itself.
  const beside = () => picture().parentElement!;
  const room = () => preview()!.querySelector("[data-image-preview-picture]")!;
  await pressOn(picture());
  expect(preview()).not.toBeNull();
  // A drag that started on the picture and was let go beside it.
  await pressOn(picture(), beside());
  expect(preview()).not.toBeNull();
  await pressOn(beside());
  expect(preview()).toBeNull();
  await act(async () => container.querySelector<HTMLButtonElement>("[data-desk-thread-image-open]")!.click());
  await pressOn(room());
  expect(preview()).toBeNull();
});

it("keeps a picture open while the row that opened it leaves the rows the conversation draws", async () => {
  layOut({ viewport: 400, row: 100 });
  const stage = "6e1d2c3b-4f5a-4b6c-9d7e-8f9a0b1c2d3e";
  keepSentPicture(`${stage}-0`, "shot.png", "blob:shot");
  const { container } = await mount({ ...job, activity: "done" });
  const later = Array.from({ length: 20 }, (_, index) => [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: `later ${index}` } }, said(`later answer ${index}`)]).flat();
  const first = { sessionUpdate: "user_message_chunk", content: { type: "text", text: `"/Users/me/.hide/state/attachments/${stage}-0-shot.png" 봐 줘` } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [first, said("봤어요"), ...later], parts: {}, sessions: {} } }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await laidOut();
  await scrollConversation(container, 0);
  await act(async () => container.querySelector<HTMLButtonElement>('[data-desk-attachment-open="shot.png"]')!.click());
  expect(shownPicture().src).toBe("blob:shot");
  // The conversation follows its foot while the picture is open, and the row that opened it is no longer drawn.
  await scrollConversation(container, "end");
  expect(container.querySelector('[data-desk-attachment-open="shot.png"]')).toBeNull();
  expect(shownPicture()).toEqual({ at: "0", name: "shot.png", src: "blob:shot", count: undefined });
});

/** Answers one `file_bytes` read with `bytes`, the whole file, as hided does. */
async function answerRead(read: Record<string, unknown>, bytes: number[]) {
  const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: read.request_id, path: read.path, offset: 0, total: bytes.length, eof: true }));
  const frame = new Uint8Array(4 + header.length + bytes.length);
  new DataView(frame.buffer).setUint32(0, header.length, false);
  frame.set(header, 4);
  frame.set(bytes, 4 + header.length);
  await act(async () => receiveBytes(frame.buffer));
}

it("draws a picture the operator sent again after a reload, read back from the session's machine by the name Hide gave it", async () => {
  const reads: Record<string, unknown>[] = [];
  configureFileBytes((event) => { reads.push(event.payload as Record<string, unknown>); });
  // A test window makes no object addresses; one stands in, and is let go of with the pictures read back.
  const made = { createObjectURL: URL.createObjectURL, revokeObjectURL: URL.revokeObjectURL };
  Object.assign(URL, { createObjectURL: () => "blob:read-back", revokeObjectURL: () => undefined });
  onTestFinished(() => {
    forgetSentPictures();
    Object.assign(URL, made);
  });
  const { container } = await mount();
  const stage = "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f";
  const folder = "/home/me/.hide/state/terminal-attachments";
  const sent = operator(`"${folder}/hide-${stage}-0.png" "${folder}/hide-${stage}-1.log" 봐 줘`);
  await act(async () => useShellStore.setState({ sessionThread: section({ machine: "mini", tail: { record: "r1", start: 0, updates: [sent, said("봤어요")], parts: {}, sessions: {} } }) }));
  // Only the picture is asked, by its name alone, from the machine the session runs on.
  expect(reads).toEqual([{ request_id: expect.any(String), path: `hide-${stage}-0.png`, sent: true, offset: 0, length: 20 * 1024 * 1024, device_id: "mini" }]);
  await answerRead(reads[0]!, [1, 2, 3]);
  const picture = () => container.querySelector(`[data-desk-attachment-open="hide-${stage}-0.png"] img`)?.getAttribute("src");
  expect(picture()).toBe("blob:read-back");
  // The same picture drawn again is not asked again, and opens large as one this window sent does.
  await act(async () => useShellStore.setState({ sessionThread: section({ machine: "mini", tail: { record: "r1", start: 0, updates: [sent, said("봤어요"), sent], parts: {}, sessions: {} } }) }));
  expect(reads).toHaveLength(1);
  await act(async () => container.querySelector<HTMLButtonElement>(`[data-desk-attachment-open="hide-${stage}-0.png"]`)!.click());
  expect(shownPicture().src).toBe("blob:read-back");
});

it("leaves a sent picture that is gone as its name and does not ask for it again", async () => {
  const reads: Record<string, unknown>[] = [];
  configureFileBytes((event) => { reads.push(event.payload as Record<string, unknown>); });
  const { container } = await mount();
  const name = "5d6e7f8a-9b0c-4d1e-8f2a-3b4c5d6e7f8a-0-old.png";
  const sent = operator(`"/Users/me/.hide/state/input-attachments/${name}" 이거`);
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [sent], parts: {}, sessions: {} } }) }));
  expect(reads).toMatchObject([{ path: name, sent: true, device_id: "mac" }]);
  await act(async () => receiveBytesRefusal(name, "not_found"));
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [sent, said("네"), sent], parts: {}, sessions: {} } }) }));
  expect(reads).toHaveLength(1);
  const tile = container.querySelector("[data-desk-sent-attachments] [data-desk-attachment]");
  expect([tile?.querySelector('[role="img"]')?.getAttribute("aria-label"), tile?.querySelector("img")]).toEqual(["old.png", null]);
});

it("draws an image the session showed as its tile's picture, made from the file's bytes as every tile makes one (feedback 2 frame M 나)", async () => {
  const reads: Record<string, unknown>[] = [];
  configureFileBytes((event) => { reads.push(event.payload as Record<string, unknown>); });
  const { container } = await mount();
  useShellStore.setState({ agents: [workingRow()] });
  const shown = { sessionUpdate: "tool_call", toolCallId: "f", kind: "execute", title: "hide file open /repo/shots/dark.png", status: "completed" };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [shown], parts: { f: { kind: "view", view: "file", target: "/repo/shots/dark.png", view_id: null } }, sessions: {} } }) }));
  const answer = async (read: Record<string, unknown>, bytes: number[], total: number) => {
    const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: read.request_id, path: "/repo/shots/dark.png", offset: 0, total, eof: true }));
    const frame = new Uint8Array(4 + header.length + bytes.length);
    new DataView(frame.buffer).setUint32(0, header.length, false);
    frame.set(header, 4);
    frame.set(bytes, 4 + header.length);
    await act(async () => receiveBytes(frame.buffer));
  };
  // Its size first, then the whole file, since it is under the image cap.
  expect(reads).toMatchObject([{ path: "/repo/shots/dark.png", length: 1 }]);
  await answer(reads[0]!, [1], 2);
  await vi.waitFor(() => expect(reads).toHaveLength(2));
  expect(reads[1]).toMatchObject({ path: "/repo/shots/dark.png", length: null });
  await answer(reads[1]!, [1, 2], 2);
  const tile = container.querySelector('[data-desk-hide-part="view"] [data-desk-output-thumb="image"]');
  await vi.waitFor(() => expect(tile?.querySelector("[data-desk-tile-picture]")?.getAttribute("src")).toBe("data:image/jpeg;drawn"));
  expect(drawPreview).toHaveBeenCalledWith("image", new Uint8Array([1, 2]), "/repo/shots/dark.png", expect.any(AbortSignal));
});

it("draws a turn the operator stopped as one end line with how long it worked, which opens nothing, and never as the operator's message", async () => {
  const { container } = await mount();
  const at = new Date(2026, 11, 6, 9, 0).getTime();
  const call = { sessionUpdate: "tool_call", toolCallId: "c1", kind: "execute", title: "Bash", rawInput: { command: "pnpm test" }, status: "completed", _meta: { hide: { at_ms: at + 500 } } };
  const cut = { sessionUpdate: "tool_call_update", toolCallId: "turn_end:u2", _meta: { hide: { at_ms: at + 1_400, turn_end: { reason: "interrupted" } } } };
  const tail = { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "다크도 찍어줘" }, _meta: { hide: { at_ms: at } } }, said("라이트는"), call, cut], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const line = container.querySelector('[data-conversation-turn-end="interrupted"]');
  expect(line?.textContent).toBe("Interrupted · worked 1s");
  // It stands in no one's message, and the only message of mine is the operator's own words.
  expect(line?.closest("[data-desk-message]")).toBeNull();
  expect(Array.from(container.querySelectorAll('[data-desk-message="me"] [data-desk-thread-words]')).map((one) => one.textContent)).toEqual(["다크도 찍어줘"]);
  // What the turn did opens from its run's own line, not a second time from the end line (review O2).
  expect(line!.querySelector("button")).toBeNull();
  expect(container.querySelectorAll("[data-conversation-run]")).toHaveLength(1);
});

it("draws a refused turn as 차례 끊김 with why, and no end for a turn the agent went on with after the error", async () => {
  const { container } = await mount();
  const at = new Date(2026, 11, 6, 9, 0).getTime();
  const mine = (text: string, ms: number) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text }, _meta: { hide: { at_ms: ms } } });
  const end = (id: string, reason: string, ms: number | null) => ({ sessionUpdate: "tool_call_update", toolCallId: `turn_end:${id}`, _meta: { hide: { ...(ms === null ? {} : { at_ms: ms }), turn_end: { reason } } } });
  const tail = {
    record: "r1",
    start: 0,
    updates: [
      mine("PR 정리해 줘", at), said("PR 목록을 읽고 있어요"), end("a", "limit", at + 4 * 60_000 + 5_000),
      // A retried error is not the turn's end: the agent wrote more after it.
      mine("다시 해 줘", at + 10 * 60_000), end("b", "error", at + 10 * 60_000 + 2_000), said("다 했어요"),
      // An end whose record says no time (agy) says no time.
      mine("또", at + 20 * 60_000), end("c", "error", null),
    ],
    parts: {},
    sessions: {},
  };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const ends = Array.from(container.querySelectorAll("[data-conversation-turn-end]"));
  expect(ends.map((one) => [one.getAttribute("data-conversation-turn-end"), one.textContent])).toEqual([
    ["limit", "Turn cut off · usage limit · worked 4m"],
    ["error", "Turn cut off · error"],
  ]);
  // A turn with no steps has nothing to unfold.
  expect(ends.every((one) => one.querySelector("button") === null)).toBe(true);
});

it("draws a session's turns as a bot thread's messages: mine as 나 at the left, the agent's under its logo and name, one turn's lines one message however long it took, and 글 복사 alone on hover", async () => {
  const copied: string[] = [];
  const { container } = await mount(job, null, { onCopy: async (text) => { copied.push(text); return true; } });
  const at = new Date(2026, 11, 3, 13, 0).getTime();
  const mine = (text: string, ms: number) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text }, _meta: { hide: { at_ms: ms } } });
  const theirs = (text: string, id: string, ms: number) => ({ ...said(text), messageId: id, _meta: { hide: { at_ms: ms } } });
  const tail = { record: "r1", start: 0, updates: [mine("다크도 찍어줘", at), theirs("라이트는 찍었어요.", "m1", at + 60_000), theirs("다크도 찍었어요.", "m2", at + 3 * 60_000), theirs("한 시간 뒤에 다시 봤어요.", "m3", at + 70 * 60_000)], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const messages = Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]"));
  // Each line's writer and whether it joins the one before: the agent's second line is two minutes on, its third an
  // hour, all one answer, so one message under one head, as a bot's reply is.
  expect(messages.map((one) => [one.dataset.deskMessage, one.dataset.deskMessageGrouped ?? null])).toEqual([["me", null], ["agent", null], ["agent", "true"], ["agent", "true"]]);
  const heads = messages.map((one) => one.querySelector("[data-desk-message-head]")?.querySelector("b")?.textContent ?? null);
  expect(heads).toEqual(["Me", "Claude Code", null, null]);
  // My words stand at the left with no bubble; the agent's face is its logo, not a bot's.
  expect(container.querySelector("[data-desk-thread-bubble]")).toBeNull();
  expect(messages[0]!.querySelector("[data-my-face]")).not.toBeNull();
  expect(messages[1]!.querySelector('[data-agent-mark="claude"]')).not.toBeNull();
  expect(messages[1]!.querySelector("[data-bot-face-agent]")).toBeNull();
  // A session's box takes no quote: its tools copy the words and nothing else.
  expect(Array.from(messages[1]!.querySelectorAll<HTMLElement>("[data-desk-post-tool]")).map((one) => one.dataset.deskPostTool)).toEqual(["copy", "more"]);
  // Icons only (operator 2026-12-04): each tool says its words in its name and tooltip, never beside its icon.
  expect(messages[1]!.querySelector("[data-desk-post-tools]")!.textContent).toBe("");
  expect(Array.from(messages[1]!.querySelectorAll<HTMLElement>("[data-desk-post-tool]")).every((one) => one.getAttribute("aria-label"))).toBe(true);
  // Review round 1 (C4): without a mouse, Tab reaches them; they are never taken out of the tree at rest.
  const tools = messages[1]!.querySelector<HTMLElement>("[data-desk-post-tools]")!;
  expect(tools.className.split(" ")).not.toContain("hidden");
  expect(Array.from(tools.querySelectorAll<HTMLElement>("[data-desk-post-tool]")).every((one) => one.tabIndex >= 0 && !one.closest("[hidden],[aria-hidden=true],[inert]"))).toBe(true);
  await act(async () => messages[1]!.querySelector<HTMLElement>('[data-desk-post-tool="copy"]')!.click());
  await act(async () => messages[0]!.querySelector<HTMLElement>('[data-desk-post-tool="copy"]')!.click());
  expect(copied).toEqual(["라이트는 찍었어요.", "다크도 찍어줘"]);
});

it.each(["session tab", "terminal conversation"])("copies the source of a question's explanation in the %s", async (place) => {
  const copied: string[] = [];
  const { container } = await mount(place === "session tab" ? { ...job, activity: "done" } : null, null, {
    paneConversation: place === "terminal conversation",
    onCopy: async (text) => { copied.push(text); return true; },
  });
  const explanation = "서명 키는 **내일** 만료돼요.";
  await shown({
    record: "r1", start: 0, updates: [
      operator("서명을 확인해 줘"),
      said(explanation),
      { sessionUpdate: "tool_call", toolCallId: "choose", title: "AskUserQuestion", kind: "other", status: "pending",
        _meta: { hide: { question: [{ text: "새 서명 키를 만들까요?", choices: ["새로 만들기", "유지"] }] } } },
    ],
    parts: {},
    sessions: {},
  });
  // The words before its question are the turn's answer, since it wrote none after (frame dqk_SRhC8M ③).
  const progress = container.querySelector("[data-conversation-text]");
  const copy = progress?.closest("[data-desk-message]")?.querySelector<HTMLElement>('[data-desk-post-tool="copy"]');
  expect(copy).toBeDefined();
  await act(async () => copy!.click());
  expect(copied).toEqual([explanation]);
});

// A picture left out for its size (hide-session's B10) is a line of the operator's with nothing to show: it takes no
// message and no room, so a page of them moves nothing (session-thread-older.spec.ts reads on past it), and the words
// after it keep their own head.
it("draws no message for an operator line whose only picture was left out, and the words after it keep their head", async () => {
  const { container } = await mount(job);
  const at = new Date(2026, 11, 3, 13, 0).getTime();
  const left = { sessionUpdate: "user_message_chunk", content: { type: "image", data: "", mimeType: "image/png", _meta: { hide: { truncated: true, bytes: 3_800_000 } } }, messageId: "u1", _meta: { hide: { at_ms: at } } };
  const words = { sessionUpdate: "user_message_chunk", content: { type: "text", text: "중간 질문" }, messageId: "u2", _meta: { hide: { at_ms: at + 1_000 } } };
  const tail = { record: "r1", start: 0, updates: [left, words], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const messages = Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]"));
  expect(messages.map((one) => [one.dataset.deskMessage, one.dataset.deskMessageGrouped ?? null])).toEqual([["me", null]]);
  expect(messages[0]!.textContent).toContain("중간 질문");
  expect(container.querySelectorAll("[data-thread-row]")).toHaveLength(2);
  expect(container.querySelector("[data-thread-row]")!.textContent, "the left-out picture's row draws nothing").toBe("");
});

const operator = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text } });
/**
 * `count` rows that only take room, for a test of where rows stand: an agent's message draws an editor of its own, several times
 * what one of the operator's costs.
 */
const plain = (count: number, words = "question") => Array.from({ length: count }, (_, index) => ({ ...operator(`${words} ${index}`), messageId: `${words}-${index}` }));
const shell = (toolCallId: string, command: string, status = "completed") => ({ sessionUpdate: "tool_call", toolCallId, kind: "execute", title: command, status, rawInput: { command } });
const edit = (toolCallId: string, path: string, oldText: string | null, newText: string, status = "completed") => ({ sessionUpdate: "tool_call", toolCallId, kind: "edit", title: `Edit ${path}`, status, content: [{ type: "diff", path, oldText, newText }] });
const heldMission = { id: "mission-3", title: "Desk 1차", status: "running", decision: null, conductor: { present: true }, nodes: [{ key: "a", depends_on: [], status: "done", attention: null }, { key: "b", depends_on: [], status: "working", attention: null }] };
const shown = async (tail: ThreadPage) => act(async () => useShellStore.setState({ rest: { missions: { items: [heldMission] } } as unknown as SnapshotRest, sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));

it("draws a turn's mission once per target with its newest state, its title once inside the chip, and every letter as its own band", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({
    record: "r1", start: 0, updates: [
      operator("미션 돌려줘"),
      shell("m1", "hide mission show --mission mission-3"),
      shell("l1", "hide request send agent-7 --body 첫 편지"),
      shell("m2", "hide mission node add --mission mission-3"),
      shell("l2", "hide request send agent-7 --body 둘째 편지"),
      shell("m3", "hide mission show --mission mission-3"),
      said("다 했어요"),
      operator("한 번 더"),
      shell("m4", "hide mission show --mission mission-3"),
      said("그대로예요"),
    ],
    parts: {
      m1: { kind: "mission", mission: "mission-3" },
      l1: { kind: "letter", to: "agent-7", body: "첫 편지", letter_kind: null, reply_to: null },
      m2: { kind: "mission", mission: "mission-3" },
      l2: { kind: "letter", to: "agent-7", body: "둘째 편지", letter_kind: null, reply_to: null },
      m3: { kind: "mission", mission: "mission-3" },
      m4: { kind: "mission", mission: "mission-3" },
    },
    sessions: {},
  });
  await unfold(container);
  const parts = (turn: number) => within(turnsIn(container)[turn]!, "[data-desk-hide-part]").map((part) => part.getAttribute("data-desk-hide-part"));
  const first = () => turnsIn(container)[0]!;
  // Three mission calls are one chip, where the turn first reached the mission; two letters to one session are two bands (mockup v3 section 5).
  expect(parts(0)).toEqual(["mission"]);
  expect(within(first(), "[data-conversation-letter]").map((band) => band.textContent)).toEqual([expect.stringContaining("첫 편지"), expect.stringContaining("둘째 편지")]);
  // The chip names the mission once, inside it.
  expect(within(first(), '[data-desk-hide-part="mission"]')[0]?.textContent?.split("Desk 1차").length).toBe(2);
  // Another turn that reaches the same mission draws it again: the rule holds within a turn.
  expect(parts(1)).toEqual(["mission"]);
});

it("folds the calls between a running turn's words into gray lines and draws the call still running as one live line, never what came out", async () => {
  const { container } = await mount();
  useShellStore.setState({ agents: [workingRow()] });
  const tail = (newest: object[]) => ({
    record: "r1", start: 0, updates: [
      operator("칩을 고쳐줘"),
      said("먼저 칩을 고칠게요."),
      shell("r0", "rg -n mission web/src"),
      { sessionUpdate: "tool_call_update", toolCallId: "r0", content: [{ type: "content", content: { type: "text", text: "web/src/threadView.ts:105: mission" } }] },
      shell("m1", "hide mission show --mission mission-3"),
      edit("e1", "web/src/desk.ts", "one\ntwo", "one\n2\nthree"),
      ...newest,
    ],
    parts: { m1: { kind: "mission", mission: "mission-3" } },
    sessions: {},
  }) as ThreadPage;
  const runs = () => Array.from(container.querySelectorAll<HTMLElement>("[data-conversation-run]"));
  const live = () => container.querySelector("[data-conversation-live]");
  await shown(tail([edit("e2", "web/src/thread-view.tsx", "a\nb", "a2\nb2", "in_progress")]));
  // What it said and the mission it reached stay in view; the mission splits its calls into two gray lines, folded.
  expect(wordsOf(turnsIn(container)[0]!)).toContain("먼저 칩을 고칠게요.");
  expect(container.querySelectorAll('[data-desk-hide-part="mission"]')).toHaveLength(1);
  expect(runs().map((run) => [run.getAttribute("data-conversation-run"), run.textContent])).toEqual([["folded", "Ran 1 command"], ["folded", "Changed 1 file+2 −1"]]);
  expect(container.querySelectorAll('[data-desk-thread-line="tool"]')).toHaveLength(0);
  expect(container.textContent).not.toContain("threadView.ts:105");
  // The edit still running is out of its gray line, and the working line's word alone says it: only a command or a read
  // stands in it.
  expect(live()).toBeNull();
  // A command that comes next takes its place, as its first line alone, and the finished edit joins the gray line.
  await shown(tail([edit("e2", "web/src/thread-view.tsx", "a\nb", "a2\nb2"), shell("r1", "pnpm --dir web test\n  --run desk", "in_progress")]));
  expect(live()?.textContent).toBe("pnpm --dir web test");
  expect(runs()[1]?.textContent).toBe("Changed 2 files+4 −3");
  await shown(tail([{ sessionUpdate: "tool_call", toolCallId: "e3", kind: "edit", title: "Edit web/src/app.ts", status: "in_progress" }]));
  expect(live()).toBeNull();
  // Opened, every finished call is one row of its run's list, what came out left for the row's own press.
  for (const run of runs()) await act(async () => run.click());
  expect(runs().map((run) => run.getAttribute("data-conversation-run"))).toEqual(["open", "open"]);
  expect(container.querySelectorAll("[data-run-row]")).toHaveLength(2);
  expect(container.textContent).not.toContain("threadView.ts:105");
  // Once the session rests, nothing is live and the call joins its gray line.
  await act(async () => useShellStore.setState({ agents: [] }));
  await shown(tail([{ sessionUpdate: "tool_call", toolCallId: "e3", kind: "edit", title: "Edit web/src/app.ts", status: "completed" }]));
  expect(live()).toBeNull();
});

// The owl's time is the turn's one start, the core's: before, a call that began a second ago in a six-minute turn
// read 1s, and the last turn's call the record still showed open read 13m right after a second message.
it("counts the owl's time from the turn's start whatever call runs", async () => {
  const { container } = await mount();
  const now = Date.now();
  const turn = (started: number) => ({ phase: "working" as const, started_at_unix_ms: started, left: NO_WORK_LEFT });
  useShellStore.setState({ agents: [{ ...workingRow(), turn: turn(now - 6 * 60_000) }] });
  const owl = () => container.querySelector("[data-working-line]")?.textContent ?? "";
  const running = { ...shell("r1", "pnpm test", "in_progress"), _meta: { hide: { at_ms: now - 1_000 } } };
  await shown({ record: "r1", start: 0, updates: [operator("테스트 돌려줘"), running], parts: {}, sessions: {} } as ThreadPage);
  expect(owl()).toMatch(/6m$/u);
  await act(async () => useShellStore.setState({ agents: [{ ...workingRow(), turn: turn(now - 1_000) }] }));
  const left = { ...shell("r1", "pnpm test", "in_progress"), _meta: { hide: { at_ms: now - 13 * 60_000 } } };
  await shown({ record: "r1", start: 0, updates: [operator("테스트 돌려줘"), left], parts: {}, sessions: {} } as ThreadPage);
  expect(owl()).toMatch(/\D[0-3]s$/u);
});

// A core that predates the turn sends a row with no turn: the working line, its time and ■ stay, read from the row's
// own working value and time, as before.
it("keeps the working line and stop for a row from a core that sends no turn", async () => {
  const { container } = await mount();
  const now = Date.now();
  const older = { pane_id: "w1:p2", agent_kind: "claude", activity: "working", state: { working: true, asking: false }, last_prompt_at_unix_ms: now - 2 * 60_000 } as AgentRow;
  useShellStore.setState({ agents: [older] });
  await shown({ record: "r1", start: 0, updates: [operator("테스트 돌려줘")], parts: {}, sessions: {} } as ThreadPage);
  expect(container.querySelector("[data-working-line-time]")?.textContent).toBe("2m");
  expect(container.querySelector("[data-desk-composer-stop]")).not.toBeNull();
});

// A gray line the operator opened, whose first calls come with the page before, stayed keyed by its old first call and
// folded on its own; now it stays open, and one press folds it.
it("keeps an opened gray line open when the page before adds calls at its start, and folds it with one press", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  const tail = { record: "r1", start: 100, updates: [shell("b", "pnpm test"), said("고쳤어요.")], parts: {}, sessions: {} } as ThreadPage;
  const older = { record: "r1", start: 0, updates: [operator("고쳐 줘"), shell("a", "rg old")], parts: {}, sessions: {} } as ThreadPage;
  await shown(tail);
  const run = () => container.querySelector<HTMLElement>("[data-conversation-run]")!;
  await act(async () => run().click());
  expect(run().getAttribute("data-conversation-run")).toBe("open");
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [older] } }));
  expect(run().getAttribute("data-conversation-run")).toBe("open");
  expect(container.querySelectorAll("[data-run-row]")).toHaveLength(2);
  await act(async () => run().click());
  expect(run().getAttribute("data-conversation-run")).toBe("folded");
});

// A background end's line opened on a press and folded again at once: the conversation forgot every open key it did
// not count among its runs and letters.
it("opens a background end's line in place and folds it with one press", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({
    record: "r1", start: 0, updates: [
      operator("빌드 돌려 줘"),
      shell("b1", "pnpm build"),
      { sessionUpdate: "tool_call", toolCallId: "bg:t1", kind: "execute", title: "Build", status: "failed", _meta: { hide: { background_end: { kind: "command", result: "failed", exit_code: 2, description: "Build", call: "b1" } } } },
      said("빌드가 실패했어요."),
    ],
    parts: {}, sessions: {},
  } as ThreadPage);
  await unfold(container);
  const line = () => container.querySelector<HTMLElement>("[data-conversation-background-line]")!;
  expect(line().getAttribute("data-conversation-background-line")).toBe("folded");
  await act(async () => line().click());
  expect(line().getAttribute("data-conversation-background-line")).toBe("open");
  expect(container.querySelector("[data-background-body]")?.textContent).toBe("pnpm buildExit code 2");
  await act(async () => line().click());
  expect(line().getAttribute("data-conversation-background-line")).toBe("folded");
});

// Where the agent compacted stands between the messages as no one's divider, ending the agent's message before it,
// and the messages before it stay (operator 2026-12-04).
it("draws where the agent compacted as a divider between its messages, the ones before it kept", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({
    record: "r1", start: 0, updates: [
      operator("로그인 고쳐 줘"),
      said("테스트가 실패해요."),
      { sessionUpdate: "tool_call_update", toolCallId: "compaction:5000", _meta: { hide: { at_ms: 5_000, compaction: true } } },
      said("고쳤어요."),
    ],
    parts: {}, sessions: {},
  } as ThreadPage);
  const lines = container.querySelectorAll<HTMLElement>("[data-conversation-compaction]");
  expect(lines).toHaveLength(1);
  expect(lines[0]!.textContent).toBe("Conversation summarized");
  expect(lines[0]!.closest("[data-desk-message]")).toBeNull();
  const words = Array.from(container.querySelectorAll<HTMLElement>("[data-conversation-text]"), (node) => node.textContent);
  expect(words).toEqual(["테스트가 실패해요.", "고쳤어요."]);
});

it("tells parts apart by what they lead to, not by how they are drawn or typed", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({
    record: "r1", start: 0, updates: [
      operator("둘 다 리뷰 맡기고 노트 열어줘"),
      shell("s1", "hide agent spawn --name review"),
      shell("s2", "hide agent spawn --name review"),
      shell("v1", "hide file open notes.md"),
      shell("v2", "hide file open ./notes.md"),
      said("맡겼어요"),
    ],
    parts: {
      s1: { kind: "spawn", name: "review", agent_id: "agent-11", intent: null },
      s2: { kind: "spawn", name: "review", agent_id: "agent-12", intent: null },
      v1: { kind: "view", view: "file", target: "notes.md", view_id: "v1" },
      v2: { kind: "view", view: "file", target: "./notes.md", view_id: "v1" },
    },
    sessions: {},
  });
  await unfold(container);
  // Two sessions that ended under one name are two sessions; one View opened under two spellings is one output.
  expect(container.querySelectorAll('[data-desk-hide-part="spawn"]')).toHaveLength(2);
  expect(container.querySelectorAll("[data-desk-output]")).toHaveLength(1);
});

// A new session, interim words and the session's end share the agent's activity rail.
it("draws progress, a new session and its end on the agent's activity rail", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  const thought = { sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "서명부터" } };
  const ended = { sessionUpdate: "user_message_chunk", content: { type: "text", text: "✓ release-check" }, _meta: { hide: { notice: { name: "release-check", stopped: false, reason: null } } } };
  await shown({
    record: "r1", start: 0, updates: [
      operator("1.3.1 서명 확인해 줘"),
      thought, shell("c1", "codesign -dv Hide.app"), shell("c2", "spctl -a Hide.app"), shell("s1", "hide agent spawn --name release-check"),
      said("세션 하나를 띄웠어요"),
      shell("c3", "ls"),
      ended,
      said("서명이 codesign 단계에서 깨져 있었어요"),
    ],
    parts: { s1: { kind: "spawn", name: "release-check", agent_id: "agent-11", intent: null } },
    sessions: {},
  });
  await unfold(container);
  const rail = (message: Element) => Array.from(message.querySelectorAll<HTMLElement>("[data-rail-mark]")).map((step) => [step.dataset.railMark, step.dataset.railLink]);
  const messages = Array.from(container.querySelectorAll<HTMLElement>("[data-desk-message]"));
  // The operator's words stand on no rail.
  expect(messages.filter((one) => one.dataset.deskMessage === "me").flatMap(rail)).toEqual([]);
  // Opened, the finished turn's steps stand on one rail (frame dqk_SRhC8M): its first run, the new session, the words
  // between calls with the run after them hung under them, and the end.
  expect(messages.filter((one) => one.dataset.deskMessage === "agent").flatMap(rail)).toEqual([["step", "down"], ["new", "up down"], ["step", "up down"], ["none", "up down"], ["done", "up"]]);
  expect(container.querySelector("[data-rail-progress]")?.textContent).toBe("세션 하나를 띄웠어요");
  // Each step's line has no kind icon of its own; the rail's mark leads it.
  expect(container.querySelector("[data-desk-message] [data-tool-mark]")).toBeNull();
  // The end is a check in the agent's message, naming the session that ended.
  const end = container.querySelector<HTMLElement>('[data-desk-message="agent"] [data-conversation-end]')!;
  expect(end.dataset.railMark).toBe("done");
  expect(end.querySelector("[data-end-session]")?.textContent).toBe("release-check");
  expect(container.querySelector('[data-desk-message="session"]')).toBeNull();
  // A new session Hide cannot place has nowhere to go: no press and no ›, though its name stands (review round 1).
  const spawn = container.querySelector<HTMLElement>('[data-desk-hide-part="spawn"]')!;
  expect(spawn.querySelector("button")).toBeNull();
  expect(spawn.querySelector("svg.lucide-chevron-right")).toBeNull();
  expect(spawn.textContent).toContain("release-check");
});

it("goes to a new session from anywhere on its line once Hide places it, its project read from its card", async () => {
  const onSession = vi.fn();
  const { container } = await mount({ ...job, activity: "done" }, null, { onSession });
  await shown({
    record: "r1", start: 0, updates: [operator("세션 하나 띄워 줘"), shell("s1", "hide agent spawn --name release-check")],
    parts: { s1: { kind: "spawn", name: "release-check", agent_id: "agent-11", intent: null } },
    sessions: { "agent-11": { pane_id: "w1:p11", machine: "mac" } },
  });
  await unfold(container);
  const spawn = container.querySelector<HTMLElement>('[data-desk-hide-part="spawn"]')!;
  expect(spawn.textContent).toMatch(/^New session/);
  expect(spawn.querySelector("svg.lucide-chevron-right")).not.toBeNull();
  const line = spawn.querySelector<HTMLButtonElement>('button[aria-label="Open release-check"][tabindex="-1"]')!;
  await act(async () => line.click());
  expect(onSession).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ pane_id: "w1:p11" }));
});

it("leaves a new-session line still when a different listed session has its name", async () => {
  const onSession = vi.fn();
  const { container } = await mount({ ...job, activity: "done" }, null, { onSession });
  await shown({
    record: "r1", start: 0, updates: [operator("세션 하나 띄워 줘"), shell("s1", "hide agent spawn --name release-check")],
    parts: { s1: { kind: "spawn", name: "release-check", agent_id: "agent-11", intent: null } },
    sessions: { "agent-11": { pane_id: "", machine: "mac", name: "release-check" } },
  });
  await unfold(container);
  await act(async () => useShellStore.setState({ agents: [{ ...claudeRow, pane_id: "w1:p12", identity_label: "release-check" }] }));
  const line = container.querySelector<HTMLElement>('[data-desk-hide-part="spawn"]')!;
  expect(line.textContent).toContain("release-check");
  expect(line.querySelector("button, [tabindex], svg.lucide-chevron-right")).toBeNull();
  await act(async () => line.click());
  expect(onSession).not.toHaveBeenCalled();
});

it("reaches an ended session from its end's node, and draws the sessions and projects words and letters name as chips", async () => {
  const onSession = vi.fn();
  const { container } = await mount({ ...job, activity: "done" }, null, { onSession });
  const fromChild = (text: string) => ({ sessionUpdate: "user_message_chunk", content: { type: "text", text }, _meta: { hide: { origin: "letter", from: "release-check", kind: "report" } } });
  const ended = { sessionUpdate: "user_message_chunk", content: { type: "text", text: "✓ release-check" }, _meta: { hide: { notice: { name: "release-check", stopped: false, reason: null } } } };
  await shown({
    record: "r1", start: 0, updates: [
      operator("`@session(w1:p7 release-check)`와 @project(/repo repo) 확인해 줘"),
      shell("c1", "ls"),
      said("`@session(w1:p7 release-check)`에 맡겼어요"),
      fromChild("@session(w1:p9 리뷰어)에게도 알렸어요"),
      ended,
    ],
    parts: {},
    sessions: {},
  });
  // Each row stands in its writer's message, one element per row.
  const rows = (writer: string) => Array.from(container.querySelectorAll<HTMLElement>(`[data-desk-message="${writer}"]`));
  const one = (writer: string, selector: string) => rows(writer).map((row) => row.querySelector<HTMLElement>(selector)).find(Boolean) ?? null;
  // The operator's words draw the session and the project they spell as chips with no mentions list, the quoted one too.
  expect(one("me", "[data-desk-thread-words] [data-desk-session-chip]")?.textContent).toBe("release-check");
  expect(one("me", '[data-desk-thread-words] [data-mention-chip="project"]')?.textContent).toContain("repo");
  expect(one("me", "[data-desk-thread-words]")?.textContent).not.toMatch(/@session\(|@project\(|`/);
  // The agent's words and the child's letter draw the sessions they spell as chips, the quoted one too.
  expect(one("agent", "[data-conversation-text] [data-desk-session-chip]")?.textContent).toBe("release-check");
  expect(one("agent", "[data-conversation-text]")?.textContent).not.toContain("@session(");
  expect(Array.from(container.querySelectorAll('[data-desk-message="agent"] [data-conversation-letter] [data-desk-session-chip]'), (chip) => chip.textContent)).toEqual(["release-check", "리뷰어"]);
  // The end stands in the agent's message naming the child; its name is the chip that goes to the session.
  const named = one("agent", "[data-conversation-end] [data-end-session] button")!;
  expect(named.textContent).toBe("release-check");
  await act(async () => named.click());
  expect(onSession).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ name: "release-check" }));
});

it("names a command still running by its input's command and a read by its file, and no other call", async () => {
  const { container } = await mount();
  useShellStore.setState({ agents: [workingRow()] });
  const running = (call: object) => shown({ record: "r1", start: 0, updates: [operator("찾아줘"), shell("r", "rg old-step"), { status: "in_progress", ...call }], parts: {}, sessions: {} } as ThreadPage);
  const live = () => container.querySelector("[data-conversation-live]")?.textContent;
  // A command, as every agent's reader keeps it, under `command` (`with_command` in hide-session).
  await running({ sessionUpdate: "tool_call", toolCallId: "m", kind: "execute", title: "Terminal", rawInput: { command: "pnpm test" } });
  expect(live()).toBe("pnpm test");
  // A call whose input keeps no command shows none: its title may be a tool's own word (`Terminal`), never a command
  // (operator 2026-12-18); the working line says a command runs.
  await running({ sessionUpdate: "tool_call", toolCallId: "m", kind: "execute", title: "Terminal" });
  expect(live()).toBeUndefined();
  // A search shows nothing beside the word, which says it.
  await running({ sessionUpdate: "tool_call", toolCallId: "g", kind: "search", title: "grep", rawInput: { pattern: "needle", path: "src" } });
  expect(live()).toBeUndefined();
  // A read shows its file alone, whether its place names it or its title does too (Claude Code's "Read app.ts"):
  // the kind's mark says it was read (mockup v3 section 4).
  await running({ sessionUpdate: "tool_call", toolCallId: "rd", kind: "read", title: "read", locations: [{ path: "src/app.ts" }] });
  expect(live()).toBe("src/app.ts");
  await running({ sessionUpdate: "tool_call", toolCallId: "rc", kind: "read", title: "Read app.ts", rawInput: { file_path: "/w/src/app.ts" } });
  expect(live()).toBe("/w/src/app.ts");
});

// claude-agent-acp reports a command first with its input empty, titled `Terminal`, and the command a moment later:
// the line under the owl waits for the command rather than showing the stand-in (operator decision 2026-12-05).
it("draws no live line for a call whose input has not come, and the command once it does", async () => {
  const { container } = await mount();
  useShellStore.setState({ agents: [workingRow()] });
  const started = { sessionUpdate: "tool_call", toolCallId: "t", kind: "execute", title: "Terminal", status: "pending", rawInput: {} };
  const page = (...calls: object[]) => shown({ record: "r1", start: 0, updates: [operator("빌드해줘"), ...calls], parts: {}, sessions: {} } as ThreadPage);
  const live = () => container.querySelector("[data-conversation-live]");
  await page(started);
  expect(container.querySelector("[data-working-line]")).not.toBeNull();
  // A small ring turns in the owl's place, as everywhere a conversation works (frame fXcC-a1HGH ①).
  expect(container.querySelector("[data-working-line] [data-working-owl]")).toBeNull();
  expect(live()).toBeNull();
  expect(container.textContent).not.toContain("Terminal");
  await page(started, { sessionUpdate: "tool_call_update", toolCallId: "t", title: "pnpm --dir web build", status: "in_progress", rawInput: { command: "pnpm --dir web build" } });
  expect(live()?.textContent).toBe("pnpm --dir web build");
  // It stands in the working line itself, so its coming and going adds and takes away no line.
  expect(live()?.closest("[data-working-line]")).not.toBeNull();
});

it("folds a finished turn's calls under one gray line of counts by kind, with no live line", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({ record: "r1", start: 0, updates: [operator("고쳐줘"), shell("r0", "rg -n mission"), edit("e1", "web/src/desk.ts", "a", "b"), said("고쳤어요")], parts: {}, sessions: {} });
  expect(container.querySelector("[data-conversation-run]")?.textContent).toBe("Ran 1 command · Changed 1 file+1 −1");
  expect(container.querySelector("[data-conversation-live]")).toBeNull();
  expect(container.querySelectorAll('[data-desk-thread-line="tool"]')).toHaveLength(0);
});

/** Waits until the lazily loaded Markdown language parsed the messages, so a code block carries its copy button. */
const codeCopyDrawn = (container: HTMLElement) => act(() => vi.waitFor(() => expect(container.querySelector("[data-code-block-action]")).not.toBeNull()));

it("draws the agent's words as Markdown, copies a code block's code, and offers no copy under a message for now (operator decision 2026-11-27)", async () => {
  const copied: [string, string][] = [];
  const { container } = await mount(job, null, { onCopy: async (text, what) => { copied.push([text, what]); return true; } });
  const words = "**라이트**는 끝났어요.\n\n```\nopen https://play.google.com/console\n```";
  const tail = { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "다크도 찍어줘" } }, said(words)], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await codeCopyDrawn(container);
  const message = container.querySelector('[data-desk-thread-line="agent"]')!;
  expect(message.querySelector('[data-markdown-text="true"]')).not.toBeNull();
  // Neither the answer nor the operator's bubble carries a copy row.
  expect(container.querySelectorAll('[data-copy-words="message"]')).toHaveLength(0);
  await act(async () => message.querySelector<HTMLElement>('[data-code-block-action] [data-copy-words="code block"]')!.click());
  expect(copied).toEqual([["open https://play.google.com/console", "code block"]]);
  // A copy that took says so on the button that made it.
  expect(message.querySelector('[data-copy-words="code block"]')?.getAttribute("data-copied")).toBe("true");
});

it("keeps every message's view while the operator types and while the last message streams, so a selection in one stays", async () => {
  // Mounted as Desk mounts it: no mentions passed.
  const { container, type } = await mount();
  const answer = (id: string, text: string) => ({ sessionUpdate: "agent_message_chunk", messageId: id, content: { type: "text", text } });
  const turns = (last: string) => ({ record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "첫 질문" } }, answer("a", "첫 **답**"), { sessionUpdate: "user_message_chunk", content: { type: "text", text: "둘째 질문" } }, answer("b", last)], parts: {}, sessions: {} });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: turns("쓰는 중") }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const views = () => Array.from(container.querySelectorAll('[data-desk-thread-line="agent"] .cm-editor'));
  const [first, second] = views();
  expect([first, second].every(Boolean)).toBe(true);
  await type("다");
  expect(views()).toEqual([first, second]);
  // A streamed chunk redraws only the message it grows.
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: turns("쓰는 중, 더 썼어요") }) }));
  expect(views()[0]).toBe(first);
  expect(container.textContent).toContain("쓰는 중, 더 썼어요");
});

const answer = (text: string, at: number) => ({ sessionUpdate: "agent_message_chunk", messageId: text, content: { type: "text", text }, _meta: { hide: { at_ms: at } } });
const asked = (...updates: ThreadPage["updates"]) => ({ record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "스크린샷 찍어 줘" } }, ...updates], parts: {}, sessions: {} });

it("draws only the rows near the viewport, one long turn's messages each a row of its own, and draws a row again on return", async () => {
  layOut({ viewport: 400, row: 100 });
  const { container, type } = await mount();
  useShellStore.setState({ agents: [workingRow()] });
  // One running turn whose work holds forty messages: it must not stay drawn whole.
  const updates = Array.from({ length: 40 }, (_, index) => [
    answer(`Past **answer ${index}**`, index + 1),
    { sessionUpdate: "tool_call", toolCallId: `call-${index}`, kind: "execute", title: "echo work", status: "completed" },
  ]).flat();
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(...updates, answer("Newest **answer**", 100)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  // The rows it drew are measured taller than their estimates, and the conversation follows its foot as they grow.
  await laidOut();
  await laidOut();
  expect(container.querySelector("[data-desk-thread-lines]")?.getAttribute("data-desk-thread-lines")).toBe("82");
  // It opens at its foot: the newest answer is drawn, the first is not, and no more rows than the viewport and a few past it.
  const bounded = () => expect(drawnRows(container).length).toBeLessThanOrEqual(4 + 2 * 6 + 2);
  bounded();
  expect(drawnWords(container).some((words) => words.includes("Newest answer"))).toBe(true);
  expect(drawnWords(container).some((words) => words.includes("answer 0"))).toBe(false);
  await type("keep my draft");
  await scrollConversation(container, 0);
  bounded();
  expect(drawnWords(container).some((words) => words.includes("answer 0"))).toBe(true);
  expect(drawnWords(container).some((words) => words.includes("Newest answer"))).toBe(false);
  expect(container.querySelector("textarea")!.value).toBe("keep my draft");
  // Back at the foot, the newest answer is drawn again as Markdown.
  await scrollConversation(container, "end");
  const newest = drawnRows(container).find((row) => row.textContent?.includes("Newest answer"));
  expect(newest?.querySelector(".cm-editor")).not.toBeNull();
  expect(container.querySelector("textarea")!.value).toBe("keep my draft");
});

it("keeps a turn's unfolded work while its rows leave the viewport and come back", async () => {
  layOut({ viewport: 400, row: 100 });
  const { container } = await mount({ ...job, activity: "done" });
  const later = plain(40, "later");
  await shown({ record: "r1", start: 0, updates: [operator("고쳐줘"), shell("r0", "rg -n first-turn"), said("고쳤어요"), ...later], parts: {}, sessions: {} });
  await scrollConversation(container, 0);
  await act(async () => container.querySelector<HTMLElement>("[data-conversation-run]")!.click());
  expect(container.querySelector("[data-conversation-run]")?.getAttribute("data-conversation-run")).toBe("open");
  expect(drawnWords(container).some((words) => words.includes("rg -n first-turn"))).toBe(true);
  await scrollConversation(container, "end");
  expect(drawnWords(container).some((words) => words.includes("first-turn") || words.includes("고쳐줘"))).toBe(false);
  await scrollConversation(container, 0);
  expect(container.querySelector("[data-conversation-run]")?.getAttribute("data-conversation-run")).toBe("open");
  expect(drawnWords(container).some((words) => words.includes("rg -n first-turn"))).toBe(true);
});

it("forgets the fold of a turn whose page was let go, so the same turn read again starts folded", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  const older = { record: "r1", start: 0, updates: [operator("고쳐줘"), shell("r0", "rg -n first-turn"), said("고쳤어요")], parts: {}, sessions: {} };
  const tail = { record: "r1", start: 500, updates: [operator("다음"), said("했어요")], parts: {}, sessions: {} };
  const read = (pages: ThreadPage[]) => act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages } }));
  await read([older]);
  await act(async () => container.querySelector<HTMLElement>("[data-conversation-run]")!.click());
  expect(container.querySelector("[data-conversation-run]")?.getAttribute("data-conversation-run")).toBe("open");
  // The core let the older page go, then read it again.
  await read([]);
  await read([older]);
  expect(container.querySelector("[data-conversation-run]")?.getAttribute("data-conversation-run")).toBe("folded");
});

it("starts a record replaced at the same path with fresh rows, none of the old record's folds on them", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  const page = (record: string, task: string, command: string) => ({ record, start: 0, updates: [operator(task), shell("c1", command), said(`${task} 했어요`)], parts: {}, sessions: {} });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: page("r1", "고쳐줘", "rg -n old-record") }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await act(async () => container.querySelector<HTMLElement>("[data-conversation-run]")!.click());
  expect(drawnWords(container).some((words) => words.includes("rg -n old-record"))).toBe(true);
  // The agent's record was replaced: the core reads the new file from its start, in the same thread, with no empty frame between.
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: page("r2", "다른 일", "rg -n new-record") }) }));
  expect(container.querySelector("[data-conversation-run]")?.getAttribute("data-conversation-run")).toBe("folded");
  expect(drawnWords(container).some((words) => words.includes("rg -n new-record"))).toBe(false);
});

it("reads a page in above without moving the row the operator reads", async () => {
  layOut({ viewport: 200, row: 40 });
  const { container } = await mount({ ...job, activity: "done" });
  const pageOf = (from: number) => ({ record: "r1", start: from * 100, updates: plain(40, `page ${from}:`), parts: {}, sessions: {} });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: pageOf(20), has_older: true }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await scrollConversation(container, 600);
  const box = container.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
  // The row at the viewport's top edge, and how far below the edge it stands.
  const reading = () => {
    const row = drawnRows(container).find((one) => Number.parseFloat(one.style.top) + 40 > box.scrollTop)!;
    return { key: row.dataset.threadRow, words: row.textContent, offset: Number.parseFloat(row.style.top) - box.scrollTop };
  };
  const before = reading();
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [pageOf(0)] } }));
  expect(container.querySelector("[data-desk-thread-lines]")?.getAttribute("data-desk-thread-lines")).toBe("80");
  expect(reading()).toEqual(before);
});

// Reading older past the pages kept lets the live page and the newest kept page go below while a page joins above.
it("keeps the row the operator reads in place when a page joins above and the newest pages go below", async () => {
  layOut({ viewport: 200, row: 40 });
  const { container } = await mount({ ...job, activity: "done" });
  const pageOf = (from: number) => ({ record: "r1", start: from * 100, updates: plain(40, `page ${from}:`), parts: {}, sessions: {} });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: pageOf(60), has_older: true }), sessionThreadHistory: { generation: 4, pages: [pageOf(20), pageOf(40)] } }));
  await scrollConversation(container, 600);
  const box = container.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
  const reading = () => {
    const row = drawnRows(container).find((one) => Number.parseFloat(one.style.top) + 40 > box.scrollTop)!;
    return { key: row.dataset.threadRow, words: row.textContent, offset: Number.parseFloat(row.style.top) - box.scrollTop };
  };
  const before = reading();
  expect(before.words).toContain("page 20:");
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: null, has_older: true, detached: true }), sessionThreadHistory: { generation: 4, pages: [pageOf(0), pageOf(20)] } }));
  expect(container.querySelector("[data-desk-thread-lines]")?.getAttribute("data-desk-thread-lines")).toBe("80");
  expect(reading()).toEqual(before);
});

// The row the operator reads is a gray line whose run the page before extends at its start, so its key moves to that
// call's; before, the reading place held on the old key was dropped and the conversation ran to its end.
it("keeps a gray line being read in place when the page read in above extends its run", async () => {
  layOut({ viewport: 200, row: 40 });
  const { container } = await mount({ ...job, activity: "done" });
  const later = plain(40);
  const tail = { record: "r1", start: 100, updates: [shell("b", "pnpm test"), said("고쳤어요."), ...later], parts: {}, sessions: {} } as ThreadPage;
  const older = { record: "r1", start: 0, updates: [...plain(20, "old"), operator("고쳐 줘"), shell("a", "rg old")], parts: {}, sessions: {} } as ThreadPage;
  await act(async () => useShellStore.setState({ sessionThread: section({ tail, has_older: true }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const box = container.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
  await scrollConversation(container, 20);
  const reading = () => {
    const row = drawnRows(container).find((one) => Number.parseFloat(one.style.top) + 40 > box.scrollTop)!;
    return { words: row.textContent, offset: Number.parseFloat(row.style.top) - box.scrollTop };
  };
  const before = reading();
  expect(before.words).toContain("1");
  await act(async () => useShellStore.setState({ sessionThreadHistory: { generation: 4, pages: [older] } }));
  const after = reading();
  // The same gray line, now counting the call the page before added, stands where it stood.
  expect(after.offset).toBe(before.offset);
  expect(after.words).toContain("2");
  expect(box.scrollTop + box.clientHeight).toBeLessThan(box.scrollHeight);
});

it("keeps the row being read in place when a row above it grows, while the reader scrolls up", async () => {
  const heights = new Map<string, number>();
  layOut({ viewport: 200, row: (row) => heights.get(row.dataset.threadRow!) ?? 40 });
  const { container } = await mount({ ...job, activity: "done" });
  await shown({ record: "r1", start: 0, updates: plain(60), parts: {}, sessions: {} });
  await laidOut();
  const box = container.querySelector<HTMLElement>("[data-desk-thread-conversation]")!;
  const heightOf = (row: HTMLElement) => heights.get(row.dataset.threadRow!) ?? 40;
  // The row at the viewport's top edge, and how far below the edge it stands.
  const reading = () => {
    const row = drawnRows(container).find((one) => Number.parseFloat(one.style.top) + heightOf(one) > box.scrollTop)!;
    return { key: row.dataset.threadRow, offset: Number.parseFloat(row.style.top) - box.scrollTop };
  };
  await scrollConversation(container, 1400);
  await laidOut();
  await scrollConversation(container, 1200);
  await laidOut();
  // Every row drawn is measured. The reader scrolls up a little, and a row above what they read grows, as a picture
  // that arrives late makes it; nothing else changes height.
  await scrollConversation(container, box.scrollTop - 20);
  const before = reading();
  const above = drawnRows(container).find((one) => Number.parseFloat(one.style.top) + heightOf(one) < box.scrollTop)!;
  heights.set(above.dataset.threadRow!, 140);
  await laidOut();
  expect(reading()).toEqual(before);
});

it("draws the message a question goes to wherever it stands, keeps it drawn while lit, and lets it go after", async () => {
  layOut({ viewport: 400, row: 100 });
  const scrolled: string[] = [];
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const { container } = await mount({ ...job, activity: "done" }, null, { asks: [{ id: "far-0", text: "어느 화면을 찍을지", at_unix_ms: 1_500, quote: "어느 화면을 찍을까요?" }] });
  const later = Array.from({ length: 30 }, (_, index) => [operator(`later ${index}`), answer(`later answer ${index}`, 2_000 + index)]).flat();
  await shown({ record: "r1", start: 0, updates: [operator("찍어줘"), answer("어느 화면을 찍을까요? 라이트와 다크가 있어요.", 1_000), ...later], parts: {}, sessions: {} });
  const asking = () => drawnWords(container).some((words) => words.includes("어느 화면을 찍을까요?"));
  expect(asking()).toBe(false);
  vi.useFakeTimers();
  try {
    await act(async () => container.querySelector<HTMLElement>('[data-desk-thread-ask="far-0"]')!.click());
    expect(asking()).toBe(true);
    expect(scrolled.some((text) => text.includes("어느 화면을 찍을까요?"))).toBe(true);
    await act(async () => vi.advanceTimersByTime(2_000));
    // Lit no more and still away from the viewport, the message is let go.
    expect(asking()).toBe(false);
  } finally {
    vi.useRealTimers();
  }
});

it("keeps every row between a selection's ends drawn while it stands, so a copy holds all of it", async () => {
  layOut({ viewport: 400, row: 100 });
  const { container } = await mount({ ...job, activity: "done" });
  await shown({ record: "r1", start: 0, updates: plain(30), parts: {}, sessions: {} });
  await scrollConversation(container, 0);
  const start = drawnRows(container).find((row) => row.textContent?.includes("question 1"))!;
  const select = (to: Node | null) => act(async () => {
    const selection = document.getSelection()!;
    if (to) selection.setBaseAndExtent(start, 0, to, 0);
    else selection.removeAllRanges();
    document.dispatchEvent(new Event("selectionchange"));
  });
  await select(start.nextElementSibling);
  // The drag goes on to the foot: the browser scrolls, and the rows between both ends stay drawn.
  await scrollConversation(container, "end");
  const last = drawnRows(container).at(-1)!;
  await select(last);
  const words = drawnWords(container);
  for (let index = 1; index < 30; index += 1) expect(words.some((one) => one.includes(`question ${index}`)), `question ${index}`).toBe(true);
  expect(document.getSelection()!.toString()).toContain("question 1");
  await select(null);
  expect(drawnRows(container).length).toBeLessThanOrEqual(4 + 2 * 6);
});

it("leaves a press on a message's words to the browser, so a drag can select across messages, and a code block's 복사 still takes its press", async () => {
  const { container } = await mount({ ...job, activity: "done" });
  await shown({ record: "r1", start: 0, updates: [operator("보여줘"), said("첫 답이에요"), operator("코드도"), said("이 코드예요\n\n```\nconst a = 1;\n```")], parts: {}, sessions: {} });
  await codeCopyDrawn(container);
  const reached: EventTarget[] = [];
  const seen = (event: Event) => reached.push(event.target!);
  document.addEventListener("mousedown", seen);
  // A message that takes a press finds its place by the words' boxes, which a test window does not lay out.
  const laidOut = { getClientRects: () => [] as unknown as DOMRectList, getBoundingClientRect: () => new DOMRect() };
  for (const [name, value] of Object.entries(laidOut)) Object.defineProperty(Range.prototype, name, { configurable: true, writable: true, value });
  try {
    const press = (target: Element, modifier = false) => {
      const event = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, metaKey: modifier, ctrlKey: modifier });
      target.dispatchEvent(event);
      return event;
    };
    // The words: no message takes the press, so the browser's own selection starts and can run on into the next message.
    const words = container.querySelector('[data-desk-thread-line="agent"] .cm-line')!;
    const event = press(words);
    expect(event.defaultPrevented).toBe(false);
    expect(reached).not.toContain(words);
    // A ⌘- or Ctrl-press is still the message's, which opens a link under it.
    press(words, true);
    expect(reached).toContain(words);
    // A code block's 복사 is pressed as before, and its head is no part of a copied selection.
    const copy = container.querySelector('[data-code-block-action] [data-copy-words="code block"]')!;
    press(copy);
    expect(reached).toContain(copy);
    expect(container.querySelector("[data-code-block-head]")?.className).toContain("select-none");
  } finally {
    document.removeEventListener("mousedown", seen);
    for (const name of Object.keys(laidOut)) delete (Range.prototype as unknown as Record<string, unknown>)[name];
  }
});

it("shows a question in Hide AI's one sentence above the box, the agent's own on a rest, and lights only the agent's sentence in its message for 2 s (Doop N3 가)", async () => {
  const scrolled: string[] = [];
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "다크 화면을 넣을지", at_unix_ms: 1_500, quote: "다크 화면도 넣을까요?" }] });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer("라이트를 찍었어요. 다크 화면도 넣을까요? 넣으면 두 배예요.", 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const line = container.querySelector("[data-desk-thread-asks]")!;
  const row = line.querySelector('[data-desk-thread-ask-row="missed-1-0"]')!;
  // One row above the box: 확인할 것, the sentence the row and 내 차례 say, when it was asked and ×; no message unfolds under it.
  expect(row.querySelector("[data-desk-thread-ask-lead]")?.textContent).toBe("To check");
  const words = row.querySelector('[data-desk-thread-ask-words="missed-1-0"]')!;
  expect([words.textContent, words.getAttribute("title")]).toEqual(["다크 화면을 넣을지", "다크 화면도 넣을까요?"]);
  expect(row.querySelector("[data-desk-thread-ask-ago]")?.textContent).toMatch(/\S ago$/);
  expect(row.querySelector('[data-desk-thread-ask-dismiss="missed-1-0"]')).not.toBeNull();
  expect(line.querySelector("[data-desk-thread-ask-body]")).toBeNull();
  expect(line.compareDocumentPosition(container.querySelector("textarea")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  // The question colour is only on 확인할 것: the box is the neutral ground inside a hairline.
  expect(row.querySelector("[data-desk-thread-ask-lead]")?.className).toContain("text-open-ask");
  expect([/warning|open-ask/.test(line.className), line.className.includes("border-hairline"), line.className.includes("bg-code-block")]).toEqual([false, true, true]);

  vi.useFakeTimers();
  try {
    await act(async () => row.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
    const lit = () => Array.from(container.querySelectorAll("[data-desk-thread-message] [data-markdown-lit]")).map((one) => one.textContent);
    expect(lit()).toEqual(["다크 화면도 넣을까요?"]);
    // The lit sentence is what is brought to the middle of the conversation.
    expect(scrolled.at(-1)).toBe("다크 화면도 넣을까요?");
    expect(row.getAttribute("data-lit")).toBe("true");
    await act(async () => vi.advanceTimersByTime(1_999));
    expect(lit()).toHaveLength(1);
    await act(async () => vi.advanceTimersByTime(1));
    expect(lit()).toEqual([]);
    expect(row.getAttribute("data-lit")).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});

it("goes to the later message that asked a question again, not to the older turn's progress line", async () => {
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = () => undefined;
  const quote = "이제 스테이징 배포를 시작해도 될까요?";
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "스테이징에 배포할지", at_unix_ms: 1_200, quote, quoted_at_unix_ms: 5_000 }] });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer("스테이징에 먼저 올릴까요?", 1_000), answer("도구 실행 결과를 확인해 볼게요.", 1_200), answer(`리뷰를 반영했어요. ${quote}`, 5_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await act(async () => container.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
  const lit = Array.from(container.querySelectorAll("[data-desk-thread-message] [data-markdown-lit]")).map((one) => one.textContent);
  expect(lit).toEqual([quote]);
});

it("shows the agent's sentence on a rest without Markdown marks and still lights the same sentence in its message", async () => {
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = () => undefined;
  const quote = "**시간 선택지:** `1일`로 할지 [문서](https://example.com/doc)를 볼지 정해 주세요.";
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "시간을 정할지", at_unix_ms: 1_500, quote }] });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer(`먼저 라이트를 찍었어요.\n\n- ${quote}\n\n다크는 그다음에 찍을게요.`, 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const row = container.querySelector('[data-desk-thread-ask-row="missed-1-0"]')!;
  const words = row.querySelector('[data-desk-thread-ask-words="missed-1-0"]')!;
  expect([words.textContent, words.getAttribute("title")]).toEqual(["시간을 정할지", "시간 선택지: 1일로 할지 문서를 볼지 정해 주세요."]);
  await act(async () => row.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
  // Pressing lights only the sentence of the message, in its words as written, not the line's and not the text around it.
  const lit = Array.from(container.querySelectorAll("[data-desk-thread-message] [data-markdown-lit]")).map((one) => one.textContent).join("");
  expect(lit).toContain("시간 선택지");
  expect(lit).toContain("문서");
  expect(lit).not.toContain("먼저 라이트를 찍었어요");
  expect(lit).not.toContain("다크는 그다음에");
});

it("stands the questions as a tray behind the input box's top: directly over it, tucked under it", async () => {
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "다크 화면을 넣을지", at_unix_ms: 1_500, quote: "다크 화면도 넣을까요?" }] });
  const tray = container.querySelector<HTMLElement>("[data-desk-thread-asks]")!;
  const box = container.querySelector<HTMLElement>("[data-desk-composer]")!;
  // The tray's wrapper and the box's wrapper are siblings in one column, the tray first, its bottom pulled under the box.
  expect(tray.parentElement!.nextElementSibling).toBe(box.parentElement);
  expect(tray.parentElement!.className).toContain("-mb-md");
  expect(box.parentElement!.className).toContain("relative");
  expect([tray.className.includes("rounded-t-lg"), tray.className.includes("rounded-b"), tray.className.includes("border-b-0")]).toEqual([true, false, true]);
});

it("goes to the answer of a question kept without its sentence, in Hide AI's words, lighting the message once and no sentence, again on each press", async () => {
  const scrolled: string[] = [];
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "다크 화면을 넣을지", at_unix_ms: 1_500 }] });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer("라이트를 찍었어요. 다크도 넣을까요?", 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const row = container.querySelector('[data-desk-thread-ask-row="missed-1-0"]')!;
  expect(row.querySelector("[data-desk-thread-ask-words]")?.textContent).toBe("다크 화면을 넣을지");
  expect(row.querySelector("[data-desk-thread-ask-words]")?.getAttribute("title")).toBeNull();
  await act(async () => row.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
  expect(scrolled.at(-1)).toContain("라이트를 찍었어요.");
  expect(container.querySelector("[data-markdown-lit]")).toBeNull();
  // The whole message lights with the found fill, which a press while it is lit starts over.
  const wash = container.querySelector('[data-desk-thread-message] [data-found-wash]');
  expect(wash?.className).toContain("animate-quote-found");
  await act(async () => row.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
  const again = container.querySelector('[data-desk-thread-message] [data-found-wash]');
  expect(again).not.toBeNull();
  expect(again).not.toBe(wash);
});

// `대화에서 보기` on the pane's sheet (docs/ui-behavior/pane-asks.md) asks before the conversation has read its record.
it("goes to a question sought from the pane's sheet once its record is read, and only once", async () => {
  const scrolled: string[] = [];
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "다크 화면을 넣을지", at_unix_ms: 1_500 }] });
  await act(async () => useUiStore.setState({ askSought: { paneId: job.pane_id!, id: "missed-1-0" } }));
  expect(container.querySelector("[data-found-wash]")).toBeNull();
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer("라이트를 찍었어요. 다크도 넣을까요?", 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(scrolled.at(-1)).toContain("라이트를 찍었어요.");
  expect(container.querySelector("[data-desk-thread-message] [data-found-wash]")).not.toBeNull();
  expect(useUiStore.getState().askSought).toBeNull();
});

it("reads the pages before for a question asked further up, and says so when the conversation no longer holds it", async () => {
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = () => undefined;
  const { actions, container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "배포할지", at_unix_ms: 500, quote: "지금 배포할까요?" }] });
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, tail: asked(answer("새로 시작했어요.", 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await act(async () => container.querySelector<HTMLElement>('[data-desk-thread-ask="missed-1-0"]')!.click());
  expect(actions.readOlderThread).toHaveBeenCalledWith(4);
  expect(container.querySelector("[data-desk-thread-ask-gone]")).toBeNull();
  // Every page read and still not there: one quiet line says so, and the question stays.
  await act(async () => useShellStore.setState({ sessionThread: section({ has_older: false, tail: asked(answer("새로 시작했어요.", 1_000)) }) }));
  expect(container.querySelector('[data-desk-thread-ask-gone="missed-1-0"]')?.textContent).toBe("Not in the conversation");
  expect(container.querySelector('[data-desk-thread-ask-row="missed-1-0"]')).not.toBeNull();
  // A gone row has nothing to press, and reads no more pages.
  expect(container.querySelector('[data-desk-thread-ask="missed-1-0"]')).toBeNull();
  expect(actions.readOlderThread).toHaveBeenCalledTimes(1);
});

it("draws a question whose message is gone dim, whole and inert, with a hollow dot, and back as N3 가 once its message is found (Doop N3b 가)", async () => {
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  Element.prototype.scrollIntoView = () => undefined;
  const long = `${"이 화면을 어떻게 나눌지 정해야 해요. ".repeat(12)}어느 쪽으로 할까요?`;
  const asks: AskLine[] = [
    { id: "missed-1-0", text: "화면을 나눌지", at_unix_ms: 500, quote: long },
    { id: "missed-2-0", text: "다크도 찍을지", at_unix_ms: 1_500, quote: "다크도 찍을까요?" },
  ];
  const { container } = await mount(job, null, { asks });
  const thread = (...lines: ThreadPage["updates"]) => useShellStore.setState({ sessionThread: section({ has_older: false, tail: asked(...lines, answer("라이트를 찍었어요. 다크도 찍을까요?", 1_000)) }), sessionThreadHistory: { generation: 4, pages: [] } });
  // No answer written by the time the first was found: the record holds no message of it.
  await act(async () => thread());
  // Folded, the line takes the first question's look: dim.
  const folded = container.querySelector<HTMLElement>("[data-desk-thread-asks-head]")!;
  expect(folded.querySelector("[data-desk-thread-ask-lead]")?.className).toContain("text-open-ask");
  expect(folded.textContent).toContain("화면을 나눌지");
  expect(folded.querySelector("[data-tray-head-words] > span")?.className).toContain("text-muted-foreground");
  await act(async () => folded.click());
  const look = (id: string) => {
    const row = container.querySelector(`[data-desk-thread-ask-row="${id}"]`)!;
    const words = row.querySelector<HTMLElement>("[data-desk-thread-ask-words]")!;
    return {
      dot: row.querySelector("[data-desk-thread-ask-dot]")?.getAttribute("data-desk-thread-ask-dot"),
      dim: words.className.includes("text-muted-foreground"),
      clamped: words.className.includes("line-clamp-2"),
      said: words.textContent,
      tail: row.querySelector("[data-desk-thread-ask-gone]")?.textContent ?? null,
      pressable: row.querySelector("[data-desk-thread-ask]") !== null,
      dismissable: row.querySelector("[data-desk-thread-ask-dismiss]") !== null,
    };
  };
  expect(look("missed-1-0")).toEqual({ dot: "ring", dim: true, clamped: false, said: "화면을 나눌지", tail: "Not in the conversation", pressable: false, dismissable: true });
  expect(look("missed-2-0")).toEqual({ dot: "true", dim: false, clamped: true, said: "다크도 찍을지", tail: null, pressable: true, dismissable: true });
  // Read again with the message in it: the row is N3 가 at once.
  await act(async () => thread(answer(long, 400)));
  expect(look("missed-1-0")).toEqual({ dot: "true", dim: false, clamped: true, said: "화면을 나눌지", tail: null, pressable: true, dismissable: true });
});

it("folds several questions to one head row, 확인할 것 N and the first, that stays the same row unfolded, oldest first under it, a press on it folding them again, and keeps 무시하기 struck through with 되돌리기 (Doop N3 가, 볼 것 더 잘 보이게 ⑤)", async () => {
  const set: [string, string][] = [];
  const asks: AskLine[] = [
    { id: "missed-2-0", text: "본인 확인을 직접 해 줄 수 있는지", at_unix_ms: 2_500, quote: "본인 확인을 직접 해 줄 수 있어?" },
    { id: "missed-1-0", text: "다크도 찍을지", at_unix_ms: 1_500, quote: "다크도 찍을까요?" },
  ];
  const { container } = await mount(job, null, { asks, onAsk: (id, status) => set.push([id, status]) });
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: asked(answer("라이트를 찍었어요. 다크도 찍을까요?", 1_000), answer("본인 확인을 직접 해 줄 수 있어?", 2_000)) }), sessionThreadHistory: { generation: 4, pages: [] } }));
  const line = () => container.querySelector("[data-desk-thread-asks]")!;
  const rows = () => Array.from(line().querySelectorAll("[data-desk-thread-ask-row]")).map((row) => row.getAttribute("data-desk-thread-ask-row"));
  const row = () => line().querySelector<HTMLElement>("[data-desk-thread-asks-head]")!;
  expect(row().textContent).toBe("To check 2·다크도 찍을지");
  expect(row().getAttribute("aria-expanded")).toBe("false");
  const folded = row().className;
  expect(rows()).toEqual([]);

  await act(async () => row().click());
  expect(line().getAttribute("data-desk-thread-asks-open")).toBe("true");
  // The head row is the folded one, its words, size and press unchanged, only its chevron turned; the rows follow,
  // oldest first, each with its dot, its time and ×.
  expect(row().textContent).toBe("To check 2·다크도 찍을지");
  expect(row().className).toBe(folded);
  expect(row().getAttribute("aria-expanded")).toBe("true");
  expect(line().querySelectorAll("button[aria-expanded]"), "the head row is the one thing that folds").toHaveLength(1);
  const head = () => line().querySelector("[data-desk-thread-ask-lead]")?.textContent;
  expect(head()).toBe("To check 2");
  expect(rows()).toEqual(["missed-1-0", "missed-2-0"]);
  expect(line().querySelectorAll("[data-desk-thread-ask-dot]")).toHaveLength(2);
  expect(line().querySelectorAll("[data-desk-thread-ask-ago]")).toHaveLength(2);

  // × is 무시하기: the core is told, and the row stays struck through with 되돌리기 until it is brought back.
  await act(async () => line().querySelector<HTMLElement>('[data-desk-thread-ask-dismiss="missed-2-0"]')!.click());
  expect(set).toEqual([["missed-2-0", "dismissed"]]);
  const away = line().querySelector('[data-desk-thread-ask-row="missed-2-0"]')!;
  expect(away.getAttribute("data-dismissed")).toBe("true");
  expect(head()).toBe("To check 1");
  await act(async () => away.querySelector<HTMLElement>('[data-desk-thread-ask-undo="missed-2-0"]')!.click());
  expect(set).toEqual([["missed-2-0", "dismissed"], ["missed-2-0", "open"]]);
  expect(head()).toBe("To check 2");
  await act(async () => row().click());
  expect(line().getAttribute("data-desk-thread-asks-open")).toBe("false");
  expect(rows()).toEqual([]);
});

it("folds the unfolded question list on Esc before Esc reaches what is under it", async () => {
  const asks: AskLine[] = [
    { id: "missed-1-0", text: "다크도 찍을지", at_unix_ms: 1_500 },
    { id: "missed-2-0", text: "본인 확인을 직접 해 줄 수 있는지", at_unix_ms: 2_500 },
  ];
  const under = vi.fn();
  const pop = useUiStore.getState().pushEscape(under);
  try {
    const { container } = await mount(job, null, { asks });
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
    const line = () => container.querySelector("[data-desk-thread-asks]")!;
    await act(async () => line().querySelector<HTMLElement>("[data-desk-thread-asks-head]")!.click());
    expect(line().getAttribute("data-desk-thread-asks-open")).toBe("true");
    // Esc runs the innermost layer, as keyboard.ts does.
    await act(async () => useUiStore.getState().escapeLayers.at(-1)!());
    expect(line().getAttribute("data-desk-thread-asks-open")).toBe("false");
    expect(under).not.toHaveBeenCalled();
    // Folded, the next Esc is the layer's under it again.
    expect(useUiStore.getState().escapeLayers.at(-1)).toBe(under);
  } finally {
    pop();
  }
});

it("draws a code block under a head row with its language and 복사, the code below it, a block in a quote too (Doop N 1 나)", async () => {
  const copied: string[] = [];
  const { container } = await mount(job, null, { onCopy: async (text) => { copied.push(text); return true; } });
  const words = "한 줄:\n\n```\nopen https://play.google.com/console\n```\n\n여러 줄:\n\n```bash\npnpm --dir web install\npnpm --dir web build\n```\n\n> 인용 안:\n> ```sh\n> echo hi\n> ```";
  const tail = { record: "r1", start: 0, updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "알려 줘" } }, said(words)], parts: {}, sessions: {} };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] } }));
  await act(() => vi.waitFor(() => expect(container.querySelectorAll("[data-code-block-head]")).toHaveLength(3)));
  const [one, several] = Array.from(container.querySelectorAll<HTMLElement>("[data-code-block]"));
  // The head names the fence's language, or says it is code when it names none.
  expect([one, several].map((block) => block!.querySelector("[data-code-block-language]")?.textContent)).toEqual(["Code", "bash"]);
  // The code is the block's own text, without its fences, and 복사 stands in the head, never in the code.
  expect(one!.querySelector("pre")?.textContent).toBe("open https://play.google.com/console");
  expect(several!.querySelector("pre")?.textContent).toBe("pnpm --dir web install\npnpm --dir web build");
  for (const block of [one!, several!]) {
    const button = block.querySelector('[data-code-block-head] [data-copy-words="code block"]');
    expect(button?.textContent).toBe("Copy");
    expect(block.querySelector("pre")?.contains(button!)).toBe(false);
  }
  await act(async () => several!.querySelector<HTMLElement>('[data-copy-words="code block"]')!.click());
  // A block opened in a quote keeps its lines in the text and still has its head and 복사, which copies the code without the quote's marks.
  const quoted = container.querySelector<HTMLElement>(".cm-md-code-head-row [data-code-block-head]")!;
  expect(quoted.querySelector("[data-code-block-language]")?.textContent).toBe("sh");
  await act(async () => quoted.querySelector<HTMLElement>('[data-copy-words="code block"]')!.click());
  expect(copied).toEqual(["pnpm --dir web install\npnpm --dir web build", "echo hi"]);
  // 복사 says it copied, in its own words.
  expect(several!.querySelector('[data-copy-words="code block"]')?.textContent).toBe("Copied");
});

// mission-106: the session's box has Desk's `/` and `@` menus and its model and effort under it, its agent fixed.
const claudeRow = { pane_id: "w1:p2", agent_kind: "claude", activity: "stopped", state: { working: false, asking: false } } as AgentRow;
const projectRest = { navigator: { workspaces: [{ id: "w", device_id: "mac", label: "herdr-ide", path: "/repo", checkouts: [{ id: "c", path: "/repo", tabs: [{ panes: [{ id: "w1:p2" }] }] }] }] } } as unknown as SnapshotRest;
const deskSessions: DeskMentions = {
  sessions: [
    { id: "w1:p9", name: "grab-market 기준선", agent_kind: "claude", mark: "going", detail: null, parent: null, project: "shop", branch: null, last_prompt_at_unix_ms: null },
    { id: "w1:p2", name: "갤러리 캡처 비교", agent_kind: "claude", mark: "going", detail: null, parent: null, project: "herdr-ide", branch: null, last_prompt_at_unix_ms: null },
  ],
  projects: [{ id: "/shop", name: "shop", sessions: ["w1:p9"] }], threads: [],
};
const key = (box: HTMLTextAreaElement, name: string) => act(async () => { box.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true })); });

it("opens the session's agent's own commands on `/`, in Desk's panel, and writes the one picked into the box", async () => {
  const { actions, box, type } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow], deskCommands: { lists: { claude: [{ name: "/compact", description: "Free up context" }, { name: "/review", description: "Review the diff" }], codex: [{ name: "/codex-only", description: "" }] }, unread: {} } }));
  await type("/r");
  await type("/re");
  // One check that the list is current per opening of the menu, none per key.
  expect(actions.deskCommandsCheck.mock.calls).toEqual([["claude"]]);
  const rows = Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-command]")).map((row) => row.dataset.deskCommand);
  expect(rows).toEqual(["/review"]);
  await key(box(), "Enter");
  expect(box().value).toBe("/review ");
  // A pick is no send: the words go when the operator sends them, as the agent's own command.
  expect(events).toEqual([]);
});

it("says why the session's agent has no list yet, the same as Desk's box, and sends `/` words as typed", async () => {
  const { box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow], deskCommands: { lists: {}, unread: { claude: "reading" } } }));
  await type("/compact");
  expect(document.body.querySelector('[data-desk-command-menu="waiting"]')).not.toBeNull();
  await act(async () => useShellStore.setState({ deskCommands: { lists: {}, unread: { claude: "sign_in" } } }));
  expect(document.body.querySelector('[data-desk-command-unread="sign_in"]')).not.toBeNull();
  await enter();
  expect(events[0]).toMatchObject({ kind: "thread_input", payload: { text: "/compact" } });
  // Sent, the words leave the box at once.
  expect(box().value).toBe("");
});

it("lists the project's files above Desk's sessions on `@`, without the session itself, and writes each as its agent reads it", async () => {
  const { actions, box, type } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow], rest: projectRest, deskMentions: deskSessions }));
  vi.useFakeTimers();
  await type("고쳐줘 @gr");
  await act(async () => { vi.advanceTimersByTime(200); });
  vi.useRealTimers();
  expect(actions.requestFileIndex).toHaveBeenCalledWith("/repo", "gr", "mac");
  await act(async () => useShellStore.setState({ fileIndex: { device_id: "mac", root_path: "/repo", query: "gr", files: [{ path: "/repo/docs/grab market.md", relative_path: "docs/grab market.md" }, { path: "/repo/scripts/grader.ts", relative_path: "scripts/grader.ts" }], truncated: false, indexing: false, unavailable: null } }));
  const groups = Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-mention-group]")).map((group) => group.dataset.deskMentionGroup);
  expect(groups).toEqual(["files", "sessions"]);
  expect(Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-mention-session]")).map((row) => row.dataset.deskMentionSession)).toEqual(["w1:p9"]);
  // No project group: a session's `@` names files and sessions.
  expect(document.body.querySelector('[data-desk-mention-group="projects"]')).toBeNull();
  await key(box(), "Enter");
  expect(box().value).toBe('고쳐줘 @"docs/grab market.md" ');
  await type(`${box().value}@grab`);
  await key(box(), "Enter");
  expect(box().value).toBe('고쳐줘 @"docs/grab market.md" @grab-market 기준선 (pane w1:p9) ');
});

it("shows the session's model and effort with its agent fixed, and a change types the agent's own line through the core", async () => {
  const { actions, container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ choice: { model: { value: "opus", from: "picked" } } }), agents: [claudeRow] }));
  const bar = container.querySelector<HTMLElement>('[data-session-agent-bar="claude"]')!;
  expect(bar.querySelector('[data-session-bar="agent"]')?.textContent).toContain("Claude");
  expect(bar.querySelector('[data-session-bar="agent"]')?.tagName).toBe("SPAN");
  expect(bar.querySelector('[data-session-bar="model"]')?.textContent).toContain("opus");
  expect(bar.querySelector('[data-session-bar="effort"]')?.textContent).toBe("Effort");
  const effort = bar.querySelector<HTMLButtonElement>('[data-session-bar="effort"]')!;
  await act(async () => {
    effort.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  });
  const high = document.body.querySelector<HTMLElement>('[data-bar-choice="high"]')!;
  await act(async () => high.click());
  expect(actions.switchThread).toHaveBeenCalledWith(4, "w1:p2", { effort: "high" });
});

// the bar names the model and effort a reply ran with, and the menu marks
// the row of its list that model is, even where the list names it by an alias.
it("names what the default ran and marks that model's row in the menu", async () => {
  // The agents' lists are kept for the page's life; this one is not the next test's.
  onTestFinished(forgetCatalogs);
  const { container } = await mount();
  const rest = { status: { background_ai: { providers: [{ id: "claude", agent: "claude-code", device_id: null, state: "ready", models: ["opus", "sonnet"], model_labels: { opus: "Opus 5.5", sonnet: "Sonnet 5.5" }, model_runs: { opus: "claude-opus-5-5" } }] } } } as unknown as SnapshotRest;
  await act(async () => useShellStore.setState({
    rest,
    sessionThread: section({ choice: { model: { value: "claude-opus-5-5", from: "replied" }, effort: { value: "xhigh", from: "replied" } } }),
    agents: [claudeRow],
  }));
  const bar = container.querySelector<HTMLElement>('[data-session-agent-bar="claude"]')!;
  expect(bar.querySelector('[data-session-bar="model"]')?.textContent).toBe("Opus 5.5");
  expect(bar.querySelector('[data-session-bar="effort"]')?.textContent).toBe("xhigh");
  const model = bar.querySelector<HTMLButtonElement>('[data-session-bar="model"]')!;
  await act(async () => {
    model.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  });
  const opus = document.body.querySelector<HTMLElement>('[data-bar-choice="opus"]')!;
  expect(opus.getAttribute("aria-checked")).toBe("true");
  expect(opus.querySelector("[data-default-mark]")?.getAttribute("aria-label")).toBe("Default");
  expect(document.body.querySelector('[data-bar-choice="sonnet"] [data-default-mark]')).toBeNull();
  expect(document.body.querySelector('[data-bar-choice="claude-opus-5-5"]')).toBeNull();
});

it("says the reason a change typed nothing and keeps the session's choice", async () => {
  const { actions, container } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section({ choice: { model: { value: "opus", from: "picked" } } }), agents: [claudeRow] }));
  for (const [reason, words] of [
    ["agent_asking", "The agent is asking something: answer it first"],
    ["agent_busy", "The agent is working: change it once the turn ends"],
    ["draft", "The terminal's input holds words not sent yet: send or clear them first"],
  ]) {
    actions.switchThread.mockReturnValueOnce(`switch-${reason}`);
    const effort = container.querySelector<HTMLButtonElement>('[data-session-bar="effort"]')!;
    await act(async () => {
      effort.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    });
    await act(async () => document.body.querySelector<HTMLElement>('[data-bar-choice="high"]')!.click());
    await act(async () => completeInput(section({ choice: { model: { value: "opus", from: "picked" } }, input: { request_id: `switch-${reason}`, state: "refused", reason } })));
    expect(container.querySelector('[data-desk-composer-notice="true"]')?.textContent).toBe(words);
    expect(container.querySelector('[data-session-bar="model"]')?.textContent).toContain("opus");
  }
  // Each refusal leaves the bar free for the next pick.
  expect(actions.switchThread).toHaveBeenCalledTimes(3);
});

it("holds the bar while the agent's question card is on screen: a change's Enter would answer it", async () => {
  const { actions, container } = await mount(job);
  await act(async () => useShellStore.setState({ sessionThread: section({ choice: { model: { value: "opus", from: "picked" } } }), agents: [{ ...claudeRow, device_id: "local", state: { working: false, asking: true } } as AgentRow] }));
  const effort = container.querySelector<HTMLButtonElement>('[data-session-bar="effort"]')!;
  expect(effort.disabled).toBe(true);
  await act(async () => {
    effort.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  });
  expect(document.body.querySelector('[data-bar-choice="high"]')).toBeNull();
  expect(actions.switchThread).not.toHaveBeenCalled();
});

// Operator report 2026-12-01: an Antigravity session's model menu opened empty while Hide had not read agy's list.
it("says why the model menu has no list instead of opening it empty, and lists agy's models by agy's names once read", async () => {
  forgetCatalogs();
  const { container } = await mount();
  const agyRow = { pane_id: "w1:p2", agent_kind: "agy", activity: "stopped", state: { working: false, asking: false } } as AgentRow;
  const agy = (row: Record<string, unknown>) => ({ status: { background_ai: { providers: [{ id: "antigravity", agent: "antigravity", device_id: null, state: "needs_login", models: [], model_labels: {}, ...row }] } } }) as unknown as SnapshotRest;
  const openModel = async () => {
    const model = container.querySelector<HTMLButtonElement>('[data-session-bar="model"]')!;
    await act(async () => model.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
  };
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [agyRow], rest: agy({ models_unavailable_reason: "antigravity_not_authenticated" }) }));
  await openModel();
  const signedOut = document.body.querySelector<HTMLElement>('[data-session-bar-list="signed_out"]')!;
  expect(signedOut.textContent).toContain("Could not read the model list");
  expect(signedOut.textContent).toContain("Sign in to Antigravity");
  expect(signedOut.querySelector('[data-sign-in-command="antigravity"]')?.textContent).toContain("agy");
  await openModel();
  await act(async () => useShellStore.setState({ rest: agy({ state: "ready", models: ["gemini-4-neon-high", "gemini-pro-orchestrator"], model_labels: { "gemini-4-neon-high": "Gemini 4 Neon (High)" } }) }));
  await openModel();
  expect(document.body.querySelector("[data-session-bar-list]")).toBeNull();
  expect(Array.from(document.body.querySelectorAll<HTMLElement>("[data-bar-choice]")).map((one) => one.textContent)).toEqual(["Gemini 4 Neon (High)", "gemini-pro-orchestrator"]);
});

it("keeps a slot Hide cannot change in a running session read-only, and says so", async () => {
  const { container } = await mount();
  // omp changes its model only in its own picker, and its effort by a line.
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [{ pane_id: "w1:p2", agent_kind: "omp", state: { working: false, asking: false } } as AgentRow] }));
  const model = container.querySelector<HTMLElement>('[data-session-bar="model"]')!;
  expect(model.dataset.sessionBarFixed).toBe("true");
  expect(model.getAttribute("aria-label")).toContain("cannot change the model here yet");
  expect(container.querySelector('[data-session-bar="effort"]')?.getAttribute("data-session-bar-fixed")).toBeNull();
});

// Operator request 2026-11-27 (mission-109): a session's input keeps what was written in it per pane, as Desk's own
// box keeps its draft, while another session is open beside Desk, and forgets it once the pane took it.
it("keeps a session's words while another session opens beside Desk and gives them back on its return, and forgets them once sent", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await first.type("다크도 부탁해\n라이트도");
  await act(async () => first.root.unmount());
  const other = await mount({ ...job, pane_id: "w1:p3" }, null, { pane: "w1:p3" });
  expect(other.box().value).toBe("");
  await other.type("다른 세션");
  await act(async () => other.root.unmount());
  const back = await mount();
  expect(back.box().value).toBe("다크도 부탁해\n라이트도");
  await back.enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => completeInput(section({ input: { request_id: request, state: "sent" } })));
  expect(back.box().value).toBe("");
  await act(async () => back.root.unmount());
  expect((await mount()).box().value).toBe("");
  expect((await mount({ ...job, pane_id: "w1:p3" }, null, { pane: "w1:p3" })).box().value).toBe("다른 세션");
});

// Operator request 2026-11-27 (mission-109) and its walk on main: `답하기` gives the keyboard to the box of the session it
// was pressed for, once, whether that session was open at the press or opens because of it.
it("takes the keyboard for a 답하기 pressed while it is open, and spends the press", async () => {
  const opened = await mount();
  expect(document.activeElement).not.toBe(opened.box());
  await opened.redraw(true);
  expect(document.activeElement).toBe(opened.box());
  expect(opened.answered).toHaveBeenCalledTimes(1);
});

it("takes the keyboard for the 답하기 that opened it, before its card arrives", async () => {
  // The session opens because of the press, its card still on its way: its pane's box stands and takes the press once.
  const opened = await mount(null, null, { answer: true });
  expect(document.activeElement).toBe(opened.box());
  expect(opened.answered).toHaveBeenCalledTimes(1);
  await opened.redraw(false, job);
  expect(opened.answered).toHaveBeenCalledTimes(1);
});

it("takes no keyboard when it opens with no press naming it", async () => {
  const opened = await mount();
  expect(document.activeElement).not.toBe(opened.box());
  expect(opened.answered).not.toHaveBeenCalled();
});

// CR-06: the wire answers each input even when another window's snapshot wins the same burst.
it("ignores display outcomes and settles each direct outcome even when React batches another result", async () => {
  const { box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section() }));
  await type("keep these words");
  await enter();
  const request = events[0]!.payload.request_id as string;
  await act(async () => useShellStore.setState({ sessionThread: section({ input: { request_id: request, state: "sent" } }) }));
  await enter();
  expect(events).toHaveLength(1);
  await act(async () => {
    receiveThreadInputResult({ request_id: request, state: "refused", reason: "in_flight" });
    receiveThreadInputResult({ request_id: "another-window", state: "sent" });
  });
  expect(box().value).toBe("keep these words");
  await enter();
  expect(events).toHaveLength(2);
});

it("keeps new words while reconnecting, before a snapshot, or when the live socket declines them", async () => {
  const panel = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow] }));
  await panel.type("not sent yet");
  for (const connection of ["reconnecting", "connecting"] as const) {
    await act(async () => useShellStore.setState({ connection }));
    await panel.enter();
    expect(panel.box().value).toBe("not sent yet");
    expect(useUiStore.getState().sessionDrafts.find((draft) => draft.pane === "w1:p2")?.sending).toBeUndefined();
  }
  expect(events).toEqual([]);
  await act(async () => useShellStore.setState({ connection: "live" }));
  configureAttachments({ dispatch: () => false, sendBinary: () => undefined });
  await panel.enter();
  expect(panel.box().value).toBe("not sent yet");
  expect(useUiStore.getState().sessionDrafts.find((draft) => draft.pane === "w1:p2")?.sending).toBeUndefined();
  configureAttachments({ dispatch: (event) => events.push({ kind: event.kind, payload: event.payload }), sendBinary: () => undefined });
  await panel.enter();
  expect(events).toHaveLength(1);
});

it("keeps an unanswered send uncertain across reconnect and remount until its terminal is visited", async () => {
  const first = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow] }));
  await first.type("check the terminal first");
  await first.enter();
  await act(async () => useShellStore.setState({ connection: "reconnecting" }));
  await act(async () => first.root.unmount());
  await act(async () => useShellStore.setState({ connection: "live" }));
  const back = await mount();
  expect(back.box().value).toBe("check the terminal first");
  await back.enter();
  expect(events).toHaveLength(1);
  const terminal = Array.from(back.container.querySelectorAll("button")).find((button) => button.textContent === "Go to terminal")!;
  expect(terminal).toBeDefined();
  await act(async () => terminal.click());
  await back.enter();
  expect(events).toHaveLength(2);
});

// PRD desk-queue: words sent while the agent works wait over the box, one going at each rest; ■ stops the turn and the line.
const NO_WORK_LEFT = { background: 0, children: 0, subagents: 0 };
const workingRow = (asking = false) => ({ pane_id: "w1:p2", agent_kind: "claude", activity: asking ? "stopped" : "working", turn: { phase: asking ? "asking" : "working", left: NO_WORK_LEFT }, state: { working: !asking, asking } }) as AgentRow;
const line = (id: number, text: string, extra: Partial<NonNullable<SessionThreadSection["queue"]>["lines"][number]> = {}) => ({ id, text, files: [], sending: false, ...extra });

it("clears the box once the core queues the words, and draws the pane's waiting line over it with each line's ✕ (B1, B2, B7)", async () => {
  const { actions, container, box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ agents: [workingRow()], sessionThread: section() }));
  await type("테스트도 같이 돌려 줘");
  await enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  const queue = { state: "waiting" as const, lines: [line(1, "테스트도 같이 돌려 줘", { files: ["shot.png"] }), line(2, "끝나면 PR 열어 줘", { sending: true })], max: 8, full: false };
  await act(async () => completeInput(section({ input: { request_id: request, state: "queued" }, queue })));
  expect(box().value).toBe("");
  expect(useUiStore.getState().sessionDrafts.find((draft) => draft.pane === "w1:p2")?.sending ?? false).toBe(false);
  expect(container.querySelector("[data-queue-group='waiting']")?.textContent).toContain("Waiting · 2");
  expect(container.querySelector("[data-queue-line='1'] [data-queue-line-files]")?.textContent).toBe("shot.png");
  // A line on its way has no ✕; a waiting one has, and it is the core's one event.
  expect(container.querySelector("[data-queue-remove='2']")).toBeNull();
  await act(async () => container.querySelector<HTMLElement>("[data-queue-remove='1']")!.click());
  expect(actions.inputQueue).toHaveBeenCalledWith("w1:p2", "remove", 1);
  // Folded, the head alone stands.
  await act(async () => container.querySelector<HTMLElement>("[data-queue-fold]")!.click());
  expect(container.querySelector("[data-queue-lines]")).toBeNull();
});

it("puts ■ in send's place while the agent works, keeps ↵ adding to the line, and says why a stop typed nothing (B10, B12)", async () => {
  const { actions, container, type, enter } = await mount();
  await act(async () => useShellStore.setState({ agents: [workingRow()], sessionThread: section() }));
  expect(container.querySelector("[data-desk-composer-send]")).toBeNull();
  await type("하나 더");
  await enter();
  expect(events.filter((event) => event.kind === "thread_input")).toHaveLength(1);
  const sent = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => completeInput(section({ input: { request_id: sent, state: "queued" } })));
  await act(async () => container.querySelector<HTMLElement>("[data-desk-composer-stop]")!.click());
  expect(actions.interruptThread).toHaveBeenCalledWith(4, "w1:p2");
  await act(async () => completeInput(section({ input: { request_id: "stop-1", state: "refused", reason: "agent_asking" } })));
  expect(container.querySelector("[data-desk-composer-notice]")?.textContent).toBe("The agent is asking something: answer it first");
  // An agent asking is answered with the box: send stands again.
  await act(async () => useShellStore.setState({ agents: [workingRow(true)] }));
  expect(container.querySelector("[data-desk-composer-stop]")).toBeNull();
  expect(container.querySelector("[data-desk-composer-send]")).not.toBeNull();
});

// Mission-115 (stop-sync): a turn that ended leaving a background shell rested the agent while its row waited on the
// shell, and the conversation drew `답하는 중 · 14분` with ■, which the core refused as nothing to stop. The working line,
// ■ and Esc follow the agent's own activity; a row that waits (a background task, its children, a reply) draws none.
it("draws no working line and no ■ while the agent rests and its row waits on a background task", async () => {
  const { container } = await mount();
  const waiting = { ...workingRow(), activity: "stopped", turn: { phase: "waiting", waits_on: "background", left: { ...NO_WORK_LEFT, background: 1 } }, wait: "background", status_code: "waiting", state: { working: true, asking: false } } as unknown as AgentRow;
  await act(async () => useShellStore.setState({ agents: [waiting], sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(container.querySelector("[data-working-line]")).toBeNull();
  expect(container.querySelector("[data-desk-composer-stop]")).toBeNull();
  expect(container.querySelector("[data-desk-composer-send]")).not.toBeNull();
});

// Mission-115 (stop-sync), operator decision 2026-12-04: Escape is ■'s press while the agent works and nothing at rest or
// while it asks. Beside Desk it reaches ■ from anywhere on the screen, through the shell's one Escape owner; over a pane,
// whose screen holds other agents' terminals, only from the box.
it.each(["desk", "workspace"] as const)("stops the turn with Escape as ■ does while the agent works, and does nothing at rest or while it asks (%s)", async (screen) => {
  await act(async () => useUiStore.setState({ screen: { kind: screen }, escapeLayers: [], escapeStops: [] }));
  const { actions, box } = await mount();
  const remove = installKeyboard(createActions(() => true));
  // The box's focus is drawn before the press, as a person's is.
  const esc = async (from: HTMLElement) => {
    await act(async () => from.focus());
    await act(async () => { from.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
  };
  try {
    await act(async () => useShellStore.setState({ agents: [claudeRow], sessionThread: section() }));
    await esc(box());
    await act(async () => useShellStore.setState({ agents: [workingRow(true)] }));
    await esc(box());
    expect(actions.interruptThread).not.toHaveBeenCalled();
    await act(async () => useShellStore.setState({ agents: [workingRow()] }));
    await act(async () => box().blur());
    await esc(document.body);
    expect(actions.interruptThread).toHaveBeenCalledTimes(screen === "desk" ? 1 : 0);
    if (screen === "workspace") {
      await esc(box());
      expect(actions.interruptThread).toHaveBeenCalledWith(4, "w1:p2");
    }
  } finally {
    remove();
  }
});

// CR-08/F9: a lost stop answer must recover like another accepted command,
// with no automatic replay and without losing the words already in the box.
it.each(["", "keep these unsent words"])("recovers a lost stop completion after reconnect with draft %j", async (draft) => {
  const { actions, container, box, type, enter } = await mount();
  await act(async () => useShellStore.setState({ agents: [workingRow()], sessionThread: section() }));
  await type(draft);
  await act(async () => container.querySelector<HTMLElement>("[data-desk-composer-stop]")!.click());
  await act(async () => useShellStore.setState({ connection: "reconnecting" }));
  await act(async () => useShellStore.setState({ connection: "live", agents: [claudeRow], sessionThread: section({ input: { request_id: "stop-1", state: "sent" } }) }));
  expect(box().value).toBe(draft);
  await enter();
  expect(events).toHaveLength(0);
  expect(actions.interruptThread).toHaveBeenCalledTimes(1);
  const terminal = Array.from(container.querySelectorAll("button")).find((button) => button.textContent === "Go to terminal");
  expect(terminal).toBeDefined();
  await act(async () => terminal!.click());
  await type("send after checking the terminal");
  await enter();
  expect(events).toHaveLength(1);
  expect(events[0]).toMatchObject({ kind: "thread_input", payload: { text: "send after checking the terminal" } });
});

it("says under the first waiting line that it goes when the stopped mission goes on", async () => {
  const { container } = await mount();
  const waiting = { state: "waiting" as const, lines: [line(1, "문서도 고쳐 줘"), line(2, "끝나면 PR 열어 줘")], max: 8, full: false, halted: true };
  await act(async () => useShellStore.setState({ agents: [claudeRow], sessionThread: section({ queue: waiting }) }));
  expect([...container.querySelectorAll("[data-queue-line]")].map((row) => row.querySelector("[data-queue-line-halted]")?.textContent)).toEqual(["Goes when the mission goes on", undefined]);
  await act(async () => useShellStore.setState({ sessionThread: section({ queue: { ...waiting, halted: undefined } }) }));
  expect(container.querySelector("[data-queue-line-halted]")).toBeNull();
});

it("offers 모두 지우기, 이어 보내기 and each line's 보내기 once paused, 보내기 waiting while the agent works, and 되돌리기 after a clear (B14-B17, B23)", async () => {
  const { actions, container } = await mount();
  const paused = { state: "paused" as const, lines: [line(1, "테스트도 같이 돌려 줘", { failure: "uncertain" as const }), line(2, "끝나면 PR 열어 줘")], max: 8, full: false };
  await act(async () => useShellStore.setState({ agents: [workingRow()], sessionThread: section({ queue: paused }) }));
  expect(container.querySelector("[data-queue-group='paused']")?.textContent).toContain("Paused · 2");
  expect(container.querySelector("[data-queue-line-failure='uncertain']")?.textContent).toBe("Hide could not tell whether it was sent");
  expect(container.querySelector<HTMLButtonElement>("[data-queue-send='1']")!.disabled).toBe(true);
  await act(async () => useShellStore.setState({ agents: [claudeRow] }));
  expect(container.querySelector<HTMLButtonElement>("[data-queue-send='1']")!.disabled).toBe(false);
  await act(async () => container.querySelector<HTMLElement>("[data-queue-send='2']")!.click());
  await act(async () => container.querySelector<HTMLElement>("[data-queue-resume]")!.click());
  await act(async () => container.querySelector<HTMLElement>("[data-queue-clear]")!.click());
  expect(actions.inputQueue.mock.calls).toEqual([["w1:p2", "send", 2], ["w1:p2", "resume", undefined], ["w1:p2", "clear", undefined]]);
  await act(async () => useShellStore.setState({ sessionThread: section({ queue: { state: "waiting", lines: [], max: 8, full: false, cleared: { count: 2, until_unix_ms: Date.now() + 10_000 } } }) }));
  expect(container.querySelector("[data-queue-cleared]")?.textContent).toContain("Cleared 2");
  await act(async () => container.querySelector<HTMLElement>("[data-queue-restore]")!.click());
  expect(actions.inputQueue).toHaveBeenLastCalledWith("w1:p2", "restore", undefined);
  // Its ten seconds over, 되돌리기 goes.
  await act(async () => useShellStore.setState({ sessionThread: section({ queue: { state: "waiting", lines: [], max: 8, full: false, cleared: { count: 2, until_unix_ms: Date.now() - 1 } } }) }));
  expect(container.querySelector("[data-queue-group]")).toBeNull();
});

it("offers 이어 보내기 on a waiting line only once the core says its last words opened no turn, and says why a 되돌리기 brought nothing back", async () => {
  const { actions, container } = await mount();
  const waiting = { state: "waiting" as const, lines: [line(1, "끝나면 PR 열어 줘")], max: 8, full: false };
  await act(async () => useShellStore.setState({ agents: [claudeRow], sessionThread: section({ queue: waiting }) }));
  expect(container.querySelector("[data-queue-group='waiting']")).not.toBeNull();
  expect(container.querySelector("[data-queue-resume]")).toBeNull();
  await act(async () => useShellStore.setState({ sessionThread: section({ queue: { ...waiting, stalled: true } }) }));
  await act(async () => container.querySelector<HTMLElement>("[data-queue-resume]")!.click());
  expect(actions.inputQueue).toHaveBeenLastCalledWith("w1:p2", "resume", undefined);
  const cleared = { count: 2, until_unix_ms: Date.now() + 10_000, refused: "queue_full" as const };
  await act(async () => useShellStore.setState({ sessionThread: section({ queue: { ...waiting, cleared } }) }));
  expect(container.querySelector("[data-queue-restore-refused='queue_full']")?.textContent).toContain("The waiting line is full");
});

it("words a refusal of a full line and of its files under the box (B8, B9)", async () => {
  const { container, type, enter } = await mount();
  await act(async () => useShellStore.setState({ agents: [workingRow()], sessionThread: section() }));
  await type("아홉 번째");
  await enter();
  const request = events.find((event) => event.kind === "thread_input")!.payload.request_id as string;
  await act(async () => completeInput(section({ input: { request_id: request, state: "refused", reason: "queue_full" } })));
  expect(container.querySelector("[data-desk-composer-notice]")?.textContent).toBe("The waiting line is full");
  expect(container.querySelector("textarea")!.value).toBe("아홉 번째");
});

// Mission-115 (activity): what the agent does is its sidebar row's, the value its mark and its terminal's status show.
// The conversation beside Desk and over the pane draws the working line and the agent's question card from that row
// alone, whatever the card says of its place (a session moved out of Desk's group) and with no card at all (a session
// Desk did not start), as the session "파리크라상 교육 자료 구성안 초안" did not.
describe("what the agent does, from its sidebar row", () => {
  const row = (state: { working: boolean; asking: boolean }) => ({ pane_id: "w1:p2", device_id: "local", agent_kind: "claude", activity: state.working ? "working" : "stopped", turn: { phase: state.asking ? "asking" : state.working ? "working" : "resting", left: NO_WORK_LEFT }, state }) as AgentRow;
  const ask = { kind: "question" as const, turn: "7", since_ms: null, text: "구성안을 이대로 확정할까요?", choices: [{ id: "1", label: "네" }, { id: "2", label: "아니요" }], answerable: true };
  const movedOut: DeskJob = { ...job, state: "moved_out", activity: "done" };

  it.each([["a session moved out of Desk's group", movedOut], ["a session Desk did not start", null]] as const)("draws the working line while the row works, for %s", async (_, card) => {
    const { container } = await mount(card);
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [row({ working: true, asking: false })] }));
    expect(container.querySelector("[data-working-line]")).not.toBeNull();
    await act(async () => useShellStore.setState({ agents: [row({ working: false, asking: false })] }));
    expect(container.querySelector("[data-working-line]")).toBeNull();
  });

  it.each([["a session moved out of Desk's group", movedOut], ["a session Desk did not start", null]] as const)("reads and shows the agent's question while the row asks, for %s", async (_, card) => {
    const { actions, container } = await mount(card);
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [row({ working: false, asking: true })] }));
    expect(actions.askPane).toHaveBeenCalledWith("local", "w1:p2");
    await act(async () => useShellStore.setState({ paneAsk: { device_id: "local", pane_id: "w1:p2", ask, reason: null } }));
    expect(container.querySelectorAll("[data-phone-ask-choice]")).toHaveLength(2);
    expect(container.querySelector("[data-working-line]")).toBeNull();
    // The row stops asking: the card goes, whatever the card still says.
    await act(async () => useShellStore.setState({ agents: [row({ working: true, asking: false })] }));
    expect(container.querySelector("[data-phone-ask-choice]")).toBeNull();
  });

  it("reads the question again once its words reach a row that asks already, in a conversation left open", async () => {
    const { actions } = await mount(null);
    const asks = row({ working: false, asking: true });
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [asks] }));
    expect(actions.askPane).toHaveBeenCalledTimes(1);
    await act(async () => useShellStore.setState({ agents: [{ ...asks, user_turn: { kind: "question", content: { text: ask.text, choices: ["네", "아니요"], truncated: false } } }] }));
    expect(actions.askPane).toHaveBeenCalledTimes(2);
    await act(async () => useShellStore.setState({ agents: [{ ...asks, last_activity: "8", user_turn: { kind: "question", content: { text: ask.text, choices: ["네", "아니요"], truncated: false } } }] }));
    expect(actions.askPane).toHaveBeenCalledTimes(2);
  });

  it("shows no question card for a card that says it asks while its row does not", async () => {
    const { actions, container } = await mount({ ...job, activity: "asking", ask: "question", question: "남은 질문" });
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] }, agents: [row({ working: false, asking: false })], paneAsk: { device_id: "local", pane_id: "w1:p2", ask, reason: null } }));
    expect(actions.askPane).not.toHaveBeenCalled();
    expect(container.querySelector("[data-phone-ask-choice]")).toBeNull();
  });
});

// Mission-132 thread-chips: a pane's conversation lists this machine's Hide Bot threads on `@` and types the thread's
// reference, and draws that reference, and a thread's token in the agent's words, as the thread's chip, which opens it.
const hereRest = { navigator: { devices: [{ id: "mac", kind: "local" }], workspaces: [{ id: "w", device_id: "mac", label: "herdr-ide", path: "/repo", checkouts: [{ id: "c", path: "/repo", tabs: [{ panes: [{ id: "w1:p2" }] }] }] }] } } as unknown as SnapshotRest;
const deskThreads: DeskMentions = { ...deskSessions, threads: [{ number: 18, bot: "hide", title: "커리큘럼 정리", state: "done", text: "" }] };

it("lists this machine's Hide Bot threads on `@` and writes the one picked as its reference", async () => {
  const { box, type } = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), agents: [claudeRow], rest: hereRest, deskMentions: deskThreads }));
  await type("이거 이어서 @18");
  expect(Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-mention-thread]")).map((row) => row.dataset.deskMentionThread)).toEqual(["18"]);
  await key(box(), "Enter");
  expect(box().value).toBe("이거 이어서 @Hide #18 커리큘럼 정리 (thread 18, device mac) ");
});

it("draws a thread's reference and its token as the thread's chip, which opens it, and another machine's reference as words", async () => {
  const { actions, container } = await mount({ ...job, activity: "done" });
  await shown({
    record: "r1", start: 0, updates: [
      operator("@Hide #18 커리큘럼 정리 (thread 18, device mac) 이거 이어서 해 줘, @Hide #3 옛일 (thread 3, device other)도"),
      said("@thread(18 커리큘럼 정리)를 읽었어요"),
    ],
    parts: {},
    sessions: {},
  });
  await act(async () => useShellStore.setState({ rest: hereRest }));
  const mine = container.querySelector<HTMLElement>('[data-desk-message="me"] [data-desk-thread-words]')!;
  expect(Array.from(mine.querySelectorAll('[data-mention-chip="thread"]'), (chip) => chip.textContent)).toEqual(["#18 커리큘럼 정리"]);
  expect(mine.textContent).toContain("@Hide #3 옛일 (thread 3, device other)도");
  const answer = container.querySelector<HTMLElement>('[data-desk-message="agent"] [data-conversation-text]')!;
  expect(answer.textContent).not.toContain("@thread(");
  await act(async () => answer.querySelector<HTMLElement>('[data-mention-chip="thread"]')!.click());
  await act(async () => mine.querySelector<HTMLElement>('[data-mention-chip="thread"]')!.click());
  expect(actions.openDeskThread.mock.calls).toEqual([[18], [18]]);
});

describe("the running tray over the input box (Doop page 입력칸 위 · 도는 서브에이전트·백그라운드, candidate A)", () => {
  // A shell call moved to the background, as the record writes it: the call, then the start the reader marks for it.
  const backgrounded = (id: string, command: string, at: number) => [
    { sessionUpdate: "tool_call", toolCallId: id, kind: "execute", title: command, status: "completed", rawInput: { command }, _meta: { hide: { at_ms: at } } },
    { sessionUpdate: "tool_call_update", toolCallId: `bg:${id}`, _meta: { hide: { background_start: { kind: "command", call: id } } } },
  ];
  const runningRow = (subagents: AgentRow["subagent_rows"], background: number) => ({
    ...claudeRow, subagents: subagents?.length || undefined, subagent_rows: subagents, turn: { phase: "working", left: { background, children: 0, subagents: subagents?.length ?? 0 } },
  }) as AgentRow;
  const explore = { id: "a1", kind: "Explore", task: "로그인 흐름 찾기", started_unix_ms: 3_000 };
  const page = asked(answer("테스트를 뒤에서 돌릴게요.", 1_000), ...backgrounded("w1", "pnpm test --watch", 1_200), answer("탐색은 서브에이전트에게 맡길게요.", 2_500));

  it("stands as one line in the box's tray while work runs, unfolds a row each oldest first, shares the tray under the questions, and goes once nothing runs", async () => {
    const { container } = await mount(job, null, { asks: [{ id: "missed-1-0", text: "다크도 찍을지", at_unix_ms: 2_600 }] });
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [runningRow([explore], 1)] }));
    const tray = container.querySelector<HTMLElement>("[data-desk-thread-asks]")!;
    const line = tray.querySelector<HTMLElement>('[data-running-tray="folded"]')!;
    expect(line.textContent).toContain("Running");
    expect(line.querySelector("[data-running-counts]")?.textContent).toBe("Subagents 1 · Background 1");
    expect(line.querySelector('[data-mark="going"]')).not.toBeNull();
    // The question first, the running line under it, in the one tray.
    const ask = tray.querySelector("[data-desk-thread-ask-row]")!;
    expect(ask.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const head = () => tray.querySelector<HTMLElement>("[data-running-head]")!;
    const folded = { text: head().textContent, look: head().className };
    await act(async () => line.click());
    // Unfolded, the head row is the folded one, its words and size unchanged and only its chevron turned (볼 것 더 잘 보이게 ⑤).
    expect({ text: head().textContent, look: head().className }).toEqual(folded);
    expect(head().getAttribute("aria-expanded")).toBe("true");
    const rows = Array.from(tray.querySelectorAll<HTMLElement>("[data-running-row]"));
    // Each row is the sidebar's subagent line, a background job's with its command as the task; its hover names what it draws.
    expect(rows.map((row) => [row.dataset.runningKind, row.querySelector("[data-subagent-row]")?.getAttribute("title")])).toEqual([
      ["subagent", "Explore · 로그인 흐름 찾기"],
      ["background", "pnpm test --watch"],
    ]);
    expect(tray.querySelector('[data-running-tray="open"] [data-running-counts]')?.textContent).toBe("Subagents 1 · Background 1");
    // The core counting a second subagent it does not name closes the list as `n more`.
    await act(async () => useShellStore.setState({ agents: [{ ...runningRow([explore], 1), subagents: 2 }] }));
    expect(tray.querySelector('[data-running-tray] [data-subagent-more]')?.textContent).toContain("1 more");
    // A press on the head row folds it again.
    await act(async () => head().click());
    expect(tray.querySelector("[data-running-tray]")?.getAttribute("data-running-tray")).toBe("folded");
    expect(tray.querySelector("[data-running-row]")).toBeNull();
    // Nothing runs: the line goes and the question stays alone in its tray.
    await act(async () => useShellStore.setState({ agents: [runningRow(undefined, 0)] }));
    expect(container.querySelector("[data-running-tray]")).toBeNull();
    expect(container.querySelector("[data-desk-thread-ask-row]")).not.toBeNull();
  });

  // letter-59714: a session's conversation and a Hide Bot thread mount the one tray (`ThreadAsks`), which every screen hands
  // its running work (`running`, typed required); the same work draws the same rows in it wherever it stands.
  it("is the one tray a bot thread mounts: the same running work draws the same rows there as over a session's box", async () => {
    const row = runningRow([explore, { id: "a2", kind: "general-purpose", task: "깨진 테스트 고치기", started_unix_ms: 3_500 }], 0);
    const { container } = await mount(job, null);
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [row] }));
    await act(async () => container.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    // The bot thread's place: the tray alone with the list the core sends on the thread's row, as DeskScreen hands it.
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    onTestFinished(() => { act(() => root.unmount()); host.remove(); });
    await act(async () => root.render(<TooltipProvider><ThreadAsks asks={[]} onGo={vi.fn()} onSet={vi.fn()} views={null} running={{ work: threadRunningWork({ subagents: row.subagents, subagent_rows: row.subagent_rows }, [])!, onGo: vi.fn(), onOpen: vi.fn(), canGo: () => true, face: ROW_FACE }} /></TooltipProvider>));
    await act(async () => host.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    const drawn = (scope: Element) => scope.querySelector('[data-desk-thread-asks] [data-running-tray="open"]')!.outerHTML;
    expect(drawn(host)).toBe(drawn(container));
    expect(host.querySelectorAll("[data-running-row]")).toHaveLength(2);
  });

  it("stands alone in the tray with no question, one job as its own row, and draws nothing for an agent whose row counts nothing", async () => {
    const { container } = await mount();
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [runningRow(undefined, 1)] }));
    // One-regular.html ①: one piece of work is its own row, its words in place of the count, with nothing to fold.
    const one = container.querySelector("[data-desk-thread-asks]")?.querySelector<HTMLElement>('[data-running-tray="one"]');
    expect(one?.textContent).toContain("Running·pnpm test --watch");
    expect(one?.getAttribute("aria-expanded")).toBeNull();
    // The record still says the call started background work, but the core counts none: nothing over the box.
    await act(async () => useShellStore.setState({ agents: [claudeRow] }));
    expect(container.querySelector("[data-desk-thread-asks]")).toBeNull();
  });

  it("brings where a row's work started to the middle, reads the pages before for one started further up, and leaves one with no start time plain", async () => {
    const scrolled: string[] = [];
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
    const { actions, container } = await mount();
    const earlier = { id: "a0", kind: "Plan", task: "계획 세우기", started_unix_ms: 500 };
    const untimed = { id: "a2", kind: "Review" };
    await act(async () => useShellStore.setState({ sessionThread: section({ has_older: true, tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [runningRow([earlier, explore, untimed], 1)] }));
    await act(async () => container.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    const press = (id: string) => act(async () => container.querySelector<HTMLElement>(`button[data-running-row="${id}"]`)!.click());
    await press("w1");
    expect(scrolled.at(-1)).toContain("테스트를 뒤에서 돌릴게요.");
    await press("subagent:a1");
    expect(scrolled.at(-1)).toContain("탐색은 서브에이전트에게 맡길게요.");
    // Started before every message the pages read hold: the page before is read in to find it.
    await press("subagent:a0");
    expect(actions.readOlderThread).toHaveBeenCalledWith(4);
    // A subagent the hook gave no start time has no place to go to: its row is words, not a press.
    expect(container.querySelector('[data-running-row="subagent:a2"]')?.tagName).not.toBe("BUTTON");
  });

  it("lists a session it started on top, and opens that session from its row as its chip does", async () => {
    const onSession = vi.fn();
    const { container } = await mount(job, null, { onSession });
    // Shaped as the core publishes it: the row's line is its `detail`, trimmed (`hide-core/src/agent_state/turn.rs`).
    const child = { ...claudeRow, pane_id: "w1:p7", identity_label: "결제 테스트 정리", agent_kind: "codex", mark: "going", lineage_parent_pane_id: "w1:p2", detail: "명령 실행 중",
      state: { ...claudeRow.state, working: true, line: { text: "명령 실행 중", mode: "quiet", tone: { kind: "subtle", read: false } }, mark_tone: { kind: "working", read: false } }, turn: { phase: "working", started_at_unix_ms: 400, left: { background: 0, children: 0, subagents: 0 } } } as AgentRow;
    const parent = { ...runningRow([explore], 1), lineage_child_pane_ids: ["w1:p7"], direct_child_counts: { error: 0, approval: 0, question: 0, working: 1, done: 0 } } as AgentRow;
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [parent, child] }));
    expect(container.querySelector('[data-running-tray="folded"] [data-running-counts]')?.textContent).toBe("Sessions 1 · Subagents 1 · Background 1");
    await act(async () => container.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    const rows = Array.from(container.querySelectorAll<HTMLElement>("[data-running-row]"));
    expect(rows.map((one) => one.dataset.runningKind)).toEqual(["session", "subagent", "background"]);
    // The session is its sidebar row: its title on the row's body, and under it the quiet sentence of what it does now.
    expect(rows[0]!.querySelector("[data-session-row-body] [data-agent-title]")?.textContent).toBe("결제 테스트 정리");
    expect(rows[0]!.querySelector("[data-session-row-detail] [data-running-now]")?.textContent).toBe("명령 실행 중");
    await act(async () => container.querySelector<HTMLElement>('button[data-running-row="session:w1:p7"]')!.click());
    expect(onSession).toHaveBeenCalledWith({ name: "결제 테스트 정리", mark: "going", agent_kind: "codex", pane_id: "w1:p7" });
  });

  // mission-135 tray-hierarchy (one-regular.html ①, operator 2026-12-07): the one session a session runs is its own row,
  // its logo and title after `도는 중`, what it does now in grey under them, and a press opens it at once.
  it("draws the one session it started as its own row with what it does now under it, and opens it on one press", async () => {
    const onSession = vi.fn();
    const { container } = await mount(job, null, { onSession });
    const child = { ...claudeRow, pane_id: "w1:p7", identity_label: "결제 테스트 정리", agent_kind: "codex", mark: "going", lineage_parent_pane_id: "w1:p2", detail: "명령 실행 중",
      state: { ...claudeRow.state, working: true, line: { text: "명령 실행 중", mode: "quiet", tone: { kind: "subtle", read: false } }, mark_tone: { kind: "working", read: false } }, turn: { phase: "working", started_at_unix_ms: 400, left: { background: 0, children: 0, subagents: 0 } } } as AgentRow;
    const parent = { ...runningRow(undefined, 0), lineage_child_pane_ids: ["w1:p7"], direct_child_counts: { error: 0, approval: 0, question: 0, working: 1, done: 0 } } as AgentRow;
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [parent, child] }));
    const one = container.querySelector<HTMLElement>('button[data-running-tray="one"]')!;
    expect(one.dataset.runningRow).toBe("session:w1:p7");
    expect(one.querySelector("[data-tray-head-words]")?.textContent).toBe("결제 테스트 정리");
    // Agent logos hidden, as by default: `·` leads its words, as on the lines above (review round 1, M1).
    expect(one.textContent).toContain("Running·결제 테스트 정리");
    expect(one.querySelector("[data-running-now]")?.textContent).toBe("명령 실행 중");
    await act(async () => one.click());
    expect(onSession).toHaveBeenCalledWith({ name: "결제 테스트 정리", mark: "going", agent_kind: "codex", pane_id: "w1:p7" });
  });

  // mission-135 tray-session-line (operator 2026-12-07): a working session's row says under its title, in grey, what it
  // does now, the words its Desk card shows (`now`, the row's `detail`); a row with none stays the title alone, and a
  // line the sidebar gives it, such as its question, keeps the place. Rows are shaped as the core publishes them, the
  // line's text the trimmed `detail`, so the question is told apart by its line's mode, not by other words.
  it("draws under a working session's title what it does now in grey, nothing for one with no words, and keeps a question's line", async () => {
    const { container } = await mount(job, null);
    const working = (detail: string | null) => ({ ...claudeRow.state, working: true, asking: false, line: detail ? { text: detail.trim(), mode: "quiet", tone: { kind: "subtle", read: false } } : null, mark_tone: { kind: "working", read: false } });
    const child = (pane: string, title: string, detail: string | null, extra: Partial<AgentRow> = {}) => ({ ...claudeRow, pane_id: pane, identity_label: title, agent_kind: "codex", mark: "going", lineage_parent_pane_id: "w1:p2",
      detail, state: working(detail), turn: { phase: "working", started_at_unix_ms: 400, left: { background: 0, children: 0, subagents: 0 } }, ...extra }) as AgentRow;
    const doing = child("w1:p7", "결제 테스트 정리", "  thread-asks.tsx 머리 줄 합치는 중 ");
    const silent = child("w1:p8", "로그인 화면 문구", null);
    const asking = child("w1:p9", "배포 확인", "지금 배포할까요?", { mark: "turn", status_code: "question", state: { ...claudeRow.state, working: false, asking: true, line: { text: "지금 배포할까요?", mode: "request", tone: { kind: "warning", read: false } }, mark_tone: { kind: "warning", read: false }, chip_tone: { kind: "warning", read: false } }, turn: { phase: "waiting", started_at_unix_ms: 450, left: { background: 0, children: 0, subagents: 0 } } });
    const parent = { ...runningRow(undefined, 0), lineage_child_pane_ids: ["w1:p7", "w1:p8", "w1:p9"], direct_child_counts: { error: 0, approval: 0, question: 0, working: 3, done: 0 } } as AgentRow;
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [parent, doing, silent, asking] }));
    await act(async () => container.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    const row = (pane: string) => container.querySelector<HTMLElement>(`[data-running-row="session:${pane}"]`)!;
    const now = row("w1:p7").querySelector<HTMLElement>("[data-session-row-detail] [data-running-now]");
    expect(now?.textContent).toBe("thread-asks.tsx 머리 줄 합치는 중");
    expect(now?.className).toContain("text-muted-foreground");
    expect(row("w1:p8").querySelector("[data-session-row-detail]"), "no words, no second line").toBeNull();
    expect(row("w1:p9").querySelector("[data-session-row-detail]")?.textContent).toBe("지금 배포할까요?");
    expect(row("w1:p9").querySelector("[data-running-now]")).toBeNull();
  });

  // verify round 1: the ones a kind counts but does not name stay with that kind, so `외 N개` never reads as the next kind's.
  it("closes each kind with its own n more, in the line's order of kinds", async () => {
    const { container } = await mount(job, null);
    const child = { ...claudeRow, pane_id: "w1:p7", identity_label: "결제 테스트 정리", mark: "going", lineage_parent_pane_id: "w1:p2",
      state: { ...claudeRow.state, working: true, mark_tone: { kind: "working", read: false } }, turn: { phase: "working", started_at_unix_ms: 400, left: { background: 0, children: 0, subagents: 0 } } } as AgentRow;
    const parent = { ...runningRow([explore, { id: "a2", kind: "Plan", task: "취소 흐름 정리", started_unix_ms: 3_500 }], 2), subagents: 3,
      lineage_child_pane_ids: ["w1:p7"], direct_child_counts: { error: 0, approval: 0, question: 0, working: 2, done: 0 } } as AgentRow;
    await act(async () => useShellStore.setState({ sessionThread: section({ tail: page }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [parent, child] }));
    await act(async () => container.querySelector<HTMLElement>('[data-running-tray="folded"]')!.click());
    const order = Array.from(container.querySelectorAll<HTMLElement>("[data-running-row], li[data-running-more]"), (one) => one.dataset.runningRow ?? `more:${one.dataset.runningMore}`);
    expect(order).toEqual(["session:w1:p7", "more:session", "subagent:a1", "subagent:a2", "more:subagent", "w1", "more:background"]);
  });

  it("brings the operator's message to the middle for work the agent started before it wrote anything", async () => {
    const scrolled: string[] = [];
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
    const { container } = await mount();
    const asking = { sessionUpdate: "user_message_chunk", content: { type: "text", text: "테스트 감시를 뒤에서 돌려 줘" }, _meta: { hide: { at_ms: 900 } } };
    const tail = { record: "r1", start: 0, updates: [asking, ...backgrounded("w1", "pnpm test --watch", 1_000), answer("돌려 뒀어요.", 1_100)], parts: {}, sessions: {} };
    await act(async () => useShellStore.setState({ sessionThread: section({ tail }), sessionThreadHistory: { generation: 4, pages: [] }, agents: [runningRow(undefined, 1)] }));
    // Its one job is its own row: one press goes there, with nothing to unfold first.
    await act(async () => container.querySelector<HTMLElement>('button[data-running-row="w1"]')!.click());
    expect(scrolled.at(-1)).toContain("테스트 감시를 뒤에서 돌려 줘");
  });
});

it("answers a question of the tray from the box: its band, the question typed before the words, and the message drawn as the two", async () => {
  const onAsk = vi.fn();
  const { container, type, enter } = await mount(job, null, { asks: [{ id: "q1", text: "다시 돌릴까요?", at_unix_ms: 5 }], onAsk });
  await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
  const click = (selector: string) => act(async () => container.querySelector<HTMLElement>(selector)!.click());
  await click("[data-desk-thread-ask-answer]");
  expect(container.querySelector("[data-desk-composer-frame] [data-answer-band]")?.textContent).toContain("다시 돌릴까요?");
  await type("응, 돌려 줘");
  await click("[data-answer-cancel]");
  expect(container.querySelector("[data-answer-band]")).toBeNull();
  expect(container.querySelector("textarea")!.value).toBe("응, 돌려 줘");
  await click("[data-desk-thread-ask-answer]");
  await enter();
  const text = events.find((event) => event.kind === "thread_input")!.payload.text as string;
  expect(text).toBe("> [Replied to a question] 다시 돌릴까요?\n\n응, 돌려 줘");
  expect(container.querySelector("[data-answer-band]")).toBeNull();
  const typed = { sessionUpdate: "user_message_chunk", content: { type: "text", text } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [typed], parts: {}, sessions: {} } }) }));
  const line = container.querySelector<HTMLElement>('[data-desk-thread-line="user"]')!;
  expect(line.querySelector("[data-desk-quote]")?.textContent).toBe("Replied to a question다시 돌릴까요?");
  expect(line.querySelector("[data-desk-thread-words]")?.textContent).toBe("응, 돌려 줘");
  // Several answered in one message stand each under its own question, in their order.
  const both = { sessionUpdate: "user_message_chunk", content: { type: "text", text: `${text}\n\n> [Replied to a question] 지울까요?\n\n> 아까 말한\n\n아니` } };
  await act(async () => useShellStore.setState({ sessionThread: section({ tail: { record: "r1", start: 0, updates: [both], parts: {}, sessions: {} } }) }));
  expect(Array.from(container.querySelectorAll('[data-desk-thread-line="user"] :is([data-desk-quote], [data-desk-thread-words])')).map((one) => one.textContent)).toEqual([
    "Replied to a question다시 돌릴까요?", "응, 돌려 줘", "Replied to a question지울까요?", "> 아까 말한\n\n아니",
  ]);
});

// docs/ui-behavior/voice-input.md: a session's box, beside Desk and over its pane alike, dictates as a bot's does.
it("dictates into the session's box by 🎤 and its chord, keeps the words as the pane's draft, and sends nothing", async () => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
  const without = await mount();
  await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
  expect(without.container.querySelector("textarea")).not.toBeNull();
  expect(without.container.querySelector("[data-voice-button]"), "a page that cannot record").toBeNull();
  await act(async () => without.root.unmount());
  mounted = [];

  microphone.supported = true;
  const asked: string[] = [];
  const before = configureVoice({
    events: {
      voiceModelRead: () => true, voiceModelWarm: () => true, voiceModelDownload: () => true, voiceModelDownloadCancel: () => undefined,
      voiceStart: () => (asked.push("start"), true), voiceStop: () => void asked.push("stop"), voiceCancel: () => void asked.push("cancel"),
    },
    sendAudio: () => undefined,
  });
  onTestFinished(() => { microphone.supported = false; });
  try {
    receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 1 } });
    const { container, type, box } = await mount();
    await act(async () => useShellStore.setState({ sessionThread: section(), sessionThreadHistory: { generation: 4, pages: [] } }));
    await type("고마워.");
    const chord = async (target: HTMLElement) => {
      await act(async () => {
        target.dispatchEvent(new KeyboardEvent("keydown", { key: "s", code: "KeyS", metaKey: true, shiftKey: true, bubbles: true, cancelable: true }));
        await new Promise((done) => setTimeout(done, 0));
      });
    };
    await chord(box());
    const session = useVoiceStore.getState().session!;
    expect(session.box).toBe("session:w1:p2");
    expect(container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
    await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session: session.id, text: "문구도 봐 줘", capped: false } }));
    expect(box().value).toBe("고마워. 문구도 봐 줘");
    expect(useUiStore.getState().sessionDrafts.find((draft) => draft.pane === "w1:p2")?.text).toBe("고마워. 문구도 봐 줘");
    expect(events).toEqual([]);
    expect(asked).toEqual(["start"]);
    expect(container.querySelector("[data-voice-button]")).not.toBeNull();
  } finally {
    await act(async () => void configureVoice(before));
  }
});
