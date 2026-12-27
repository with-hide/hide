// @vitest-environment jsdom
import { Blob as NodeBlob } from "node:buffer";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { configureAttachments } from "./attachments";
import { configureFileBytes, receiveBytes, receiveBytesError } from "./fileBytes";
import { clearPreviews } from "./filePreview";
import { TooltipProvider } from "./components/ui/tooltip";
import type { DeskAgent, DeskItem, DeskJob, DeskOption, DeskOutput } from "./desk";
import { DeskScreen, DeskSettingsPage } from "./DeskScreen";
import { BotWindows } from "./BotWindows";
import { clientI18n } from "./i18n/translator";
import { wireWords } from "../test/wireWords";
import type { DeskAttachment, DeskBot, DeskBotMemoryProblem, DeskCommands, DeskLive, DeskLiveTurn, DeskMention, DeskMentions, DeskQueuedMessage, DeskRecord, DeskSection, DeskThreadAsk, DeskThreadBlocked, DeskThreadPage, DeskThreadRow, DeskThreadsSection, DeskThreadState, DetailItem, InputQueueCleared, Mission, SnapshotRest } from "./snapshot";
import { threadRowMenu } from "./components/desk/thread-row-menu";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { installKeyboard } from "./keyboard";
import { DESK_ROOM_CLOSED, leftSession, openBot, openSession, openThread, selectTab, showDesk } from "./deskRoom";
import type { DeskThreadCall } from "./deskThreadCall";
import { keepSent, letGoTrays } from "./deskComposer";
import { emptyScope } from "../test/legacyAgentScope";
import type { DispatchFn } from "./ws";
import { botBox, EMPTY_BOX, threadBox, type DeskDraft } from "./deskBoxes";
import { layOutConversation, watchResizes } from "./components/desk/thread-test-layout";
import { configureVoice, receiveVoiceFrame, useVoiceStore } from "./voice/dictation";
import { blankMission } from "./blankRows";

// The window's thread calls, answered here as the core answers them (`threadCalls.answer`), each call kept.
// The conversation's own page is read beside an open thread's, so it is answered apart (`talk`) and not among `made`.
const threadCalls = vi.hoisted(() => ({ made: [] as unknown[], answer: (call: unknown): unknown => call, talk: (call: unknown): unknown => void call }));
// The microphone is the window's, which a test has none of (docs/ui-behavior/voice-input.md).
vi.mock("./voice/microphone", async (load) => ({
  ...(await load<typeof import("./voice/microphone")>()),
  microphoneSupported: () => true,
  openMicrophone: async () => ({ finish: async () => undefined, close: () => undefined }),
}));

vi.mock("./deskThreadCall", async (load) => ({
  ...(await load<typeof import("./deskThreadCall")>()),
  callDeskThreads: (call: unknown) => {
    const talk = threadCalls.talk(call);
    if (talk !== undefined) return Promise.resolve(talk);
    threadCalls.made.push(call);
    return Promise.resolve(threadCalls.answer(call));
  },
}));

// xterm asks jsdom for a canvas it lacks; what these read is where the session's terminal stands and which terminal
// was given the keyboard, not its drawing.
const shownTerminals = vi.hoisted(() => [] as string[]);
const focusedTerminals = vi.hoisted(() => [] as string[]);
vi.mock("./terminals", async (load) => ({
  ...(await load<typeof import("./terminals")>()),
  attachTerminal: (paneId: string) => {
    shownTerminals.push(paneId);
    return () => void shownTerminals.splice(shownTerminals.indexOf(paneId), 1);
  },
  focusTerminal: (paneId: string) => void focusedTerminals.push(paneId),
}));

// How often the conversation's messages, its threads' lines and the open thread's replies are drawn: each line draws its
// mark (`ThreadMark`) and each message its words (`MarkdownText`), so a count that does not move says none was drawn again.
const drawn = vi.hoisted(() => ({ lines: 0, words: 0 }));
vi.mock("./components/desk/thread-mark", async (load) => {
  const real = await load<typeof import("./components/desk/thread-mark")>();
  return { ...real, ThreadMark: (props: Parameters<typeof real.ThreadMark>[0]) => { drawn.lines += 1; return real.ThreadMark(props); } };
});
vi.mock("./MarkdownText", async (load) => {
  const real = await load<typeof import("./MarkdownText")>();
  return { ...real, MarkdownText: (props: Parameters<typeof real.MarkdownText>[0]) => { drawn.words += 1; return real.MarkdownText(props); } };
});

const NO_GLANCE = { sessions: [], files: [], bot_files_more: {} };

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
Element.prototype.scrollIntoView = () => {};

// Project `repo` is named in the `@` menu by its primary checkout's path, as the core sends it.
const rest = {
  navigator: {
    focused_device_id: "local", focused_checkout_id: null, focused_workspace_id: null,
    devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
    workspaces: [{ id: "w-repo", label: "repo", path: "/work/repo-home", device_id: "local", agent_scope: emptyScope(), checkouts: [
      { id: "c-fix", workspace_id: "w-repo", path: "/work/repo-fix", label: "fix", tabs: [], active_tab_id: null, strip: [] },
      { id: "c-home", workspace_id: "w-repo", path: "/work/repo-home", label: "main", is_primary: true, tabs: [], active_tab_id: null, strip: [] },
    ] }],
  },
} as unknown as SnapshotRest;

const claude = (state: DeskAgent["state"], signedIn: boolean | null): DeskAgent => ({ id: "claude", label: "Claude Code", state, detail: null, signed_in: signedIn, login_command: "claude /login", models: [], efforts: [] });

/** Hide Bot's section: what its agent can do now. A thread's conversation is read apart (`Thread`). */
const desk = (state: DeskAgent["state"] = "ready", signedIn: boolean | null = true): DeskSection => ({
  selection: { agent: "claude", model: null, effort: null },
  agents: [claude(state, signedIn)],
  settings: { enabled: true, location: "worktree", threads_cap: null },
  lane: { view_width: null, session_width: null },
}) as DeskSection;

/** Thread 1 as the core keeps it: its first post (the page's head), the conversation after it, and its waiting replies. */
type Thread = {
  head: { text: string; mentions: DeskMention[]; attachments: DeskAttachment[] };
  items: DeskItem[];
  queued: DeskQueuedMessage[];
  held: boolean;
  paused: boolean;
  cleared: InputQueueCleared | null;
  state: DeskThreadState;
  blocked: DeskThreadBlocked | null;
  /** The threads the page names that the core no longer keeps. */
  gone?: number[];
  /** The records of the thread's gone sessions, which the page carries past the snapshot's 256 (D-28). */
  records?: DeskRecord[];
  /** What the row says beyond what the body gives it: its preview, Hide AI's summary, unread. */
  row?: Partial<DeskThreadRow>;
  /** What its page says it asks over the reply box, read or not, until answered or folded, whether `×` folds it, and the question it holds under another ask. */
  question?: DeskThreadAsk;
  folds?: boolean;
  heldQuestion?: DeskThreadAsk;
};
const thread = (items: DeskItem[] = [], line: Partial<Thread> = {}): Thread => ({
  head: { text: "first post", mentions: [], attachments: [] }, items, queued: [], held: false, paused: false, cleared: null, state: "done", blocked: null, ...line,
});
const threadRowOf = (body: Thread, rev: number): DeskThreadRow => ({
  number: 1, opener: { kind: "operator" }, origin: { conversation: TALK, item: 2, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: 0, last_at_unix_ms: 0, agent: "claude", title: body.head.text, text: body.head.text, text_cut: false, files: body.head.attachments.length, attachments: body.head.attachments.slice(0, 3),
  preview: null, summary: null, replies: body.items.filter((item) => item.kind === "reply").length, sessions: spawnedJobs(body).length, state: body.state, wait: null, unread: false, mark: "quiet", mark_read: false, blocked: body.blocked, rev,
  bot: "hide", projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: 0, ...body.row,
});
const spawnedJobs = (body: Thread) => body.items.flatMap((item) => (item.kind === "job" ? [item.job_id] : []));
/** The bot's lasting conversation: a message, and the answer thread 1 was started from. */
const TALK = 4_503_599_627_370_497;
const talkRow = (rev: number): DeskThreadRow => ({ ...threadRowOf(thread(), rev), number: TALK, source: "conversation", origin: undefined, title: "Hide", text: "look into it" });
const talkPage = (rev: number): DeskThreadPage => ({
  ...pageOf(thread([{ kind: "reply", id: 2, agent: "claude", text: "I opened a thread for it.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }], { head: { text: "look into it", mentions: [], attachments: [] } }), rev), row: talkRow(rev),
});
const threadsOf = (body: Thread | null, rev: number): DeskThreadsSection => ({
  sources: [], resting: [], reads: [], bots: [], ...(body ? { bots: [{ bot: "hide", conversation: talkRow(rev), unread: false, turn: false, counts: { asking: 0, reads: 0, active: 0 }, more: false, desk: TALK, rows_rev: 1, parts: [], listed: 0, opened: { room: 0, automation: 0, outside: 0 }, outside: [], outside_unread: false }] } : {}),
  rows: body ? [threadRowOf(body, rev)] : [], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false,
});
/** What a `read` answers, as `thread_call.rs` builds it: the head apart from the items, a pause or hold only over waiting lines, and the thread's sessions with the cards the snapshot holds now. */
const pageOf = (body: Thread, rev: number): DeskThreadPage => {
  const cards = useShellStore.getState().deskJobs?.jobs ?? [];
  return {
    row: threadRowOf(body, rev), agent: "claude", model: null, effort: null, head: { item: 1, author: { kind: "operator" }, ...body.head, at_unix_ms: 0 }, items: body.items, more: false,
    queued: body.queued, queued_max: 8, queued_paused: body.paused && body.queued.length > 0, queued_held: body.held && body.queued.length > 0, queued_cleared: body.cleared,
    spawned: spawnedJobs(body).map((id) => {
      const card = cards.find((one) => one.id === id) ?? null;
      return { job_id: id, pane_id: card?.pane_id ?? null, card };
    }),
    cards: [], records: body.records ?? [], gone_threads: body.gone ?? [],
    ...(body.question ? { question: body.question } : {}),
    ...(body.folds ? { question_folds: true } : {}),
    profile: null, ...(body.heldQuestion ? { held_question: body.heldQuestion } : {}),
  };
};
/** The reply thread `1` is writing now (`desk_live.threads`), or none. */
const writingNow = (turn: Partial<DeskLiveTurn> | null): DeskLive | null => {
  if (!turn) return null;
  const live: Pick<DeskLive, "threads"> = { threads: { 1: { text: "", started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1, ...turn } } };
  return live as DeskLive;
};

const ROOM = botBox("hide");
const REPLY = threadBox(1);

const fixer = { kind: "session" as const, id: "w1:p2", name: "fixer" };
const repo = { kind: "project" as const, id: "/work/repo-home", name: "repo" };

describe("Hide Bot's room", () => {
  let container: HTMLDivElement;
  let root: Root;
  let saved: ReturnType<typeof useShellStore.getState>;
  let savedUi: ReturnType<typeof useUiStore.getState>;
  let events: Parameters<DispatchFn>[0][];

  beforeEach(async () => {
    focusedTerminals.length = 0;
    saved = useShellStore.getState();
    savedUi = useUiStore.getState();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    // The `@` menu's list measures itself, which jsdom cannot.
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    // The session beside Desk draws only the rows its viewport reaches, which a test window does not lay out.
    layOutConversation();
    events = [];
    body = null;
    rev = 1;
    sendAnswer = () => ({ ok: true, value: { thread: 1 } });
    stopAnswer = () => ({ ok: true, value: { back: null } });
    threadCalls.made.length = 0;
    threadCalls.talk = (call) => {
      const one = call as DeskThreadCall;
      return "read" in one && "thread" in one.read && one.read.thread === TALK ? { ok: true, value: talkPage(rev) } : undefined;
    };
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if ("read" in one) return { ok: true, value: pageOf(body ?? thread(), rev) };
      if ("send" in one) return sendAnswer();
      if ("list" in one) return { ok: true, value: { rows: [], more: false } };
      if ("stop" in one) return stopAnswer();
      return { ok: false, code: "thread_not_found" };
    };
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => { await clientI18n.changeLanguage("en"); });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    clearPreviews();
    // The kept trays are the module's, which every test shares.
    letGoTrays(() => true);
  });

  // Thread 1 as the core keeps it now, its row's `rev`, and what the core answers the next `send`.
  let body: Thread | null;
  let rev: number;
  let sendAnswer: () => unknown;
  /** What the core answers ■: the message it gave back, none by default. */
  let stopAnswer: () => unknown = () => ({ ok: true, value: { back: null } });
  /** The ■ presses the window called, each its thread. */
  const stops = () => threadCalls.made.flatMap((call) => ("stop" in (call as DeskThreadCall) ? [(call as Extract<DeskThreadCall, { stop: unknown }>).stop] : []));
  /** Lets the window's calls take their answers and draw them. */
  const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });

  let actions = createActions(() => true);
  /** The room; with `opened`, thread 1 is listed and open at the right on its replies tab. */
  async function render(section: DeskSection, mentions: DeskMentions = { sessions: [], projects: [], threads: [] }, opened: Thread | null = null) {
    actions = createActions((event) => { events.push(event); return true; });
    body = opened;
    await act(async () => {
      useShellStore.setState({ connection: "live", rest, desk: section, deskThreads: threadsOf(body, rev), deskLive: null, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE }, deskMentions: mentions });
      if (opened) useUiStore.getState().setDeskRoom((now) => openThread(now, 1));
      root.render(<TooltipProvider><DeskScreen actions={actions} /><BotWindows actions={actions} /></TooltipProvider>);
    });
    await settle();
  }
  /** Hide Bot's section moved; with `next`, thread 1 changed too, so its row's `rev` moves and the open thread reads it again. */
  const show = async (section: DeskSection, next?: Thread) => {
    await act(async () => {
      if (next) {
        body = next;
        rev += 1;
      }
      useShellStore.setState({ desk: section, ...(next ? { deskThreads: threadsOf(body, rev) } : {}) });
    });
    await settle();
  };
  const sent = (kind: string) => events.filter((event) => event.kind === kind).map((event) => event.payload);
  /** What each `send` call carried, new posts and replies alike. */
  const posts = () => threadCalls.made.flatMap((call) => ("send" in (call as DeskThreadCall) ? [(call as { send: unknown }).send] : []));
  /** What a message to the bot's conversation carries beside its words. */
  const TO_TALK = { bot: "hide", source: "conversation", intent: expect.any(String) };
  /** Holds the core's answer to the next `send` until the test gives it. */
  const holdSend = () => {
    let give: (answer: unknown) => void = () => undefined;
    const held = new Promise((resolve) => { give = resolve; });
    sendAnswer = () => held;
    return async (answer: unknown) => {
      give(answer);
      await settle();
    };
  };
  const OPEN = "[data-hide-bot-thread='1']";
  /** The open thread's own box, under its replies. */
  const replyBox = () => document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-composer-input]`)!;
  /** What a box of the window holds: the room's bot's conversation box, or thread 1's. */
  const held = (key: string) => useUiStore.getState().deskBoxes[key];
  const setBox = (key: string, draft: DeskDraft) => useUiStore.setState((now) => ({ deskBoxes: { ...now.deskBoxes, [key]: { ...(now.deskBoxes[key] ?? EMPTY_BOX), draft } } }));
  const setReplyDraft = (text: string, mentions: DeskMention[] = []) => setBox(REPLY, { text, mentions });
  const replyDraft = () => held(REPLY)?.draft ?? { text: "", mentions: [] };
  const press = async (selector: string) => {
    const element = document.body.querySelector<HTMLElement>(selector);
    if (!element) throw new Error(`missing ${selector}`);
    await act(async () => element.click());
  };
  /** A tab of the room's panel pressed as a pointer presses it: its tab comes in on the press, as the strip's part does. */
  const pressTab = async (tab: string) => {
    const element = document.body.querySelector<HTMLElement>(`[data-room-panel-tab='${tab}']`);
    if (!element) throw new Error(`missing the ${tab} tab`);
    await act(async () => { element.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 })); });
  };

  // Mission-168 frames 1, 11, 20 (design.md settled 2): a thread stands in the 스레드 tab under `‹`, a tab switch keeps it,
  // `‹` gives the list back with its words as they were left, and every way in (개요's row, the sidebar's, ⌘K, a line in
  // the conversation, all through `openDeskThread`) opens it there again.
  const panel = (tab: string) => `[data-room-panel='${tab}']`;
  it("opens a thread inside the 스레드 tab, and keeps it across a tab switch", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    expect(document.body.querySelector(`${panel("threads")} ${OPEN} [data-desk-thread-back]`)).not.toBeNull();
    expect(document.body.querySelector("[data-desk-thread-close]")).toBeNull();
    await pressTab("files");
    expect(document.body.querySelector(OPEN)).toBeNull();
    await pressTab("threads");
    expect(document.body.querySelector(`${panel("threads")} ${OPEN}`), "the tab switch kept it").not.toBeNull();
  });

  it("opens a thread inside the 스레드 tab from another tab", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    await act(async () => useUiStore.getState().setDeskRoom((now) => selectTab(now, "overview")));
    expect(document.body.querySelector(OPEN)).toBeNull();
    await act(async () => actions.openDeskThread(1));
    await settle();
    expect(document.body.querySelector(`${panel("threads")} ${OPEN}`)).not.toBeNull();
  });

  it.each([
    ["‹", () => press(`${OPEN} [data-desk-thread-back]`)],
    // Operator decision 2026-12-22.
    ["the tab pressed again over its open thread", () => pressTab("threads")],
  ])("gives the list back with its words as they were left on %s", async (_, back) => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    await back();
    expect(document.body.querySelector(OPEN)).toBeNull();
    expect(document.body.querySelector(`${panel("threads")} [data-desk-threads-list] [data-desk-thread-row='1']`)).not.toBeNull();
    const field = () => document.body.querySelector<HTMLInputElement>("[data-desk-threads-find]")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field(), "first");
      field().dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
    await press("[data-desk-thread-row='1'] [data-desk-thread-row-open]");
    expect(document.body.querySelector(`${panel("threads")} ${OPEN}`)).not.toBeNull();
    await back();
    expect(document.body.querySelector(OPEN)).toBeNull();
    expect(field().value).toBe("first");
  });

  // Operator decision 2026-12-22: a thread just opened was taken for the bot's conversation.
  it("rings a thread once when a press opens it, again when it is pressed while open, and not when it comes back with its tab or under a session", async () => {
    // The tab's presence names each animation that ends inside it through this, which jsdom lacks.
    vi.stubGlobal("CSS", { escape: (name: string) => name });
    const ringed = () => [...document.body.querySelectorAll("[data-pane-arrive]")].map((ring) => ring.parentElement!.getAttribute("data-hide-bot-thread"));
    const end = () => act(async () => { document.body.querySelector("[data-pane-arrive]")!.dispatchEvent(Object.assign(new Event("animationend", { bubbles: true }), { animationName: "pane-arrive" })); });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    expect(ringed(), "a room that comes back on its thread").toEqual([]);
    await act(async () => actions.openDeskThread(1));
    expect(ringed(), "the thread alone, never the conversation").toEqual(["1"]);
    await end();
    expect(ringed()).toEqual([]);
    await act(async () => actions.openDeskThread(1));
    expect(ringed()).toEqual(["1"]);
    await end();
    await act(async () => actions.deskSelectTab("overview"));
    await act(async () => actions.deskSelectTab("threads"));
    await act(async () => actions.openDeskThread(1, "hide", { reply: false }));
    expect(ringed()).toEqual([]);
  });

  // Mission-132 bot-typing (operator 2026-12-06: typing in a bot's box stuttered where a terminal did not): a key in the
  // room's box or a thread's reply box draws that box alone, never the conversation, its lines or the open thread's replies, and
  // the words are the store's draft all the same, so they stay through closing the thread and go with ↵.
  const roomBox = () => document.body.querySelector<HTMLElement>("[data-desk-chat-drop] [data-desk-composer-input]")!;
  const write = (box: () => HTMLElement, text: string) => act(async () => {
    box().textContent = text;
    box().dispatchEvent(new Event("input", { bubbles: true }));
  });
  // Two boxes stand, the one the cursor is not in dimmed: a press on it gives it the cursor.
  const enter = (at: string) => press(`${at} [data-desk-composer-dimmed]`);
  /** Thread 1 open on six replies beside eleven more threads, every one's line in the conversation. */
  const manyDrawn = async () => {
    const replies: DeskItem[] = Array.from({ length: 6 }, (_, n) => ({ kind: "reply", id: n + 2, agent: "claude", text: `**Answer ${n}** with \`code\`\n\n\`\`\`ts\nconst at = ${n};\n\`\`\``, at_ms: n, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }));
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread(replies));
    const others = Array.from({ length: 11 }, (_, n) => ({ ...threadRowOf(thread(), rev), number: n + 2, unread: true, mark: "done" as const, title: `post ${n + 2}`, text: `post ${n + 2}` }));
    const listed = [threadRowOf(body!, rev), ...others];
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(body, rev), rows: listed } }));
    await settle();
    return listed;
  };
  it("draws neither the conversation's messages and lines nor the open thread's replies on a key in either box", async () => {
    await manyDrawn();
    expect(document.body.querySelectorAll("[data-desk-line]")).toHaveLength(12);
    expect(document.body.querySelectorAll(`${OPEN} [data-markdown-text]`).length).toBeGreaterThanOrEqual(6);
    const typeIn = async (box: () => HTMLElement, text: string) => {
      for (let at = 1; at <= text.length; at += 1) await write(box, text.slice(0, at));
    };
    await enter("[data-desk-chat-drop]");
    const before = { ...drawn };
    await typeIn(roomBox, "deploy it");
    expect(held(ROOM)?.draft.text).toBe("deploy it");
    await enter(OPEN);
    await typeIn(replyBox, "한글 답장");
    expect(replyDraft().text).toBe("한글 답장");
    expect(drawn, "no message, line or reply was drawn again by a key").toEqual(before);
    // The seat preload heard each box start once, not each key, and the conversation's let go as it dimmed (R-103).
    expect(sent("desk_typing")).toEqual([{ thread: TALK, typing: true }, { thread: TALK, typing: false }, { thread: 1, typing: true }]);
  });

  it("draws again only the line of the thread that changed, and none as a minute passes", async ({ onTestFinished }) => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"], now: new Date(2026, 11, 15, 12) });
    onTestFinished(() => { vi.useRealTimers(); });
    const listed = await manyDrawn();
    await act(async () => useUiStore.getState().setDeskRoom((now) => selectTab(now, "overview")));
    await settle();
    const once = drawn.lines;
    await act(async () => void vi.advanceTimersByTime(60_000));
    expect(drawn.lines - once, "a minute drew no line whose words stood").toBe(0);
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(body, rev), rows: listed.map((row) => (row.number === 5 ? { ...row, title: "post 5 renamed", text: "post 5 renamed" } : row)) } }));
    await settle();
    expect(document.body.querySelector("[data-desk-line='5']")?.textContent).toContain("post 5 renamed");
    expect(drawn.lines - once, "only the changed line was drawn again").toBe(1);
  });

  it("holds each box's words while its thread is set aside, and ↵ sends the words the box holds", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    await enter("[data-desk-chat-drop]");
    await write(roomBox, "deploy it");
    await enter(OPEN);
    await write(replyBox, "한글 답장");
    await act(async () => useUiStore.getState().setDeskRoom((now) => selectTab(now, "overview")));
    await settle();
    expect(document.body.querySelector(OPEN)).toBeNull();
    await act(async () => useUiStore.getState().setDeskRoom((now) => openThread(now, 1)));
    await settle();
    expect(replyBox().textContent).toBe("한글 답장");
    expect(roomBox().textContent).toBe("deploy it");
    await act(async () => { replyBox().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); });
    await settle();
    expect(posts()).toEqual([expect.objectContaining({ thread: 1, text: "한글 답장" })]);
  });

  it("leaves the room when Hide Bot is switched off in front (B41, B44)", async () => {
    const off = (section: DeskSection): DeskSection => ({ ...section, settings: { ...section.settings, enabled: false } });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    // No panel came before Hide Bot here, so All projects takes its place.
    await show(off(desk()));
    expect(useUiStore.getState().screen).toEqual({ kind: "main" });
  });

  // PRD D-31 (mockup row-files F1): a first post's files all stand under its words at the head of its thread.
  it("draws every file of a thread's first post under its words", async () => {
    const file = (name: string): DeskAttachment => ({ name, bytes: 10, path: `/state/desk-attachments/${name}` });
    const files = ["a.pdf", "b.log", "c.txt", "d.md"].map(file);
    await render(desk(), undefined, thread([], { head: { text: "what is this", mentions: [], attachments: files } }));
    // The first post stands whole at the head of the replies, every file under its words.
    const first = document.body.querySelector(`${OPEN} [data-desk-thread-first]`)!;
    expect(first.querySelector("[data-desk-user-words]")?.textContent).toBe("what is this");
    expect(first.querySelectorAll("[data-desk-attachment]")).toHaveLength(4);
    // The first post and its files carry the thread's post menu, as every post does (B12; review round 1).
    expect(first.querySelector("[data-desk-post-menu]")).not.toBeNull();
    expect(first.querySelector('[data-desk-file-menu="b.log"]')).not.toBeNull();
  });

  // Operator decision 2026-11-27 (mission-109): leaving is the sidebar's row and the recent-tab chord, and a new
  // conversation has no entry on screen, so the head carries neither; it reads Hide Bot's face, its name and where a
  // new post goes (Doop frame ①), and a count stands only while a thread counts.
  // Drawing ⑪ ①: the agent a new post goes to is the box's agent bar's, so the head no longer says it.
  it("draws Hide Bot's face in its head, and no agent words, 새 대화 or 나가기", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    const head = document.body.querySelector("[data-desk-chat-head]")!;
    expect(head.querySelector("[data-hide-bot-face]")).not.toBeNull();
    expect(head.querySelector("[data-desk-head-agent]")).toBeNull();
    expect(head.querySelectorAll("button")).toHaveLength(0);
  });

  // Contract B19 (drawing 01; operator decision 2026-12-10, thread #85; mission-168 frame 17): the head's counts are one
  // pill of the core's groups in the sidebar's order, the same threads stand as one `지금 n` list at 개요's top in that
  // order, and the pill brings the 개요 tab back at that top.
  // Operator 2026-12-22: 개요 with nothing going on leads back into what was talked about last.
  it("lists the three threads that moved last at 개요's top while nothing goes on, and gives the place to 지금 n once something does", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    const moved = Date.now();
    const row = (number: number, minutes: number) => ({ ...threadRowOf(thread(), 1), number, title: `post ${number}`, text: `post ${number}`, state: "done" as const, mark: "quiet" as const, unread: false, last_at_unix_ms: moved - minutes * 60_000 });
    const counts = { asking: 0, reads: 0, active: 0 };
    const section = { ...threadsOf(null, 1), rows: [row(3, 1), row(4, 90), row(5, 40), row(6, 5)], bots: [{ bot: "hide", unread: false, turn: false, more: false, listed: 4, outside: [], counts, desk: TALK, conversation: null, rows_rev: 1, parts: [], opened: { room: 4, automation: 0, outside: 0 }, outside_unread: false }], counts, asking: [], reads: [], active: [], asks: [] };
    await act(async () => useShellStore.setState({ deskThreads: section }));
    const listed = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-glance-recent] [data-desk-thread-row]")].map((line) => line.dataset.deskThreadRow);
    expect(listed()).toEqual(["3", "6", "5"]);
    await press("[data-desk-thread-row='6'] [data-desk-thread-row-open]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "threads", thread: 6 });
    await act(async () => useUiStore.getState().setDeskRoom(() => openBot(DESK_ROOM_CLOSED, "hide")));
    expect(document.body.querySelector("[data-desk-glance-recent-all]")?.textContent).toBe("All 4");
    await press("[data-desk-glance-recent-all]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "threads", thread: null });
    await act(async () => useUiStore.getState().setDeskRoom(() => openBot(DESK_ROOM_CLOSED, "hide")));
    const going = { ...counts, active: 1 };
    await act(async () => useShellStore.setState({ deskThreads: { ...section, rows: section.rows.map((one) => (one.number === 4 ? { ...one, state: "working" as const, mark: "going" as const } : one)), bots: [{ ...section.bots[0]!, counts: going }], counts: going, active: [4] } }));
    expect(document.body.querySelector("[data-desk-glance-recent]")).toBeNull();
    expect(document.body.querySelector("[data-desk-now-count] [data-desk-thread-row]")?.getAttribute("data-desk-thread-row")).toBe("4");
  });

  it("lists what goes on now under one `지금 n` at 개요's top, in the sidebar's order, and the head's pill brings it back", async ({ onTestFinished }) => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 15, 12) });
    onTestFinished(() => { vi.useRealTimers(); });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    expect(document.body.querySelector("[data-desk-head-now], [data-desk-now-group]")).toBeNull();
    const row = (number: number, over: Partial<DeskThreadRow>) => ({ ...threadRowOf(thread(), 1), number, title: `post ${number}`, text: `post ${number}`, ...over });
    const minutes = (count: number) => ({ last_at_unix_ms: Date.now() - count * 60_000, moved_at_unix_ms: Date.now() - count * 60_000 });
    const ask: DeskThreadAsk = { id: "desk:3:4", thread: 3, title: "post 3", since_unix_ms: Date.now() - 190_000, ask: { kind: "question", line: "PRD에 넣을까요?" }, bot: "hide", menu: { replies: 0, unread: false, running: 0 } };
    // Thread 4 is one the window holds no row of (past the section's live rows): the core counts it, and no line names it.
    await act(async () => useShellStore.setState({ deskThreads: {
      ...threadsOf(null, 1),
      rows: [
        row(3, { state: "asking", mark: "turn" }),
        row(5, { state: "done", mark: "done", unread: true, moved_at_unix_ms: Date.now(), preview: { kind: "text", text: "슬라이드를 12장으로 줄였어요. 표지는 그대로예요." }, summary: "12장으로 줄였어요" }),
        row(7, { state: "working", mark: "waiting", ...minutes(2), child_work: { sessions: [{ job: "j1", pane_id: "w1:p1", title: "화면 구현", agent_kind: "claude", mark: "going", started_at_unix_ms: 1 }, { job: "j2", pane_id: "w1:p2", title: "리뷰", agent_kind: "codex", mark: "going", started_at_unix_ms: 1 }] } }),
        row(8, { state: "waiting", wait: 2, mark: "waiting", ...minutes(9) }),
        row(9, { state: "stopped", mark: "unread", unread: true }),
      ],
      bots: [{ bot: "hide", unread: true, turn: true, more: false, listed: 6, outside: [], counts: { asking: 1, reads: 3, active: 2 }, desk: TALK, conversation: null, rows_rev: 1, parts: [], opened: { room: 0, automation: 0, outside: 0 }, outside_unread: false }],
      counts: { asking: 1, reads: 3, active: 2 }, asking: [3], reads: [4, 5, 9], active: [7, 8], asks: [ask],
    } }));
    expect(document.body.querySelector("[data-desk-head-now]")?.getAttribute("data-desk-head-now")).toBe("needs_you:1 done:3 working:2");
    const groups = [...document.body.querySelectorAll<HTMLElement>("[data-desk-now-group]")];
    expect(groups.map((group) => [group.dataset.deskNowGroup, [...group.querySelectorAll<HTMLElement>("[data-desk-thread-row]")].map((line) => line.dataset.deskThreadRow)]))
      .toEqual([["needs_you", ["3"]], ["done", ["9", "5"]], ["working", ["7", "8"]]]);
    expect(document.body.querySelector("[data-desk-now-count] h3")?.textContent).toBe("Now 6");
    const of = (thread: number, part: string) => document.body.querySelector<HTMLElement>(`[data-desk-thread-row='${thread}'] [data-desk-thread-row-${part}]`)?.textContent;
    expect([3, 5, 9, 7, 8].map((thread) => of(thread, "words"))).toEqual(["PRD에 넣을까요?", "12장으로 줄였어요", "The reply didn't finish", "화면 구현 1 more", "2 in line"]);
    expect([3, 5, 7].map((thread) => of(thread, "number"))).toEqual(["#3", "#5", "#7"]);
    expect([3, 5, 7, 8].map((thread) => of(thread, "end"))).toEqual(["3m", "Just now", "2m", "9m"]);
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-thread-row-action]")].map((one) => one.dataset.deskThreadRowAction)).toEqual(["retry", "cancel"]);

    // A thread opened from it stands in 스레드; the pill brings 개요 back, at its top however far it was scrolled, the
    // thread waiting in 스레드.
    await press("[data-desk-thread-row='5'] [data-desk-thread-row-open]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "threads", thread: 5, keyboard: null, box: "side" });
    await press("[data-desk-head-now]");
    const scroller = document.body.querySelector<HTMLElement>("[data-desk-glance-scroll]")!;
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "overview", thread: null, shelf: { thread: 5 } });
    scroller.scrollTop = 400;
    await press("[data-desk-head-now]");
    expect(scroller.scrollTop).toBe(0);
  });

  // Inventory R-181: 읽을 것 counts every thread with an answer to read, and the window is sent the rows of some; the
  // rest are listed on a press. What came from outside is in none of these groups, and its place's row says its answer.
  it("lists the threads to read past the rows it was sent, and says an outside answer on its place's row alone", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    const row = (number: number, over: Partial<DeskThreadRow> = {}) => ({ ...threadRowOf(thread(), 1), number, bot: "hide", title: `post ${number}`, text: `post ${number}`, state: "done" as const, mark: "done" as const, unread: true, last_at_unix_ms: number, ...over });
    const away = row(8, { source: "connection", opener: { kind: "connection", id: "c1", name: "Hermes" } });
    await act(async () => useShellStore.setState({ deskThreads: {
      ...threadsOf(null, 1), rows: [row(7), away], reads: [1, 2, 7, 8], counts: { asking: 0, reads: 4, active: 0 },
      bots: [{ bot: "hide", unread: true, turn: false, more: true, listed: 3, outside: [{ place: "connection", id: "c1", name: "Hermes", threads: 1, last_at_unix_ms: 8 }], outside_unread: true, counts: { asking: 0, reads: 3, active: 0 }, desk: TALK, conversation: null, rows_rev: 1, parts: [], opened: { room: 0, automation: 0, outside: 0 } }],
    } }));
    const listed = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-now-group='done'] [data-desk-thread-row]")].map((line) => line.dataset.deskThreadRow);
    const more = () => document.body.querySelector("[data-desk-glance-more='reads']")?.textContent ?? null;
    expect([listed(), more()]).toEqual([["7"], "2 more"]);
    expect(document.body.querySelector("[data-desk-outside-connection='c1']")?.textContent).toMatch(/^HHermesdisconnected · 1 · New answer.*post 8$/);
    threadCalls.answer = () => ({ ok: true, value: { rows: [row(7), row(2), row(1)], hits: [], next: null, rev: 1, unreadable: [] } });
    await press("[data-desk-glance-more='reads']");
    expect([listed(), more()]).toEqual([["7", "2", "1"], null]);
    expect(threadCalls.made.at(-1)).toMatchObject({ threads: { bot: "hide", place: "room", unread: true, from: null } });
  });

  // A core before that list counts outside threads among them too and pages its threads by number, its newest rows and some
  // older live ones sent. The room head and 개요 say the one number those rows give, at least so many, and reading on
  // lists every thread of the room, no outside one, with neither number moved.
  it("lists every thread an older core counts to read, the head and 개요 saying one number throughout", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    const row = (number: number, over: Partial<DeskThreadRow> = {}) => ({ ...threadRowOf(thread(), 1), number, bot: "hide", title: `post ${number}`, text: `post ${number}`, state: "done" as const, mark: "done" as const, unread: true, last_at_unix_ms: number, ...over });
    const all = Array.from({ length: 160 }, (_, at) => row(at + 1, at === 3 ? { source: "program", opener: { kind: "operator", from: "Muse" } } : {}));
    const toRead = all.filter((one) => one.number % 2 === 0);
    threadCalls.answer = (call) => {
      const rest = all.filter((one) => one.number < (call as { list: { before: number } }).list.before);
      return { ok: true, value: { rows: rest.slice(-50), more: rest.length > 50 } };
    };
    const counts = { asking: 0, reads: 80, active: 0 };
    await act(async () => useShellStore.setState({ deskThreads: {
      ...threadsOf(null, 1), rows: all.slice(-10), live_rows: toRead.filter((one) => one.number <= 150).slice(-20), reads: toRead.map((one) => one.number), counts,
      bots: [{ bot: "hide", unread: true, turn: false, more: true, counts }],
    } as unknown as DeskThreadsSection }));
    const listed = () => document.body.querySelectorAll("[data-desk-now-group='done'] [data-desk-thread-row]").length;
    const said = () => [document.body.querySelector<HTMLElement>("[data-desk-now-count]")?.dataset.deskNowCount, document.body.querySelector("[data-desk-head-now] [data-badge-part='done']")?.textContent];
    const more = () => document.body.querySelector("[data-desk-glance-more='reads']");
    expect([listed(), said(), more()?.textContent]).toEqual([25, ["25+", "25+"], "Show more"]);
    for (let presses = 0; presses < 4 && more(); presses += 1) {
      await press("[data-desk-glance-more='reads']");
      for (let pages = 0; pages < 6; pages += 1) await act(async () => undefined);
      expect(said()).toEqual(["25+", "25+"]);
    }
    expect([listed(), more(), document.body.querySelector("[data-desk-now-group='done'] [data-desk-thread-row='4']")]).toEqual([79, null, null]);
  });

  // Contract B19, inventory Q-4: the lasting conversation stands among them only while it calls the operator, by its bot's
  // name and with no number, and its line leads to the centre.
  it("stands the bot's conversation in 내 차례 by its name alone, leading to the centre's box", async ({ onTestFinished }) => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 15, 12) });
    onTestFinished(() => { vi.useRealTimers(); });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    const talk = 4_503_599_627_370_498;
    const conversation = { ...threadRowOf(thread(), 1), number: talk, bot: "hide", source: "conversation" as const, title: "Hide", text: "Hide", state: "asking" as const, mark: "turn" as const };
    const ask: DeskThreadAsk = { id: `desk:${talk}:4`, thread: talk, bot: "hide", title: "Hide", since_unix_ms: Date.now() - 180_000, ask: { kind: "bot", line: "메일을 보낼까요?" }, menu: { replies: 0, unread: false, running: 0 } };
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(null, 1), rows: [], counts: { asking: 1, reads: 0, active: 0 }, asking: [talk], asks: [ask], bots: [{ bot: "hide", conversation, unread: false, turn: true, counts: { asking: 1, reads: 0, active: 0 }, more: false, desk: TALK, rows_rev: 1, parts: [], listed: 0, opened: { room: 0, automation: 0, outside: 0 }, outside: [], outside_unread: false }] } }));
    const line = document.body.querySelector<HTMLElement>("[data-desk-thread-row]")!;
    expect(line.textContent).toBe("Hide3m메일을 보낼까요?");
    await press("[data-desk-thread-row] [data-desk-thread-row-open]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: null, box: "centre" });
  });

  // PRD Hide Bot 2 B10-B13, B15 (drawings ② and ③): a bot's room lists its own threads, each with where its sessions went
  // after its counts; that project's press filters the room through the core's lane, and a filter that leaves no thread
  // says so with the way back; a row's right-click holds drawing ③'s menu; the @ menu lists the room's bot's threads alone.
  const roomBot = (id: string, name: string): DeskBot => ({
    id, name, default: id === "hide", look: id === "hide" ? null : { animal: "cat", color: "teal" }, look_picked: false, photo: null, agent: "claude", model: null, effort: null,
    selection: { agent: "claude", model: null, effort: null }, project: null, words: "", memory: false, memory_problem: null, threads: 1, running: 0, profile: null, role: null, answer_style: "", talk_limit: 6,
  });
  const withBots = (lane: Partial<DeskSection["lane"]> = {}): DeskSection => ({ ...desk(), bots: [roomBot("hide", "Hide"), roomBot("b-rev", "리뷰")], lane: { ...desk().lane, ...lane } });
  // The core names a thread's projects and judges them gone: `api` is one Hide no longer lists.
  const ROOM_ROWS = [
    threadRowOf(thread([], { row: { projects: [{ id: "w-repo", label: "repo", gone: false }, { id: "w-api", label: "api", gone: true }] } }), 1),
    threadRowOf(thread([], { row: { number: 2, bot: "b-rev", title: "review it", text: "review it" } }), 1),
  ];
  // mission-135 bot-side-automation (operator 2026-12-07; mission-168 B73; round-3 정한 것 10): a row of the 자동화 tab opens
  // into its card in place; an automation opened inside the room (a reply's chip) stands its detail, the automation
  // screen's own, in that tab under `‹ 자동화 › <name>`, the room staying in front; its `편집` opens the form in a dialog over
  // the bot; deleted, the rows stand again.
  it("keeps the operator in the bot when an automation is opened in its room, its 편집 a dialog over the bot", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    const task = Array.from({ length: 12 }, (_, line) => `${line + 1}. 열린 PR을 모아 정리해 주세요.`).join("\n");
    const mine = { id: "a1", name: "매일 아침 PR 정리", task, schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: null, agent: { kind: "claude" }, running: false, done: false, unseen: 0, records: [], bot: { id: "hide" }, thread: { number: 2, bot: "hide", state: "done" }, method: { line: "gh로 열린 PR을 봐요", steps: ["gh pr list"], miss: "로그인이 풀리면 못 봄" } };
    const section = { items: [mine], unseen: 0 } as never;
    await act(async () => useShellStore.setState({ automations: section }));
    await render(withBots());
    await pressTab("automations");
    await press("[data-auto-row='a1'] [data-auto-row-press]");
    expect(document.body.querySelector("[data-auto-card='a1']"), "the row opens into its card in place").not.toBeNull();
    await act(async () => actions.openAutomation("a1", null, "bot"));
    expect(useUiStore.getState().screen?.kind).toBe("desk");
    const side = () => document.body.querySelector("[data-desk-automation-side='a1']");
    expect(side()?.querySelector("[data-desk-glance-crumb]")?.textContent).toContain("Automations");
    expect(side()?.querySelector("[data-automation-detail='a1'] [data-automation-detail-head] h1")?.textContent).toBe("매일 아침 PR 정리");
    // The right side leads back itself, so the detail draws no way back of its own; the long task starts folded.
    expect(side()?.querySelector("[data-automation-back]")).toBeNull();
    expect(side()?.querySelector("[data-automation-task]")?.className).toContain("line-clamp-4");
    // Its 지침 has its check method under it, and its head a line to its one thread (round-3 decision 26; 자동화 ⇄ 스레드).
    expect(side()?.querySelector("[data-automation-method]")?.textContent).toBe("How it checksgh로 열린 PR을 봐요gh pr listCouldn't check · 로그인이 풀리면 못 봄");
    expect(side()?.querySelector("[data-auto-thread-line='2']")?.textContent).toContain("This automation's thread #2");
    expect(document.body.querySelector("[data-desk-automations-tab]"), "the cards gave their place").toBeNull();
    await press("[data-automation-edit='a1']");
    const dialog = () => document.body.querySelector("[data-desk-glance-automation-dialog] [data-automation-form='edit'][data-automation-dialog='hide']");
    expect(dialog()).not.toBeNull();
    expect(useUiStore.getState().screen?.kind).toBe("desk");
    await press("[data-desk-glance-automation-dialog] [data-automation-cancel]");
    expect(dialog()).toBeNull();
    await press("[data-desk-glance-back]");
    expect(side()).toBeNull();
    expect(document.body.querySelector("[data-auto-row='a1']")).not.toBeNull();
    // Deleted while its detail stands, the rows stand again.
    await act(async () => actions.openAutomation("a1", null, "bot"));
    expect(side()).not.toBeNull();
    await act(async () => useShellStore.setState({ automations: { items: [], unseen: 0 } as never }));
    await settle();
    expect(side()).toBeNull();
    expect(useUiStore.getState().deskRoom.automation).toBeNull();
  });

  // The core gives four reasons (`DeskBotMemoryProblem`); the two over the bots' file say no more than that it could not be set up.
  it("says in words why a bot's memory is not kept, whichever reason the core gives", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    const said: (string | null | undefined)[] = [];
    for (const memory_problem of wireWords<DeskBotMemoryProblem>("DeskBotMemoryProblem")) {
      const shown = withBots();
      await render({ ...shown, bots: shown.bots.map((bot) => ({ ...bot, memory: true, memory_problem })) });
      await act(async () => actions.openBotSettings({ id: "hide" }));
      said.push(document.body.querySelector(`[data-bot-settings-memory-problem='${memory_problem}']`)?.textContent);
    }
    expect(said.map((words) => words?.includes("deskBots."))).toEqual([false, false, false, false]);
    expect(new Set(said).size).toBe(2);
  });

  it("warns that deleting this bot ends its own external connections", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    const connections = ["b-rev", "hide"].map((bot) => ({
      id: bot, name: bot, mode: { kind: "bot" as const, bot }, program: null, created_ms: 0,
      last_used_ms: 0, post_count: 0, agent_count: 0, mission_count: 0,
    }));
    await act(async () => useShellStore.setState({ access: { machine: "m", limit: 16, pending: [], invites: [], connections } }));
    await act(async () => actions.openBotSettings({ id: "b-rev" }));
    await press("[data-bot-settings-delete='true']");
    expect(document.querySelector("[data-bot-delete-connections]")?.textContent).toBe("Its 1 external connection is disconnected too");
    await act(async () => useShellStore.setState({ access: null }));
    expect(document.querySelector("[data-bot-delete-connections]")).toBeNull();
  });

  // Review round 1, S2 (mission-134 decision 7; mission-168): the settings opened over a folded panel, from the sidebar
  // tile's `봇 설정`, stand over it, and their `‹` and a save the core took leave the panel's tab standing, the core's fold
  // untouched until the panel's own `▯`.
  it("leaves the panel's tab standing when the settings opened over a folded panel go back or save", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots({ bot_sides: { hide: { glance_folded: true } } }));
    const unfolds = () => sent("desk_lane").filter((payload) => JSON.stringify(payload) === JSON.stringify({ glance_fold: { bot: "hide", folded: false } })).length;
    await act(async () => actions.openBotSettings({ id: "hide" }));
    expect(document.body.querySelector("[data-bot-settings='edit']")).not.toBeNull();
    await press("[data-desk-glance-back]");
    expect([useUiStore.getState().deskRoom.settings, unfolds(), document.body.querySelector("[data-desk-glance]") !== null]).toEqual([null, 0, true]);
    threadCalls.answer = (call) => ("bot_edit" in (call as DeskThreadCall) ? { ok: true, value: { bot: "hide" } } : call);
    await act(async () => actions.openBotSettings({ id: "hide" }));
    await press("[data-bot-settings-save]");
    await settle();
    expect([useUiStore.getState().deskRoom.settings, unfolds(), document.body.querySelector("[data-desk-glance]") !== null]).toEqual([null, 0, true]);
  });

  // Issue 4178: a start folder saved from the 파일 tab, or in another window, reaches the bot after its settings opened. They
  // show it at once, and saving another field leaves it as it is.
  it("follows a start folder saved while the settings stand, and a save of another field leaves it", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    threadCalls.answer = (call) => ("bot_edit" in (call as DeskThreadCall) ? { ok: true, value: { bot: "b-rev" } } : call);
    await act(async () => actions.openBotSettings({ id: "b-rev" }));
    const project = () => document.body.querySelector("[data-bot-settings-project]")?.textContent;
    expect(project()).toBe("Not set");
    await act(async () => {
      const name = document.body.querySelector<HTMLInputElement>("[data-bot-settings-name]")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(name, "검토");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const saved = withBots();
    await act(async () => useShellStore.setState({ desk: { ...saved, bots: saved.bots!.map((bot) => (bot.id === "b-rev" ? { ...bot, project: { id: "notes", name: "notes", gone: true } } : bot)) } }));
    expect(project()).toBe("notes");
    expect(document.body.querySelector<HTMLInputElement>("[data-bot-settings-name]")?.value, "what was typed stays").toBe("검토");
    await press("[data-bot-settings-save]");
    expect(threadCalls.made.at(-1)).toEqual({ bot_edit: { id: "b-rev", name: "검토" } });
  });

  // mission-181 with issue 4178: 답변 스타일 is a field of the settings like the others, the bot's newest until it is changed here.
  it("follows an answer style saved elsewhere while the settings stand, and saves it only once changed here", async () => {
    const saved = withBots();
    const styled = (answer_style: string): DeskSection => ({ ...saved, bots: saved.bots!.map((bot) => ({ ...bot, answer_style: bot.id === "b-rev" ? answer_style : "" })) });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(styled(""));
    threadCalls.answer = (call) => ("bot_edit" in (call as DeskThreadCall) ? { ok: true, value: { bot: "b-rev" } } : call);
    const type = (at: string, text: string) => act(async () => {
      const field = document.body.querySelector<HTMLInputElement | HTMLTextAreaElement>(at)!;
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")!.set!.call(field, text);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const style = () => document.body.querySelector<HTMLTextAreaElement>("[data-bot-settings-style-words]")!.value;
    const elsewhere = (words: string) => act(async () => useShellStore.setState({ desk: styled(words) }));

    await act(async () => actions.openBotSettings({ id: "b-rev" }));
    await type("[data-bot-settings-words]", "Reviews pull requests.");
    await elsewhere("반말로");
    expect(style()).toBe("반말로");
    await press("[data-bot-settings-save]");
    expect(threadCalls.made.at(-1)).toEqual({ bot_edit: { id: "b-rev", words: "Reviews pull requests." } });

    await act(async () => actions.openBotSettings({ id: "b-rev" }));
    await type("[data-bot-settings-style-words]", "짧게");
    await elsewhere("존댓말로");
    expect(style(), "what was typed stays").toBe("짧게");
    await press("[data-bot-settings-save]");
    expect(threadCalls.made.at(-1)).toEqual({ bot_edit: { id: "b-rev", answer_style: "짧게" } });
  });

  // Operator 2026-12-13: `⚙` stands in the room's head whatever the right shows, 개요 folded or a thread open, pressed
  // while the settings stand there, and pressed again closes them.
  it("keeps ⚙ in the room's head with 개요 folded and with a thread open, pressed while the settings stand, and a second press closes them", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots({ bot_sides: { hide: { glance_folded: true } } }));
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(null, 1), rows: ROOM_ROWS, bots: threadsOf(thread(), 1).bots } }));
    const gear = () => document.body.querySelector<HTMLElement>("[data-desk-chat-head] [data-desk-head-settings]");
    expect(document.body.querySelector("[data-desk-glance]"), "개요 is folded").toBeNull();
    expect(gear()?.getAttribute("aria-pressed")).toBe("false");
    await press("[data-desk-line='1'] [data-desk-line-open]");
    expect(useUiStore.getState().deskRoom.thread).toBe(1);
    expect(gear()?.getAttribute("aria-pressed")).toBe("false");
    await press("[data-desk-chat-head] [data-desk-head-settings]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: null, settings: { id: "hide" } });
    expect(document.body.querySelector("[data-bot-settings='edit']")).not.toBeNull();
    // Their `‹` names the tab under them, 스레드 here (mission-168 review).
    expect(document.body.querySelector("[data-bot-settings='edit'] [data-desk-glance-crumb]")?.textContent).toBe("ThreadsBot settings");
    expect(gear()?.getAttribute("aria-pressed")).toBe("true");
    await press("[data-desk-chat-head] [data-desk-head-settings]");
    expect(useUiStore.getState().deskRoom.settings).toBeNull();
    expect(document.body.querySelector("[data-bot-settings='edit']")).toBeNull();
    expect(gear()?.getAttribute("aria-pressed")).toBe("false");
  });

  // Mission-132 (operator 2026-12-05): the sidebar's `+` makes a bot in a window over the screen in front, the room's
  // right left as it was, with the same form; a save the core took closes it and brings the made bot's room forward.
  it("makes a new bot in a window over the screen in front, whose save brings the made bot's room forward", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots({ bot_sides: { hide: { glance_folded: false } } }));
    threadCalls.answer = (call) => ("bot_create" in (call as DeskThreadCall) ? { ok: true, value: { bot: "b-new" } } : call);
    await act(async () => actions.openBotCreate());
    expect(document.body.querySelector("[data-bot-create] [data-bot-settings='create']")).not.toBeNull();
    expect(useUiStore.getState().deskRoom.settings, "nothing stands at the room's right").toBeNull();
    await act(async () => {
      const name = document.body.querySelector<HTMLInputElement>("[data-bot-settings-name]")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(name, "크리에이터");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await press("[data-bot-settings-save]");
    await settle();
    expect(document.body.querySelector("[data-bot-create]")).toBeNull();
    expect(useUiStore.getState().deskRoom.bot).toBe("b-new");
  });

  // Review round 1, S3: a new bot's save answered after the operator closed its window moves nothing; the made bot
  // waits in the sidebar.
  it("leaves the room in front when a new bot's save is answered after its window closed", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots({ bot_sides: { hide: { glance_folded: true } } }));
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(null, 1), rows: ROOM_ROWS, bots: threadsOf(thread(), 1).bots } }));
    let give: (answer: unknown) => void = () => undefined;
    threadCalls.answer = (call) => ("bot_create" in (call as DeskThreadCall) ? new Promise((resolve) => { give = resolve; }) : call);
    await act(async () => actions.openBotCreate());
    await act(async () => {
      const name = document.body.querySelector<HTMLInputElement>("[data-bot-settings-name]")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(name, "크리에이터");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await press("[data-bot-settings-save]");
    await press("[data-bot-create] [data-slot='dialog-close']");
    expect(document.body.querySelector("[data-bot-create]")).toBeNull();
    await press("[data-desk-line='1'] [data-desk-line-open]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "hide", thread: 1, settings: null });
    const before = sent("desk_lane").length;
    await act(async () => give({ ok: true, value: { bot: "b-new" } }));
    await settle();
    expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "hide", thread: 1, settings: null });
    expect(sent("desk_lane")).toHaveLength(before);
  });

  // Mission-135 (Doop frames ④ ⑤): `인용해 말하기` stands where `대화창에 @로 넣기` stood and quotes the thread over its
  // bot room's box with the thread's band: its last reply with words, its first post while it has none; ✕ takes it out,
  // a second press replaces it, and the room's next post sends it ahead of its words, naming the thread it came from.
  it("quotes a thread over its room's box from its row's 인용해 말하기, its last reply or else its first post, and sends it with the next post", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(withBots());
    await act(async () => useShellStore.setState({ deskThreads: { ...threadsOf(null, 1), rows: ROOM_ROWS, bots: threadsOf(thread(), 1).bots } }));
    expect(await menuItems("[data-desk-thread-menu='1']")).toEqual(["open", "repeat", "read (off)", "unread (off)", "quote", "reference", "copy", "stop (off)", "cancel (off)", "delete"]);
    expect(document.body.querySelector("[data-menu-item='quote']")?.textContent).toBe("Quote in a new post");
    const band = () => document.body.querySelector<HTMLElement>("[data-desk-chat-drop] [data-desk-quote-band]");
    await press("[data-menu-item='quote']");
    await settle();
    expect(threadCalls.made.at(-1)).toEqual({ read: { thread: 1 } });
    expect(held(ROOM)?.quote).toEqual({ item: 1, who: null, at_ms: 0, line: "first post", thread: 1 });
    expect(band()?.dataset.deskQuoteThread).toBe("1");
    expect(band()?.textContent).toMatch(/^Thread quote · Me · \d\d:\d\dfirst post$/u);
    await press("[data-desk-chat-drop] [data-desk-quote-remove]");
    expect(band()).toBeNull();
    expect(held(ROOM)?.quote).toBeUndefined();

    const reply = (id: number, text: string): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
    body = thread([reply(2, "**둘 다** 아직 열려 있어요.\n나머지는 없어요."), { kind: "user", id: 3, text: "그래?", at_ms: 0, mentions: [] }, reply(4, "")]);
    await menuItems("[data-desk-thread-menu='1']");
    await press("[data-menu-item='quote']");
    await settle();
    expect(held(ROOM)?.quote).toEqual({ item: 2, who: "Hide", at_ms: 0, line: "둘 다 아직 열려 있어요.", thread: 1 });
    expect(band()?.dataset.deskQuoteBand).toBe("2");
    expect(document.activeElement?.closest("[data-desk-chat-drop]"), "the room's box takes the keyboard under its quote").not.toBeNull();

    await act(async () => setBox(ROOM, { text: "그럼 3580부터 고쳐 줘", mentions: [] }));
    const roomBox = document.body.querySelector<HTMLElement>("[data-desk-chat-drop] [data-desk-composer-input]")!;
    await act(async () => roomBox.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })));
    await settle();
    const [post] = posts() as { text: string; bot: string; thread?: number }[];
    expect(post!.text).toMatch(/^> \[Hide · \d\d:\d\d\]\(#thread-1-item-2\)\n> 둘 다 아직 열려 있어요\.\n\n그럼 3580부터 고쳐 줘$/u);
    expect(post).toMatchObject({ bot: "hide" });
    expect(post!.thread).toBeUndefined();
    expect(held(ROOM)?.quote).toBeUndefined();
    expect(band()).toBeNull();
  });

  // `스레드 지우기…` (operator 2026-12-03): the menu's last item asks once; with nothing it started running there is no
  // choice to make; a refusal is said in the question; once the core deleted it, its pane at the right closes.
  it("deletes a thread from its row's menu after one question, and closes its open pane", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([]));
    expect(useUiStore.getState().deskRoom.thread).toBe(1);
    const ask = async () => {
      await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
      await settle();
      const item = document.body.querySelector<HTMLElement>("[data-menu-item='delete']")!;
      expect(item.textContent).toBe("Delete thread…");
      await press("[data-menu-item='delete']");
    };
    await ask();
    const question = () => document.body.querySelector("[data-desk-thread-delete='1']");
    expect(question()?.textContent).toContain("This thread's conversation is deleted. This can't be undone.");
    expect(question()?.querySelectorAll("[data-desk-thread-delete-confirm]"), "one answer, as before").toHaveLength(1);
    await press("[data-desk-thread-delete-confirm]");
    await settle();
    expect(threadCalls.made.at(-1)).toEqual({ delete: { thread: 1, end_sessions: false } });
    expect(document.body.querySelector("[data-desk-thread-delete-failed]"), "the default answer refuses it").not.toBeNull();
    expect(useUiStore.getState().deskRoom.thread, "a refused delete leaves the pane").toBe(1);

    const answer = threadCalls.answer;
    threadCalls.answer = (call) => ("delete" in (call as DeskThreadCall) ? { ok: true, value: { thread: 1 } } : answer(call));
    await press("[data-desk-thread-delete-confirm]");
    await settle();
    expect(question()).toBeNull();
    expect(useUiStore.getState().deskRoom.thread).toBeNull();
  });

  // issue 3784 (Doop `스레드 지우기 선택 (12-08)`, design A, approved 12-08): while sessions the thread started
  // run, the question lists them with their marks and how many work now, and
  // offers `스레드만 지우기`, which has the keyboard, and `세션도 끝내기`, each one delete call.
  it.each([
    ["Delete thread only", false],
    ["End sessions too", true],
  ])("offers to end a thread's own sessions with it, and %s sends one delete", async (label, endSessions) => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    const ending = {
      sessions: [
        { pane_id: "w1:p2", title: "결제 로그 정리", mark: "going" as const, project: "shop-api", working: true },
        { pane_id: "w1:p3", title: "재현 테스트 추가", mark: "quiet" as const, project: "shop-api", working: false },
        { pane_id: "w1:p4", title: "빌드 기다리기", mark: "waiting" as const, project: "shop-api", working: true },
      ],
    };
    await render(desk(), undefined, thread([], { row: { running: 5, ending } }));
    await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    await settle();
    await press("[data-menu-item='delete']");
    const question = document.body.querySelector<HTMLElement>("[data-desk-thread-delete='1']")!;
    expect(question.textContent).toContain("This thread started 3 sessions");
    expect(question.querySelector("[data-desk-thread-ending-working]")?.textContent, "one at work, one waiting on its background job").toBe("Working 2");
    const listed = [...question.querySelectorAll<HTMLElement>("[data-desk-thread-ending-session]")];
    expect(listed.map((row) => row.dataset.deskThreadEndingSession)).toEqual(["w1:p2", "w1:p3", "w1:p4"]);
    expect(listed[2]!.textContent).toContain("working");
    expect(listed[0]!.textContent).toContain("working");
    expect(listed[1]!.className, "a session at rest is dimmed").toContain("opacity-");
    expect(question.querySelector("[data-desk-thread-ending-missions]")).toBeNull();
    const answers = [...question.querySelectorAll<HTMLButtonElement>("[data-desk-thread-delete-confirm]")];
    expect(answers.map((button) => button.textContent)).toEqual(["Delete thread only", "End sessions too"]);
    expect(document.activeElement, "Enter deletes the thread only").toBe(answers[0]);
    threadCalls.answer = () => ({ ok: true, value: { thread: 1 } });
    await act(async () => answers.find((button) => button.textContent === label)!.click());
    await settle();
    expect(threadCalls.made.filter((call) => "delete" in (call as DeskThreadCall))).toEqual([{ delete: { thread: 1, end_sessions: endSessions } }]);
    expect(document.body.querySelector("[data-desk-thread-delete='1']")).toBeNull();
  });

  it("says the sessions all rest when none of them works", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    // One finished and not read yet works no more than one at rest (review round 1, R6).
    const ending = {
      sessions: [
        { pane_id: "w1:p2", title: "결제 로그 정리", mark: "quiet" as const, project: "shop-api", working: false },
        { pane_id: "w1:p3", title: "재현 테스트 추가", mark: "done" as const, project: "shop-api", working: false },
      ],
    };
    await render(desk(), undefined, thread([], { row: { running: 2, ending } }));
    await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    await settle();
    await press("[data-menu-item='delete']");
    const question = document.body.querySelector<HTMLElement>("[data-desk-thread-delete='1']")!;
    expect(question.querySelector("[data-desk-thread-ending-resting]")?.textContent).toBe("All resting");
    expect(question.querySelector("[data-desk-thread-ending-working]")).toBeNull();
    expect(question.querySelector("[data-desk-thread-ending-missions]")).toBeNull();
  });

  // Review round 1 (R2): the thread is gone but a session did not end; the question stays and says so, and
  // `세션도 끝내기` again sends the same one call, which ends what is left.
  it("says when a session did not end, and ends it again from the same question", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    const ending = { sessions: [{ pane_id: "w1:p2", title: "결제 로그 정리", mark: "going" as const, project: "shop-api", working: true }] };
    await render(desk(), undefined, thread([], { row: { running: 1, ending } }));
    await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    await settle();
    await press("[data-menu-item='delete']");
    threadCalls.answer = () => ({ ok: false, code: "desk_thread_sessions_not_ended" });
    await press("[data-desk-thread-delete-confirm='sessions']");
    await settle();
    const failed = document.body.querySelector<HTMLElement>("[data-desk-thread-delete-failed]");
    expect(failed?.dataset.deskThreadDeleteFailed).toBe("sessions");
    expect(failed?.textContent).toBe("The thread is deleted, but some sessions did not end. Press End sessions too again.");
    expect(useUiStore.getState().deskRoom.thread, "the deleted thread's pane closes").toBeNull();
    threadCalls.answer = () => ({ ok: true, value: { thread: 1 } });
    await press("[data-desk-thread-delete-confirm='sessions']");
    await settle();
    expect(threadCalls.made.filter((call) => "delete" in (call as DeskThreadCall)).slice(-2)).toEqual([
      { delete: { thread: 1, end_sessions: true } },
      { delete: { thread: 1, end_sessions: true } },
    ]);
    expect(document.body.querySelector("[data-desk-thread-delete='1']")).toBeNull();
  });

  // Review round 1 (C8): an answer that comes after its question closed says nothing to the question asked now.
  it("leaves another thread's delete question as it is when an earlier delete answers late", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([]));
    const second = threadRowOf(thread([], { row: { number: 2, title: "second", text: "second" } }), 1);
    await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, rows: [...useShellStore.getState().deskThreads!.rows, second] } }));
    let late: (answer: unknown) => void = () => undefined;
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => ("delete" in (call as DeskThreadCall) && (call as { delete: { thread: number } }).delete.thread === 1 ? new Promise((done) => { late = done; }) : answer(call));
    const ask = async (number: number) => {
      await act(async () => { document.body.querySelector(`[data-desk-thread-menu='${number}']`)!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
      await settle();
      await press("[data-menu-item='delete']");
    };
    await ask(1);
    await press("[data-desk-thread-delete-confirm]");
    await act(async () => { document.body.querySelector<HTMLElement>("[data-desk-thread-delete='1'] button:not([data-desk-thread-delete-confirm])")!.click(); });
    await settle();
    await ask(2);
    expect(document.body.querySelector("[data-desk-thread-delete='2']")).not.toBeNull();
    await act(async () => late({ ok: false, code: "desk_thread_delete_unsaved" }));
    await settle();
    expect(document.body.querySelector("[data-desk-thread-delete='2']"), "the second question stays").not.toBeNull();
    expect(document.body.querySelector("[data-desk-thread-delete-failed]"), "the first thread's refusal is not said in it").toBeNull();
  });

  // Review round 2 (C8): the same thread asked again and confirmed again; the first press's late answer, a refusal or
  // a success, leaves the second press's question busy, and only its own answer closes it.
  it.each([
    ["refusal", { ok: false, code: "desk_thread_unsaved" }],
    ["success", { ok: true, value: { thread: 1 } }],
  ])("answers only the press a delete question waits on when the same thread is asked again (first press's %s)", async (_, first) => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([]));
    const waiting: ((answer: unknown) => void)[] = [];
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => ("delete" in (call as DeskThreadCall) ? new Promise((done) => { waiting.push(done); }) : answer(call));
    const askAndConfirm = async () => {
      await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
      await settle();
      await press("[data-menu-item='delete']");
      await press("[data-desk-thread-delete-confirm]");
    };
    const confirm = () => document.body.querySelector<HTMLButtonElement>("[data-desk-thread-delete-confirm]");
    await askAndConfirm();
    await act(async () => { document.body.querySelector<HTMLElement>("[data-desk-thread-delete='1'] button:not([data-desk-thread-delete-confirm])")!.click(); });
    await settle();
    await askAndConfirm();
    expect(waiting).toHaveLength(2);
    await act(async () => waiting[0]!(first));
    await settle();
    expect(document.body.querySelector("[data-desk-thread-delete='1']"), "the second question stays").not.toBeNull();
    expect(document.body.querySelector("[data-desk-thread-delete-failed]"), "with no refusal said in it").toBeNull();
    expect(confirm()?.disabled, "busy until its own answer").toBe(true);
    await act(async () => waiting[1]!({ ok: true, value: { thread: 1 } }));
    await settle();
    expect(document.body.querySelector("[data-desk-thread-delete='1']"), "its own answer closes it").toBeNull();
  });

  // Doop `가독성 (Slack처럼) 12-03` (ThreadMsg, FeedDivider `count`): the first post stands whole with `답글 N` under it;
  // every message stands at the left with its face, a writer's messages under five minutes apart grouped, and a model
  // change is a line between messages that ends a group. Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦: no line over the
  // tabs names the bot, its agent or its model; the reply box's agent bar names the agent.
  it("names the agent in the reply box's bar, not over the tabs, and draws the replies as grouped messages under the first post", async () => {
    const at = new Date(2026, 11, 3, 9, 0).getTime();
    const minute = 60_000;
    const reply = (id: number, ms: number): DeskItem => ({ kind: "reply", id, agent: "claude", text: `reply ${id}`, at_ms: ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
    const items: DeskItem[] = [
      reply(2, at + minute),
      reply(3, at + 2 * minute),
      { kind: "user", id: 4, text: "and this", at_ms: at + 20 * minute, mentions: [] },
      { kind: "model", id: 5, model: null, effort: null },
      reply(6, at + 21 * minute),
    ];
    await render(desk(), undefined, thread(items, { row: { replies: 3, origin: undefined } }));
    const top = document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-top]`)!;
    expect(top.previousElementSibling, "the tab strip is the thread's top").toBeNull();
    expect(top.textContent).not.toContain("Claude");
    expect(document.body.querySelector(`${OPEN} [data-desk-agent-bar] [data-desk-bar='agent']`)?.textContent).toContain("Claude Code");
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-count]`)?.textContent).toBe("3 replies");
    const messages = [...document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-message]`)].map((one) => `${one.dataset.deskMessage}${one.dataset.deskMessageGrouped ? "+" : ""}`);
    expect(messages, "first post, two replies a minute apart, my reply, then a reply past the model line").toEqual(["me", "bot", "bot+", "me", "bot"]);
    // The agent stands as the badge on the bot's face, never as words in a message's head.
    const firstReply = document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-message='bot']`)[0]!;
    expect(firstReply.querySelector("[data-bot-face-agent='claude']")).not.toBeNull();
    expect(firstReply.querySelector("[data-desk-message-head]")?.textContent).not.toContain("Claude");
  });

  // Mission-124 compaction-line: where the bot's agent compacted is no one's line between its messages, so the reply's
  // words after it stand under a new head.
  it("draws where the bot's agent compacted as a line between messages that ends the bot's message", async () => {
    const at = new Date(2026, 11, 3, 9, 0).getTime();
    const items: DeskItem[] = [{ kind: "reply", id: 2, agent: "claude", text: "앞 말. 뒷 말.", at_ms: at, state: "done", thought_ms: null, mentions: [], missions: [], compactions: [{ at: 9, before: 0, at_ms: at }], steps: {} }];
    await render(desk(), undefined, thread(items, { row: { replies: 1 } }));
    const line = document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-conversation-compaction]`);
    expect(line).toHaveLength(1);
    expect(line[0]!.textContent).toBe("Conversation summarized");
    expect(line[0]!.closest("[data-desk-message]")).toBeNull();
    const rows = [...document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-message], ${OPEN} [data-conversation-compaction]`)];
    expect(rows.map((one) => one.dataset.deskMessage ?? "divider")).toEqual(["me", "bot", "divider", "bot"]);
    expect(rows[1]!.textContent).toContain("앞 말.");
    expect(rows[3]!.textContent).toContain("뒷 말.");
    expect(rows[3]!.hasAttribute("data-desk-message-grouped")).toBe(false);
  });

  // docs/ui-behavior/voice-input.md: a thread's box dictates as the room's does, into its own words, under its own key.
  it("dictates into a thread's box, which the thread's words take and the room's box does not", async () => {
    const sent: string[] = [];
    const before = configureVoice({
      events: {
        voiceModelRead: () => (sent.push("voice_model_read"), true),
        voiceModelWarm: () => true,
        voiceModelDownload: () => true,
        voiceModelDownloadCancel: () => undefined,
        voiceStart: () => (sent.push("voice_start"), true),
        voiceStop: () => void sent.push("voice_stop"),
        voiceCancel: () => void sent.push("voice_cancel"),
      },
      sendAudio: () => undefined,
    });
    try {
      Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
      receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 1 } });
      await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
      await render(desk(), undefined, thread([], { row: { replies: 1 } }));
      await act(async () => actions.openDeskThread(1));
      await settle();
      const mic = document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [data-voice-button]")!;
      await act(async () => mic.click());
      await settle();
      const session = useVoiceStore.getState().session!;
      expect(session.box).toBe(REPLY);
      expect(document.body.querySelector("[data-hide-bot-thread='1'] [data-voice-bar='listening']")).not.toBeNull();
      await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session: session.id, text: "다크 모드도 해 줘", capped: false } }));
      await settle();
      expect(useUiStore.getState().deskBoxes[REPLY]?.draft.text).toBe("다크 모드도 해 줘");
      expect(useUiStore.getState().deskBoxes[ROOM]?.draft.text ?? "").toBe("");
      // The press started one session and sent nothing else of it.
      expect(sent.filter((kind) => kind !== "voice_model_read")).toEqual(["voice_start"]);
    } finally {
      // Handing the window's events back ends the box's session, which the still-drawn room shows.
      await act(async () => void configureVoice(before));
    }
  });

  // Operator 2026-12-03: a 내 차례 press opens its thread with the keyboard in the reply box, a waiting card above it.
  it("puts the keyboard in the reply box when a 내 차례 press opens the thread, under its waiting card", async () => {
    const card: DeskItem = { kind: "ask", id: 2, question: "Dark mode too?", choices: ["Yes", "No"], session: null, at_ms: 0, answer: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([card], { state: "asking", row: { mark: "turn" } }));
    const input = () => document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [data-desk-composer-input]")!;
    await act(async () => actions.deskCloseSession());
    await act(async () => actions.openDeskThread(1));
    await settle();
    expect(document.activeElement).toBe(input());
    expect(useUiStore.getState().deskRoom.keyboard, "the press is spent").toBeNull();
    const waiting = document.body.querySelector("[data-hide-bot-thread='1'] [data-desk-ask-card='waiting']")!;
    expect(waiting.compareDocumentPosition(input()) & Node.DOCUMENT_POSITION_FOLLOWING, "the card stands above the box").toBeTruthy();
  });

  // one-regular.html ①, operator 2026-12-07: a thread's one question is its own row, `확인할 것 · <question>`, as a
  // session's is (the 12-06 head over it is gone), and a press goes to it; while a session's question stands there the
  // box says the bot passes the answer on; the bot's own keeps the plain words.
  it("draws its one question as its own row with no head over it, and says the bot passes a session's answer on", async () => {
    const session: DeskThreadAsk = { id: "desk:1:2", thread: 1, title: "first post", since_unix_ms: 1, ask: { kind: "session", name: "fixer", pane_id: "w1:p2", line: "Move the flaky issue?" }, bot: "hide", menu: { replies: 0, unread: false, running: 0 } };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([], { state: "asking", row: { mark: "turn", mark_read: true }, question: session }));
    await act(async () => actions.openDeskThread(1));
    await settle();
    const tray = document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [data-desk-thread-asks]")!;
    expect(tray.querySelector("[data-tray-head]"), "one question has no head over it").toBeNull();
    const row = tray.querySelector<HTMLElement>("[data-desk-thread-ask-row='desk:1:2']")!;
    expect(row.querySelector("[data-desk-thread-ask-lead]")?.textContent).toBe("To check");
    expect(row.querySelector("[data-desk-thread-ask-words]")?.textContent).toContain("Move the flaky issue?");
    expect(row.querySelector("[data-desk-thread-ask]"), "the row itself is the press").not.toBeNull();
    const said = () => document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [aria-placeholder]")!.getAttribute("aria-placeholder");
    expect(said()).toBe("Write an answer and the bot passes it to that session");
    // with-hide/hide issue 3838: a session's call stands until its answer, so `×` does not put it away.
    expect(row.querySelector("[data-desk-thread-ask-dismiss]")).toBeNull();
    // The question the bot holds stands under the call, where `×` folds it.
    const own: DeskThreadAsk = { ...session, id: "desk:1:5", ask: { kind: "bot", line: "Which one?" } };
    await show(desk(), thread([], { state: "asking", row: { mark: "turn" }, question: session, heldQuestion: own }));
    const head = document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [data-desk-thread-asks-head]")!;
    expect(head.getAttribute("data-desk-thread-asks-head")).toBe("2");
    await act(async () => head.click());
    const dismissable = [...document.body.querySelectorAll("[data-hide-bot-thread='1'] [data-desk-thread-ask-dismiss]")].map((one) => one.getAttribute("data-desk-thread-ask-dismiss"));
    expect(dismissable).toEqual(["desk:1:5"]);

    await show(desk(), thread([], { state: "asking", row: { mark: "turn" }, question: { ...session, ask: { kind: "bot", line: "Which one?" } }, folds: true }));
    expect(said()).toBe("Keep going");
    expect(document.body.querySelector("[data-hide-bot-thread='1'] [data-desk-thread-ask-dismiss='desk:1:2']"), "the bot's own question folds").not.toBeNull();
    // A mission's question is its own card's over the box, never a second line in the tray.
    await show(desk(), thread([], { state: "asking", row: { mark: "turn" }, question: { ...session, ask: { kind: "mission", mission: "m1", title: "Ship it" } } }));
    expect(document.body.querySelector("[data-hide-bot-thread='1'] [data-desk-thread-ask-row]")).toBeNull();
  });

  // mission-135 running-tray-bot: the thread's agent's background work, the core's list on its row, stands in the one
  // tray over its box as a session's does (`ThreadAsks`), goes to where it started when pressed, and goes once it ends.
  it("lists what its agent still runs in the tray over its box, goes to where it started, and drops it once it ends", async () => {
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    const items: DeskItem[] = [
      { kind: "user", id: 2, text: "watch the tests", at_ms: 100, mentions: [] },
      { kind: "reply", id: 3, agent: "claude", text: "Watching them.", at_ms: 300, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    ];
    const running = { background: 1, background_rows: [{ id: "bg:b1", task: "pnpm test --watch", started_unix_ms: 150 }], subagents: 1, subagent_rows: [{ id: "bg:b2", kind: "Explore", task: "Find the cap", started_unix_ms: 200 }] };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread(items, { row: running }));
    await act(async () => actions.openDeskThread(1));
    await settle();
    const tray = () => document.body.querySelector<HTMLElement>("[data-hide-bot-thread='1'] [data-desk-thread-asks]");
    const line = tray()!.querySelector<HTMLElement>('[data-running-tray="folded"]')!;
    expect(line.querySelector("[data-running-counts]")?.textContent).toBe("Subagents 1 · Background 1");
    await act(async () => line.click());
    const rows = [...tray()!.querySelectorAll<HTMLElement>("[data-running-row]")];
    expect(rows.map((row) => [row.dataset.runningKind, row.querySelector("[data-subagent-row]")?.getAttribute("title")])).toEqual([
      ["subagent", "Explore · Find the cap"],
      ["background", "pnpm test --watch"],
    ]);
    // Started after the operator's message and before the reply was written: the message that asked for it.
    await act(async () => tray()!.querySelector<HTMLElement>('button[data-running-row="background:bg:b1"]')!.click());
    await settle();
    expect(shown.at(-1)?.getAttribute("data-scroll-anchor")).toBe("2");
    // The record said it ended: the core's list is empty and the line goes.
    await show(desk(), thread(items, { row: {} }));
    expect(document.body.querySelector("[data-hide-bot-thread='1'] [data-running-tray]")).toBeNull();
  });

  // Operator decision 2026-12-09, thread #66 (Doop IU3tK-WzHi page rDxwRPDU0I, frames 1, 4; mission-141 decision D-C):
  // the head's panel toggle opens the left with the thread's list beside the desk; a 볼 것 line opens its View, its ×
  // takes it off the list alone, and 볼 것's head shows them all as picture cards.
  it("opens the thread's list at the left from the head's panel toggle, and its lines and × act on it", async () => {
    const view = (id: string, seen: boolean): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "local", checkout: "/work/repo", path: `/work/repo/${id}.md`, url: null });
    const pull = { url: "https://github.com/o/r/pull/7", number: 7, title: "Fix", state: "pending" as const, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null, pane: "w1:p5" };
    const made = { outputs: [view("draft", false), view("notes", true)].map((output) => ({ ...output, project: "w-repo" })), pulls: [pull] };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([], { row: { made } }));
    const toggle = () => document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-toggle]`)!;
    expect(toggle().dataset.deskThreadToggle).toBe("closed");
    // Two Views and one pull request.
    expect(toggle().textContent).toBe("3");
    expect(document.body.querySelector("[data-thread-list]")).toBeNull();

    await press(`${OPEN} [data-desk-thread-toggle]`);
    expect(toggle().dataset.deskThreadToggle).toBe("open");
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-tool-column='list'] [data-thread-list]")).not.toBeNull();
    expect(document.body.querySelector(OPEN), "the thread stays at the right").not.toBeNull();
    expect([...document.body.querySelectorAll("[data-thread-list-group]")].map((group) => group.getAttribute("data-thread-list-group"))).toEqual(["views", "pulls"]);

    await press("[data-thread-list-view='draft'] [data-slot='row-overlay-button']");
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "output", id: "draft" });
    await press("[data-thread-list-view-close='notes']");
    expect(document.body.querySelector("[data-thread-list-view='notes']"), "taken off the list").toBeNull();
    expect(sent("view_layout"), "the View itself stays open").toEqual([]);

    await press("[data-thread-list-views-all]");
    expect(useUiStore.getState().deskRoom.left?.views).toBe(true);
    expect([...document.body.querySelectorAll("[data-desk-tab-panel] [data-thread-views-card]")].map((card) => card.getAttribute("data-thread-views-card"))).toEqual(["draft"]);
  });

  /** A mission the store holds, running, with nothing asked. */
  const missionOf = (id: string, extra: Partial<Mission> = {}): Mission => ({ ...blankMission(),
    id, title: "결제 모듈 정리", workspace_id: "w-repo", project: "/work/repo-home", checkout_path: "/work/repo-home", device_id: "local", status: "running", scope: "pr", cap: 4, exempt: false, strength: null,
    conductor: { pane_id: "w1:p5", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null,
    decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra,
  });
  /** The core's desk of thread 1 with one tab in front, a card's, which takes the keyboard in its area a frame later. */
  const deskInFront = (card: DetailItem) => act(async () => {
    const display = { id: "d1", tab_id: null, path: "", label: "card", kind: "card" as const, committed: null, preview: false, state: "open" as const, reason: null, card };
    const layout = { root: { area: { id: "a1", active: display.id, displays: [display] } }, active_area: "a1", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } };
    useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: { device_id: "local", path: "hide:desk/thread/1", thread: 1, layout, opened: 1, in_front_since: 0 } } });
    await new Promise((resolve) => requestAnimationFrame(resolve));
  });

  // Operator, thread #94, 2026-12-11 ("한 번에 열려야 한다"): the head's mission chip only opened the left at its line of the
  // list, the content standing empty for a second press there, and the PR chip did the same. Each opens what it names at
  // the thread's left at once, as its line of the list does, and the line of the tab the desk shows in front reads picked.
  it("opens the mission's map and the pull request's card at the thread's left at once from the head's chips, and picks the line of the tab in front", async () => {
    // The map and the card take the keyboard in their area once the desk shows them, which names the area by its id.
    vi.stubGlobal("CSS", { escape: (value: string) => value });
    const pull = { url: "https://github.com/o/r/pull/7", number: 7, title: "Fix", state: "pending" as const, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null, pane: "w1:p5" };
    const second = { ...pull, url: "https://github.com/o/r/pull/8", number: 8, title: "Docs" };
    const listing = { ...rest, missions: { items: [missionOf("mission-7")] }, navigator: { ...rest.navigator, workspaces: rest.navigator!.workspaces!.map((workspace) => ({ ...workspace, pull_requests: [{ url: pull.url, number: 7 }, { url: second.url, number: 8 }] })) } } as unknown as SnapshotRest;
    const made = (pulls: (typeof pull)[]) => thread([], { row: { missions: ["mission-7"], made: { outputs: [], pulls, missions: ["mission-7"] } } });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, made([pull]));
    await act(async () => useShellStore.setState({ rest: listing }));
    expect(useUiStore.getState().deskRoom.left, "the left starts folded").toBeNull();

    await press(`${OPEN} [data-desk-thread-chips] [data-mission-chip]`);
    expect(sent("desk_view_open").at(-1), "the map opens on the thread's desk").toMatchObject({ kind: "card", card: { kind: "mission", mission: "mission-7" }, thread: 1 });
    expect(useUiStore.getState().deskRoom.left, "the left shows the desk the map opens on").toMatchObject({ session: null, views: false });
    await deskInFront({ kind: "mission", mission: "mission-7" });
    const picked = () => [...document.body.querySelectorAll("[data-thread-list] [aria-current='true']")].map((line) => line.getAttribute("data-thread-list-mission") ?? line.getAttribute("data-thread-list-pull"));
    expect(picked(), "the mission's line reads picked").toEqual(["mission-7"]);

    await press(`${OPEN} [data-desk-thread-pulls] button`);
    expect(sent("desk_view_open").at(-1), "the card opens on the thread's desk").toMatchObject({ kind: "card", card: { kind: "pull_request", workspace_id: "w-repo", number: 7 }, thread: 1 });
    await deskInFront({ kind: "pull_request", workspace_id: "w-repo", number: 7 });
    expect(picked(), "the pull request's line reads picked").toEqual(["7"]);

    // Several pull requests: the mark every row draws lists them under it, the thread's list staying as it is, and a
    // pick opens that one's card.
    await show(desk(), made([pull, second]));
    const left = useUiStore.getState().deskRoom.left;
    await act(async () => document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-pulls] button`)!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
    expect([...document.body.querySelectorAll("[data-pr-list] [data-pr-list-item]")].map((item) => item.getAttribute("data-pr-list-item")), "in the row's order").toEqual(["7", "8"]);
    expect(useUiStore.getState().deskRoom.left, "the list under the mark moves nothing at the left").toEqual(left);
    await press("[data-pr-list-item='8']");
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "pull_request", workspace_id: "w-repo", number: 8 }, thread: 1 });
  });

  // Operator, thread #94, 2026-12-11: the mission's card over the thread's box and its end at the conversation's foot opened
  // the mission's map and its pull requests in the Workspace, leaving the thread. They open at the thread's left, as the
  // head's chips and the list's lines do.
  it("opens the map and the pull requests the thread's mission card and its end name at the thread's left, never leaving the room", async () => {
    const asks = missionOf("mission-7", { conductor: { ...missionOf("mission-7").conductor, thread: { thread: 1 } }, decision: "어느 쪽으로 갈까요?", question: { key: 1, why: null, options: ["A", "B"], recommend: null, node: null, asked_at_unix_ms: 1 }, asks: [{ kind: "decision", since_unix_ms: 1 }] });
    const node = { key: "a", title: "a", kind: "change", depends_on: [], status: "done", pr: 11, pr_state: "mergeable", prs: [{ number: 11, state: "mergeable", url: null }] } as unknown as Mission["nodes"][number];
    const ended = missionOf("mission-8", { status: "done", closed_at_unix_ms: 2, nodes: [node] });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([], { row: { asking_missions: ["mission-7"], missions: ["mission-7", "mission-8"], made: { outputs: [], pulls: [], missions: ["mission-7"] } } }));
    await act(async () => useShellStore.setState({ rest: { ...rest, missions: { items: [asks, ended] } } as unknown as SnapshotRest }));

    await press(`${OPEN} [data-thread-mission-ask='mission-7'] [data-thread-mission-open]`);
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "mission", mission: "mission-7" }, thread: 1 });
    await press(`${OPEN} [data-thread-mission-id='mission-8'] [data-thread-mission-report]`);
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "mission", mission: "mission-8" }, thread: 1 });
    await act(async () => document.body.querySelector<HTMLElement>(`${OPEN} [data-thread-mission-id='mission-8'] [data-thread-mission-pulls]`)!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
    await press("[data-thread-mission-pull='11']");
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "pull_request", workspace_id: "w-repo", number: 11 }, thread: 1 });
    expect(sent("detail_open").concat(sent("pr_open")), "nothing opens in the Workspace").toEqual([]);
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
  });

  // PRD mission-multi-repo B-27: a finished mission whose nodes work in be-a and fe-a lists each repository's #12 by its name,
  // and each opens in its own repository's project, never the home's #12.
  it("opens each repository's #12 a finished thread mission lists in that repository's project", async () => {
    const ref = (repo: string) => ({ repository: { host: "github", authority: "github.com", path: `acme/${repo}` }, number: 12, key: `github.com/acme/${repo}#12`, label: "#12", url: `https://github.com/acme/${repo}/pull/12`, checks_url: "", files_url: "" });
    const at = (key: string, repo: string) => ({ key, title: key, kind: "change", depends_on: [], status: "done", pr: 12, pr_state: "merged", repos: [{ key: repo }], prs: [{ number: 12, repo, state: "merged", url: ref(repo).url, reference: ref(repo) }] }) as unknown as Mission["nodes"][number];
    const project = (id: string, repo: string) => ({ id, label: repo, path: `/work/shop/${repo}`, device_id: "local", agent_scope: emptyScope(), pull_requests: [{ number: 12, url: ref(repo).url, reference: ref(repo), state: "merged" }], checkouts: [{ id: `c-${repo}`, workspace_id: id, path: `/work/shop/${repo}`, label: "main", is_primary: true, tabs: [], active_tab_id: null, strip: [] }] });
    const ended = missionOf("mission-9", { status: "done", closed_at_unix_ms: 2, nodes: [at("api", "be-a"), at("login", "fe-a")], repos: [
      { key: "shop", label: "shop", root: "/work/shop", git: false, worked: false },
      { key: "be-a", label: "be-a", root: "/work/shop/be-a", git: true, workspace_id: "w-be", worked: true },
      { key: "fe-a", label: "fe-a", root: "/work/shop/fe-a", git: true, workspace_id: "w-fe", worked: true },
    ] });
    const navigator = { ...rest.navigator!, workspaces: [...rest.navigator!.workspaces!, project("w-be", "be-a"), project("w-fe", "fe-a")] };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([], { row: { missions: ["mission-9"], made: { outputs: [], pulls: [], missions: [] } } }));
    await act(async () => useShellStore.setState({ rest: { ...rest, navigator, missions: { items: [ended] } } as unknown as SnapshotRest }));
    await act(async () => document.body.querySelector<HTMLElement>(`${OPEN} [data-thread-mission-id='mission-9'] [data-thread-mission-pulls]`)!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
    const items = [...document.body.querySelectorAll<HTMLElement>("[data-thread-mission-pull='12']")];
    expect(items.map((item) => item.querySelector("[data-pr-mark]")?.textContent?.trim())).toEqual(["be-a #12", "fe-a #12"]);
    await act(async () => items[1]!.click());
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "pull_request", workspace_id: "w-fe", number: 12 } });
  });

  // PRD mission-multi-repo B-27: a finished mission's pull request with no address opens only in its own repository's
  // project row; fe-a's #12 beside the home's #12, with fe-a held by no row, opens nothing rather than the home's #12.
  it("opens a finished mission's url-less pull request only in its own repository, never the home's of the same number", async () => {
    const node = (key: string, repo: string) => ({ key, title: key, kind: "change", depends_on: [], status: "done", pr: 12, pr_state: "mergeable", repos: [{ key: repo }], prs: [{ number: 12, repo, state: "mergeable", url: null }] }) as unknown as Mission["nodes"][number];
    const repos = [{ key: "repo", label: "repo", root: "/repo", git: true, workspace_id: "w-repo", worked: true }, { key: "fe-a", label: "fe-a", root: "/repo/fe-a", git: true, worked: true }];
    const ended = missionOf("mission-8", { status: "done", closed_at_unix_ms: 2, repos, nodes: [node("api", "repo"), node("login", "fe-a")] } as Partial<Mission>);
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([], { row: { missions: ["mission-8"], made: { outputs: [], pulls: [], missions: [] } } }));
    await act(async () => useShellStore.setState({ rest: { ...rest, missions: { items: [ended] } } as unknown as SnapshotRest }));
    const menu = async () => act(async () => document.body.querySelector<HTMLElement>(`${OPEN} [data-thread-mission-id='mission-8'] [data-thread-mission-pulls]`)!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
    const opened = () => sent("desk_view_open").filter((event) => (event as { card?: { kind?: string } }).card?.kind === "pull_request").length;
    await menu();
    await press("[data-thread-mission-pull='12'][title='login']");
    expect(opened(), "fe-a's #12 has no row: nothing opens, not the home's #12").toBe(0);
    await menu();
    await press("[data-thread-mission-pull='12'][title='api']");
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "pull_request", workspace_id: "w-repo", number: 12 }, thread: 1 });
  });

  it("keeps a message to the bot separate from the written answer to a gate above it", async () => {
    const one = missionOf("mission-7");
    const gate = {
      ...one, conductor: { ...one.conductor, thread: { thread: 1 } }, decision: "배치를 확인해 주세요",
      question: { key: 4, why: null, options: ["Go on", "Something to fix"], recommend: null, node: "screen", asked_at_unix_ms: 1 },
      nodes: [{ key: "screen", title: "Layout", gate: { state: "open", ask: 4 } } as Mission["nodes"][number]],
      asks: [{ kind: "decision" as const, since_unix_ms: 1 }],
    };
    setReplyDraft("기다려 줘");
    await render(desk(), undefined, thread([], { row: { asking_missions: [gate.id], missions: [gate.id] } }));
    await act(async () => useShellStore.setState({ rest: { ...rest, missions: { items: [gate] } } as unknown as SnapshotRest }));
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(posts().at(-1)).toMatchObject({ thread: 1, text: "기다려 줘" });
    expect(sent("mission_answer")).toEqual([]);
    const input = document.body.querySelector<HTMLInputElement>(`${OPEN} [data-thread-mission-ask] [data-mission-answer-input]`)!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "버튼 위치 고쳐 주세요");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    expect(sent("mission_answer")).toEqual([{ mission: gate.id, key: 4, text: "버튼 위치 고쳐 주세요" }]);
    expect(posts()).toHaveLength(1);
  });

  // mission-149, the operator's thread 105: an answer to the mission stood at the conversation's foot below every later
  // reply. It is the core's item now, drawn as one line where it was given; the bot's reply after it stands after it, and a
  // press opens the mission's map at the thread's left, at the question's node.
  it("draws the operator's answer to a mission as one line where it was given, and a press opens the map at its question's node", async () => {
    const answered = missionOf("mission-148", { nodes: [{ key: "rail", title: "목록 열" } as unknown as Mission["nodes"][number]] });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([
      { kind: "reply", id: 2, agent: "claude", text: "미션이 물어요", at_ms: 1, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
      { kind: "mission_answer", id: 3, mission: "mission-148", question: "목록 열이 끌 때 어떻게 따라올까요?", answer: "실시간으로 따라오게", option: 1, key: 2, node: "rail", at_ms: 2 },
      { kind: "reply", id: 4, agent: "claude", text: "답을 받았어요", at_ms: 3, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    ], { row: { missions: ["mission-148"] } }));
    await act(async () => useShellStore.setState({ rest: { ...rest, missions: { items: [answered] } } as unknown as SnapshotRest }));
    const chat = document.body.querySelector(`${OPEN} [data-desk-chat]`)!;
    const text = chat.textContent ?? "";
    expect([text.indexOf("미션이 물어요"), text.indexOf("M148 asked:"), text.indexOf("답을 받았어요")].every((at, index, all) => at >= 0 && (index === 0 || at > all[index - 1]!)), text).toBe(true);
    const line = chat.querySelector("[data-desk-item='mission_answer']")!;
    expect(line.textContent).toBe("M148 asked: 목록 열이 끌 때 어떻게 따라올까요? → Me: 실시간으로 따라오게 · View map");
    expect(line.getAttribute("data-mission-answer-state"), "the mission no longer holds it").toBe("settled");
    expect(document.body.querySelector("[data-thread-mission-foot]"), "nothing stands apart at the foot").toBeNull();
    await press(`${OPEN} [data-desk-item='mission_answer'] [data-mission-answer-open]`);
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "mission", mission: "mission-148" }, thread: 1 });
    expect(useUiStore.getState().missionPick).toEqual({ mission: "mission-148", node: "rail" });
  });

  // Operator, thread #94, 2026-12-11: with thread 1 open, a press on thread 2's PR mark or its sessions' line opened what
  // it named beside thread 1. It brings thread 2 to the right, as a press on its bar does, and opens it at thread 2's left,
  // thread 1 keeping the left it had.
  it("brings another row's thread to the right on a press on its PR mark or its sessions' line, opening that at its left, the open thread keeping its own", async () => {
    const pull = { url: "https://github.com/o/r/pull/7", number: 7, title: "Fix", state: "pending" as const, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null, pane: "w1:p5" };
    const listing = { ...rest, navigator: { ...rest.navigator, workspaces: rest.navigator!.workspaces!.map((workspace) => ({ ...workspace, pull_requests: [{ url: pull.url, number: 7 }] })) } } as unknown as SnapshotRest;
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    const second: DeskThreadRow = { ...threadRowOf(thread(), rev), number: 2, made: { outputs: [], pulls: [pull] }, child_work: { sessions: [{ job: "job-p5", pane_id: "w1:p5", title: "fixer", agent_kind: "claude", mark: "going", started_at_unix_ms: 1 }] } };
    await act(async () => useShellStore.setState({ rest: listing, deskThreads: { ...threadsOf(body, rev), rows: [threadRowOf(body!, rev), second] } }));
    await settle();
    await press(`${OPEN} [data-desk-thread-toggle]`);
    const first = useUiStore.getState().deskRoom.left;
    expect(first, "thread 1's left stands on its list").not.toBeNull();

    await press("[data-desk-line-pr='2'] button");
    expect(useUiStore.getState().deskRoom.thread, "thread 2 at the right").toBe(2);
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "card", card: { kind: "pull_request", number: 7 }, thread: 2 });

    await press("[data-desk-line='1'] [data-desk-line-open]");
    expect(useUiStore.getState().deskRoom.left, "thread 1's left as it left it").toEqual(first);
    await press("[data-desk-thread-child-session='w1:p5']");
    expect(useUiStore.getState().deskRoom.thread).toBe(2);
    expect(useUiStore.getState().deskRoom.left?.session?.pane, "the session at thread 2's left").toBe("w1:p5");

    await press("[data-desk-line='1'] [data-desk-line-open]");
    expect(useUiStore.getState().deskRoom.left).toEqual(first);
  });

  // Operator, thread #94, 2026-12-11: a list with no line stood as an empty column beside the desk.
  it("draws no list column while the thread's list holds no line, and the column again at its kept width once one comes", async () => {
    const view: DeskOutput = { id: "draft", kind: "doc", label: "draft.md", thumb: null, seen: false, pr_state: null, device_id: "local", checkout: "/work/repo", path: "/work/repo/draft.md", url: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    await act(async () => useShellStore.setState({ desk: { ...desk(), lane: { view_width: null, session_width: null, list_width: 320 } } }));
    await press(`${OPEN} [data-desk-thread-toggle]`);
    expect(useUiStore.getState().deskRoom.left, "the left is open").not.toBeNull();
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-tool-column]")).toBeNull();
    // Nothing stands at the left to pick a file from: the desk says the thread opened nothing yet.
    expect(document.body.querySelector("[data-desk-panel-empty]")?.textContent).toBe("Nothing is open in this thread yet");
    expect(sent("desk_lane"), "the column's width and fold stay the operator's").toEqual([]);

    await show({ ...desk(), lane: { view_width: null, session_width: null, list_width: 320 } }, thread([], { row: { made: { outputs: [{ ...view, project: "w-repo" }], pulls: [] } } }));
    const column = document.body.querySelector<HTMLElement>("[data-desk-tab-panel] [data-desk-tool-column='list']");
    expect(column?.querySelector("[data-thread-list-view='draft']")).not.toBeNull();
    expect(column?.getAttribute("data-desk-list-column")).toBe("list");
    expect(Number.parseFloat(column!.style.width), "the width the core kept").toBe(320);
  });

  // mission-135 tray-views (Doop 볼 것 더 잘 보이게 ⑥): the Views the thread's sessions opened that the operator has not
  // looked at stand as 볼 것 in the tray over its box, read from the list its head's `뷰 N` chip gathers, and a row
  // opens its View as that chip's row does.
  // Verify round 2 of mission-135, V2-1: the View is a page the core lists in the thread's made while the session's card, past
  // its newest, no longer does; it opens by its id all the same.
  it("lists its sessions' Views not looked at as 볼 것 over its box, the head chip's rows, and opens one from its row", async () => {
    const view = (id: string, seen: boolean): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "local", checkout: "/work/repo", path: `/work/repo/${id}.md`, url: null });
    const page = (id: string, seen: boolean): DeskOutput => ({ ...view(id, seen), kind: "page", label: `${id}.md`, path: null, url: `https://example.org/${id}` });
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "writer", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "done", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [view("notes", true)], joined: false, reason: null, failure: null, ask: null,
      mark: "quiet", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    const jobs = { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE };
    // What its sessions made is the core's, on the thread's row (`made.rs`): the head's chip and the tray read it alike.
    const made = (outputs: DeskOutput[]) => ({ outputs: outputs.map((output) => ({ ...output, project: "w-repo" })) });
    const items: DeskItem[] = [{ kind: "job", id: 2, job_id: "intent-1" }];
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => useShellStore.setState({ deskJobs: jobs }));
    await render(desk(), undefined, thread(items, { row: { made: made([page("draft", false), view("notes", true)]) } }));
    await act(async () => useShellStore.setState({ deskJobs: jobs }));
    const head = () => document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-asks] [data-tray-views-head]`);
    // One View is its own row (one-regular.html ①): its name, and a press opens it at once.
    expect(head()?.textContent).toBe("To look at·draft.md");
    // The head's panel toggle wears the green dot for it, the views chip being gone (operator decision 2026-12-09, thread #66).
    expect(document.body.querySelector(`${OPEN} [data-desk-views]`)).toBeNull();
    expect(document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-toggle]`)?.dataset.deskThreadToggleDot).toBe("look");
    await act(async () => head()!.click());
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "output", id: "draft" });
    // Looked at: the line goes.
    await act(async () => useShellStore.setState({ deskThreads: threadsOf(thread(items, { row: { made: made([page("draft", true), view("notes", true)]) } }), 9) }));
    expect(head()).toBeNull();
  });

  it("lists only the room's bot's threads in its @ menu (B15)", async () => {
    const threadsListed = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-mention-thread]")].map((one) => one.dataset.deskMentionThread);
    setBox(ROOM, { text: "@", mentions: [] });
    setBox(botBox("b-rev"), { text: "@", mentions: [] });
    await render(withBots(), { sessions: [], projects: [], threads: [{ number: 1, title: "first post", state: "done", bot: "hide", text: "" }, { number: 2, bot: "b-rev", title: "review it", state: "done", text: "" }] });
    expect(threadsListed()).toEqual(["1"]);
    await act(async () => useUiStore.getState().setDeskRoom((now) => openBot(now, "b-rev")));
    await settle();
    expect(threadsListed()).toEqual(["2"]);
  });

  const menuItems = async (selector: string) => {
    await act(async () => { document.body.querySelector(selector)!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    await settle();
    return [...document.body.querySelectorAll<HTMLElement>("[data-menu-item]")].map((item) => `${item.dataset.menuItem}${item.hasAttribute("data-disabled") ? " (off)" : ""}`);
  };

  // PRD Hide Bot 2 B12, B14 (drawings ③ and ⑥): a post's right-click copies or quotes it; the quote waits over the box
  // with ✕, goes ahead of the reply's words as a Markdown quote, and the quote block of the sent reply finds the post.
  it("quotes a reply over the box, sends the quote ahead of the words, and lights the quoted post from the sent quote (B12, B14)", async () => {
    // A test window lays nothing out, so it has no scrolling into view of its own.
    Element.prototype.scrollIntoView = vi.fn();
    const reply: DeskItem = { kind: "reply", id: 3, agent: "claude", text: "**6개 중 1개**가 빠졌어요.\n나머지는 있어요.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    await render(desk(), undefined, thread([reply]));
    expect(await menuItems("[data-desk-post-menu='3']")).toEqual(["quote", "copy"]);
    await press("[data-menu-item='quote']");
    expect(held(REPLY)?.quote).toEqual({ item: 3, who: "Hide", at_ms: 0, line: "6개 중 1개가 빠졌어요." });
    expect(document.body.querySelector("[data-desk-quote-band='3']")?.textContent).toContain("6개 중 1개가 빠졌어요.");
    await press("[data-desk-quote-remove]");
    expect(document.body.querySelector("[data-desk-quote-band]")).toBeNull();

    await menuItems("[data-desk-post-menu='3']");
    await press("[data-menu-item='quote']");
    setReplyDraft("이걸로 문장까지 써 줘");
    await settle();
    await act(async () => replyBox().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })));
    await settle();
    const [sentReply] = posts() as { text: string }[];
    expect(sentReply!.text).toMatch(/^> \[Hide · \d\d:\d\d\]\(#item-3\)\n> 6개 중 1개가 빠졌어요\.\n\n이걸로 문장까지 써 줘$/u);
    expect(held(REPLY)?.quote).toBeUndefined();

    await show(desk(), thread([reply, { kind: "user", id: 4, text: sentReply!.text, at_ms: 0, mentions: [] }]));
    await press("[data-desk-quote='3']");
    expect(document.body.querySelector("[data-scroll-anchor='3']")?.getAttribute("data-desk-quoted")).toBe("true");
    expect(document.body.querySelector("[data-scroll-anchor='4'] [data-desk-item='user']")?.textContent).toContain("이걸로 문장까지 써 줘");

    // Review round 1 (C7): a reply quoting the first post finds it at the head.
    await show(desk(), thread([{ kind: "user", id: 5, text: "> [나 · 09:00](#item-1)\n> first post\n\n이어서", at_ms: 0, mentions: [] }]));
    await press("[data-desk-quote='1']");
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-first='1']`)?.getAttribute("data-desk-quoted")).toBe("true");
  });

  // The operator's ask (mission-132): a thread row's menu holds a session row's `이름·ID 복사`, which copies the thread in a
  // session reference's shape, `@<bot> #<n> <title> (thread <n>, device <id>)`, the address an agent gives to
  // `hide thread read <n> --device <id>`: the machine it names is this window's core's, never a device's it shows.
  it("copies a thread as a reference from its row's 이름·ID 복사, the address hide thread read takes", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([]));
    const rest = useShellStore.getState().rest!;
    await act(async () => useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator, devices: [{ id: "mini", kind: "remote" }, { id: "mac-node", kind: "local" }] } } as never }));
    const copied = vi.spyOn(actions, "copyText").mockResolvedValue(true);
    await act(async () => { document.body.querySelector("[data-desk-thread-menu='1']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    await settle();
    const item = document.body.querySelector<HTMLElement>("[data-menu-item='reference']")!;
    expect(item.textContent).toBe("Copy name and ID");
    await act(async () => item.click());
    expect(copied).toHaveBeenCalledWith(expect.stringMatching(/^@\S.* #1 first post \(thread 1, device mac-node\)$/u), "thread reference");
    copied.mockRestore();
  });

  // final.html ⑥⑦ (operator 2026-12-05): no session tabs; the head's second row starts with `작업공간 ↗`, led by one
  // status mark per session the thread started that still stands, the list under the marks naming each with its state,
  // and a session pressed there, by its chip or its line, opens at the room's left (operator decision 2026-12-09).
  describe("a thread's way to its sessions", () => {
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "asker", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
      mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    // A second session asks the operator in the same tab; a third ended, and stands nowhere.
    const answering: DeskJob = { ...card, id: "intent-2", pane_id: "w1:p6", title: "tester", activity: "asking", mark: "turn" };
    const ended: DeskJob = { ...card, id: "intent-3", pane_id: "w1:p7", title: "gone", state: "closed", mark: null };
    const jobs = [card, answering, ended];
    const asker = { pane_id: "w1:p5", name: "asker", agent_kind: "claude", mark: "going" as const };
    const focused = () => sent("focus_pane").map((payload) => (payload as { pane_id: string }).pane_id);
    beforeEach(async () => {
      await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
      await act(async () => useShellStore.setState({ deskJobs: { jobs, workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
      await render(desk(), undefined, thread([{ kind: "job", id: 2, job_id: "intent-1" }, { kind: "job", id: 4, job_id: "intent-2" }, { kind: "job", id: 5, job_id: "intent-3" }, { kind: "reply", id: 3, agent: "claude", text: "@session(w1:p5 asker)이 물어요.", at_ms: 0, state: "done", thought_ms: null, mentions: [asker], missions: [], steps: {} }]));
      await act(async () => useShellStore.setState({ deskJobs: { jobs, workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
      await act(async () => useShellStore.setState({ agents: [
        { pane_id: "w1:p5", identity_label: "asker", agent_kind: "claude", mark: "going", status_code: "working", state: { working: true, asking: false } },
        { pane_id: "w1:p6", identity_label: "tester", agent_kind: "claude", mark: "turn", status_code: "question", state: { working: false, asking: true } },
      ] as never }));
    });
    const chip = (name: string) => act(async () => [...document.body.querySelectorAll<HTMLElement>(`${OPEN} button[data-desk-session-chip]`)].find((one) => one.dataset.deskSessionChip === name)!.click());

    it("draws a mark for each session in its head, and leads to its first session's pane, or its own tab once it has one", async () => {
      // One row, the session tabs gone: the panel toggle, the number and title, the way to the Workspace and ✕ (operator decision 2026-12-09, thread #66).
      expect(document.body.querySelector(`${OPEN} [data-desk-thread-tab], ${OPEN} [role=tablist]`)).toBeNull();
      expect(document.body.querySelector(`${OPEN} [data-desk-thread-title]`)?.textContent).toBe("first post#1");
      expect(document.body.querySelectorAll(`${OPEN} [data-desk-thread-head-row]`)).toHaveLength(1);
      expect(document.body.querySelector(`${OPEN} [data-desk-thread-head-row='1'] [data-desk-thread-toggle]`)).not.toBeNull();
      // The two sessions standing, in the order the thread started them, each with its sidebar row's mark, named as one.
      const marks = () => document.body.querySelector<HTMLElement>("[data-desk-thread-workspace] [data-desk-thread-workspace-marks]")!;
      expect([...marks().querySelectorAll("[data-desk-thread-workspace-mark]")].map((mark) => [mark.getAttribute("data-desk-thread-workspace-mark"), mark.getAttribute("data-mark")])).toEqual([["intent-1", "going"], ["intent-2", "turn"]]);
      expect(marks().getAttribute("aria-label")).toMatch(/^2 sessions, 1 working: asker.*, tester/);
      // No tab holds the thread: `작업공간 ↗` goes to its first session's pane.
      await press("[data-desk-thread-workspace-open]");
      expect(focused()).toEqual(["w1:p5"]);
      const now = useShellStore.getState().rest!;
      const [project] = now.navigator!.workspaces!;
      const [fix, home] = project!.checkouts;
      const groups = { selected: null, drafts: [], groups: [{ id: null, name: null, tabs: [] }, { id: "g1", name: "Hide Bot", tabs: ["t-thread"], role: "desk" as const, bot: null, threads: [{ thread: 1, tab_id: "t-thread" }] }] };
      const tabs = [{ id: "t-thread", workspace_id: "w1", checkout_id: "c-fix", label: null, empty: false, delegated: false, panes: [{ id: "w1:p6" }, { id: "w1:p5" }] }];
      await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
      await act(async () => useShellStore.setState({ rest: { ...now, navigator: { ...now.navigator!, workspaces: [{ ...project!, checkouts: [{ ...fix!, tabs, agent_groups: groups }, home!] }] } } as SnapshotRest }));
      // Its tab now stands: `작업공간 ↗` brings that tab in front.
      await press("[data-desk-thread-workspace-open]");
      expect(sent("focus_tab")).toEqual([expect.objectContaining({ workspace_id: "w-repo", checkout_id: "c-fix", tab_id: "t-thread" })]);
    });

    it("names each session in the list its marks open, whose line opens that session's terminal at the left", async () => {
      await press("[data-desk-thread-workspace-marks]");
      const lines = [...document.body.querySelectorAll<HTMLElement>("[data-desk-thread-session]")];
      // Each says its state in the task list's own words (final.html ⑦, operator 2026-12-06), never a mark's (조용함, 재움).
      expect(lines.map((line) => [line.dataset.deskThreadSession, line.querySelector("[data-mark]")?.getAttribute("data-mark"), line.textContent])).toEqual([
        ["intent-1", "going", "askerWorking"],
        ["intent-2", "turn", "testerNeeds You"],
      ]);
      // A session's line opens it at the room's left on its terminal, the thread staying at the right, no pane focused in
      // the Workspace (operator decisions 2026-12-09, thread #66, and 2026-12-11, thread #94).
      await act(async () => lines[1]!.click());
      expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 1, left: { session: { pane: "w1:p6", terminal: true } } });
      expect(focused()).toEqual([]);
    });

    it("opens a session at the left from its chip in the replies", async () => {
      await chip("asker");
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 1, left: { session: { pane: "w1:p5", terminal: true } } });
      expect(focused()).toEqual([]);
    });

    // A session's row in the thread's list opens it on its terminal too, its conversation a press of `터미널 ⌘J` away
    // (operator decision 2026-12-10, thread #80).
    it("opens a session from the thread's list on its terminal, and an ended one on its conversation", async () => {
      // The list stands beside what is open at the left.
      await chip("asker");
      await press("[data-desk-tool-column='list'] [data-thread-list-session='w1:p6'] [data-slot='row-overlay-button']");
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 1, left: { session: { pane: "w1:p6", terminal: true } } });
      expect(document.body.querySelector("[data-desk-session-terminal-panel='w1:p6']")).not.toBeNull();
      expect(focused()).toEqual([]);
      // An ended one has no pane to show the terminal of: its conversation stands, never an empty terminal.
      await press("[data-desk-tool-column='list'] [data-thread-list-session='w1:p7'] [data-slot='row-overlay-button']");
      expect(document.body.querySelector("[data-desk-session-terminal-panel]")).toBeNull();
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 1, left: { session: { pane: "w1:p7", terminal: false } } });
    });
  });

  // The activity lines, option B (operator 2026-12-04): a session the bot started, its letter and its end stand as one
  // rail in the bot's message, the end a check in place of the line between two rules it was, the letter naming its
  // session since the message is the bot's.
  it("draws a started session, its letter and its end as one rail in the bot's message, broken by the bot's words", async () => {
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "release-check", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "done", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
      mark: "quiet", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    const minute = 60_000;
    await render(desk(), undefined, thread([
      { kind: "user", id: 1, text: "1.3.1 서명 확인해 줘", at_ms: 0, mentions: [] },
      { kind: "reply", id: 2, agent: "claude", text: "세션 하나를 띄웠어요", at_ms: minute, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
      { kind: "job", id: 3, job_id: "intent-1" },
      { kind: "letter", id: 4, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", letter_kind: "report", line: "**다시 빌드해 서명했어요**", letter_id: "letter-1", at_ms: 2 * minute, agent_kind: "claude", mark: null },
      // What the bot answered in the session's prompts: the choice's words, what its keys did, and lines kept before
      // 2026-12-04 by their keys' names, of which keys that only moved the highlight are no line.
      { kind: "answered", id: 7, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", sent: "[down]", at_ms: 2 * minute },
      { kind: "answered", id: 8, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", sent: "[down] [enter]", answer: "chose", at_ms: 2 * minute },
      { kind: "answered", id: 9, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", sent: "[down] [enter]", at_ms: 2 * minute },
      { kind: "answered", id: 10, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", sent: "[esc]", answer: "refused", at_ms: 2 * minute },
      { kind: "answered", id: 11, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", sent: "다시 해 줘 [enter]", answer: "typed", words: "다시 해 줘", at_ms: 2 * minute },
      { kind: "session_end", id: 5, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", end: "done", turn: 1, at_ms: 3 * minute },
      { kind: "reply", id: 6, agent: "claude", text: "서명이 깨져 있었어요", at_ms: 4 * minute, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    ]));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    const bot = Array.from(document.body.querySelectorAll<HTMLElement>('[data-desk-message="bot"]'));
    expect(bot.flatMap((message) => Array.from(message.querySelectorAll<HTMLElement>("[data-rail-mark]")).map((step) => [step.dataset.railMark, step.dataset.railLink]))).toEqual([
      ["new", "down"], ["letter", "up down"], ["step", "up down"], ["step", "up down"], ["step", "up down"], ["step", "up down"], ["done", "up"],
    ]);
    // An answered line says the typed words or what the send did, never a key's name or a choice.
    const answered = Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-answered]"));
    expect(answered.map((line) => line.dataset.deskAnswered)).toEqual(["chose", "chose", "refused", "words"]);
    expect(answered[3]!.textContent).toBe("다시 해 줘");
    expect(answered.map((line) => line.closest("[data-desk-item]")?.textContent ?? "").join(" ")).not.toMatch(/\[|down|enter/);
    // The end stands in the bot's message now, and no line between two rules is left.
    expect(document.body.querySelector('[data-desk-message="bot"] [data-desk-item="session_end"] [data-end-session]')?.textContent).toBe("release-check");
    expect(document.body.querySelector('[data-desk-item="session_end"] [data-conversation-end]')?.getAttribute("data-rail-mark")).toBe("done");
    // The started session's line reads New session first, then the session and its project (option D).
    expect(document.body.querySelector('[data-desk-item="job"]')?.textContent).toBe("New sessionrelease-checkrepo");
    // In the bot's message a session's letter names the session it came from, and still opens on a press.
    expect(document.body.querySelector('[data-desk-item="letter"] [data-letter-peer]')?.textContent).toBe("release-check");
    expect(document.body.querySelector('[data-desk-item="letter"] [data-conversation-letter]')?.getAttribute("data-conversation-letter")).toBe("received");
    // One line: which way it went, the other side, then its first line, and the whole letter under it on a press.
    expect(document.body.querySelector('[data-desk-item="letter"] [data-letter-tag]')?.textContent).toBe("Received");
    expect(document.body.querySelector('[data-desk-item="letter"] [data-letter-note]')?.textContent).toBe("다시 빌드해 서명했어요");
    const press = document.body.querySelector<HTMLButtonElement>('[data-desk-item="letter"] button[aria-expanded]')!;
    await act(async () => press.click());
    expect(document.body.querySelector('[data-desk-item="letter"] [data-letter-text]')?.textContent, "opened, as it was written").toBe("**다시 빌드해 서명했어요**");
  });

  // final.html ⑥ (operator 2026-12-05): in a thread's conversation a session's name, where the bot started it, a letter
  // names it or a reply mentions it, carries the status mark its sidebar row wears; a session no longer listed has none.
  it("marks a session's name with its sidebar row's status wherever the thread's conversation names it", async () => {
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "release-check", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "asking", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
      mark: "turn", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    const listed = { pane_id: "w1:p5", device_id: "local", identity_label: "release-check", agent_kind: "claude", mark: "turn", state: { working: false, asking: true } } as never;
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([
      { kind: "user", id: 1, text: "서명 확인해 줘", at_ms: 0, mentions: [] },
      { kind: "reply", id: 2, agent: "claude", text: "@session(w1:p5 release-check)을 띄웠어요", at_ms: 1, state: "done", thought_ms: null, mentions: [{ pane_id: "w1:p5", name: "release-check", agent_kind: "claude", mark: "turn" }], missions: [], steps: {} },
      { kind: "job", id: 3, job_id: "intent-1" },
      { kind: "letter", id: 4, agent_id: "agent-11", pane_id: "w1:p5", name: "release-check", letter_kind: "question", line: "어느 키로 서명할까요?", letter_id: "letter-1", at_ms: 2, agent_kind: "claude", mark: "turn" },
    ]));
    await act(async () => useShellStore.setState({ agents: [listed], deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    const mark = (item: string) => document.body.querySelector(`${OPEN} [data-desk-item="${item}"] [data-desk-session-chip] [data-desk-session-chip-mark]`)?.getAttribute("data-desk-session-chip-mark") ?? null;
    expect([mark("job"), mark("letter")]).toEqual(["turn", "turn"]);
    // A reply's own chip wears it too (verify round 1): every session name in the thread's conversation does.
    expect(document.body.querySelector(`${OPEN} [data-desk-message="bot"] [data-desk-reply] [data-desk-session-chip-mark]`)?.getAttribute("data-desk-session-chip-mark")).toBe("turn");
    // Its row gone, the session has no live state, so its name stands alone.
    await act(async () => useShellStore.setState({ agents: [] }));
    expect([mark("job"), mark("letter")]).toEqual([null, null]);
    expect(document.body.querySelector(`${OPEN} [data-desk-reply] [data-desk-session-chip-mark]`)).toBeNull();
  });

  it("lands at the list's foot when Hide Bot opens again, though the browser nudges the view as the rows fill in", async () => {
    const { laidOut } = watchResizes();
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    const box = document.body.querySelector<HTMLElement>("[data-desk-chat-scroll]")!;
    // The rows fill in after Hide Bot's layout pass: the content grows, and scroll anchoring moves the view down 1 px first.
    Object.defineProperty(box, "scrollHeight", { configurable: true, value: 3072 });
    Object.defineProperty(box, "clientHeight", { configurable: true, value: 600 });
    await act(async () => { box.scrollTop = 1; box.dispatchEvent(new Event("scroll")); });
    await laidOut();
    expect(box.scrollTop).toBe(3072);
  });

  it("takes a message to the bot out of the box as it is sent, gives it back with why when the core refuses, and stays in the conversation (B11, B22)", async () => {
    setBox(ROOM, { text: "ask @session(w1:p2 fixer)", mentions: [fixer] });
    await render(desk());
    const answer = holdSend();
    await press("[data-desk-composer-send]");
    expect(posts()).toEqual([{ ...TO_TALK, text: "ask @session(w1:p2 fixer)", mentions: [fixer] }]);
    expect(held(ROOM)?.draft.text).toBe("");

    await answer({ ok: false, code: "desk_posts_full" });
    expect(held(ROOM)?.draft.text).toBe("ask @session(w1:p2 fixer)");
    expect(document.body.querySelector("[data-desk-composer-notice]")?.textContent).toBe("Eight new posts already wait for a seat");
    expect(useUiStore.getState().deskRoom.thread).toBeNull();

    sendAnswer = () => ({ ok: false, code: "desk_conversation_unreadable" });
    await press("[data-desk-composer-send]");
    await settle();
    expect(document.body.querySelector("[data-desk-composer-notice]")?.textContent).toBe("Hide can’t read this bot’s conversation. Restore it and restart Hide.");
    expect(held(ROOM)?.draft.text).toBe("ask @session(w1:p2 fixer)");

    sendAnswer = () => ({ ok: true, value: { thread: 1 } });
    await press("[data-desk-composer-send]");
    await settle();
    expect(held(ROOM)?.draft).toBeUndefined();
    expect(document.body.querySelector("[data-desk-composer-notice]")).toBeNull();
    expect(useUiStore.getState().deskRoom.thread, "no thread opens for it").toBeNull();
  });

  // Review round 1: the box compared the words it sent with themselves, so
  // words typed while the post was on its way were wiped with it.
  it("keeps words typed while a post is on its way, without the post's own, and gives those back before them when it is refused", async () => {
    setBox(ROOM, { text: "first", mentions: [] });
    await render(desk());
    let answer = holdSend();
    await press("[data-desk-composer-send]");
    // The next key lands in an empty box: the post's words are not sent a second time with it.
    expect(document.body.querySelector("[data-desk-composer-input]")?.textContent).toBe("");
    await act(async () => setBox(ROOM, { text: "more", mentions: [] }));
    await answer({ ok: true, value: { thread: 1 } });
    expect(held(ROOM)?.draft.text).toBe("more");

    answer = holdSend();
    await press("[data-desk-composer-send]");
    await act(async () => setBox(ROOM, { text: "last", mentions: [] }));
    await answer({ ok: false, code: "desk_posts_full" });
    expect(held(ROOM)?.draft.text).toBe("more\nlast");
  });

  it("leaves the caret where it was in the words typed since when a refused post's words come back before them", async () => {
    setBox(ROOM, { text: "first", mentions: [] });
    await render(desk());
    const box = () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!;
    const answer = holdSend();
    await act(async () => box().focus());
    await press("[data-desk-composer-send]");
    await act(async () => box().focus());
    await act(async () => setBox(ROOM, { text: "ab", mentions: [] }));
    await act(async () => getSelection()!.collapse(box().firstChild, 1));
    await answer({ ok: false, code: "desk_posts_full" });
    expect(box().textContent).toBe("first\nab");
    expect(getSelection()!.focusOffset).toBe("first\na".length);
  });

  // threads' wire (letter-54584): a send refused after hided took its files
  // hands them back; the box holds them as kept ones and sends their paths
  // with the next send, whichever box it is.
  it("holds the files a refused reply already handed over and sends them as kept with the next reply", async () => {
    const file = { name: "shot.png", bytes: 2, path: "/state/desk-attachments/s1-shot.png" };
    setReplyDraft("이거 봐 줘");
    await render(desk(), undefined, thread());
    configureAttachments({ dispatch: () => true, sendBinary: () => undefined });
    await dropFile("shot.png", [1, 2], OPEN + " [data-desk-composer-frame]");
    sendAnswer = () => ({ ok: false, code: "desk_posts_full", kept: [file] });
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(document.body.querySelector(`${OPEN} [data-desk-attachments]`)?.textContent).toContain("shot.png");
    expect(held(REPLY)?.kept).toEqual([file]);

    sendAnswer = () => ({ ok: true, value: { thread: 1 } });
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(posts().at(-1)).toMatchObject({ thread: 1, text: "이거 봐 줘", kept: [file.path] });
    expect(held(REPLY)?.kept).toBeUndefined();
    expect(document.body.querySelector(`${OPEN} [data-desk-attachments]`)).toBeNull();
  });

  // PRD bot-other-device 5 (operator 2026-12-22, frame 4): the box of a thread a bot of another device leads sends while
  // that device is away, since the core keeps the message for it; the empty box only says when it goes.
  it("sends a reply to a bot whose device is away, and keeps the words of one the core has no room for", async () => {
    const build = { id: "core:mini:bot:b2", device_id: "mini", device: "Mac mini", name: "Build" };
    const led = thread([], { row: { lead: build.id, participants: [{ bot: build.id, role: "lead", state: "thinking" }], device_bots: [{ ...build, unreachable: "not_connected" }], reconnecting: { device_id: "mini", device: "Mac mini" } } });
    await render(desk(), undefined, led);
    expect(document.body.querySelector<HTMLElement>(`${OPEN} [aria-placeholder]`)?.getAttribute("aria-placeholder")).toBe("Goes to Mac mini once it is connected");
    await act(async () => setReplyDraft("Clear it and run again"));
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(posts()).toEqual([{ thread: 1, text: "Clear it and run again", intent: expect.any(String), mentions: [] }]);
    expect(replyDraft().text).toBe("");
    sendAnswer = () => ({ ok: false, code: "desk_queued_full" });
    await act(async () => setReplyDraft("And the size"));
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(replyDraft().text).toBe("And the size");
    expect(document.body.querySelector(OPEN)?.textContent).toContain("The waiting line is full");
  });

  it("stops a bot of another device at work with ■, and with the thread's menu while that device is away", async () => {
    const build = { id: "core:mini:bot:b2", device_id: "mini", device: "Mac mini", name: "Build" };
    const led = (state: "thinking" | "waiting", over: Partial<DeskThreadRow> = {}) => thread([], { state, row: { lead: build.id, participants: [{ bot: build.id, role: "lead", state }], device_bots: [build], ...over } });
    await render(desk(), undefined, led("thinking"));
    await press(`${OPEN} [data-desk-composer-stop]`);
    expect(stops()).toEqual([{ thread: 1 }]);
    const away = led("waiting", { device_bots: [{ ...build, unreachable: "not_connected" }], reconnecting: { device_id: "mini", device: "Mac mini" } });
    await show(desk(), away);
    expect(document.body.querySelector(`${OPEN} [data-desk-composer-stop]`), "the frame's box keeps its send").toBeNull();
    // `취소` takes back a thread waiting for a seat here; the core refuses it for this one, so its line offers none.
    expect(document.body.querySelector("[data-desk-line-action='cancel']")).toBeNull();
    const menu = threadRowMenu(threadRowOf(away, 2), clientI18n.t);
    expect(menu.filter((entry) => entry.id === "stop" || entry.id === "cancel").map((entry) => [entry.id, entry.unavailable === null])).toEqual([["stop", true], ["cancel", false]]);
  });

  it("stops the turn that waits on a card of a bot of another device, and offers no ■ for what it left running or only asked", async () => {
    const build = { id: "core:mini:bot:b2", device_id: "mini", device: "Mac mini", name: "Build" };
    const at = (state: "asking" | "working", items: DeskItem[] = []) => thread(items, { state, row: { lead: build.id, participants: [{ bot: build.id, role: "lead", state }], device_bots: [build] } });
    const stop = () => document.body.querySelector(`${OPEN} [data-desk-composer-stop]`);
    const menuStops = (of: Thread) => threadRowMenu(threadRowOf(of, 2), clientI18n.t).find((entry) => entry.id === "stop")!.unavailable === null;
    const card: DeskItem = { kind: "approval", id: 9, card: "command", command: "make", folder: "/w", reason: null, options: [], state: "waiting", chosen: null, refusal: null, bot: build.id };
    const waits = at("asking", [card]);
    await render(desk(), undefined, waits);
    const section = useShellStore.getState().deskThreads!;
    await act(async () => useShellStore.setState({ deskThreads: { ...section, asks: [{ id: "desk:1:9", thread: 1, bot: "hide", title: "Build", since_unix_ms: 1, ask: { kind: "approval", card: "command" }, asker: build.id, device_bot: build, menu: { replies: 0, unread: false, running: 0 } }] } }));
    expect(stop()).not.toBeNull();
    expect(menuStops(waits)).toBe(true);
    for (const rest of [at("working"), at("asking")]) {
      await show(desk(), rest);
      expect(stop()).toBeNull();
      expect(menuStops(rest)).toBe(false);
    }
  });

  // mission-175 d1: a question a bot asks in another bot's thread moves from `asks` to `resting` once read, and its card and
  // the thread's line go on naming the bot that asks, a guest of this machine as one of another.
  it.each([
    { from: "another device", bot: { id: "core:mini:bot:b2", name: "Build" }, device: { device_id: "mini", device: "Mac mini" }, line: "Build on Mac mini" },
    { from: "this machine", bot: { id: "mk", name: "Marketing" }, device: null, line: "Marketing" },
  ])("names the guest of $from that asks on its question card and on the thread's line, waiting and read", async ({ bot, device: on, line }) => {
    const device = on ? { ...bot, ...on } : null;
    const section = { ...desk(), bots: [{ id: "hide", name: "Planner", default: true, look: null, photo: null }, ...(device ? [] : [{ ...bot, default: false, look: null, photo: null }])] } as unknown as DeskSection;
    const card: DeskItem = { kind: "ask", id: 9, question: "Delete the log?", choices: ["Delete it", "Keep it"], session: null, at_ms: 1, answer: null, bot: bot.id };
    const held = thread([card], { row: { participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: bot.id, role: "guest", state: "done" }], ...(device ? { device_bots: [device] } : {}) } });
    await render(section, undefined, held);
    const ask: DeskThreadAsk = { id: "desk:1:9", thread: 1, bot: "hide", title: "first post", since_unix_ms: 1, ask: { kind: "bot", line: "Delete the log?" }, asker: bot.id, menu: { replies: 0, unread: false, running: 0 }, ...(device ? { device_bot: device } : {}) };
    const says = async (lists: Pick<DeskThreadsSection, "asks" | "resting">) => {
      await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, ...lists } }));
      return [document.body.querySelector(`${OPEN} [data-desk-ask-card="waiting"]`)!.getAttribute("aria-label"), document.body.querySelector("[data-desk-line='1']")!.textContent];
    };
    expect(await says({ asks: [ask], resting: [] })).toEqual([`${bot.name} asks you`, expect.stringContaining(`${line} @me: Delete the log?`)]);
    expect(await says({ asks: [], resting: [ask] })).toEqual([`${bot.name} asks you`, expect.stringContaining(`${line} · Delete the log?`)]);
  });

  it("lets a reply the agent could not take go from the box, since the core keeps it first in the held line (B6)", async () => {
    setReplyDraft("ask @session(w1:p2 fixer)", [fixer]);
    await render(desk("ready", false), undefined, thread());
    await press(`${OPEN} [data-desk-composer-send]`);
    expect(posts()).toEqual([{ thread: 1, text: "ask @session(w1:p2 fixer)", intent: expect.any(String), mentions: [fixer] }]);
    expect(replyDraft()).toEqual({ text: "", mentions: [] });
    // The core refused the turn, said how to sign in and put the reply first in the waiting line.
    await show(desk("ready", false), thread([{ kind: "notice", id: 2, notice: "login_needed", agent: "claude", detail: "claude /login" }], { queued: [{ id: 3, text: "ask @session(w1:p2 fixer)", at_ms: 0, mentions: [fixer] }], held: true }));
    expect(document.body.querySelectorAll("[data-queue-line]")).toHaveLength(1);
  });

  it("sends the first post again on 다시 시도 when its own turn failed, the page keeping it as the head (B34)", async () => {
    await render(desk(), undefined, thread([
      { kind: "notice", id: 2, notice: "turn_failed", agent: "claude", detail: null },
    ], { head: { text: "@project(/work/repo-home repo) fix the build", mentions: [repo], attachments: [] } }));
    await press("[data-desk-notice-action='retry']");
    // The core picks the message, its files and who wrote it (`Runtime::desk_thread_retry`).
    expect(threadCalls.made).toContainEqual({ retry: { thread: 1 } });
    expect(posts()).toEqual([]);
  });

  it("sends the operator's newest reply again on 다시 시도, and says a refusal under the box (B34)", async () => {
    await render(desk(), undefined, thread([
      { kind: "reply", id: 2, agent: "claude", text: "done", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
      { kind: "user", id: 3, text: "now the tests", at_ms: 0, mentions: [] },
      { kind: "notice", id: 4, notice: "turn_failed", agent: "claude", detail: null },
    ]));
    sendAnswer = () => ({ ok: false, code: "agent_off" });
    await press("[data-desk-notice-action='retry']");
    await settle();
    expect(threadCalls.made).toContainEqual({ retry: { thread: 1 } });
    expect(document.body.querySelector(`${OPEN} [data-desk-composer-notice]`)?.textContent).toBeTruthy();
  });

  const dropFile = async (name: string, bytes: number[], at = "[data-desk-composer-frame]") => {
    const file = new File([new Uint8Array(bytes)], name);
    file.stream = () => new NodeBlob([new Uint8Array(bytes)]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(drop, "dataTransfer", { value: { types: ["Files"], files: [file] } });
    await act(async () => { document.body.querySelector(at)!.dispatchEvent(drop); });
    await vi.waitFor(() => expect(document.body.querySelector('[data-desk-attachment="reading"]')).toBeNull());
  };
  /** A file pasted into a box's frame, which attaches it as a drop does. */
  const pasteFile = async (name: string, bytes: number[], at: string) => {
    const file = new File([new Uint8Array(bytes)], name);
    file.stream = () => new NodeBlob([new Uint8Array(bytes)]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
    const paste = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(paste, "clipboardData", { value: { files: [file], types: ["Files"] } });
    await act(async () => { document.body.querySelector(at)!.dispatchEvent(paste); });
    await vi.waitFor(() => expect(document.body.querySelector('[data-desk-attachment="reading"]')).toBeNull());
  };
  const tiles = (at = "[data-desk-chat-column]") => [...document.body.querySelectorAll(`${at} [data-desk-composer-frame] [data-desk-attachment]`)].map((tile) => [tile.getAttribute("data-desk-attachment"), tile.textContent]);

  it("sends a dropped file's stage with a new post's words, keeps it in the box until the core takes the post, and a file dropped meanwhile stays (desk-2-ui B41)", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    setBox(ROOM, { text: "왜 끊기는지 봐 줘", mentions: [] });
    await render(desk());
    // Dropped at the conversation's top, far from the box, the file still lands in it (Doop L 가); the room's head is
    // the room's, across the panel too (mission-168).
    await dropFile("install.log", [7, 8], "[data-desk-chat-scroll]");

    const answer = holdSend();
    await press("[data-desk-composer-send]");
    const [post] = posts() as { stages: string[] }[];
    expect(post).toEqual({ ...TO_TALK, text: "왜 끊기는지 봐 줘", mentions: [], stages: [expect.stringMatching(/^[0-9a-f-]{36}-0$/)] });
    const stage = post!.stages[0]!;
    expect(sent("attachment_stage")).toEqual([{ request_id: stage, name: "install.log", size: 2, clipboard: false }]);
    expect(tiles()).toHaveLength(1);
    // A file dropped while the post is on its way stays for the next one.
    await dropFile("later.txt", [1]);

    await answer({ ok: true, value: { thread: 1 } });
    expect(tiles()).toEqual([["ready", expect.stringContaining("later.txt")]]);
  });

  // B52 (bots-contract-for-screens): a new post carries the window's key, the same on a resend of the same post, so
  // the core makes one thread whether it saved the first send (its answer lost with the link) or hided lost the
  // staging before it saved (`unknown_stage`, staged again once under the same key); a changed post takes a new key.
  it("sends a post again after a lost answer with its first key, and a changed post with a new one (B52)", async () => {
    setBox(ROOM, { text: "배포 점검해 줘", mentions: [] });
    await render(withBots());
    sendAnswer = () => ({ ok: false, code: "socket_closed" });
    await press("[data-desk-composer-send]");
    await settle();
    expect(held(ROOM)?.draft.text).toBe("배포 점검해 줘");
    sendAnswer = () => ({ ok: true, value: { thread: 1 } });
    await press("[data-desk-composer-send]");
    await settle();
    const [lost, again] = posts() as { intent: string; bot: string }[];
    expect(lost!.bot).toBe("hide");
    expect(lost!.intent).toMatch(/^[0-9a-f-]{36}$/);
    expect(again!.intent).toBe(lost!.intent);

    await act(async () => setBox(ROOM, { text: "서명도 봐 줘", mentions: [] }));
    sendAnswer = () => ({ ok: true, value: { thread: 2 } });
    await press("[data-desk-chat-column] [data-desk-composer-send]");
    await settle();
    expect(posts()).toHaveLength(3);
    expect((posts().at(-1) as { intent: string }).intent).not.toBe(lost!.intent);
  });

  it("stages a post's files again once under the same key when hided lost its staging (B52)", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    setBox(ROOM, { text: "로그 봐 줘", mentions: [] });
    await render(withBots());
    await dropFile("install.log", [7, 8]);
    let sends = 0;
    sendAnswer = () => (++sends === 1 ? { ok: false, code: "unknown_stage" } : { ok: true, value: { thread: 1 } });
    await press("[data-desk-composer-send]");
    await settle();
    await settle();
    const [first, restaged] = posts() as { intent: string; stages: string[] }[];
    expect(posts()).toHaveLength(2);
    expect(restaged!.intent).toBe(first!.intent);
    expect(restaged!.stages[0]).not.toBe(first!.stages[0]);
    expect(sent("attachment_stage")).toHaveLength(2);
  });

  it("restages only the pressed files even if a file and the words changed while waiting", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    setBox(ROOM, { text: "first", mentions: [] });
    await render(withBots());
    await dropFile("report.txt", [1]);
    const finish = holdSend();
    await press("[data-desk-composer-send]");
    await press('[data-desk-attachment-remove="report.txt"]');
    await dropFile("report.txt", [2, 3]);
    await act(async () => setBox(ROOM, { text: "later", mentions: [] }));
    sendAnswer = () => ({ ok: true, value: { thread: 1 } });
    await finish({ ok: false, code: "unknown_stage" });
    await settle();
    expect(sent("attachment_stage").map((file) => (file as { size: number }).size)).toEqual([1, 1]);
    expect(posts()[1]).toMatchObject({ text: "first", intent: (posts()[0] as { intent: string }).intent });
    expect(held(ROOM)?.draft.text).toBe("later");
    expect(tiles()).toEqual([["ready", expect.stringContaining("report.txt")]]);
  });

  it("converts only uploads still present to kept paths on refusal", async () => {
    configureAttachments({ dispatch: () => true, sendBinary: () => undefined });
    await render(withBots());
    await dropFile("one.txt", [1]);
    await dropFile("two.txt", [2]);
    const finish = holdSend();
    await press("[data-desk-composer-send]");
    await press('[data-desk-attachment-remove="one.txt"]');
    await dropFile("one.txt", [3]);
    const kept = ["one.txt", "two.txt"].map((name) => ({ name, bytes: 1, path: "/kept/" + name }));
    await finish({ ok: false, code: "desk_posts_full", kept });
    expect(held(ROOM)?.kept).toEqual([kept[1]]);
    expect(tiles()).toHaveLength(2);
  });

  // Review round 1: one tray served every room, so a file attached in one bot's room stood in every room's box.
  it("keeps a file attached in one bot's room in that room's box alone", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    await render(withBots());
    await dropFile("install.log", [7, 8]);
    expect(tiles()).toHaveLength(1);
    await act(async () => useUiStore.getState().setDeskRoom((now) => openBot(now, "b-rev")));
    expect(tiles()).toEqual([]);
    await act(async () => useUiStore.getState().setDeskRoom((now) => openBot(now, "hide")));
    expect(tiles()).toHaveLength(1);
  });

  // Operator report 2026-12-02 for the session box, the same rule here: leaving Desk and coming back keeps the files, as the words.
  it("keeps the files in Hide Bot's own box while Desk is left and comes back, and lets them go once the post is taken", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    await render(desk());
    await dropFile("install.log", [7, 8]);
    expect(tiles()).toHaveLength(1);
    await act(async () => root.render(<></>));
    expect(tiles()).toEqual([]);
    await render(desk());
    expect(tiles()).toEqual([["ready", expect.stringContaining("install.log")]]);
    await act(async () => setBox(ROOM, { text: "이거 봐 줘", mentions: [] }));
    await press("[data-desk-composer-send]");
    await settle();
    expect(tiles()).toEqual([]);
    await act(async () => root.render(<></>));
    await render(desk());
    expect(tiles()).toEqual([]);
  });

  // letter-47579: the line is the one way back, so a refused message never also returns to the box, where the next send carried its words twice.
  it("leaves the reply box empty once the core took the reply and shows it held first in line with its file (B6)", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    setReplyDraft("이거 봐 줘");
    await render(desk(), undefined, thread());
    await pasteFile("shot.png", [1, 2], `${OPEN} [data-desk-composer-frame]`);
    await press(`${OPEN} [data-desk-composer-send]`);
    const [reply] = posts() as { stages: string[] }[];
    expect(reply).toMatchObject({ thread: 1, text: "이거 봐 줘", stages: [expect.any(String)] });
    expect(replyDraft()).toEqual({ text: "", mentions: [] });
    expect(tiles(OPEN)).toEqual([]);

    // The agent was not signed in: the core moved the reply, file and all, to the head of the line and holds the line.
    const file = { name: "shot.png", bytes: 2, path: `/state/desk-attachments/${reply!.stages[0]}-shot.png` };
    await show(desk(), thread([{ kind: "notice", id: 2, notice: "login_needed", agent: "claude", detail: "claude /login" }], { queued: [{ id: 3, text: "이거 봐 줘", at_ms: 0, mentions: [], attachments: [file] }], held: true }));
    expect(replyDraft()).toEqual({ text: "", mentions: [] });
    expect(tiles(OPEN)).toEqual([]);
    const held = document.body.querySelector("[data-queue-line='3']");
    expect(held?.textContent).toContain("이거 봐 줘");
    expect(document.body.querySelector("[data-queue-group='held']")?.textContent).toContain("Sent after you restart · 1");
    expect(held?.querySelector("[data-queue-line-files]")?.textContent).toBe("shot.png");
  });

  // A file dragged onto a thread's box joins it, as on Hide Bot's own box and a session's (desk-2-ui B41).
  it("takes a file dropped on the open thread's box into that box", async () => {
    await render(desk(), undefined, thread());
    await dropFile("shot.png", [1, 2], `${OPEN} [data-desk-composer-frame]`);
    expect(tiles(OPEN)).toEqual([["ready", expect.stringContaining("shot.png")]]);
    expect(tiles()).toEqual([]);
  });

  // letter-47596: a message whose file is gone stays in the conversation, unsent, and is not offered again.
  it("opens a picture a Hide Bot message sent large, and keeps a file with no picture as its name", async () => {
    const stage = "7f2e3d4c-5a6b-4c7d-8e9f-0a1b2c3d4e5f-0";
    const made = URL.createObjectURL;
    URL.createObjectURL = () => "blob:desk-shot";
    try {
      keepSent(stage, "shot.png", new Blob([new Uint8Array([1])], { type: "image/png" }));
    } finally {
      URL.createObjectURL = made;
    }
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "이거 봐 줘", at_ms: 0, mentions: [], attachments: [
      { name: "shot.png", bytes: 1, path: `/state/desk-attachments/${stage}-shot.png` },
      { name: "install.log", bytes: 2, path: "/state/desk-attachments/7f2e3d4c-5a6b-4c7d-8e9f-0a1b2c3d4e5f-1-install.log" },
    ] }]));
    const opens = document.body.querySelectorAll<HTMLButtonElement>("[data-desk-attachment-open]");
    expect([...opens].map((open) => open.dataset.deskAttachmentOpen)).toEqual(["shot.png"]);
    await act(async () => opens[0]!.click());
    const preview = document.body.querySelector<HTMLElement>("[data-image-preview]");
    expect(preview?.querySelector("h2")?.textContent).toBe("shot.png");
    expect(preview?.querySelector("img")?.getAttribute("src")).toBe("blob:desk-shot");
    expect(preview?.querySelector("[data-image-preview-count]")).toBeNull();
  });

  it("keeps a reply whose file is gone in the thread with its line and leaves the box empty", async () => {
    configureAttachments({ dispatch: (event) => { events.push(event); return true; }, sendBinary: () => undefined });
    setReplyDraft("이거 봐 줘");
    await render(desk(), undefined, thread());
    await pasteFile("shot.png", [1, 2], `${OPEN} [data-desk-composer-frame]`);
    await press(`${OPEN} [data-desk-composer-send]`);
    const [reply] = posts() as { stages: string[] }[];
    const user: DeskItem = { kind: "user", id: 1, text: "이거 봐 줘", at_ms: 0, mentions: [], attachments: [{ name: "shot.png", bytes: 2, path: `/state/desk-attachments/${reply!.stages[0]}-shot.png` }] };

    await show(desk(), thread([user, { kind: "notice", id: 2, notice: "attachments_gone", agent: "claude", detail: null }]));
    expect(replyDraft()).toEqual({ text: "", mentions: [] });
    expect(tiles(OPEN)).toEqual([]);
    expect(document.body.querySelector("[data-desk-notice='attachments_gone']")?.textContent).toContain("The file is gone, so this wasn't sent");
    expect(document.body.querySelector("[data-desk-notice='attachments_gone'] [data-desk-notice-action]")).toBeNull();
    expect(document.body.querySelectorAll("[data-queue-line], [data-desk-thread-queued]")).toHaveLength(0);
  });

  it("draws only a failed turn in the failed colour: a stopped host is neutral words, a failed install keeps the warning colour", async () => {
    const colour = (kind: string) => document.body.querySelector<HTMLElement>(`[data-desk-notice='${kind}'] span`)!.className;
    await render(desk(), undefined, thread([{ kind: "notice", id: 1, notice: "host_stopped", agent: "claude", detail: null }, { kind: "notice", id: 3, notice: "install_failed", agent: "claude", detail: null }]));
    expect(colour("host_stopped")).not.toMatch(/text-destructive|text-warning/);
    expect(colour("install_failed")).toContain("text-warning");
  });

  // PRD external-connections B44 (final3.html ⑥): a first post to an agent whose connecting program is not fetched yet
  // says it is being fetched, once; a fetch that failed says why with 다시 받기; the post stays either way.
  it("says the first post's program is being fetched, then why it failed with 다시 받기, and keeps the post", async () => {
    const notice = (kind: string) => document.body.querySelector<HTMLElement>(`[data-desk-notice='${kind}']`);
    await render(desk(), undefined, thread([user(1), { kind: "notice", id: 2, notice: "preparing", agent: "claude", detail: null }]));
    expect(notice("preparing")?.textContent).toContain("Getting the program that connects Claude Code · first time only");
    await show(desk(), thread([user(1), { kind: "notice", id: 2, notice: "install_failed", agent: "claude", detail: "Node.js is needed" }]));
    expect(notice("install_failed")?.textContent).toContain("Couldn't get the program that connects Claude Code · Node.js is needed");
    expect(document.body.querySelector("[data-desk-notice='install_failed'] [data-desk-notice-action='reinstall']")).not.toBeNull();
    expect(document.body.querySelectorAll("[data-desk-item='user']").length).toBeGreaterThan(0);
  });

  it("hides a failed turn's 다시 시도 while its message waits, so one more press does not send it twice", async () => {
    const failed: DeskItem[] = [user(1), { kind: "notice", id: 2, notice: "turn_failed", agent: "claude", detail: null }];
    await render(desk(), undefined, thread(failed, { queued: [{ id: 3, text: "실패해 보세요", at_ms: 0, mentions: [] }] }));
    expect(document.body.querySelector("[data-desk-notice-action='retry']")).toBeNull();
    await show(desk(), thread(failed));
    expect(document.body.querySelector("[data-desk-notice-action='retry']")).not.toBeNull();
  });

  it("names the agent's own reason on a failed turn when it gave one", async () => {
    const notice = () => document.body.querySelector<HTMLElement>("[data-desk-notice='turn_failed']")!.textContent!;
    await render(desk(), undefined, thread([{ kind: "notice", id: 1, notice: "turn_failed", agent: "claude", detail: "Rate limit reached" }]));
    expect(notice()).toContain("· Rate limit reached");
    await show(desk(), thread([{ kind: "notice", id: 1, notice: "turn_failed", agent: "claude", detail: null }]));
    expect(notice()).not.toContain("·");
  });

  it("says a turn its agent's limit cut and when it opens, with no retry that would stop there again", async () => {
    const shown = async (limit: { opens_at_unix_ms?: number; rolling_hours?: number; said?: string }, detail: string | null) => {
      await show(desk(), thread([{ kind: "notice", id: 1, notice: "turn_failed", agent: "codex", detail, limit: { agent: "codex", ...limit } }]));
      const notice = document.body.querySelector<HTMLElement>("[data-desk-notice='turn_failed']")!;
      return [notice.querySelector("span")!.textContent, notice.querySelector("[data-desk-notice-action]") !== null];
    };
    await render(desk(), undefined, thread([]));
    const [words, retries] = await shown({ opens_at_unix_ms: Date.now() + 3 * 86_400_000 }, "You've hit your usage limit.");
    expect(words).toMatch(/^Codex has no usage left · it opens /);
    expect(retries).toBe(false);
    expect(await shown({ rolling_hours: 24 }, "x")).toEqual(["Codex has no usage left · it comes back bit by bit over 24 hours", false]);
    // Its own line stays where it named no time Hide could read.
    expect(await shown({ said: "Internal error: You've hit your session limit · resets 6pm" }, "x")).toEqual(["Codex has no usage left · You've hit your session limit · resets 6pm", false]);
    // The screen's clock stands at the minute's start, so a time a minute ago may not have passed on it yet.
    expect((await shown({ opens_at_unix_ms: Date.now() - 3_600_000 }, null))[1], "its time passed").toBe(true);
  });

  const reply = (id: number, words: string): DeskItem => ({ kind: "reply", id, agent: "claude", text: words, at_ms: 0, state: "stopped", thought_ms: null, mentions: [], missions: [], steps: {} });
  const user = (id: number): DeskItem => ({ kind: "user", id, text: "실패해 보세요", at_ms: 0, mentions: [] });

  it("says a failed turn's reason once, in plain words and the failed colour, and drops an older 다시 시도 once a newer turn ran", async () => {
    const refusal = "API Error: 400 이 모델은 지금 쓸 수 없어요";
    await render(desk(), undefined, thread([
      user(1), reply(2, refusal), { kind: "notice", id: 3, notice: "turn_failed", agent: "claude", detail: `Internal error: ${refusal}` },
      user(4), reply(5, refusal), { kind: "notice", id: 6, notice: "turn_failed", agent: "claude", detail: `Internal error: ${refusal}` },
    ]));
    const text = document.body.querySelector(OPEN)!.textContent!;
    // The agent's words stand in its reply alone: no wire prefix, no second copy in the notice, no `stopped` label beside them.
    expect(text).not.toContain("Internal error");
    expect(text.split("이 모델은 지금 쓸 수 없어요")).toHaveLength(3);
    expect(document.body.querySelector("[data-desk-reply='stopped']")).toBeNull();
    const notices = Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-notice='turn_failed']"));
    expect(notices.map((one) => one.querySelector("span")!.className.includes("text-destructive"))).toEqual([true, true]);
    // Only the newest failed turn offers `다시 시도`.
    expect(notices.map((one) => one.querySelector("[data-desk-notice-action]") !== null)).toEqual([false, true]);
  });

  it("names a reason the reply did not say, without the protocol's error name", async () => {
    await render(desk(), undefined, thread([user(1), reply(2, ""), { kind: "notice", id: 3, notice: "turn_failed", agent: "claude", detail: "Internal error: Rate limit reached" }]));
    const notice = document.body.querySelector<HTMLElement>("[data-desk-notice='turn_failed']")!.textContent!;
    expect(notice).toContain("· Rate limit reached");
    expect(notice).not.toContain("Internal error");
  });

  it("posts an example line at once, led by its project's chip, and only writes it in the box while the agent cannot take it", async () => {
    await render(desk());
    const example = document.body.querySelector<HTMLElement>("[data-desk-example] [data-desk-example-words]")!.textContent!;
    const post = { text: `@project(/work/repo-home repo) ${example}`, mentions: [repo] };
    await press("[data-desk-example]");
    expect(posts()).toEqual([{ ...TO_TALK, ...post }]);

    await act(async () => useUiStore.getState().setDeskRoom((now) => ({ ...now, thread: null })));
    // An agent whose adapter is still to come takes it and waits for it (PRD external-connections B44); one whose own CLI is missing cannot.
    threadCalls.made.length = 0;
    await show(desk("cli_missing"));
    await press("[data-desk-example]");
    expect(posts()).toEqual([]);
    expect(held(ROOM)?.draft).toEqual(post);
  });

  it("stands the room's own bot's face over four first tasks about a project once Hide lists one, and the ones that need none before (operator 2026-12-09)", async () => {
    await render(withBots());
    const kinds = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-empty] [data-desk-example]")].map((one) => one.dataset.deskExample);
    const face = () => document.body.querySelector<HTMLElement>("[data-desk-empty] [data-bot-face]")!.dataset.botFace;
    expect(kinds()).toEqual(["summary", "find_three", "fix", "automation"]);
    expect(face()).toBe("hide");
    // Each says its kind under its words, and a task that changes nothing says so.
    const lines = [...document.body.querySelectorAll<HTMLElement>("[data-desk-example]")].map((one) => one.textContent);
    expect(lines).toEqual([
      "Show me what this project does, on one pageLearn · changes nothing",
      "Find just 3 things worth fixing. Don't fix them yetLook into · changes nothing",
      "Pick one small problem and fix it on a new branchFix",
      "Every morning at 9, sum up what changed yesterdayBecomes an automation",
    ]);
    // The press posts the words alone after the project's chip, never the kind's line under them.
    await press("[data-desk-example='fix']");
    expect(posts()).toMatchObject([{ bot: "hide", text: "@project(/work/repo-home repo) Pick one small problem and fix it on a new branch", mentions: [repo] }]);

    // Another bot's empty room wears that bot's face; with no project in Hide it offers the tasks that need none.
    const now = useShellStore.getState().rest!;
    await act(async () => useShellStore.setState({ rest: { ...now, navigator: { ...now.navigator!, workspaces: [] } } as SnapshotRest }));
    await act(async () => useUiStore.getState().setDeskRoom((room) => openBot(room, "b-rev")));
    expect(face()).toBe("cat:teal");
    expect(kinds()).toEqual(["help", "agents", "add_project", "automation"]);
  });

  const session = (id: string, name: string, parent: string | null = null): DeskMentions["sessions"][number] => ({
    id, name, agent_kind: "claude", mark: "going", detail: "테스트 고치는 중", parent, project: "repo", branch: "main", last_prompt_at_unix_ms: null,
  });
  const tree: DeskMentions = { sessions: [session("w1:lead", "lead"), session("w1:child", "child", "w1:lead"), session("w1:other", "other")], projects: [{ id: "/work/repo-home", name: "repo", sessions: [] }], threads: [] };
  const box = () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!;
  const key = async (name: string) => act(async () => { box().dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true })); });
  const listed = () => Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-mention-session]")).map((row) => row.dataset.deskMentionSession);

  // Mission-109's walk on main efd23d6fff: Desk turned on with no default agent dropped ↵ with nothing said. Since the
  // operator's calls of 2026-12-07 (mission-135) the core shows a bot with no pick on the first agent switched on, so a box
  // has none only when no agent is on: it says so in a quiet line before anything is sent, as the phone's box does, its
  // agent menu standing out; ↵ keeps the words, and an agent then takes the line away and sends.
  it("says in a quiet line under a box with no agent to pick one before a send, keeps the words on ↵, then sends once one is", async () => {
    const unpicked = (section: DeskSection): DeskSection => ({ ...section, selection: { agent: null, model: null, effort: null } });
    const notice = () => document.body.querySelector("[data-desk-composer-hint]")?.textContent ?? null;
    const picks = () => document.body.querySelector("[data-desk-bar='agent']")?.getAttribute("data-desk-bar-pick") ?? null;
    const write = async (text: string) => act(async () => setBox(ROOM, { text, mentions: [] }));
    await render(unpicked(desk()));
    expect(notice()).toBe("Pick an agent first");
    expect(document.body.querySelector("[data-desk-composer-hint]")?.className).toContain("text-muted-foreground");
    expect(picks()).toBe("true");
    await write("빌드 고쳐 줘");
    await key("Enter");
    expect(posts()).toEqual([]);
    expect(held(ROOM)?.draft.text).toBe("빌드 고쳐 줘");
    expect(notice()).toBe("Pick an agent first");
    // Picked, the line goes and the same press sends.
    await show(desk());
    expect(notice()).toBeNull();
    expect(picks()).toBeNull();
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "빌드 고쳐 줘", mentions: [] }]);
  });

  const claudeList: NonNullable<DeskCommands["lists"]["claude"]> = [
    { name: "/compact", description: "Clear history but keep a summary", hint: "what to keep" },
    { name: "/context", description: "Show the context use" },
    { name: "/code-review", description: "Review the diff" },
  ];
  const commands: DeskCommands = { lists: { claude: claudeList }, unread: {} };
  // Each draft mounts the room anew, so the caret starts at the draft's end as it does when Desk opens.
  const withCommands = async (text: string, section: DeskCommands | null = commands) => {
    await act(async () => root.unmount());
    root = createRoot(container);
    setBox(ROOM, { text, mentions: [] });
    await render(desk());
    await act(async () => { useShellStore.setState({ deskCommands: section }); });
  };
  const commandRowsShown = () => Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-command]")).map((row) => row.dataset.deskCommand);

  it("opens the agent's commands on a / at the box's start, filtered as typed, each with its hint and what it does", async () => {
    await withCommands("/");
    expect(commandRowsShown()).toEqual(["/compact", "/context", "/code-review"]);
    const compact = document.body.querySelector("[data-desk-command='/compact']")!;
    expect(compact.querySelector("[data-desk-command-hint]")?.textContent).toBe("what to keep");
    expect(compact.querySelector("[data-desk-command-description]")?.textContent).toBe("Clear history but keep a summary");
    expect(document.body.querySelector("[data-desk-command-menu]")?.textContent).toContain("Claude Code commands");

    await withCommands("/con");
    expect(commandRowsShown()).toEqual(["/context"]);
    // Each opening of the menu asks the core once whether the list moved.
    expect(sent("desk_commands_check").at(-1)).toEqual({ agent: "claude" });
    // A name that holds the words further in comes after the ones it starts.
    await withCommands("/co");
    expect(commandRowsShown()).toEqual(["/compact", "/context", "/code-review"]);
    await withCommands("/review");
    expect(commandRowsShown()).toEqual(["/code-review"]);
  });

  it("writes the picked command and one space with ↵, sends nothing, and closes with Esc", async () => {
    await withCommands("/con");
    await key("Enter");
    expect(held(ROOM)?.draft.text).toBe("/context ");
    expect(posts()).toEqual([]);
    expect(commandRowsShown()).toEqual([]);

    await withCommands("/co");
    await key("ArrowDown");
    await press("[data-desk-command='/code-review']");
    expect(held(ROOM)?.draft.text).toBe("/code-review ");

    await withCommands("/co");
    await key("Escape");
    expect(commandRowsShown()).toEqual([]);
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "/co", mentions: [] }]);
  });

  it("opens no / menu for an agent whose session sent an empty list, past the first word or for a / inside the words", async () => {
    const cases: [string, DeskCommands | null][] = [
      ["/", { lists: { claude: [] }, unread: {} }],
      ["/compact now", commands],
      ["see /compact", commands],
    ];
    for (const [text, section] of cases) {
      await withCommands(text, section);
      expect(document.body.querySelector("[data-desk-command-menu]"), text).toBeNull();
    }
    // Another agent's list is never the chosen one's rows.
    await withCommands("/", { lists: { codex: claudeList }, unread: { claude: "sign_in" } });
    expect(document.body.querySelector<HTMLElement>("[data-desk-command-menu]")?.dataset.deskCommandUnread).toBe("sign_in");
    expect(commandRowsShown()).toEqual([]);
    // With no menu ↵ sends the words as they are.
    await withCommands("/", { lists: { claude: [] }, unread: {} });
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "/", mentions: [] }]);
  });

  it("says when no command matches, and ↵ then sends the words", async () => {
    await withCommands("/zzz");
    const line = document.body.querySelector<HTMLElement>("[data-desk-command-menu]");
    expect(line?.dataset.deskCommandMenu).toBe("none");
    expect(line?.textContent).toContain("No command matches");
    expect(line?.textContent).toContain("Claude Code commands");
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "/zzz", mentions: [] }]);
  });

  it("says Hide is reading an agent's list it never had, why one it could not read has none, and that it is on its way while a thread's session opens", async () => {
    await withCommands("/", { lists: {}, unread: { claude: "reading" } });
    const reading = document.body.querySelector<HTMLElement>("[data-desk-command-menu]");
    expect(reading?.dataset.deskCommandMenu).toBe("waiting");
    expect(reading?.textContent).toContain("Getting the command list");
    for (const [why, words] of [
      ["sign_in", "Sign in to this agent"],
      ["not_installed", "Not installed on this computer"],
      ["agent_off", "Switched off in Settings › Agents"],
      ["no_list", "sends no command list"],
      ["failed", "could not be read"],
      ["desk_off", "Turn on bots"],
    ] as const) {
      await withCommands("/", { lists: {}, unread: { claude: why } });
      const line = document.body.querySelector<HTMLElement>("[data-desk-command-menu]");
      expect(line?.dataset.deskCommandMenu, why).toBe("unread");
      expect(line?.dataset.deskCommandUnread).toBe(why);
      expect(line?.textContent).toContain(words);
      expect(line?.textContent).toContain("sends it as written");
    }
    await withCommands("/", { lists: {}, unread: { claude: "failed" } });
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "/", mentions: [] }]);
    // A thread whose agent session is still opening (`thinking`) says its list is on the way in its own box.
    await act(async () => root.unmount());
    root = createRoot(container);
    setBox(ROOM, { text: "", mentions: [] });
    setReplyDraft("/");
    await render(desk(), undefined, thread([], { state: "thinking" }));
    await act(async () => { useShellStore.setState({ deskCommands: null }); });
    const waiting = document.body.querySelector<HTMLElement>("[data-desk-command-menu]");
    expect(waiting?.dataset.deskCommandMenu).toBe("waiting");
    expect(waiting?.textContent).toContain("Getting the command list");
  });

  it("keeps the words typed after / bright in each name and mutes the rest", async () => {
    await withCommands("/co");
    expect(Array.from(document.body.querySelectorAll<HTMLElement>("[data-desk-command-match]")).map((name) => name.dataset.deskCommandMatch)).toEqual(["co", "co", "co"]);
    await withCommands("/");
    expect(document.body.querySelector("[data-desk-command-match]")).toBeNull();
  });

  it("shows a command that ended without a word as its own line, and a left-out command's notice", async () => {
    const reply = (id: number): DeskItem => ({ kind: "reply", id, agent: "claude", text: "", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
    await render(desk(), undefined, thread([
      { kind: "notice", id: 3, notice: "command_left_out", agent: "codex", detail: null },
      reply(4),
    ]));
    const lines = Array.from(document.body.querySelectorAll("[data-desk-reply-command-done]")).map((line) => line.textContent);
    expect(lines).toEqual(["Command finished"]);
    expect(document.body.querySelector("[data-desk-notice='command_left_out']")?.textContent).toBe("The bot doesn't send this command to Codex");
  });

  it("lists parents only in the @ menu, opens one with → or its fold and closes it with ← (B48)", async () => {
    setBox(ROOM, { text: "@", mentions: [] });
    await render(desk(), tree);
    expect(listed()).toEqual(["w1:lead", "w1:other"]);
    expect(document.body.querySelector("[data-desk-mention-line]")?.textContent).toBe("repo · main · 테스트 고치는 중");

    await key("ArrowRight");
    expect(listed()).toEqual(["w1:lead", "w1:child", "w1:other"]);
    await key("ArrowLeft");
    expect(listed()).toEqual(["w1:lead", "w1:other"]);
    await press("[data-desk-mention-fold]");
    expect(listed()).toEqual(["w1:lead", "w1:child", "w1:other"]);
  });

  // Operator 2026-12-03: a long list of recent sessions pushed the other groups far below, and the arrow keys moved
  // the highlight out of sight. With nothing after `@` each group shows three rows and `n개 모두 보기` on its title
  // (operator 2026-12-21), which ↵ opens in place; every move brings the highlighted row into view; a search lists every match.
  it("shows three rows a group with n개 모두 보기 while nothing is searched, opens it in place, and keeps the highlight in view", async () => {
    const many: DeskMentions = { sessions: [...Array.from({ length: 8 }, (_, at) => session(`w1:s${at}`, `s${at}`)), session("w1:kid", "kid", "w1:s0")], projects: [{ id: "/work/repo-home", name: "repo", sessions: [] }], threads: [] };
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    setBox(ROOM, { text: "@", mentions: [] });
    await render(desk(), many);
    expect(listed()).toEqual(["w1:s0", "w1:s1", "w1:s2"]);
    const more = () => document.body.querySelector<HTMLElement>("[data-desk-mention-more='sessions']");
    expect(more()?.textContent).toBe("Show all 8");
    // The projects stay in reach under the sessions' three rows.
    expect(document.body.querySelector("[data-desk-mention-project]")).not.toBeNull();
    // Review round 1 (C5): the box points at the panel's list and at each row the arrows reach, so a screen reader
    // reads it while the keyboard stays in the box.
    const box = () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!;
    const pointed = () => document.getElementById(box().getAttribute("aria-activedescendant") ?? "");
    expect(document.getElementById(box().getAttribute("aria-controls") ?? "")?.getAttribute("role")).toBe("listbox");
    expect(pointed()?.getAttribute("data-desk-mention-session")).toBe("w1:s0");
    // An opened parent's children come with it and take no other session's row.
    await key("ArrowRight");
    expect(listed()).toEqual(["w1:s0", "w1:kid", "w1:s1", "w1:s2"]);
    await key("ArrowLeft");
    await key("ArrowDown");
    expect(shown.at(-1), "the highlighted row is brought into view going down").toBe(document.body.querySelector("[data-desk-mention-session='w1:s1']"));
    await key("ArrowUp");
    await key("ArrowUp");
    expect(more()?.getAttribute("aria-selected"), "over the group's first row").toBe("true");
    expect(pointed(), "모두 보기 too").toBe(more());
    expect(shown.at(-1), "and going up").toBe(more());
    await key("Enter");
    expect(listed()).toHaveLength(8);
    expect(document.body.querySelector("[data-desk-mention-session='w1:s3']")?.getAttribute("aria-selected"), "the first row it brought in").toBe("true");
    expect(held(ROOM)?.draft.text, "opening a group writes nothing").toBe("@");
    // The open group's title folds it again.
    expect(more()?.textContent).toBe("Show fewer");
    await press("[data-desk-mention-more='sessions']");
    expect(listed()).toHaveLength(3);
    await key("Escape");
    expect(box().getAttribute("aria-activedescendant"), "a closed menu is pointed at no more").toBeNull();
    expect(box().getAttribute("aria-controls")).toBeNull();

    await act(async () => root.unmount());
    root = createRoot(container);
    setBox(ROOM, { text: "@s", mentions: [] });
    await render(desk(), many);
    expect(listed(), "a search lists every match").toHaveLength(8);
    expect(more()).toBeNull();
  });

  it("says in one row that nothing matches what follows @ and still sends the words with ↵ (Doop MentionMenu empty)", async () => {
    setBox(ROOM, { text: "@zzzz", mentions: [] });
    await render(desk(), tree);
    expect(document.body.querySelector("[data-desk-mention-empty]")?.textContent).toBe("No session or project matches");
    expect(listed()).toEqual([]);
    await key("Enter");
    expect(posts()).toEqual([{ ...TO_TALK, text: "@zzzz", mentions: [] }]);
  });

  it("closes the empty @ row with Esc", async () => {
    setBox(ROOM, { text: "@zzzz", mentions: [] });
    await render(desk(), tree);
    expect(document.body.querySelector("[data-desk-mention-empty]")).not.toBeNull();
    await key("Escape");
    expect(document.body.querySelector("[data-desk-mention-empty]")).toBeNull();
  });

  it("puts a picked session in the box as one chip, sends its token, and takes it out with one ⌫ (B49)", async () => {
    setBox(ROOM, { text: "@", mentions: [] });
    await render(desk(), tree);
    await press("[data-desk-mention-session='w1:other']");
    const other = { kind: "session" as const, id: "w1:other", name: "other", mark: "going" as const, agent_kind: "claude" };
    expect(held(ROOM)?.draft).toEqual({ text: "@session(w1:other other) ", mentions: [other] });
    expect(box().querySelectorAll("[data-desk-token]")).toHaveLength(1);
    expect(box().querySelector("[data-desk-session-chip]")?.textContent).toBe("other");

    await press("[data-desk-composer-send]");
    expect(posts()).toEqual([{ ...TO_TALK, text: "@session(w1:other other)", mentions: [{ kind: "session", id: "w1:other", name: "other" }] }]);

    // A sent post empties the box; the chip put back, the caret right after it, one ⌫ takes the whole chip.
    await act(async () => setBox(ROOM, { text: "@session(w1:other other) ", mentions: [other] }));
    await act(async () => {
      const range = document.createRange();
      range.setStartAfter(box().querySelector("[data-desk-token]")!);
      document.getSelection()!.removeAllRanges();
      document.getSelection()!.addRange(range);
    });
    await key("Backspace");
    expect(held(ROOM)?.draft.text).toBe(" ");
    expect(box().querySelectorAll("[data-desk-token]")).toHaveLength(0);
  });

  it("leaves a chip alone when ⌫ ends a Korean syllable's composition, which Safari reports as keyCode 229", async () => {
    setBox(ROOM, { text: "@", mentions: [] });
    await render(desk(), tree);
    await press("[data-desk-mention-session='w1:other']");
    await act(async () => {
      const range = document.createRange();
      range.setStartAfter(box().querySelector("[data-desk-token]")!);
      document.getSelection()!.removeAllRanges();
      document.getSelection()!.addRange(range);
      box().dispatchEvent(new KeyboardEvent("keydown", { key: "Backspace", keyCode: 229, bubbles: true, cancelable: true }));
    });
    expect(box().querySelectorAll("[data-desk-token]")).toHaveLength(1);
  });

  it("leaves the box, the `@` menu and a refusal's line alone on the Enter that ends a Korean syllable, which Safari reports as keyCode 229", async () => {
    const enter = (target: HTMLElement) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true, cancelable: true })); });
    setBox(ROOM, { text: "안녕", mentions: [] });
    await render(desk(), tree);
    await enter(box());
    expect(posts()).toEqual([]);
    expect(held(ROOM)?.draft.text).toBe("안녕");
    // The `@` menu does not take it as a choice.
    setBox(ROOM, { text: "@", mentions: [] });
    await show(desk());
    await enter(box());
    expect(held(ROOM)?.draft.mentions).toEqual([]);
    expect(document.body.querySelector("[data-desk-mention-session='w1:other']")).not.toBeNull();
  });

  /** A connected device's session beside Desk whose conversation showed `shown` with `hide file open`, its card listing `outputs`; the file reads the panel asked for. */
  async function remoteSessionShowed(shown: readonly string[], outputs: DeskOutput[]): Promise<Record<string, unknown>[]> {
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => { reads.push(event.payload as Record<string, unknown>); });
    const remoteRest = {
      navigator: {
        focused_device_id: "local", focused_checkout_id: null, focused_workspace_id: null,
        devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }, { id: "deepbox", label: "deepbox", kind: "remote", state: "connected" }],
        workspaces: [{ id: "w-deep", label: "deep", device_id: "deepbox", agent_scope: emptyScope(), checkouts: [
          { id: "c-deep", workspace_id: "w-deep", path: "/home/me/repo", label: "main", active_tab_id: "t1", strip: [], tabs: [{ id: "t1", panes: [{ id: "d:p1" }] }] },
        ] }],
      },
      status: { remote: [{ target_id: "deepbox", state: "connected" }] },
    } as unknown as SnapshotRest;
    const row = { pane_id: "d:p1", identity_label: "remote worker", agent_kind: "claude", mark: "going", device_id: "deepbox", state: { working: true, asking: false } } as never;
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    const calls = shown.map((path, index) => ({ sessionUpdate: "tool_call", toolCallId: `v${index}`, title: "Bash", kind: "execute", rawInput: { command: `hide file open ${path}` } }));
    const parts = Object.fromEntries(shown.map((path, index) => [`v${index}`, { kind: "view", view: "file", target: path }]));
    const thread = { generation: 1, state: "ready", pane_id: "d:p1", machine: "deepbox", failure: null, pane: "same", connected: true, has_older: false, older: "idle", input: null, queue: null,
      tail: { updates: [{ sessionUpdate: "user_message_chunk", content: { type: "text", text: "보여줘" } }, ...calls], parts, sessions: {} } };
    await act(async () => {
      const card: DeskJob = { id: "pane:d:p1", pane_id: "d:p1", title: "remote worker", agent_kind: "claude", project: { workspace_id: "w-deep", label: "deep" }, location: { kind: "checkout", label: "main" },
        state: "open", activity: "working", queue_position: null, now: "쓰는 중", plan: null, question: null, summary: null, pull_requests: [], outputs, joined: false, reason: null, failure: null, ask: null,
        mark: "going", mark_read: false, machine: "deepbox", disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
      useShellStore.setState({ rest: remoteRest, agents: [row], deskJobs: { jobs: [], workers: [], named: [card], records: [], moved: [], glance: NO_GLANCE } });
      // On its conversation, whose tiles and tray these read.
      useUiStore.getState().setDeskRoom((now) => openSession(now, "d:p1", { terminal: false }));
    });
    // The core answers the open with the session's thread.
    await act(async () => useShellStore.setState({ sessionThread: thread as never, sessionThreadHistory: { generation: 1, pages: [] } }));
    stubTabStripTokens();
    return reads;
  }

  /** What the last press asked Desk's own desk to open (PRD desk-own-desk D-12). */
  const lastOpen = () => sent("desk_view_open").at(-1);

  it("draws and opens a file a connected device's session showed from that device, which no card lists (PRD desk-2-ui B27)", async () => {
    const reads = await remoteSessionShowed(["/home/me/repo/new.md", "/home/me/repo/shot.png"], []);
    // Each tile's preview is read from the file on that device, as the open below reads it: the text's head, the image's size first.
    expect(reads).toMatchObject([{ path: "/home/me/repo/new.md", length: 4096, device_id: "deepbox", root: "/home/me/repo" }, { path: "/home/me/repo/shot.png", length: 1, device_id: "deepbox", root: "/home/me/repo" }]);
    await press("[data-desk-output='/home/me/repo/new.md'] [data-desk-tile-open]");
    expect(lastOpen()).toMatchObject({ kind: "file", device_id: "deepbox", path: "/home/me/repo/new.md" });
  });

  it("draws an image the card lists from the card's own checkout, not the session's, and opens it as a tab of 파일", async () => {
    const listed: DeskOutput = { id: "view-9", kind: "image", label: "shot.png", thumb: null, seen: true, pr_state: null, device_id: "deepbox", checkout: "/home/me/wt", path: "/home/me/wt/shot.png", url: null };
    const reads = await remoteSessionShowed(["/home/me/wt/shot.png"], [listed]);
    // The shelf and the conversation draw the same file, read once.
    expect(reads).toMatchObject([{ path: "/home/me/wt/shot.png", length: 1, device_id: "deepbox", root: "/home/me/wt" }]);
    await press("[data-desk-hide-part='view'] [data-desk-output='view-9'] [data-desk-tile-open]");
    // An image file opens as any file does (operator 2026-12-22): the View the card lists, from its own checkout on its device.
    expect(lastOpen()).toMatchObject({ kind: "output", device_id: "deepbox", checkout: "/home/me/wt", id: "view-9" });
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "files", picture: null });
  });

  // mission-135 tray-views: beside Desk the tray's 볼 것 reads the session's card, the list its head's `뷰 N` chip reads.
  it("lists the card's Views not looked at as 볼 것 over the box of the session beside Desk, and opens one from its row", async () => {
    const unseen: DeskOutput = { id: "view-3", kind: "doc", label: "plan.md", thumb: null, seen: false, pr_state: null, device_id: "deepbox", checkout: "/home/me/repo", path: "/home/me/repo/docs/plan.md", url: null };
    const seen: DeskOutput = { ...unseen, id: "view-4", label: "old.md", path: "/home/me/repo/old.md", seen: true };
    await remoteSessionShowed([], [unseen, seen]);
    const head = document.body.querySelector<HTMLElement>("[data-desk-thread-asks] [data-tray-views-head]")!;
    // One View is its own row (one-regular.html ①): a press opens it at once.
    expect(head.textContent).toBe("To look at·plan.md");
    await act(async () => head.click());
    expect(lastOpen()).toEqual({ kind: "output", thread: null, device_id: "deepbox", checkout: "/home/me/repo", id: "view-3" });
  });

  // PRD bot-thread-analysis D-07, B6, B7: the thread's line and its conversation's foot say Hide AI's line for the turn once
  // it came, timed as before, and neither says it past the turn's end.
  it("says Hide AI's turn line on the thread's line and at the conversation's foot while the bot answers", async () => {
    const answered: DeskItem = { kind: "reply", id: 2, agent: "claude", text: "x", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    await render(desk(), undefined, thread([answered], { state: "thinking", row: { mark: "going" } }));
    await act(async () => useShellStore.setState({ deskLive: writingNow({ text: "", step: "other", sent_at_ms: Date.now() - 7_000 }) }));
    const foot = () => document.body.querySelector(`${OPEN} [data-working-line]`);
    expect(foot()?.textContent).toContain("Running a command");
    await show(desk(), thread([answered], { state: "thinking", row: { mark: "going", working_line: "시안 두 개 만드는 중" } }));
    expect(foot()?.getAttribute("data-working-line-ai")).toBe("true");
    expect(foot()?.textContent).toMatch(/^시안 두 개 만드는 중\ds$/);
    await act(async () => useUiStore.getState().setDeskRoom(() => DESK_ROOM_CLOSED));
    const bar = () => document.body.querySelector("[data-desk-line='1']")!;
    expect(bar().querySelector("[data-working-line]")?.textContent).toBe("시안 두 개 만드는 중");
    expect(bar().querySelector("[data-desk-line-end]")?.textContent).toMatch(/^\ds$/);
    await act(async () => useShellStore.setState({ deskLive: null }));
    await show(desk(), thread([answered], { state: "done", row: { mark: "quiet" } }));
    expect(bar().querySelector("[data-working-line]")).toBeNull();

  });

  it("keeps one working line from the send to the turn's end, saying its step, and drops it while an approval waits (feedback 1 c3)", async () => {
    await render(desk(), undefined, thread());
    const line = () => document.body.querySelector(`${OPEN} [data-working-line]`)?.getAttribute("data-working-line") ?? null;
    expect(line()).toBeNull();
    await act(async () => useShellStore.setState({ deskLive: writingNow({ text: "" }) }));
    expect(line()).toBe("thinking");
    await act(async () => useShellStore.setState({ deskLive: writingNow({ text: "찾아보겠습니다." }) }));
    expect(line()).toBe("answering");
    await act(async () => useShellStore.setState({ deskLive: writingNow({ text: "찾아보겠습니다.", step: "files" }) }));
    expect(line()).toBe("files");
    expect(document.body.querySelector("[data-working-line]")?.textContent).toContain("Reading files");
    const waits: DeskItem = { kind: "approval", id: 7, card: "command", command: "npm run build", folder: "~/repo/web", reason: null, state: "waiting", options: [{ id: "allow-once", kind: "allow_once", name: "Yes" }], chosen: null, refusal: null };
    await show(desk(), thread([waits]));
    expect(line()).toBeNull();
    await show(desk(), thread());
    await act(async () => useShellStore.setState({ deskLive: null }));
    expect(line()).toBeNull();
  });

  it("turns a session, a mission and a file a streaming answer names into chips as each is written, before the answer ends", async () => {
    const asked: string[] = [];
    configureFileBytes((event) => {
      const read = event.payload as Record<string, unknown>;
      asked.push(read.path as string);
      queueMicrotask(() => answerBytes(read, [35], 40));
    });
    const held = { id: "mission-63", title: "결제 흐름 정리", status: "running", nodes: [], conductor: { present: true }, decision: null, question: null, delay: null, closed_at_unix_ms: null };
    await render(desk(), undefined, thread());
    await act(async () => useShellStore.setState({ rest: { ...rest, missions: { items: [held] } } as unknown as SnapshotRest }));
    // The core reads each token once its parenthesis closes and sends it with the words so far; the last line is still being written.
    const text = "@session(w1:p2 fix login)이 /work/repo-home/notes/live.md 를 고쳤고\n@mission(mission-63 결제 흐름 정리)도 /work/repo-home/notes/pla";
    await act(async () => useShellStore.setState({ deskLive: writingNow({ text, mentions: [{ pane_id: "w1:p2", name: "fix login", agent_kind: null, mark: null }], missions: [{ id: "mission-63", title: "결제 흐름 정리" }] }) }));
    const reply = () => document.body.querySelector("[data-desk-reply='live']")!;
    await vi.waitFor(() => expect(reply().querySelector("[data-mission-chip-lines='1']")).not.toBeNull());
    expect(reply().querySelector("[data-desk-session-chip]")?.textContent).toBe("fix login");
    expect(reply().textContent).not.toContain("@session(");
    expect(reply().textContent).not.toContain("@mission(");
    // A path on a finished line is looked up and becomes its chip; one still being written is never asked for.
    // (Its own path, so the answer checks this file keeps for 10 s name nothing another test asks about.)
    await vi.waitFor(() => expect(reply().querySelector("[data-desk-file-chip='project']")?.textContent).toBe("live.md"));
    expect(asked).toEqual(["/work/repo-home/notes/live.md"]);
  });

  it("draws a file an answer names inside a project as a chip that opens it on Hide Bot's desk, and leaves a missing path and code as words (feedback 2 frame M [2])", async () => {
    const asked: Record<string, unknown>[] = [];
    configureFileBytes((event) => {
      const read = event.payload as Record<string, unknown>;
      asked.push(read);
      queueMicrotask(() => (read.path === "/work/repo-home/docs/report.md" ? answerBytes(read, [35], 40) : receiveBytesError({ request_id: read.request_id as string, reason: "not_found" })));
    });
    await render(desk(), undefined, thread([{ kind: "reply", id: 1, text: "정리는 /work/repo-home/docs/report.md 에, 옛 메모는 /work/repo-home/old/notes.md 에 있어요.\n```\ncat /work/repo-home/docs/report.md\n```", agent: "claude", at_ms: 0, state: "done", mentions: [], missions: [], thought_ms: null, steps: {} }]));
    await vi.waitFor(() => expect(document.body.querySelectorAll("[data-desk-file-chip]")).toHaveLength(1));
    const chip = document.body.querySelector<HTMLElement>("[data-desk-file-chip='project']")!;
    expect(chip.textContent).toBe("report.md");
    expect(document.body.textContent).toContain("/work/repo-home/old/notes.md");
    expect(asked.map((read) => read.path).sort()).toEqual(["/work/repo-home/docs/report.md", "/work/repo-home/old/notes.md"]);
    stubTabStripTokens();
    // The room is on screen with Hide Bot's desk, so the chip opens where a link pressed there opens (`linkWhere`).
    const layout = { root: { area: { id: "a1", active: null, displays: [] } }, active_area: "a1", display_count: 0, limits: { areas: 6, depth: 3, displays: 32 } };
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: { device_id: "local", path: "hide:desk", layout, opened: 0 } } as unknown as SnapshotRest }));
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => chip.click());
    expect(sent("desk_view_open")).toEqual([expect.objectContaining({ kind: "file", device_id: "local", path: "/work/repo-home/docs/report.md" })]);
  });

  // Operator decision 2026-12-17 (mockup views-right ③): a file the bot opened while its desk stood behind is told only by
  // 볼 것 marks, 개요's file row and the chip of the reply that names it, until someone looks at it.
  it("marks a file chip whose file a bot opened and no one looked at with 개요's 볼 것 mark", async () => {
    configureFileBytes((event) => {
      const read = event.payload as Record<string, unknown>;
      queueMicrotask(() => answerBytes(read, [35], 40));
    });
    await render(desk(), undefined, thread([{ kind: "reply", id: 1, text: "열었어요: /work/repo-home/docs/shot.png", agent: "claude", at_ms: 0, state: "done", mentions: [], missions: [], thought_ms: null, steps: {} }]));
    await vi.waitFor(() => expect(document.body.querySelector("[data-desk-file-chip='project']")).not.toBeNull());
    const unseen = () => document.body.querySelector("[data-desk-file-chip='project']")?.getAttribute("data-desk-file-chip-unseen") ?? null;
    expect(unseen()).toBeNull();
    const file = { id: "v1", kind: "image" as const, label: "shot.png", thumb: null, seen: false, pr_state: null, device_id: "local", checkout: "/work/repo-home", path: "/work/repo-home/docs/shot.png", url: null, pane_id: null, bot: "hide" };
    const glance = (seen: boolean) => act(async () => useShellStore.setState({ deskJobs: { ...useShellStore.getState().deskJobs!, glance: { sessions: [], files: [{ thread: null, opened_at_unix_ms: null, ...file, seen }], bot_files_more: {} } } }));
    await glance(false);
    expect(unseen()).toBe("true");
    expect(document.body.querySelector("[data-desk-file-chip='project'] [data-desk-output-unseen]")).not.toBeNull();
    await glance(true);
    expect(unseen()).toBeNull();
  });

  // The one link rule (docs/ui-behavior/terminal.md, Terminal links; operator decision 2026-12-04): a press in a bot's room
  // never leaves the room, and Hide Bot's desk cannot hold a file outside every project, so the system opens it.
  it("hands a path outside every project from its chip to the system in a bot's room, and never reads it (feedback 2 frame M [2])", async () => {
    const outside = "/Users/me/Downloads/crash.log";
    const openPath = vi.fn();
    const probePaths = vi.fn(async (paths: string[]) => paths.map((path) => (path === outside ? { real: path, kind: "file" as const } : null)));
    window.hideHost = { kind: "electron", platform: "darwin", probePaths, openPath } as never;
    const asked: unknown[] = [];
    configureFileBytes((event) => asked.push(event.payload));
    try {
      await render(desk(), undefined, thread([{ kind: "reply", id: 1, text: `크래시 로그는 ${outside} 에 있어요.`, agent: "claude", at_ms: 0, state: "done", mentions: [], missions: [], thought_ms: null, steps: {} }]));
      await vi.waitFor(() => expect(document.body.querySelector("[data-desk-file-chip='outside']")).not.toBeNull());
      await act(async () => document.body.querySelector<HTMLElement>("[data-desk-file-chip='outside']")!.click());
      expect(openPath).toHaveBeenCalledWith(outside);
      expect(asked).toEqual([]);
      expect(sent("desk_view_open")).toEqual([]);
    } finally {
      delete (window as { hideHost?: unknown }).hideHost;
    }
  });

  // Review round 1 (second reviewer): the first post's chips stay pressable, and a gone thread's chip there is dimmed.
  it("keeps the first post's chips pressable, and dims a thread no longer kept (B12, B20)", async () => {
    const old = { kind: "thread" as const, id: "7", name: "old" };
    await render(desk(), undefined, thread([], { head: { text: "@thread(7 old) 처럼 @project(/work/repo-home repo) 고쳐 줘", mentions: [old, repo], attachments: [] }, gone: [7] }));
    expect(document.body.querySelector(`${OPEN} button [data-mention-chip], ${OPEN} button button`)).toBeNull();
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-chip-gone]`)).not.toBeNull();
    // The first post's words hold the box's tokens, read as chips, never shown as their spelling.
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-first]`)?.textContent).not.toContain("@thread(");
    await press(`${OPEN} [data-desk-thread-first] [data-mention-chip='project']`);
    expect(sent("focus_checkout")).toEqual([expect.objectContaining({ workspace_id: "w-repo", checkout_id: "c-home" })]);
  });

  // Review rounds 2 and 3 (C3): a chip on an earlier page is dimmed from that page's read; a sweep keeps the earlier
  // replies where the reader is and asks which threads their chips name are gone (`gone`), each number once, a hundred
  // a call, one call after another, so replies on pages cut short and replies the core no longer keeps are checked.
  const naming: DeskItem = { kind: "user", id: 5, text: "@thread(7 old) 처럼 고쳐 줘", at_ms: 0, mentions: [{ kind: "thread", id: "7", name: "old" }] };
  const newest: DeskItem = { kind: "reply", id: 10, agent: "claude", text: "newest", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
  const sweepOnce = async () => {
    await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, sweep_rev: useShellStore.getState().deskThreads!.sweep_rev + 1 } }));
    await settle();
  };
  const chipGone = () => document.body.querySelector(`${OPEN} [data-desk-thread-chip-gone]`);
  /** Answers reads with the newest page and `earlier` before it, and `gone` calls from `gone`, recording each. */
  const fakeThreads = (earlier: (before: number) => unknown, gone: () => ReadonlySet<number>, asks: number[][] = []) => {
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if ("gone" in one) {
        asks.push(one.gone.threads);
        return { ok: true, value: { gone: one.gone.threads.filter((number) => gone().has(number)) } };
      }
      if (!("read" in one)) return answer(call);
      const page = pageOf(thread([newest]), rev);
      return one.read.before === undefined ? { ok: true, value: { ...page, more: true, gone_threads: [] } } : earlier(one.read.before);
    };
    return asks;
  };
  const earlierPage = (items: DeskItem[], more = false) => ({ ok: true, value: { ...pageOf(thread([newest]), rev), items, more, gone_threads: [] } });

  // mission-132 structure check: a question in the thread's 확인할 것 is gone to by its item, the page before read in
  // while its card is not drawn, as a session's tray goes to its message.
  it("goes to the tray's question past the page drawn, reading earlier pages until its card stands", async () => {
    const card: DeskItem = { kind: "ask", id: 3, question: "Dark mode too?", choices: ["Yes", "No"], session: null, at_ms: 0, answer: null };
    const between: DeskItem = { kind: "user", id: 6, text: "between", at_ms: 0, mentions: [] };
    const question = { id: "desk:1:3", thread: 1, bot: "hide", title: "first post", since_unix_ms: 0, menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "bot" as const, line: "Dark mode too?" } };
    const pages: Record<number, { items: DeskItem[]; more: boolean }> = { 10: { items: [between], more: true }, 6: { items: [card], more: false } };
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if (!("read" in one)) return answer(call);
      const page = { ...pageOf(thread([newest]), rev), question, gone_threads: [] };
      const before = one.read.before;
      return { ok: true, value: before === undefined ? { ...page, more: true } : { ...page, ...pages[before] } };
    };
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    await render(desk(), undefined, thread([newest]));
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='3']`), "the card is not on the page drawn").toBeNull();
    await press(`${OPEN} [data-desk-thread-ask='desk:1:3']`);
    for (let page = 0; page < 3; page += 1) await settle();
    expect(threadCalls.made.filter((call) => "read" in (call as DeskThreadCall) && (call as { read: { before?: number } }).read.before !== undefined)).toEqual([{ read: { thread: 1, before: 10 } }, { read: { thread: 1, before: 6 } }]);
    expect(shown.at(-1)?.getAttribute("data-scroll-anchor"), "its card is brought into view").toBe("3");
  });

  // Operator 2026-12-10: the tray opens the body after the last operator message before its question,
  // even if a reminder or a bot question card now carries the ask id. Approval cards still open themselves.
  it.each(["question", "bot", "approval"] as const)("opens the turn's body for %s, keeping approval on its card", async (kind) => {
    const first = { ...newest, id: 2, text: "이전 본문" };
    const user: DeskItem = { kind: "user", id: 3, text: "새 본문을 확인할게요", at_ms: 0, mentions: [] };
    const bodyReply = { ...newest, id: 4, text: "확인할 본문입니다" };
    const card: DeskItem = { kind: "ask", id: 6, question: "이 내용을 진행할까요?", choices: ["네", "아니요"], session: null, at_ms: 0, answer: null };
    const reminder = { ...newest, id: 7, text: "위에꺼를 확인하고 알려주세요" };
    const laterUser: DeskItem = { ...user, id: 8, text: "추가 질문" };
    const after = { ...newest, id: 9, text: "나중 답글" };
    const item = kind === "question" ? 7 : 6;
    const ask: DeskThreadAsk["ask"] = kind === "approval" ? { kind, card: "edit" } : { kind, line: "이 내용을 진행할까요?" };
    const question = { id: `desk:1:${item}`, thread: 1, bot: "hide", title: "first post", since_unix_ms: 0, menu: { replies: 0, unread: false, running: 0 }, ask };
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    await render(desk(), undefined, thread([first, user, bodyReply, card, reminder, laterUser, after], { question }));
    await press(`${OPEN} [data-desk-thread-ask='${question.id}']`);
    await settle();
    expect(shown.at(-1)?.getAttribute("data-scroll-anchor")).toBe(kind === "approval" ? "6" : "4");
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-ask-row='${question.id}']`)?.getAttribute("data-lit")).toBe("true");
    expect(sent("desk_ask_fold")).toEqual([]);
  });

  it.each(["question", "bot"] as const)("opens the first reply to the initial post for %s and starts over on another press", async (kind) => {
    const bodyReply = { ...newest, id: 2, text: "처음 확인할 본문" };
    const card: DeskItem = { kind: "ask", id: 3, question: "진행할까요?", choices: [], session: null, at_ms: 0, answer: null };
    const question = { id: `desk:1:${kind === "bot" ? 3 : 10}`, thread: 1, bot: "hide", title: "first post", since_unix_ms: 0, menu: { replies: 0, unread: false, running: 0 }, ask: { kind, line: "진행할까요?" } };
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    await render(desk(), undefined, thread([bodyReply, card, newest], { question }));
    for (let pressAgain = 0; pressAgain < 2; pressAgain += 1) {
      shown.length = 0;
      await press(`${OPEN} [data-desk-thread-ask='${question.id}']`);
      await settle();
      expect(shown.at(-1)?.getAttribute("data-scroll-anchor")).toBe("2");
    }
  });

  it.each(["question", "bot"] as const)("reads back past a held %s to find the first reply after the operator", async (kind) => {
    const bodyReply = { ...newest, id: 4, text: "확인할 본문입니다" };
    const user: DeskItem = { kind: "user", id: 3, text: "확인할 내용을 보여줘", at_ms: 0, mentions: [] };
    const card: DeskItem = { kind: "ask", id: 9, question: "진행할까요?", choices: [], session: null, at_ms: 0, answer: null };
    const question = { id: `desk:1:${kind === "bot" ? 9 : 10}`, thread: 1, bot: "hide", title: "first post", since_unix_ms: 0, menu: { replies: 0, unread: false, running: 0 }, ask: { kind, line: "진행할까요?" } };
    const pages: Record<number, { items: DeskItem[]; more: boolean }> = {
      9: { items: [{ ...newest, id: 7, text: "중간 답글" }], more: true },
      7: { items: [user, bodyReply], more: true },
    };
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if (!("read" in one)) return answer(call);
      const page = { ...pageOf(thread([card, newest]), rev), question, gone_threads: [] };
      return { ok: true, value: one.read.before === undefined ? { ...page, more: true } : { ...page, ...pages[one.read.before] } };
    };
    const shown: Element[] = [];
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) { shown.push(this); });
    await render(desk(), undefined, thread([card, newest]));
    await press(`${OPEN} [data-desk-thread-ask='${question.id}']`);
    for (let page = 0; page < 3; page += 1) await settle();
    expect(shown.at(-1)?.getAttribute("data-scroll-anchor")).toBe("4");
    expect(threadCalls.made.filter((call) => "read" in (call as DeskThreadCall) && (call as { read: { before?: number } }).read.before !== undefined)).toEqual([{ read: { thread: 1, before: 9 } }, { read: { thread: 1, before: 7 } }]);
  });

  // PR 3739 review: the tray's row stays lit while the card it went to is lit, and goes out however that light ends,
  // here taken over by a quote pressed before the card's fill faded (a test window plays no animation to its end).
  it("lights the tray's question until the card it went to is no longer lit, a quote pressed meanwhile ending it", async () => {
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => undefined);
    const card: DeskItem = { kind: "ask", id: 3, question: "Dark mode too?", choices: ["Yes", "No"], session: null, at_ms: 0, answer: null };
    const asking: DeskItem = { kind: "reply", id: 4, agent: "claude", text: "Light is done.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], lines: [{ kind: "item", at: 0, id: 3 }], steps: {} };
    const later: DeskItem = { kind: "reply", id: 5, agent: "claude", text: "Dark is next.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    const quoting: DeskItem = { kind: "user", id: 6, text: "> [Hide · 09:00](#item-5)\n> Dark is next.\n\nok", at_ms: 0, mentions: [] };
    const question = { id: "desk:1:3", thread: 1, bot: "hide", title: "first post", since_unix_ms: 0, menu: { replies: 0, unread: false, running: 0 }, ask: { kind: "bot" as const, line: "Dark mode too?" } };
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => ("read" in (call as DeskThreadCall) ? { ok: true, value: { ...pageOf(thread([card, asking, later, quoting]), rev), question, gone_threads: [] } } : answer(call));
    await render(desk(), undefined, thread([card, asking, later, quoting]));
    const tray = () => document.body.querySelector(`${OPEN} [data-desk-thread-ask-row='desk:1:3']`)?.getAttribute("data-lit") ?? null;
    const lit = () => [...document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-quoted='true']`)].map((one) => one.dataset.scrollAnchor);
    await press(`${OPEN} [data-desk-thread-ask='desk:1:3']`);
    await settle();
    // The card stands inside the reply it was asked in, in the reply's own first row.
    expect(lit()).toEqual(["4"]);
    expect(tray()).toBe("true");
    await press(`${OPEN} [data-desk-quote='5']`);
    await settle();
    expect(lit()).toEqual(["5"]);
    expect(tray(), "the tray's row goes out with the go the quote took over").toBeNull();
  });

  // PRD bot-thread-analysis B10, B15: a record line's source chip opens the thread at the message its turn answered, the
  // reply that follows it brought into view and lit once, on the thread already open too; the press is then spent.
  it("goes to the reply that follows a source chip's item and lights it, each press again", async () => {
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => undefined);
    const asked: DeskItem = { kind: "user", id: 3, text: "tray 동작도 봐 줘", at_ms: 0, mentions: [] };
    const answered: DeskItem = { kind: "reply", id: 4, agent: "claude", text: "tray 동작은 직접 확인하지 못했어요.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    const next: DeskItem = { kind: "user", id: 5, text: "고마워", at_ms: 0, mentions: [] };
    const last: DeskItem = { kind: "reply", id: 6, agent: "claude", text: "네.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    await render(desk(), undefined, thread([asked, answered, next, last]));
    const lit = () => [...document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-quoted='true']`)].map((one) => one.dataset.scrollAnchor);
    expect(lit()).toEqual([]);
    await act(async () => createActions(() => true).openDeskThread(1, "hide", { item: 3 }));
    await settle();
    expect(lit()).toEqual(["4"]);
    expect(useUiStore.getState().deskRoom.seek, "the press is spent").toBeNull();
    await act(async () => createActions(() => true).openDeskThread(1, "hide", { item: 5 }));
    await settle();
    expect(lit()).toEqual(["6"]);
  });

  // A line from the turn the first post started names the first post, the page's head, which the held items leave out:
  // the chip lands on the first reply (live check, mission-143).
  it("goes from a source chip naming the first post to the first reply", async () => {
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => undefined);
    const notice: DeskItem = { kind: "notice", id: 2, notice: "started", text: "", at_ms: 0 } as unknown as DeskItem;
    const answered: DeskItem = { kind: "reply", id: 3, agent: "claude", text: "config/app.json이 올바른 JSON이 아니에요.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    const next: DeskItem = { kind: "user", id: 4, text: "고마워", at_ms: 0, mentions: [] };
    const last: DeskItem = { kind: "reply", id: 5, agent: "claude", text: "네.", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
    await render(desk(), undefined, thread([notice, answered, next, last]));
    const lit = () => [...document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-quoted='true']`)].map((one) => one.dataset.scrollAnchor);
    await act(async () => createActions(() => true).openDeskThread(1, "hide", { item: 1 }));
    await settle();
    expect(lit()).toEqual(["3"]);
  });

  it("keeps the earlier replies on a sweep and dims a chip there to a thread the sweep took", async () => {
    let gone = new Set<number>();
    fakeThreads(() => earlierPage([naming]), () => gone);
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='5']`), "the earlier reply is held").not.toBeNull();
    expect(chipGone(), "its thread is kept").toBeNull();
    gone = new Set([7]);
    await sweepOnce();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='5']`), "the sweep keeps it where the reader is").not.toBeNull();
    expect(chipGone(), "its thread is named gone").not.toBeNull();
  });

  it("checks every held earlier reply after a sweep, however short the core cut their pages", async () => {
    let gone = new Set<number>();
    const post = (id: number): DeskItem => (id === 1 ? { ...naming, id: 1 } : { kind: "user", id, text: `post ${id}`, at_ms: 0, mentions: [] });
    const earlierOf: Record<number, number> = { 10: 6, 6: 5, 5: 4, 4: 3, 3: 2, 2: 1 };
    fakeThreads((before) => earlierPage([post(earlierOf[before]!)], earlierOf[before]! > 1), () => gone);
    await render(desk(), undefined, thread([newest]));
    for (let page = 0; page < 6; page += 1) {
      await press("[data-desk-thread-earlier]");
      await settle();
    }
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='1']`), "six earlier pages held").not.toBeNull();
    gone = new Set([7]);
    await sweepOnce();
    expect(chipGone(), "the sixth earlier page's chip is checked").not.toBeNull();
  });

  it("checks a reply the core no longer keeps by the threads its chips name, a dimmed one and a live one", async () => {
    let gone = new Set<number>();
    const both: DeskItem = { kind: "user", id: 4, text: "@thread(7 old) @thread(8 alive)", at_ms: 0, mentions: [{ kind: "thread", id: "7", name: "old" }, { kind: "thread", id: "8", name: "alive" }] };
    let kept = true;
    const asks = fakeThreads(() => (kept ? earlierPage([both, naming]) : { ok: false, code: "item_not_found" }), () => gone);
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    // Newer replies pushed these out of what the core keeps; the window still shows them.
    kept = false;
    gone = new Set([7]);
    await sweepOnce();
    expect(asks, "each number once, in one call").toEqual([[7, 8]]);
    const chips = Array.from(document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-scroll-anchor='4'] [data-desk-thread-chip-gone]`));
    expect(chips.map((chip) => chip.textContent), "the deleted one dims").toEqual(["#7 old"]);
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='4'] button`)?.textContent, "the kept one still opens").toContain("8 alive");
  });

  it("asks about a hundred threads a call, one call after the other", async () => {
    const many: DeskItem[] = Array.from({ length: 10 }, (_, at) => ({ kind: "user", id: at + 1, text: "chips", at_ms: 0, mentions: Array.from({ length: 15 }, (_, one) => ({ kind: "thread", id: String(100 + at * 15 + one), name: "t" })) }));
    const asks = fakeThreads(() => earlierPage(many), () => new Set([249]));
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    await sweepOnce();
    expect(asks.map((one) => one.length)).toEqual([100, 50]);
    expect(new Set(asks.flat()).size, "no number twice").toBe(150);
  });

  it("checks the held earlier replies after a sweep even when a newer read overtakes it or a check call fails", async () => {
    let gone = new Set<number>();
    let newestReads = 0;
    let sweptAt: number | null = null;
    let failOnce = false;
    const asks: number[][] = [];
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if ("gone" in one) {
        asks.push(one.gone.threads);
        if (failOnce) {
          failOnce = false;
          return { ok: false, code: "desk_unavailable" };
        }
        return { ok: true, value: { gone: one.gone.threads.filter((number) => gone.has(number)) } };
      }
      if (!("read" in one)) return answer(call);
      const page = pageOf(thread([newest]), rev);
      if (one.read.before !== undefined) return earlierPage([naming]);
      newestReads += 1;
      // The sweep's own newest read never answers: a newer one overtakes it.
      if (sweptAt !== null && newestReads === sweptAt + 1) return new Promise(() => undefined);
      return { ok: true, value: { ...page, more: true, gone_threads: [] } };
    };
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    gone = new Set([7]);
    sweptAt = newestReads;
    failOnce = true;
    await sweepOnce();
    expect(chipGone(), "the check's call failed").toBeNull();
    // The thread changes: a newer read, which starts the check again.
    await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, rows: [threadRowOf(thread([newest]), rev + 1)] } }));
    await settle();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='5']`), "the earlier reply stays").not.toBeNull();
    expect(chipGone(), "the check ran again").not.toBeNull();
    // Once done, a further change asks nothing more.
    await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, rows: [threadRowOf(thread([newest]), rev + 2)] } }));
    await settle();
    expect(asks).toEqual([[7], [7]]);
  });

  // Review round 4 (C3): a check whose call a closing socket refused resumes when the connection comes back, the thread
  // quiet and its row and sweep unchanged, and on the next earlier page read in.
  it("resumes a sweep's check that a closed socket refused when the connection comes back, the thread quiet", async () => {
    let gone = new Set<number>();
    let closed = false;
    const asks: number[][] = [];
    fakeThreads(() => earlierPage([naming]), () => gone, asks);
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => ("gone" in (call as DeskThreadCall) && closed ? (asks.push([]), { ok: false, code: "socket_closed" }) : answer(call));
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    gone = new Set([7]);
    closed = true;
    await act(async () => useShellStore.setState({ connection: "reconnecting" }));
    await sweepOnce();
    expect(chipGone(), "the check's call was refused").toBeNull();
    closed = false;
    await act(async () => useShellStore.setState({ connection: "live" }));
    await settle();
    expect(chipGone(), "the connection back, the check ran").not.toBeNull();
    expect(asks, "once refused, once answered").toEqual([[], [7]]);
  });

  it("resumes a sweep's refused check when the next earlier page is read in", async () => {
    let gone = new Set<number>();
    let refuse = true;
    const asks: number[][] = [];
    const older: DeskItem = { kind: "user", id: 3, text: "older", at_ms: 0, mentions: [] };
    fakeThreads((before) => (before === 10 ? earlierPage([naming], true) : earlierPage([older])), () => gone, asks);
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      if (!("gone" in (call as DeskThreadCall)) || !refuse) return answer(call);
      refuse = false;
      return { ok: false, code: "socket_closed" };
    };
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await settle();
    gone = new Set([7]);
    await sweepOnce();
    expect(chipGone(), "the check's call was refused").toBeNull();
    await press("[data-desk-thread-earlier]");
    await settle();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='3']`), "the next page is read in").not.toBeNull();
    expect(chipGone(), "and the check ran").not.toBeNull();
    expect(asks).toEqual([[7]]);
  });

  it("drops an earlier read asked before a sweep, and the next scroll up reads it again", async () => {
    const waiting: ((answer: unknown) => void)[] = [];
    const answer = threadCalls.answer;
    threadCalls.answer = (call) => {
      const one = call as DeskThreadCall;
      if (!("read" in one)) return answer(call);
      const page = pageOf(thread([newest]), rev);
      if (one.read.before === undefined) return { ok: true, value: { ...page, more: true, gone_threads: [] } };
      const earlier = { ok: true, value: { ...page, items: [naming], more: false, gone_threads: waiting.length === 0 ? [] : [7] } };
      return waiting.length === 0 ? new Promise((done) => { waiting.push(() => done(earlier)); }) : earlier;
    };
    await render(desk(), undefined, thread([newest]));
    await press("[data-desk-thread-earlier]");
    await sweepOnce();
    await act(async () => waiting[0]!(undefined));
    await settle();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='5']`), "the answer from before the sweep is dropped").toBeNull();
    await press("[data-desk-thread-earlier]");
    await settle();
    expect(document.body.querySelector(`${OPEN} [data-scroll-anchor='5']`), "asked again, it comes").not.toBeNull();
    expect(chipGone()).not.toBeNull();
  });

  it("opens the checkout a project chip names", async () => {
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@project(/work/repo-home repo) fix the build", at_ms: 0, mentions: [repo] }]));
    await press("[data-mention-chip='project']");
    expect(sent("focus_checkout")).toEqual([expect.objectContaining({ workspace_id: "w-repo", checkout_id: "c-home" })]);
  });

  // Operator decision 2026-12-04: in a bot thread Escape is ■'s press while the bot works and nothing otherwise; it never
  // closes the thread, and an open menu takes it first.
  it("stops the thread's reply with Escape while it is written, does nothing at rest or while it asks, and never closes", async () => {
    await act(async () => useUiStore.setState({ screen: { kind: "desk" } }));
    await render(desk(), undefined, thread());
    const remove = installKeyboard(createActions(() => true));
    const esc = (from: HTMLElement = document.body) => act(async () => { from.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    try {
      await esc();
      await esc(replyBox());
      expect([useUiStore.getState().deskRoom.thread, stops()]).toEqual([1, []]);
      await act(async () => useShellStore.setState({ deskLive: writingNow({ text: "답을 쓰는 중" }) }));
      // An Escape that ends an input method's composition is the input method's, wherever ■ could be reached from.
      for (const composing of [{ isComposing: true }, { keyCode: 229 }]) {
        await act(async () => { replyBox().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true, ...composing })); });
      }
      expect(stops()).toEqual([]);
      const closeMenu = vi.fn();
      const pop = useUiStore.getState().pushEscape(closeMenu);
      await esc();
      expect([closeMenu.mock.calls.length, stops()]).toEqual([1, []]);
      await act(async () => pop());
      await esc(replyBox());
      await esc();
      expect(stops()).toEqual([{ thread: 1 }, { thread: 1 }]);
      const waits: DeskItem = { kind: "approval", id: 7, card: "command", command: "npm run build", folder: "~/repo/web", reason: null, state: "waiting", options: [{ id: "allow-once", kind: "allow_once", name: "Yes" }], chosen: null, refusal: null };
      await show(desk(), thread([waits]));
      await esc();
      expect([useUiStore.getState().deskRoom.thread, stops().length]).toEqual([1, 2]);
    } finally {
      remove();
    }
  });

  describe("a message sent while a reply is being written", () => {
    const writing = () => act(async () => useShellStore.setState({ deskLive: writingNow({ text: "답을 쓰는 중" }) }));
    const waiting = (id: number, text: string) => ({ id, text, at_ms: 0, mentions: [] });
    const keyReply = async (name: string) => act(async () => { replyBox().dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true })); });

    it("goes with ↵ and waits in the thread as a dimmed bubble where it will stand, the stop button staying (frame ④, PRD desk-queue B30)", async () => {
      setReplyDraft("끝나면 알려줘");
      await render(desk(), undefined, thread());
      await writing();
      expect(document.body.querySelector(`${OPEN} [data-desk-composer-stop]`)).not.toBeNull();
      await keyReply("Enter");
      expect(posts()).toEqual([{ thread: 1, text: "끝나면 알려줘", intent: expect.any(String), mentions: [] }]);
      // The core took it: the box lets the words go, and the thread shows them waiting.
      expect(replyDraft()).toEqual({ text: "", mentions: [] });
      await show(desk(), thread([], { queued: [waiting(5, "끝나면 알려줘")] }));
      const queued = document.body.querySelectorAll(`${OPEN} [data-desk-thread-queued]`);
      expect(queued).toHaveLength(1);
      expect(queued[0]?.textContent).toContain("끝나면 알려줘");
      // Not the line over the box, which stands only while the line is stopped.
      expect(document.body.querySelector("[data-queue-line]")).toBeNull();
      expect(document.body.textContent).not.toContain("The waiting line is full");
    });

    // with-hide/hide issue 4185: `지금 전달` gives a waiting message to the turn that runs; ↵ once more in the empty box gives the
    // first one, and nothing but a press of its own does.
    describe("지금 전달", () => {
      const delivered = () => threadCalls.made.flatMap((call) => ("deliver" in (call as DeskThreadCall) ? [(call as Extract<DeskThreadCall, { deliver: unknown }>).deliver] : []));
      const two = () => thread([], { queued: [{ ...waiting(5, "하나"), deliverable: true }, { ...waiting(6, "둘"), deliverable: true }] });
      const press = (init: KeyboardEventInit) => act(async () => { replyBox().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init })); });

      it("gives the message its button stands on, and the first one on ↵ in the empty box", async () => {
        await render(desk(), undefined, two());
        const buttons = document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-thread-queued-deliver]`);
        expect([...buttons].map((button) => button.textContent)).toEqual(["Send now↵", "Send now"]);
        await act(async () => buttons[1]!.click());
        await press({});
        expect(delivered()).toEqual([{ thread: 1, id: 6 }, { thread: 1, id: 5 }]);
        expect(posts()).toEqual([]);
      });

      it.each<[string, KeyboardEventInit]>([
        ["a key held since the send", { repeat: true }],
        ["the ↵ that ends a composition", { isComposing: true }],
        ["a composing key an input method reports as 229", { keyCode: 229 }],
        ["⌘↵", { metaKey: true }],
        ["Ctrl+↵", { ctrlKey: true }],
        ["Shift+↵", { shiftKey: true }],
      ])("gives nothing on %s", async (_, init) => {
        await render(desk(), undefined, two());
        await press(init);
        expect([delivered(), posts()]).toEqual([[], []]);
      });

      it("sends what the box holds on ↵, never the waiting one", async () => {
        setReplyDraft("셋");
        await render(desk(), undefined, two());
        await press({});
        expect([delivered(), (posts() as { text: string }[]).map((post) => post.text)]).toEqual([[], ["셋"]]);
      });

      // Operator 2026-12-22: a ↵ within half a second of the one that sent is a double tap; the button is pressed on purpose.
      it("gives nothing on a ↵ right after the send, and the button gives at once", async () => {
        const at = (ms: number) => act(async () => {
          const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
          Object.defineProperty(event, "timeStamp", { value: ms });
          replyBox().dispatchEvent(event);
        });
        setReplyDraft("셋");
        await render(desk(), undefined, two());
        await at(1000);
        await act(async () => setReplyDraft(""));
        await at(1499);
        expect([delivered(), posts().length]).toEqual([[], 1]);
        await act(async () => document.body.querySelector<HTMLElement>(`${OPEN} [data-desk-thread-queued-deliver]`)!.click());
        expect(delivered()).toEqual([{ thread: 1, id: 5 }]);
        await at(1500);
        expect(delivered()).toHaveLength(2);
      });

      it("sends a box that holds a file alone", async () => {
        const file = { name: "shot.png", bytes: 2, path: "/state/desk-attachments/s1-shot.png" };
        useUiStore.setState((now) => ({ deskBoxes: { ...now.deskBoxes, [REPLY]: { ...EMPTY_BOX, kept: [file] } } }));
        await render(desk(), undefined, two());
        await press({});
        expect([delivered(), posts().length]).toEqual([[], 1]);
      });

      it("leaves ↵ to an open / menu", async () => {
        setReplyDraft("/con");
        await render(desk(), undefined, two());
        await act(async () => { useShellStore.setState({ deskCommands: commands }); });
        await press({});
        expect([delivered(), posts(), replyDraft().text]).toEqual([[], [], "/context "]);
      });

      it("offers nothing where the running turn takes no message, and says one is on its way", async () => {
        await render(desk(), undefined, thread([], { queued: [waiting(5, "하나")] }));
        await press({});
        expect([document.querySelector("[data-desk-thread-queued-deliver]"), delivered()]).toEqual([null, []]);
        await show(desk(), thread([], { queued: [{ ...waiting(5, "하나"), delivering: true }] }));
        const line = document.querySelector(`${OPEN} [data-desk-thread-queued]`)!;
        expect(line.textContent).toContain("On its way");
        expect(line.querySelector("button")).toBeNull();
      });

      it("stops the line at a message no one can say was taken, with why", async () => {
        await render(desk(), undefined, thread([], { queued: [{ ...waiting(5, "하나"), failure: "uncertain" as const }], paused: true }));
        expect(document.querySelector("[data-queue-line-failure='uncertain']")?.textContent).toBe("Hide could not tell whether it was sent");
        expect(document.querySelector("[data-queue-send='5']")).not.toBeNull();
      });
    });

    it("groups waiting posts by program and distinguishes the operator's own post", async () => {
      const via = (id: number, from: string) => ({ ...waiting(id, "next"), author: { kind: "operator" as const, from } });
      await render(desk(), undefined, thread([], { queued: [waiting(3, "first"), via(4, "Muse"), via(5, "Muse"), via(6, "Other")] }));
      const queue = document.querySelector(`${OPEN} [data-desk-thread-queue]`)!;
      expect([...queue.querySelectorAll("[data-post-author]")].map((name) => name.textContent)).toEqual(["Me · via Muse", "Me · via Other"]);
      expect(queue.querySelector("[data-post-author-chip]")).toBeNull();
    });

    it("is taken out with its 취소, which sends the core's one event", async () => {
      await render(desk(), undefined, thread([], { queued: [waiting(5, "하나"), waiting(6, "둘")] }));
      const cancels = document.body.querySelectorAll<HTMLElement>(`${OPEN} [data-desk-thread-queued-cancel]`);
      await act(async () => cancels[1]!.click());
      expect(sent("desk_queued_remove")).toEqual([{ thread: 1, id: 6 }]);
    });

    it("draws a line stopped on its first message as waiting for a restart, and lets 다시 시작 on the sign-in notice send it, however full the line", async () => {
      const login: DeskItem = { kind: "notice", id: 2, notice: "login_needed", agent: "claude", detail: "claude /login" };
      const full = Array.from({ length: 9 }, (_, index) => waiting(10 + index, `말 ${index}`));
      await render(desk("ready", false), undefined, thread([login], { queued: [waiting(5, "로그인 뒤에 보낼 말")], held: true }));
      expect(document.body.querySelector("[data-queue-group='held']")?.textContent).toContain("Sent after you restart · 1");
      expect(document.body.querySelector("[data-desk-notice-action='restart']")?.textContent).toBe("Signed in · Restart");
      await press("[data-desk-notice-action='restart']");
      expect(sent("desk_restart")).toEqual([{ thread: 1 }]);
      // A full line stopped the same way is freed by the same button.
      await show(desk("ready", false), thread([login], { queued: full, held: true }));
      expect(document.body.querySelector("[data-desk-notice-action='restart']")).not.toBeNull();
      // mission-132: a profile's account names the profile and where to sign in to it, and offers the same restart.
      const profileLogin: DeskItem = { kind: "notice", id: 3, notice: "profile_login_needed", agent: "claude", detail: "work" };
      await show(desk("ready", false), thread([profileLogin], { queued: [waiting(5, "로그인 뒤에 보낼 말")], held: true }));
      expect(document.body.querySelector("[data-desk-notice='profile_login_needed']")?.textContent).toContain("Claude Code · work is not signed in. Sign in with this profile in Settings › Agents.");
      expect(document.body.querySelector("[data-desk-notice-action='restart']")?.textContent).toBe("Signed in · Restart");
      // Whatever refused the line, its notice carries the restart that frees it, even a notice with no action of its own.
      const resume: DeskItem = { kind: "notice", id: 4, notice: "resume_failed", agent: "claude", detail: null };
      await show(desk(), thread([resume], { queued: [waiting(5, "다시 열지 못한 대화")], held: true }));
      expect(document.body.querySelector("[data-desk-notice='resume_failed'] [data-desk-notice-action='restart']")?.textContent).toBe("Restart");
      await press("[data-desk-notice-action='restart']");
      expect(sent("desk_restart")).toEqual([{ thread: 1 }, { thread: 1 }]);
      await show(desk(), thread([resume]));
      expect(document.body.querySelector("[data-desk-notice-action]")).toBeNull();
      // A line that is not stopped waits in the thread.
      await show(desk(), thread([], { queued: [waiting(5, "그냥 기다려요")] }));
      expect(document.body.querySelectorAll(`${OPEN} [data-desk-thread-queued]`)).toHaveLength(1);
    });

    it("keeps the words in the box and says why while the core refuses a ninth waiting reply, and lets them go once it takes them", async () => {
      setReplyDraft("九番目");
      const eight = Array.from({ length: 8 }, (_, index) => waiting(index + 1, `대기 ${index + 1}`));
      await render(desk(), undefined, thread([], { queued: eight }));
      await writing();
      sendAnswer = () => ({ ok: false, code: "desk_queued_full" });
      await keyReply("Enter");
      await settle();
      expect(posts()).toEqual([{ thread: 1, text: "九番目", intent: expect.any(String), mentions: [] }]);
      expect(replyDraft().text).toBe("九番目");
      expect(document.body.querySelector(`${OPEN} [data-desk-composer-notice]`)?.textContent).toBe("The waiting line is full");
      // One leaves the line, and the same press goes.
      await show(desk(), thread([], { queued: eight.slice(1) }));
      sendAnswer = () => ({ ok: true, value: { thread: 1 } });
      await keyReply("Enter");
      await settle();
      expect(posts()).toHaveLength(2);
      expect(replyDraft()).toEqual({ text: "", mentions: [] });
    });

    // Mission-135: ■ right after a send gives the post back when the bot had done nothing yet, as `취소` gives back a
    // waiting post; the core decides it and the window only writes what came back.
    it("gives the post ■ stopped back to the thread's box, before the words written since, with its files", async () => {
      const file = { name: "a.png", bytes: 1, path: "/desk/a.png" };
      stopAnswer = () => ({ ok: true, value: { back: { text: "고쳐 줘", mentions: [], kept: [file] } } });
      await render(desk(), undefined, thread());
      await writing();
      await act(async () => setBox(REPLY, { text: "그리고", mentions: [] }));
      await press(`${OPEN} [data-desk-composer-stop]`);
      await settle();
      expect(stops()).toEqual([{ thread: 1 }]);
      expect(replyDraft()).toEqual({ text: "고쳐 줘\n그리고", mentions: [] });
      expect(document.body.querySelector(`${OPEN} [data-desk-attachment-remove='a.png']`)).not.toBeNull();
    });

    it("leaves the thread's box as it was when ■ stopped a bot that had begun", async () => {
      await render(desk(), undefined, thread());
      await writing();
      await act(async () => setBox(REPLY, { text: "그리고", mentions: [] }));
      await press(`${OPEN} [data-desk-composer-stop]`);
      await settle();
      expect([stops(), replyDraft()]).toEqual([[{ thread: 1 }], { text: "그리고", mentions: [] }]);
      expect(held(REPLY)?.kept).toEqual([]);
    });

    it("stops with ■ as a session's line does: 멈춤 offers 모두 지우기, 이어 보내기 and each message's 보내기 once the thread rests (B31)", async () => {
      const two = [waiting(5, "하나"), waiting(6, "둘")];
      await render(desk(), undefined, thread([], { queued: two }));
      await writing();
      await press(`${OPEN} [data-desk-composer-stop]`);
      expect(stops()).toEqual([{ thread: 1 }]);
      // The core paused the line; the thread still answers, so a message's 보내기 waits.
      await show(desk(), thread([], { queued: two, paused: true }));
      expect(document.body.querySelector("[data-queue-group='paused']")?.textContent).toContain("Paused · 2");
      expect(document.body.querySelector<HTMLButtonElement>("[data-queue-send='5']")?.disabled).toBe(true);
      await act(async () => useShellStore.setState({ deskLive: null }));
      expect(document.body.querySelector<HTMLButtonElement>("[data-queue-send='5']")?.disabled).toBe(false);
      await press("[data-queue-send='6']");
      // The core marked 6 to go ahead of the stopped line alone (`once`): it reads as on its way, with no 보내기 again.
      await show(desk(), thread([], { queued: [two[0]!, { ...two[1]!, once: true }], paused: true }));
      expect(document.body.querySelector("[data-queue-line='6']")?.getAttribute("data-queue-line-sending")).toBe("true");
      expect(document.body.querySelector("[data-queue-send='6']")).toBeNull();
      await press("[data-queue-resume]");
      await press("[data-queue-clear]");
      expect([sent("desk_queued_send"), sent("desk_queued_resume"), sent("desk_queued_clear")]).toEqual([[{ thread: 1, id: 6 }], [{ thread: 1 }], [{ thread: 1 }]]);
      // Cleared, as the core sends it: the line empty and no longer paused; 되돌리기 stands for its ten seconds and brings the line back.
      await show(desk(), thread([], { cleared: { count: 2, until_unix_ms: Date.now() + 10_000 } }));
      expect(document.body.querySelector("[data-queue-cleared]")?.textContent).toContain("Cleared 2");
      await press("[data-queue-restore]");
      expect(sent("desk_queued_restore")).toEqual([{ thread: 1 }]);
    });
  });

  it("says where 취소 was pressed when the core refuses it, the post having already started (B24)", async () => {
    await render(desk(), undefined, thread([], { state: "waiting" }));
    await press("[data-desk-line='1'] [data-desk-line-action='cancel']");
    await settle();
    expect(document.body.querySelector("[data-desk-line='1'] [data-desk-line-failed]")?.textContent).toBe("It already started and can no longer be taken back");
  });

  describe("permissions (D-92)", () => {
    /** Claude's own answers to a shell command, as its ACP adapter names them. */
    const claudeOptions: DeskOption[] = [
      { id: "allow-once", kind: "allow_once", name: "Yes" },
      { id: "allow-with-updates", kind: "allow_always", name: "Yes, and don't ask again for npm run commands" },
      { id: "reject", kind: "reject_once", name: "No" },
    ];
    const build: DeskItem = {
      kind: "approval", id: 7, card: "command", command: "npm run build", folder: "~/repo/web", reason: null, state: "waiting",
      options: claudeOptions, chosen: null, refusal: null,
    };
    const buttons = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-approval-option]")].map((button) => [button.dataset.deskApprovalOption, button.textContent]);
    const answers = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-approval-answer]")].map((button) => button.textContent);
    const refusal = () => document.body.querySelector<HTMLInputElement>("[data-desk-approval-refusal]");
    const type = async (value: string) => {
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
      await act(async () => { setter.call(refusal()!, value); refusal()!.dispatchEvent(new Event("input", { bubbles: true })); });
    };
    const key = (name: string, composing = false) => act(async () => { refusal()!.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, isComposing: composing })); });

    it("shows the agent's own answers as 거절… · 항상 허용 · 한 번 허용 and sends the one pressed as the agent's option", async () => {
      await render(desk(), undefined, thread([build]));
      const card = document.body.querySelector("[data-desk-item='approval']")!.textContent!;
      expect(card).toContain("Shell command");
      expect(card).toContain("npm run build");
      expect(card).toContain("~/repo/web");
      expect(buttons()).toEqual([["reject", "Reject…"], ["allow-with-updates", "Always allow"], ["allow-once", "Allow once"]]);
      // Frame A2 가: the card stands on the ask surface with its kind first, the refusal is words, and only allow-once is the primary.
      const surface = document.body.querySelector("[data-desk-item='approval']")!;
      expect(surface.className).toContain("border-warning");
      expect(surface.querySelector("p")!.textContent).toBe("Shell commandThe bot wants to do this");
      const fill = (id: string) => document.body.querySelector<HTMLElement>(`[data-desk-approval-option='${id}']`)!.className;
      expect([fill("reject").includes("border"), fill("allow-with-updates").includes("bg-secondary"), fill("allow-once").includes("bg-warning")]).toEqual([false, true, true]);
      await press("[data-desk-approval-option='allow-with-updates']");
      await press("[data-desk-approval-option='allow-once']");
      expect(sent("desk_approval")).toEqual([{ thread: 1, id: 7, option: "allow-with-updates" }, { thread: 1, id: 7, option: "allow-once" }]);
    });

    it("draws the refusal as words and every allow-once option as the primary by the option's kind, though two options of a kind read no word", async () => {
      const twice: DeskOption[] = [
        { id: "no-1", kind: "reject_once", name: "No" },
        { id: "no-2", kind: "reject_always", name: "No, and don't ask again" },
        { id: "yes-1", kind: "allow_once", name: "Yes, once" },
        { id: "yes-2", kind: "allow_once", name: "Yes, this time only" },
        { id: "always", kind: "allow_always", name: "Always" },
      ];
      await render(desk(), undefined, thread([{ ...build, options: twice }]));
      const look = (id: string) => { const names = document.body.querySelector<HTMLElement>(`[data-desk-approval-option='${id}']`)!.className; return names.includes("bg-warning") ? "primary" : names.includes("bg-secondary") ? "secondary" : "words"; };
      expect(["no-1", "no-2", "yes-1", "yes-2", "always"].map(look)).toEqual(["words", "words", "primary", "primary", "secondary"]);
    });

    it("names answers of one kind by the agent's own names, so Claude's ways out of plan mode read apart", async () => {
      const planExit: DeskOption[] = [
        { id: "exit-plan-auto", kind: "allow_always", name: "Yes, and use auto mode" },
        { id: "exit-plan-accept-edits", kind: "allow_always", name: "Yes, auto-accept edits" },
        { id: "exit-plan-default", kind: "allow_once", name: "Yes, manually approve edits" },
        { id: "reject", kind: "reject_once", name: "No" },
      ];
      await render(desk(), undefined, thread([{ ...build, card: "other", command: "ExitPlanMode", options: planExit }]));
      expect(buttons()).toEqual([
        ["reject", "Reject…"],
        ["exit-plan-auto", "Yes, and use auto mode"],
        ["exit-plan-accept-edits", "Yes, auto-accept edits"],
        ["exit-plan-default", "Allow once"],
      ]);
      await press("[data-desk-approval-option='exit-plan-accept-edits']");
      expect(sent("desk_approval")).toEqual([{ thread: 1, id: 7, option: "exit-plan-accept-edits" }]);
    });

    it("leaves permissions to the agent setting and ignores an old host's box choice", async () => {
      const old = { ...desk(), settings: { ...desk().settings, permission: "agent" } };
      await render(old);
      expect(document.body.querySelector("[data-desk-bar='permissions']")).toBeNull();
      expect(sent("desk_settings_set")).toEqual([]);
    });

    it("sends a refusal's line to Hide Bot with the agent's reject on Enter, never mid-composition, and refuses plainly when the line is empty", async () => {
      await render(desk(), undefined, thread([build]));
      await press("[data-desk-approval-option='reject']");
      expect(sent("desk_approval")).toEqual([]);
      expect(answers()).toEqual(["Reject without a reason", "Reject and send"]);
      await type("run the type check instead");
      await key("Enter", true);
      expect(sent("desk_approval")).toEqual([]);
      await act(async () => { refusal()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true })); });
      expect(sent("desk_approval")).toEqual([]);
      await key("Enter");
      expect(sent("desk_approval")).toEqual([{ thread: 1, id: 7, option: "reject", text: "run the type check instead" }]);

      // Without a reason the typed words stay behind.
      await press("[data-desk-approval-answer='reject_plain']");
      // Blank words are a plain refusal too.
      await type("   ");
      await press("[data-desk-approval-answer='reject_send']");
      expect(sent("desk_approval").slice(1)).toEqual([{ thread: 1, id: 7, option: "reject" }, { thread: 1, id: 7, option: "reject" }]);

      // Escape takes the line back to the card's answers.
      await key("Escape");
      expect(refusal()).toBeNull();
      expect(buttons().map(([id]) => id)).toEqual(["reject", "allow-with-updates", "allow-once"]);
    });

    it("ends a card that offers no refusal with Hide's own 거절…, sent as no option", async () => {
      const plan: DeskOption[] = [{ id: "plan", kind: "other", name: "Keep planning" }, { id: "go", kind: "allow_once", name: "Yes" }];
      await render(desk(), undefined, thread([{ ...build, card: "other", command: "ExitPlanMode", options: plan }]));
      expect(buttons()).toEqual([["plan", "Keep planning"], ["go", "Allow once"]]);
      await press("[data-desk-approval-kind='reject']");
      await type("keep planning instead");
      await key("Enter");
      await press("[data-desk-approval-answer='reject_plain']");
      expect(sent("desk_approval")).toEqual([{ thread: 1, id: 7, option: null, text: "keep planning instead" }, { thread: 1, id: 7, option: null }]);
    });

    it("folds an answered card to the kind of answer pressed", async () => {
      await render(desk(), undefined, thread([
        { ...build, state: "allowed", chosen: "allow_always" },
        { ...build, id: 8, state: "allowed", chosen: "allow_once" },
        { ...build, id: 9, state: "allowed", chosen: null },
        { ...build, id: 10, state: "rejected", chosen: "reject_once", refusal: "wait for it" },
        { ...build, id: 11, state: "rejected", chosen: "reject_once" },
        { ...build, id: 12, state: "closed" },
        { ...build, id: 13, state: "allowed", chosen: "other", answer: "Keep planning" },
      ]));
      const folded = [...document.body.querySelectorAll("[data-desk-approval-answered]")].map((line) => line.textContent);
      expect(folded).toEqual([
        "Always allowed·npm run build",
        "Allowed once·npm run build",
        "Allowed·npm run build",
        "Rejected · your line went to the bot·npm run build",
        "Rejected·npm run build",
        "Not run · closed by a new conversation or restart·npm run build",
        "Keep planning·npm run build",
      ]);
      expect(document.body.querySelector("[data-desk-approval-option]")).toBeNull();
    });

    it("has no permission table in Settings › 봇, whose changes leave the permission under the box alone", async () => {
      const actions = createActions((event) => { events.push(event); return true; });
      await act(async () => {
        useShellStore.setState({ connection: "live", rest, desk: desk() });
        root.render(<TooltipProvider><DeskSettingsPage actions={actions} /></TooltipProvider>);
      });
      expect(document.body.querySelector("[data-desk-settings]")).not.toBeNull();
      expect(document.body.textContent).not.toContain("Permissions");
      await press("[data-desk-use]");
      expect(sent("desk_settings_set")).toEqual([{ enabled: false, location: "worktree", threads_cap: null }]);
    });

    // Mission-135: one cap, the conversations; its menu offers the numbers, `직접 입력` and `제한 없음` last, the default.
    it("offers no sessions cap, and the conversation cap's numbers, a typed number and No limit last, which it starts on (mission-135)", async () => {
      const actions = createActions((event) => { events.push(event); return true; });
      const draw = async (threads_cap: number | null) => act(async () => {
        useShellStore.setState({ connection: "live", rest, desk: { ...desk(), settings: { ...desk().settings, threads_cap } } });
        root.render(<TooltipProvider><DeskSettingsPage actions={actions} /></TooltipProvider>);
      });
      await draw(null);
      expect(document.body.textContent).not.toContain("Sessions at once");
      expect(document.body.querySelector("[data-desk-settings-cap]")).toBeNull();
      const trigger = () => document.body.querySelector<HTMLElement>("[data-desk-settings-threads-cap]")!;
      expect(trigger().textContent).toBe("No limit");
      const open = async () => {
        trigger().focus();
        await act(async () => { trigger().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
        return [...document.querySelectorAll<HTMLElement>("[role=option]")];
      };
      const pick = async (label: string) => {
        const option = (await open()).find((item) => item.textContent === label);
        if (!option) throw new Error(`no option ${label}`);
        await act(async () => option.click());
      };
      expect((await open()).map((option) => option.textContent)).toEqual(["1", "2", "3", "4", "5", "6", "7", "8", "Type a number", "No limit"]);
      await act(async () => { document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
      await pick("3");
      expect(sent("desk_settings_set").at(-1)).toEqual({ enabled: true, location: "worktree", threads_cap: 3 });

      // A typed number is kept on Enter; one out of range keeps the cap as it was.
      await pick("Type a number");
      const field = () => document.body.querySelector<HTMLInputElement>("[data-desk-settings-threads-cap-typed]");
      const type = async (text: string) => {
        const input = field()!;
        await act(async () => {
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
          input.dispatchEvent(new Event("input", { bubbles: true }));
        });
        await act(async () => { input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
      };
      await type("12");
      expect(sent("desk_settings_set").at(-1)).toEqual({ enabled: true, location: "worktree", threads_cap: 12 });
      expect(field()).toBeNull();
      const before = sent("desk_settings_set").length;
      await pick("Type a number");
      await type("1001");
      expect(sent("desk_settings_set")).toHaveLength(before);

      // A typed number past eight stays listed, after eight; No limit goes back to none.
      await draw(12);
      expect(trigger().textContent).toBe("12");
      expect((await open()).map((option) => option.textContent).slice(7, 9)).toEqual(["8", "12"]);
      await act(async () => { document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
      await pick("No limit");
      expect(sent("desk_settings_set").at(-1)).toEqual({ enabled: true, location: "worktree", threads_cap: null });
    });

    it("draws no first-agent row and no Hide Bot heading in Settings › 봇: the Hide bot's agent is its ⚙'s, and a change here never names one (mission-135)", async () => {
      const actions = createActions((event) => { events.push(event); return true; });
      await act(async () => {
        useShellStore.setState({ connection: "live", rest, desk: desk() });
        root.render(<TooltipProvider><DeskSettingsPage actions={actions} /></TooltipProvider>);
      });
      const body = document.body.querySelector("[data-desk-settings-body]");
      expect(body).not.toBeNull();
      expect(body?.querySelector("h3")).toBeNull();
      expect(document.body.textContent).not.toContain("First agent");
      expect(document.body.querySelector('[aria-label="First agent"]')).toBeNull();
      await press('[data-desk-settings-location="checkout"] button');
      expect(sent("desk_settings_set")).toEqual([{ enabled: true, location: "checkout", threads_cap: null }]);
    });
  });

  // Operator decision 2026-12-09 (thread #66): a session a thread names opens at the room's left and the thread stays at
  // the right; Escape stays the session's, and the left's ✕ folds it, the thread staying.
  it("opens a session a thread's chip names at the left, keeps the thread at the right and Escape the session's, and folds the left alone on ✕ (D-09, B2, B21)", async () => {
    // `fixer` runs in the sidebar but Desk did not start it: it has no card until its conversation opens.
    const row = { pane_id: "w1:p2", identity_label: "fixer", agent_kind: "claude", mark: "going", state: { working: false, asking: false } } as never;
    const card: DeskJob = { id: "pane:w1:p2", pane_id: "w1:p2", title: "fixer", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "working", queue_position: null, now: "고치는 중", plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
      mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@session(w1:p2 fixer) 어디까지 왔어?", at_ms: 0, mentions: [fixer] }]));
    await act(async () => useShellStore.setState({ agents: [row] }));
    // The thread that names it stands at Hide Bot's right.
    expect(document.body.querySelector(OPEN)).not.toBeNull();
    const thread0 = useUiStore.getState().deskRoom.thread;
    expect(thread0).not.toBeNull();

    // On its terminal (operator, thread #94, 2026-12-11), whose conversation is read once ⌘J shows it.
    await press("[data-desk-session-chip]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: thread0, left: { session: { pane: "w1:p2", terminal: true } } });
    expect(document.body.querySelector("[data-desk-session-terminal-panel='w1:p2']")).not.toBeNull();
    expect(sent("session_thread_open")).toEqual([]);
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    expect(document.body.querySelector(OPEN), "the thread still stands at the right").not.toBeNull();
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-left]")?.getAttribute("data-desk-left")).toBe("session");
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-left-session='w1:p2']")).not.toBeNull();
    await act(async () => actions.deskTerminal());
    expect(sent("session_thread_open")).toEqual([{ pane_id: "w1:p2" }]);

    // The core sends the session's card with the open conversation; the head reads it.
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [], workers: [], named: [card], records: [], moved: [], glance: NO_GLANCE } }));
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-session-head]")?.textContent).toContain("fixer");
    expect(document.body.querySelector("[data-desk-left-strip]")?.textContent).toContain("fixer");
    expect(sent("session_thread_open")).toHaveLength(1);

    const remove = installKeyboard(createActions(() => true));
    const escape = () => act(async () => { document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    try {
      expect(useUiStore.getState().escapeLayers).toHaveLength(0);
      await escape();
      expect(leftSession(useUiStore.getState().deskRoom)).toBe("w1:p2");
    } finally {
      remove();
    }
    await press("[data-desk-left-strip] [data-desk-panel-close]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: thread0, left: null });
    expect(document.body.querySelector(OPEN)).not.toBeNull();
    expect(document.body.querySelector("[data-desk-tab-panel]")).toBeNull();
  });

  // Expected answers are feedback 2's frame K (가, 다) and the mission brief.
  it("draws a chip whose pane is gone from its record, opens the record read-only at the left, and leaves a chip with no record dimmed (frame K)", async () => {
    const built = { kind: "session" as const, id: "w1:p9", name: "agent-9" };
    const lost = { kind: "session" as const, id: "w1:p8", name: "agent-8" };
    const record: DeskRecord = {
      pane_id: "w1:p9", session: { device_id: "local", agent: "codex", session_id: "s-9" }, agent_kind: "codex", title: "1.3.0 후보 빌드 만들기",
      started_at_unix_ms: 1, ended_at_unix_ms: 2, line: "후보 빌드를 만들어 서명까지 확인했어요", pull_requests: [{ number: 2930, state: "merged" }],
      cwd: "/gone/worktree", path: "/sessions/s-9.jsonl", project: "/repo", thread: true,
    };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@session(w1:p9 agent-9) @session(w1:p8 agent-8) 어제 뭐 했어?", at_ms: 0, mentions: [built, lost] }]));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [], workers: [], named: [], records: [record], moved: [], glance: NO_GLANCE } }));
    // A chip is named by what it shows: the record's title, or the words that named a session with no record.
    const chip = (name: string) => document.body.querySelector<HTMLElement>(`[data-desk-session-chip="${name}"]`);
    expect(chip(record.title)?.getAttribute("data-desk-session-ended")).toBe("true");
    expect(chip(record.title)?.className).toContain("opacity-(--opacity-secondary)");
    expect(chip("agent-8")?.getAttribute("data-desk-session-gone")).toBe("true");
    expect(chip("agent-8")?.tagName).toBe("SPAN");

    const thread0 = useUiStore.getState().deskRoom.thread;
    await act(async () => chip(record.title)!.click());
    // It opens at the left, the thread staying at the right (operator decision 2026-12-09, thread #66).
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: thread0, left: { session: { pane: "w1:p9" } } });
    expect(sent("session_thread_open")).toEqual([{ pane_id: "w1:p9" }]);
    const head = document.body.querySelector("[data-desk-tab-panel] [data-desk-session-head]");
    expect(head?.getAttribute("data-desk-session-head")).toBe("ended");
    expect(head?.textContent).toContain(record.title);
    expect(head?.querySelector('[data-desk-session-pr="2930"]')).not.toBeNull();
    // It has no pane: no terminal, files, own tab or menu; the left's strip names it, with its ✕.
    expect(head?.querySelector("[data-desk-session-terminal], [data-desk-session-files], [data-desk-session-own-tab], [data-desk-session-menu]")).toBeNull();
    expect(document.body.querySelector("[data-desk-left-strip]")?.textContent).toContain(record.title);
    // Its worktree is gone: the app's one line takes `이어서 하기`'s place, and no input box stands.
    expect(document.body.querySelector("[data-desk-session-record-foot]")?.getAttribute("data-desk-session-record-foot")).toBe("blocked");
    expect(document.body.querySelector("[data-desk-session-resume-blocked]")?.textContent).toBe("The worktree was cleaned up, so this session can't resume");
    expect(document.body.querySelector("[data-desk-left-session] [data-desk-composer-input]")).toBeNull();
    // `✕` folds the left; the thread stays.
    await act(async () => document.body.querySelector<HTMLElement>("[data-desk-left-strip] [data-desk-panel-close]")!.click());
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: thread0, left: null });
  });

  // Review round 1 (second reviewer), D-28; operator decision 2026-12-09 (thread #66): an ended session the snapshot no
  // longer keeps a record of still opens, from the record its thread's page carries, as its record at the room's left.
  it("opens a thread's ended session as its record at the left from the page's record when the snapshot keeps none (D-28)", async () => {
    const record: DeskRecord = {
      pane_id: "w1:p9", session: { device_id: "local", agent: "codex", session_id: "s-9" }, agent_kind: "codex", title: "1.3.0 후보 빌드 만들기",
      started_at_unix_ms: 1, ended_at_unix_ms: 2, line: null, pull_requests: [], cwd: "/gone/worktree", path: "/sessions/s-9.jsonl", project: "/repo", thread: true,
    };
    const card: DeskJob = { id: "intent-9", pane_id: "w1:p9", title: record.title, agent_kind: "codex", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "closed", activity: "done", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null,
      mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "빌드해", at_ms: 0, mentions: [] }, { kind: "job", id: 2, job_id: "intent-9" }], { records: [record] }));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    // Ended, it stands nowhere, so no mark leads `작업공간 ↗`, and the thread has no tab, so there is none.
    expect(document.body.querySelector(`${OPEN} [data-desk-thread-workspace]`)).toBeNull();
    await press(`${OPEN} [data-desk-item='job'] button[data-slot='row-overlay-button']`);
    expect(useUiStore.getState().overview.panel).not.toEqual({ kind: "record", session: record.session });
    expect(useUiStore.getState().deskRoom.left?.session?.pane).toBe("w1:p9");
    expect(document.body.querySelector("[data-desk-tab-panel] [data-desk-session-head]")?.getAttribute("data-desk-session-head")).toBe("ended");
    expect(document.body.querySelector(OPEN), "the thread still stands at the right").not.toBeNull();
  });

  // Expected answers are frame K 다 (`이어서 하기`, the record row's resume) and the room's rule that a session Desk opens stands beside it.
  it("resumes a gone session from its record with the record's agent, session, file and checkout, and opens it beside Hide Bot (frame K 다)", async () => {
    const built = { kind: "session" as const, id: "w1:p9", name: "agent-9" };
    const record: DeskRecord = {
      pane_id: "w1:p9", session: { device_id: "local", agent: "codex", session_id: "s-9" }, agent_kind: "codex", title: "1.3.0 후보 빌드 만들기",
      started_at_unix_ms: 1, ended_at_unix_ms: 2, line: null, pull_requests: [], cwd: "/work/repo-fix", path: "/sessions/s-9.jsonl", project: "/work/repo-fix", thread: true,
    };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@session(w1:p9 agent-9) 어제 뭐 했어?", at_ms: 0, mentions: [built] }]));
    // The checkout the session ran in is still there, so the record row's rule lets it resume.
    const navigator = rest.navigator!;
    const kept = { ...rest, navigator: { ...navigator, workspaces: navigator.workspaces!.map((workspace) => ({ ...workspace, checkouts: workspace.checkouts.map((checkout) => ({ ...checkout, exists: true })) })) } } as SnapshotRest;
    await act(async () => useShellStore.setState({ rest: kept, deskJobs: { jobs: [], workers: [], named: [], records: [record], moved: [], glance: NO_GLANCE } }));
    await press(`[data-desk-session-chip="${record.title}"]`);
    const foot = document.body.querySelector("[data-desk-session-record-foot]");
    expect(foot?.getAttribute("data-desk-session-record-foot")).toBe("resume");
    expect(foot?.querySelector("[data-desk-session-record-ended]")?.textContent).toContain("Done");
    await press("[data-desk-session-record-foot] button");
    const starts = sent("agent_start_in_checkout") as { request_id: string }[];
    expect(starts).toEqual([expect.objectContaining({ checkout_path: "/work/repo-fix", provider: "codex", resume_session_id: "s-9", resume_session_path: "/sessions/s-9.jsonl" })]);
    expect(starts[0]).not.toHaveProperty("device_id");
    const operation = { id: 7, kind: "agent_start" as const, phase: "ready" as const, repository_root: "/work/repo-fix", branch: null, base_branch: null, path: "/work/repo-fix", pane_id: "w1:p20", agent_kind: "codex", failure: null, agent_phase: "started", agent_reason: null, agent_line: null, request_id: starts[0]!.request_id };
    await act(async () => useShellStore.setState({ rest: { ...kept, task_operation: operation } as unknown as SnapshotRest }));
    expect(useUiStore.getState().screen?.kind).toBe("desk");
    expect(leftSession(useUiStore.getState().deskRoom)).toBe("w1:p20");
    expect(useUiStore.getState().focusWhenListed).toBeNull();
  });

  // Expected answers are the audit's finding 보통 5: after 이어서 하기 the session is live again, so its chip is the live one.
  it("draws a gone pane's chip as the session once it runs in another pane, opens that pane, and lets the open record give way to it", async () => {
    const built = { kind: "session" as const, id: "w1:p9", name: "agent-9" };
    const record: DeskRecord = {
      pane_id: "w1:p9", session: { device_id: "local", agent: "codex", session_id: "s-9" }, agent_kind: "codex", title: "1.3.0 후보 빌드 만들기",
      started_at_unix_ms: 1, ended_at_unix_ms: 2, line: null, pull_requests: [], cwd: "/work/repo-fix", path: "/sessions/s-9.jsonl", project: "/work/repo-fix", thread: true,
    };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@session(w1:p9 agent-9) 어제 뭐 했어?", at_ms: 0, mentions: [built] }]));
    await act(async () => useShellStore.setState({ deskJobs: { jobs: [], workers: [], named: [], records: [record], moved: [], glance: NO_GLANCE } }));
    await press(`[data-desk-session-chip="${record.title}"]`);
    expect(document.body.querySelector("[data-desk-session-head]")?.getAttribute("data-desk-session-head")).toBe("ended");

    // The core found the same session running in w1:p20 (its record is no longer sent).
    const row = { pane_id: "w1:p20", device_id: "local", identity_label: "후보 빌드 이어서", agent_kind: "codex", mark: "going", state: { working: false, asking: false } } as never;
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [{ pane_id: "w1:p9", live_pane_id: "w1:p20" }], glance: NO_GLANCE } }));
    // The record open beside Hide Bot gave way to the live session.
    expect(document.body.querySelector("[data-desk-session-head]")?.getAttribute("data-desk-session-head")).not.toBe("ended");
    expect(sent("session_thread_open").at(-1)).toEqual({ pane_id: "w1:p20" });
    // The room itself moved, so the panel's terminal reaches the live pane, not the gone one.
    expect(leftSession(useUiStore.getState().deskRoom)).toBe("w1:p20");
    stubTabStripTokens();
    // `터미널 ⌘J` (operator decision 2026-12-01): the live pane's terminal stands in the panel, Hide Bot staying in front, and
    // the window tells the core it shows that pane; pressed again, the conversation is back and the pane let go. The head's
    // switch is the pane head's conversation toggle, drawn pressed while the conversation shows.
    expect(document.body.querySelector("[data-desk-session-terminal]")?.getAttribute("aria-pressed")).toBe("true");
    await press("[data-desk-session-terminal]");
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    expect(document.body.querySelector("[data-desk-session-terminal]")?.getAttribute("aria-pressed")).toBe("false");
    expect(shownTerminals).toEqual(["w1:p20"]);
    expect(sent("pane_viewing").at(-1)).toEqual({ pane_id: "w1:p20", on: true });
    await press("[data-desk-session-terminal]");
    expect(shownTerminals).toEqual([]);
    expect(sent("pane_viewing").at(-1)).toEqual({ pane_id: "w1:p20", on: false });
    expect(document.body.querySelector('[data-desk-thread-panel="w1:p20"]')).not.toBeNull();
    // Back in the thread, the gone pane's chip is the live session, and a press opens the pane it runs in now.
    await act(async () => useUiStore.getState().setDeskRoom((now) => openThread(now, 1)));
    const chip = document.body.querySelector<HTMLElement>('[data-desk-session-chip="후보 빌드 이어서"]');
    expect(chip).not.toBeNull();
    expect(chip?.getAttribute("data-desk-session-ended")).toBeNull();
    expect(chip?.getAttribute("data-desk-session-gone")).toBeNull();
    await act(async () => chip!.click());
    expect(leftSession(useUiStore.getState().deskRoom)).toBe("w1:p20");
  });

  // Expected answers are the audit's finding 보통 6: the record view reads where the session ran, as its pane did.
  it("reads a gone session's output tile and file paths from its record's device and folder", async () => {
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => {
      const read = event.payload as Record<string, unknown>;
      reads.push(read);
      queueMicrotask(() => answerBytes(read, [35], 40));
    });
    const remoteRest = {
      navigator: {
        focused_device_id: "local", focused_checkout_id: null, focused_workspace_id: null,
        devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }, { id: "deepbox", label: "deepbox", kind: "remote", state: "connected" }],
        workspaces: [{ id: "w-deep", label: "deep", device_id: "deepbox", agent_scope: emptyScope(), checkouts: [
          { id: "c-deep", workspace_id: "w-deep", path: "/home/me/repo", label: "main", active_tab_id: "t1", strip: [], tabs: [{ id: "t1", panes: [] }], exists: true },
        ] }],
      },
      status: { remote: [{ target_id: "deepbox", state: "connected" }] },
    } as unknown as SnapshotRest;
    const record: DeskRecord = {
      pane_id: "d:p4", session: { device_id: "deepbox", agent: "pi", session_id: "s-4" }, agent_kind: "pi", title: "보고서 쓰기",
      started_at_unix_ms: 1, ended_at_unix_ms: 2, line: null, pull_requests: [], cwd: "/home/me/repo", path: "/home/me/.pi/s-4.jsonl", project: "/home/me/repo", thread: true,
    };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "@session(d:p4 agent-4) 어떻게 됐어?", at_ms: 0, mentions: [{ kind: "session", id: "d:p4", name: "agent-4" }] }]));
    await act(async () => useShellStore.setState({ rest: remoteRest, agents: [], deskJobs: { jobs: [], workers: [], named: [], records: [record], moved: [], glance: NO_GLANCE } }));
    await press(`[data-desk-session-chip="${record.title}"]`);
    const conversation = { generation: 1, state: "ready", pane_id: "d:p4", machine: "deepbox", failure: null, pane: "gone", connected: true, has_older: false, older: "idle", input: null, queue: null,
      tail: { updates: [
        { sessionUpdate: "user_message_chunk", content: { type: "text", text: "보고서 써 줘" } },
        { sessionUpdate: "tool_call", toolCallId: "v1", title: "Bash", kind: "execute", rawInput: { command: "hide file open report.md" } },
        { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "메모는 `note-pi.txt`에 남겼어요." } },
      ], parts: { v1: { kind: "view", view: "file", target: "report.md" } }, sessions: {} } };
    await act(async () => useShellStore.setState({ sessionThread: conversation as never, sessionThreadHistory: { generation: 1, pages: [] } }));
    // The tile reads the file on the session's device under its folder, not a bare name on this machine.
    await vi.waitFor(() => expect(reads).toEqual(expect.arrayContaining([expect.objectContaining({ path: "/home/me/repo/report.md", device_id: "deepbox", root: "/home/me/repo" })])));
    await vi.waitFor(() => expect(document.body.querySelector("[data-desk-thread-panel='d:p4'] [data-desk-tile]")?.getAttribute("data-desk-tile")).toBe("text"));
    // The path its words name is a file chip, read on the same device.
    await vi.waitFor(() => expect(document.body.querySelector("[data-desk-file-chip='project']")?.textContent).toBe("note-pi.txt"));
    expect(reads).toEqual(expect.arrayContaining([expect.objectContaining({ path: "/home/me/repo/note-pi.txt", device_id: "deepbox", root: "/home/me/repo" })]));
  });

  // The operator's install 2026-12-04 (bfd24120): thread 10's bot opened a file beside the thread and nothing showed,
  // its desk having folded on the thread switch. A bot's open on the desk of the thread the window shows unfolds that
  // desk, however it was left, also when the switch to it and the open come in one snapshot; an open made on a thread's
  // desk while it was behind waits.
  describe("the shown thread's folded desk", () => {
    const deskOf = (on: number, opened: number, since: number, tabs: string[]) => {
      const displays = tabs.map((label, at) => ({ id: `d${at + 1}`, tab_id: null, path: "", label, kind: "card" as const, committed: null, preview: false, state: "open" as const, reason: null, card: { kind: "mission" as const, mission: `mission-d${at + 1}` } }));
      const layout = { root: { area: { id: "a1", active: displays.at(-1)!.id, displays } }, active_area: "a1", display_count: displays.length, limits: { areas: 6, depth: 3, displays: 32 } };
      return { device_id: "local", path: `hide:desk/thread/${on}`, thread: on, layout, opened, in_front_since: since };
    };
    /**
     * The core's desk in front: `on`'s, its tabs, the last in front, the number of the last open on it, and the open
     * number when the window brought it in front.
     */
    const front = (on: number, opened: number, since: number, tabs: string[]) => act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: deskOf(on, opened, since, tabs) } }));
    const room = () => useUiStore.getState().deskRoom;
    const fold = () => act(async () => useUiStore.getState().setDeskRoom((now) => ({ ...now, left: null })));
    const go = (on: number) => act(async () => useUiStore.getState().setDeskRoom((now) => openThread(now, on)));
    // The tabs the shown desk draws; which one is in front is the core's (`a_seats_open_lands_on_its_threads_desk…`).
    const shown = () => document.body.querySelector("[data-desk-tab-panel] [data-desk-desk]")?.getAttribute("data-desk-desk") ?? null;
    beforeEach(async () => {
      await render(desk("ready", false), undefined, thread());
      stubTabStripTokens();
    });

    it("unfolds for its bot's open", async () => {
      // Thread 1's desk holds a tab and is folded, as a switch back to the thread finds it.
      await front(1, 3, 3, ["part2"]);
      await go(2);
      await go(1);
      expect([room().thread, room().left !== null]).toEqual([1, false]);
      expect(document.body.querySelector("[data-desk-tab-panel]")).toBeNull();
      // Its bot opens a file: the core counts the open on thread 1's desk, which is in front.
      await front(1, 4, 3, ["part2", "part3-lessons"]);
      expect(room().left !== null).toBe(true);
      expect(shown()).toBe("2");
    });

    it("leaves an open made while it was behind waiting, and unfolds for the next one", async () => {
      await fold();
      await go(2);
      await front(2, 5, 5, ["release-notes"]);
      expect([room().thread, room().left !== null]).toEqual([2, false]);
      expect(shown()).toBeNull();
      await front(2, 6, 5, ["release-notes", "draft"]);
      expect(room().left !== null).toBe(true);
      expect(shown()).toBe("2");
    });

    // The core takes the switch, then the open, and sends both in one snapshot, the window's last desk being thread 2's.
    // The open came after thread 1 came in front.
    it("unfolds for an open that comes with the switch", async () => {
      await go(2);
      await front(2, 6, 5, ["release-notes", "draft"]);
      await fold();
      await go(1);
      expect([room().thread, room().left !== null]).toEqual([1, false]);
      await front(1, 7, 6, ["part2", "part3-lessons", "part4"]);
      expect(room().left !== null).toBe(true);
      expect(shown()).toBe("3");
    });

    // The switch and the core's first desk of the thread can land in one render, with no desk-less render between.
    it.each([
      ["stays folded for an open made while it was behind", 8, 8, false],
      ["unfolds for an open made after it came in front", 10, 9, true],
    ])("%s when the switch and its desk land in one render", async (_, opened, since, unfolded) => {
      await front(1, 7, 6, ["part2"]);
      await act(async () => {
        useUiStore.getState().setDeskRoom((now) => ({ ...openThread(now, 2), left: null }));
        useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: deskOf(2, opened, since, ["release-notes", "draft", "late"]) } });
      });
      expect([room().thread, room().left !== null, shown()]).toEqual([2, unfolded, unfolded ? "3" : null]);
    });
  });

  // Operator decision 2026-12-17 (mockup views-right ①, ③, ⑤; mission-168): a file the bot opened from its conversation
  // floated its desk over the sidebar and the conversation being talked in. The conversation's desk is the panel's 파일
  // tab, with no dim; the bot's open brings it in front of 개요, a thread opened over it waits in 스레드, and 파일 stands
  // again as it was.
  it("stands the conversation's desk in the 파일 tab, never over the conversation", async () => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    stubTabStripTokens();
    const tab = { id: "d1", tab_id: null, path: "", label: "plan", kind: "card" as const, committed: null, preview: false, state: "open" as const, reason: null, card: { kind: "mission" as const, mission: "mission-1" } };
    const layout = { root: { area: { id: "a1", active: "d1", displays: [tab] } }, active_area: "a1", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } };
    // The bot opens a file from its conversation: the core counts the open on the conversation's desk, which is in front.
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: { device_id: "local", path: "hide:desk", layout, opened: 2, in_front_since: 1 } } as unknown as SnapshotRest }));
    const room = () => useUiStore.getState().deskRoom;
    expect(room().tab).toBe("files");
    const right = () => document.body.querySelector("aside [data-room-panel='files'] [data-desk-tab-panel='right']");
    expect(right()).not.toBeNull();
    expect(document.body.querySelector("[data-desk-tab-panel='left']")).toBeNull();
    expect(document.body.querySelector("[data-desk-dim]")).toBeNull();
    expect(right()!.querySelector("[data-desk-desk]")?.getAttribute("data-desk-desk")).toBe("1");
    // The panel's head widens and folds it: its View strip draws no `⤢` and no `✕` of its own (mission-168 review).
    expect(right()!.querySelectorAll("[data-desk-panel-close], [data-desk-expand]")).toHaveLength(0);
    expect(document.body.querySelectorAll("aside [data-room-panel-wide], aside [data-room-panel-fold]")).toHaveLength(2);

    // A thread opened over it waits in 스레드, and 파일 stands again as it was.
    await act(async () => useUiStore.getState().setDeskRoom((now) => openThread(now, 1)));
    expect(right()).toBeNull();
    await pressTab("files");
    expect(right()?.querySelector("[data-desk-desk]")?.getAttribute("data-desk-desk")).toBe("1");
    expect(room().shelf).toEqual({ thread: 1, start: null });

    // 개요 is a tab away, the desk's tab staying; with nothing open 파일 stands on its explorer and says where a file opens.
    await pressTab("overview");
    expect([room().tab, right()]).toEqual(["overview", null]);
    await act(async () => useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: { device_id: "local", path: "hide:desk", layout: { ...layout, root: { area: { id: "a1", active: null, displays: [] } }, display_count: 0 }, opened: 2, in_front_since: 1 } } as unknown as SnapshotRest }));
    await pressTab("files");
    expect(right()?.querySelector("[data-desk-files-explorer]")).not.toBeNull();
    expect(right()?.querySelector("[data-desk-panel-empty='pick']")?.textContent).toBe("Pick a file to open it here");
  });

  // Operator decision 2026-12-18 (mockup views-unify ①, ②; mission-168): a project's tree and a session opened from 개요
  // or the conversation covered the sidebar and the conversation at the left. Everything the conversation's desk shows
  // stands in 파일, with no dim and no way back of its own: the panel's tabs are the way back.
  it("stands a project's tree and a session opened from the conversation in the 파일 tab", async () => {
    const row = { pane_id: "w1:p2", device_id: "local", identity_label: "fixer", agent_kind: "claude", mark: "going", state: { working: false, asking: false } } as never;
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    // The project's home checkout is on disk, so its tree lists it.
    const listed = { ...rest, navigator: { ...rest.navigator!, workspaces: (rest.navigator!.workspaces ?? []).map((one) => ({ ...one, checkouts: one.checkouts.map((checkout) => ({ ...checkout, exists: true })) })) } } as SnapshotRest;
    await act(async () => useShellStore.setState({ agents: [row], rest: listed }));
    const room = () => useUiStore.getState().deskRoom;
    const right = () => document.body.querySelector("aside [data-room-panel='files'] [data-desk-tab-panel='right']");
    const covered = () => [document.body.querySelector("[data-desk-tab-panel='left']"), document.body.querySelector("[data-desk-dim]")];

    // ① 파일's explorer, its project unfolded on its tree, beside the desk's empty place.
    await pressTab("files");
    await act(async () => actions.deskFilesProject("w-repo", null));
    expect([room().tab, room().left?.tree]).toEqual(["files", { project: "w-repo" }]);
    expect(right()?.querySelector("[data-desk-tool-column='explorer'] [data-desk-files-project='w-repo'][data-desk-files-open='true']")).not.toBeNull();
    expect(right()?.querySelector("[data-explorer-inline]")).not.toBeNull();
    expect(covered()).toEqual([null, null]);
    // 개요's tab puts it away; 파일 brings it back as it was.
    await pressTab("overview");
    expect([room().left, right()]).toEqual([null, null]);
    expect(document.body.querySelector("[data-desk-glance]")).not.toBeNull();

    // ② A session opened from 개요, on its terminal, in 파일 beside the explorer, its strip with no `⤢` of its own.
    await act(async () => actions.openDeskSession("w1:p2"));
    expect(room()).toMatchObject({ tab: "files", back: "overview" });
    expect(right()?.querySelector("[data-desk-left-session='w1:p2'] [data-desk-session-terminal-panel='w1:p2']")).not.toBeNull();
    expect(right()?.querySelector("[data-desk-tool-column='explorer']")).not.toBeNull();
    expect(covered()).toEqual([null, null]);
    expect(right()?.querySelector("[data-desk-left-strip] [data-desk-expand]")).toBeNull();
    // Its `✕` takes the session away and gives the panel back to 개요, which it came over; 파일 keeps its explorer.
    await press("[data-desk-left-strip] [data-desk-panel-close]");
    expect(room().tab).toBe("overview");
    await pressTab("files");
    expect([room().left?.session, room().left?.tree]).toEqual([null, { project: "w-repo" }]);
  });

  // mission-168, frame 22 (P1) and design.md 파일 tab: one tree of every project of the bot, its start folder first and
  // unfolded, the others folded with the number of their threads (frame 23: the number alone, its words on hover; a gone
  // folder says so), then what its threads opened with their `#n`; with no project, the start folder's pick and what its
  // threads opened alone.
  it("lists every project of the bot in 파일's one tree, the start folder unfolded, and what it opened as 볼 것, each with its #n or its conversation", async () => {
    const bot = { id: "hide", name: "Hide", default: true, look: null, look_picked: false, photo: null, agent: "claude", model: null, effort: null, selection: { agent: "claude", model: null, effort: null }, project: { id: "w-repo", name: "repo", gone: false }, words: "", memory: true, threads: 0, running: 0 };
    const app = { id: "w-app", label: "hide-app", path: "/work/hide-app", device_id: "local", agent_scope: emptyScope(), checkouts: [{ id: "c-app", workspace_id: "w-app", path: "/work/hide-app", label: "main", is_primary: true, tabs: [], active_tab_id: null, strip: [] }] };
    const listed = { ...rest, navigator: { ...rest.navigator!, workspaces: [...(rest.navigator!.workspaces ?? []), app].map((one) => ({ ...one, checkouts: one.checkouts.map((checkout) => ({ ...checkout, exists: true })) })) } } as SnapshotRest;
    const made = (id: string, path: string, thread: number) => ({ id, kind: "doc" as const, label: path.split("/").at(-1)!, thumb: null, seen: true, pr_state: null, device_id: "local", checkout: "/work/repo-home", path, url: null, pane_id: null, thread, bot: "hide", opened_at_unix_ms: 0 });
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render({ ...desk(), bots: [bot] } as DeskSection, undefined, thread());
    await act(async () => useShellStore.setState({
      rest: listed,
      deskThreads: { ...threadsOf(thread(), 1), bots: [{ ...threadsOf(thread(), 1).bots![0]!, parts: [{ project: { id: "w-repo", label: "repo", gone: false }, start: true, threads: 38, recent: [] }, { project: { id: "w-app", label: "hide-app", gone: false }, start: false, threads: 3, recent: [] }, { project: { id: "w-old", label: "old-site", gone: true }, start: false, threads: 2, recent: [] }] }] },
      deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [made("v1", "/work/repo-home/기획/구성안.md", 31), { ...made("v2", "/work/repo-home/썸네일.html", 27), seen: false }, made("v3", "/work/repo-home/대화.md", TALK)], bot_files_more: {} } },
    }));
    await pressTab("files");
    const column = () => document.body.querySelector("aside [data-room-panel='files'] [data-desk-files-explorer]")!;
    const rows = () => [...column().querySelectorAll("[data-desk-files-project]")].map((row) => [row.getAttribute("data-desk-files-project"), row.textContent, row.getAttribute("data-desk-files-open")]);
    expect(column().querySelector("[data-desk-list-head='projects']")?.textContent).toBe("Projects 3");
    expect(rows()).toEqual([["w-repo", "repoStart folder", "true"], ["w-app", "hide-app3", null], ["w-old", "old-siteFolder missing", null]]);
    expect(column().querySelector("[data-desk-files-threads='3']")?.getAttribute("aria-label")).toBe("3 threads");
    expect(column().querySelector<HTMLButtonElement>("[data-desk-files-project='w-old']")?.disabled).toBe(true);
    expect(column().querySelector("[data-desk-files-open] + [data-explorer-inline]")?.getAttribute("data-explorer")).toBe("/work/repo-home");
    expect(column().querySelector("[data-desk-files-add]")).not.toBeNull();
    // What the bot opened, its threads' with their thread and its conversation's with `Chat`, the one not looked at first
    // with the 볼 것 dot (operator decision 2026-12-20).
    expect([...column().querySelectorAll("[data-desk-files-made-row]")].map((row) => row.textContent)).toEqual(["썸네일.html#27", "구성안.md#31", "대화.mdChat"]);
    expect([...column().querySelectorAll<HTMLElement>("[data-desk-files-made-row] [data-desk-output-unseen]")].map((dot) => dot.closest<HTMLElement>("[data-desk-files-made-row]")!.dataset.deskFilesMadeRow)).toEqual(["v2"]);
    // Each with its file's mark, and its name cut in the middle with its end kept (frame 23).
    expect([...column().querySelectorAll<HTMLElement>("[data-desk-files-made-mark]")].map((mark) => mark.dataset.deskFilesMadeMark)).toEqual(["file", "file", "file"]);
    expect([...column().querySelectorAll<HTMLElement>("[data-desk-files-made-name]")].map((name) => name.dataset.deskFilesMadeName)).toEqual(["썸네일.html", "구성안.md", "대화.md"]);
    // The head's fold folds the column by the one fold the core keeps for the room's lists.
    await press("[data-desk-list-head='projects'] [data-list-fold='fold']");
    expect(sent("desk_lane").at(-1)).toEqual({ list_folded: true });
    // Another project's row unfolds it, the start folder folding.
    await press("[data-desk-files-project='w-app']");
    expect(rows().map((row) => row[2])).toEqual([null, "true", null]);
    expect(column().querySelector("[data-explorer-inline]")?.getAttribute("data-explorer")).toBe("/work/hide-app");
    // A made row opens in 파일 itself, its tab in front.
    await press("[data-desk-files-made-row='v1']");
    expect(sent("desk_view_open").at(-1)).toMatchObject({ thread: TALK, id: "v1" });
    expect(useUiStore.getState().deskRoom.tab).toBe("files");

    // With no project the start folder's pick stands where the tree would, and what its threads opened under it: here
    // pages outside every project, with hide-app folded again.
    await press("[data-desk-files-project='w-app']");
    const outside = (id: string, path: string, thread: number) => ({ ...made(id, path, thread), checkout: null });
    await act(async () => useShellStore.setState({
      desk: { ...desk(), bots: [{ profile: null, role: null, answer_style: "", talk_limit: 6, memory_problem: null, ...bot, project: null }] } as DeskSection,
      deskThreads: threadsOf(thread(), 1),
      deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [outside("v4", "/tmp/a.html", 31), outside("v5", "/tmp/b.html", 27), { ...outside("v6", "/tmp/c", 27), kind: "page" as const, label: "withhide.dev/guide/bot-rooms", path: null, url: "https://withhide.dev/guide/bot-rooms" }], bot_files_more: {} } },
    }));
    expect(rows()).toEqual([]);
    expect(column().querySelector("[data-desk-glance-start-folder='pick']")).not.toBeNull();
    expect(column().querySelector("[data-desk-files-add]")).toBeNull();
    expect(column().querySelectorAll("[data-desk-files-made-row]")).toHaveLength(3);
    // A web page is the globe a page's View is, its address cut in the middle with its end kept.
    const page = column().querySelector<HTMLElement>("[data-desk-files-made-row='v6']")!;
    expect(page.querySelector<HTMLElement>("[data-desk-files-made-mark]")?.dataset.deskFilesMadeMark).toBe("page");
    expect(page.querySelector<HTMLElement>("[data-desk-files-made-name]")?.dataset.deskFilesMadeName).toBe("ot-rooms");
  });

  // design.md, Where a press opens (frame 13): a message's picture pressed in the conversation opens beside it, nothing
  // moving; an image file opens as any file; what a thread opened stands at its left with no head of its own (operator 2026-12-22).
  it("opens a message's picture in the panel's place and an image file as a tab, and heads nothing over what a thread opened", async () => {
    const row = { pane_id: "w1:p2", device_id: "local", identity_label: "fixer", agent_kind: "claude", mark: "going", state: { working: false, asking: false } } as never;
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk(), undefined, thread());
    const empty = { root: { area: { id: "a1", active: null, displays: [] } }, active_area: "a1", display_count: 0, limits: { areas: 6, depth: 3, displays: 32 } };
    await act(async () => useShellStore.setState({ agents: [row], rest: { ...rest, desk_view: { device_id: "local", path: "hide:desk/thread/1", thread: 1, layout: empty, opened: 0, in_front_since: 0 } } as unknown as SnapshotRest }));
    const room = () => useUiStore.getState().deskRoom;
    // Pressed in the conversation while thread 1 stands in 스레드: the picture stands in the panel's place, the thread
    // kept in 스레드 under it, and its ✕ gives the thread back.
    const before = room();
    expect(before).toMatchObject({ tab: "threads", thread: 1 });
    const shot = [{ src: "data:image/png;base64,AA", name: "shot.png" }];
    await act(async () => actions.deskShowPictures(shot, 0, "room"));
    expect(room()).toEqual({ ...before, shown: true, picture: { from: "room", images: shot, at: 0 } });
    expect(document.body.querySelector("[data-desk-room-picture='panel'] [data-image-preview-docked]")).not.toBeNull();
    expect(document.body.querySelector("[data-hide-bot-thread]")).toBeNull();
    await press("[data-image-preview-close]");
    expect(room()).toEqual({ ...before, shown: true });
    // A tab pressed puts it away too, its tab coming in front.
    await act(async () => actions.deskShowPictures(shot, 0, "room"));
    await act(async () => actions.deskSelectTab("threads"));
    expect(room().picture).toBeNull();

    // An image file pressed in the thread opens on its desk as any file does, taking the place of a picture open there.
    await act(async () => actions.deskShowPictures(shot, 0, "thread"));
    expect(document.body.querySelector("[data-desk-thread-left='1'] [data-image-preview-docked]")).not.toBeNull();
    await act(async () => actions.deskOpen({ kind: "file", device_id: "local", root: "/work/repo-home", path: "/work/repo-home/shot.png" }));
    expect(sent("desk_view_open").at(-1)).toMatchObject({ kind: "file", path: "/work/repo-home/shot.png", thread: 1 });
    expect(room()).toMatchObject({ tab: "threads", thread: 1, picture: null, left: { session: null } });

    // A session a thread opens stands at its left, the thread staying in 스레드 and carrying its own name.
    await act(async () => actions.openDeskSession("w1:p2"));
    expect(room()).toMatchObject({ tab: "threads", thread: 1, left: { session: { pane: "w1:p2" } } });
    expect(document.body.querySelector("[data-desk-thread-left='1']")?.textContent).not.toContain("first post");
    expect(document.body.querySelector("[data-desk-thread-left='1'] [data-desk-left-session='w1:p2']")).not.toBeNull();

    // A web address and a View pressed in the conversation land in 파일 on the conversation's desk, thread 1 set aside
    // in 스레드, never at its left (design.md rule 2, S15).
    useUiStore.getState().setDeskRoom((now) => ({ ...now, left: null }));
    await act(async () => actions.openClickedLink("https://example.com/plan", false, undefined, "room"));
    expect(room()).toMatchObject({ tab: "files", thread: null, shelf: { thread: 1 }, back: "threads" });
    expect(sent("browser_open").at(-1)).toMatchObject({ url: "https://example.com/plan", workspace: { path: `hide:desk/thread/${TALK}` } });
    await pressTab("threads");
    expect(room(), "the press that brings 스레드 in front keeps its thread").toMatchObject({ tab: "threads", thread: 1 });
    const view = { id: "v9", kind: "doc" as const, label: "plan.md", thumb: null, seen: true, pr_state: null, device_id: "local", checkout: "/work/repo-home", path: "/work/repo-home/plan.md", url: null };
    await act(async () => actions.deskOpen({ kind: "output", output: view, listed: true }, { from: "room" }));
    expect(room()).toMatchObject({ tab: "files", thread: null, shelf: { thread: 1 } });
    expect(sent("desk_view_open").at(-1)).toMatchObject({ thread: TALK, id: "v9" });
  });

  // Operator, thread #94, 2026-12-11: closing a thread's last tab left its list and an empty desk standing. A left opened
  // for a tab folds with its last tab, one the operator opened stays on its list, and only this thread's own desk
  // losing its last tab counts: another desk in front reads as no desk, never as this one emptied.
  it("folds a thread's left opened for a tab when its last tab closes, keeps one the operator opened, and reads another desk in front as no change", async () => {
    await render(desk("ready", false), undefined, thread());
    stubTabStripTokens();
    const front = (on: number, tabs: string[]) => act(async () => {
      const displays = tabs.map((label, at) => ({ id: `d${at + 1}`, tab_id: null, path: "", label, kind: "card" as const, committed: null, preview: false, state: "open" as const, reason: null, card: { kind: "mission" as const, mission: `mission-${at}` } }));
      const layout = { root: { area: { id: "a1", active: displays.at(-1)?.id ?? null, displays } }, active_area: "a1", display_count: displays.length, limits: { areas: 6, depth: 3, displays: 32 } };
      useShellStore.setState({ rest: { ...useShellStore.getState().rest!, desk_view: { device_id: "local", path: `hide:desk/thread/${on}`, thread: on, layout, opened: 0, in_front_since: 0 } } });
    });
    const room = () => useUiStore.getState().deskRoom;
    const panel = () => document.body.querySelector("[data-desk-tab-panel]");
    const toggle = () => document.body.querySelector("[data-desk-thread-toggle]")?.getAttribute("data-desk-thread-toggle");

    // A tab opened on thread 1's desk shows at the left; its last tab closing folds the left.
    await front(1, ["part2"]);
    await act(async () => useUiStore.getState().setDeskRoom(showDesk));
    expect([panel() !== null, toggle()]).toEqual([true, "open"]);
    await front(1, []);
    expect([room().left, panel(), toggle()]).toEqual([null, null, "closed"]);

    // Another desk coming in front, as another window's thread brings it, empties nothing here.
    await front(1, ["part2"]);
    await act(async () => useUiStore.getState().setDeskRoom(showDesk));
    await front(2, ["notes"]);
    await front(1, ["part2"]);
    expect(panel()).not.toBeNull();

    // Opened from the head's panel toggle, it stays on its list with nothing in it once its last tab closes.
    await press("[data-desk-thread-toggle]");
    expect(toggle()).toBe("closed");
    await press("[data-desk-thread-toggle]");
    await front(1, []);
    expect([room().left?.opener, toggle()]).toEqual(["operator", "open"]);
    expect(document.body.querySelector("[data-desk-panel-empty]")).not.toBeNull();
  });

  // Mission-109's walk on main efd23d6fff: 답하기 on the card of a session not open opened it beside Desk with the keyboard
  // left on the button, so typed letters landed nowhere (a regression of pull request 3076). The card left the
  // conversation (mockup v3 section 8): the asking session's name on its `＋ 새 세션` line is that press now; a thread's
  // session opens at the room's left, the thread staying at the right (operator decision 2026-12-09, thread #66), on its
  // terminal, which answers its question too, with the keyboard there (operator, thread #94, 2026-12-11).
  it("gives the keyboard to the terminal of the asking session whose name was pressed, its box on its conversation, and none to a session opened later", async () => {
    const row = { pane_id: "w1:p5", device_id: "local", identity_label: "asker", agent_kind: "claude", mark: "turn", state: { working: false, asking: true } } as never;
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "asker", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "asking", queue_position: null, now: null, plan: null, question: "Which one?", summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: "question",
      mark: "turn", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    const sessionBox = () => document.body.querySelector<HTMLTextAreaElement>("[data-desk-thread-panel='w1:p5'] [data-desk-composer-input]");
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "물어봐", at_ms: 0, mentions: [] }, { kind: "job", id: 2, job_id: "intent-1" }]));
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    // The thread shows its replies and the keyboard is in Hide Bot's own box.
    await act(async () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!.focus());
    expect(sessionBox()).toBeNull();

    await press("[data-desk-job-id='intent-1'] [data-desk-session-chip]");
    expect([useUiStore.getState().deskRoom.thread, leftSession(useUiStore.getState().deskRoom)]).toEqual([1, "w1:p5"]);
    expect(document.body.querySelector("[data-desk-session-terminal-panel='w1:p5']")).not.toBeNull();
    expect(focusedTerminals.at(-1)).toBe("w1:p5");
    expect(useUiStore.getState().deskRoom.answer, "the terminal took the press").toBeNull();
    // Turned to its conversation, its box takes the keyboard; pressed again there, the box keeps it.
    await act(async () => actions.deskTerminal());
    expect(document.activeElement).toBe(sessionBox());
    await act(async () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!.focus());
    await press("[data-desk-job-id='intent-1'] [data-desk-session-chip]");
    expect(useUiStore.getState().deskRoom.left?.session).toEqual({ pane: "w1:p5", terminal: false });
    expect(document.activeElement).toBe(sessionBox());

    // Folded, opened again on its conversation by a way in that picks it rather than by its name: the earlier press is
    // spent, so the keyboard stays.
    await act(async () => actions.deskHideDesk());
    await act(async () => document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!.focus());
    const deskBox = document.activeElement;
    await act(async () => actions.openDeskSession("w1:p5", { terminal: false }));
    expect(sessionBox()).not.toBeNull();
    expect(document.activeElement).toBe(deskBox);
  });

  // Review round 1 of pull request 3099, F1: a press whose pane closed before its box stood ended nowhere, and the pane
  // the session resumed in later took the keyboard from Hide Bot's box with no new press.
  it("ends an answering press when its pane closes before its box stands, so the pane it resumes in takes no keyboard", async () => {
    const row = { pane_id: "w1:p5", device_id: "local", identity_label: "asker", agent_kind: "claude", mark: "turn", state: { working: false, asking: true } } as never;
    const card: DeskJob = { id: "intent-1", pane_id: "w1:p5", title: "asker", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "asking", queue_position: null, now: null, plan: null, question: "Which one?", summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: "question",
      mark: "turn", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    await render(desk(), undefined, thread([{ kind: "user", id: 1, text: "물어봐", at_ms: 0, mentions: [] }, { kind: "job", id: 2, job_id: "intent-1" }]));
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } }));
    // The press and the pane's close land in one frame, before the session's box stands.
    await act(async () => {
      document.body.querySelector<HTMLElement>("[data-desk-job-id='intent-1'] [data-desk-session-chip]")!.click();
      useShellStore.setState({ agents: [], deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: NO_GLANCE } });
    });
    expect(useUiStore.getState().deskRoom.answer).toBeNull();
    const deskBox = document.body.querySelector<HTMLElement>("[data-desk-composer-input]")!;
    await act(async () => deskBox.focus());
    // The session runs again in another pane.
    await act(async () => useShellStore.setState({ agents: [{ ...(row as object), pane_id: "w1:p9" }] as never, deskJobs: { jobs: [{ ...card, pane_id: "w1:p9" }], workers: [], named: [], records: [], moved: [{ pane_id: "w1:p5", live_pane_id: "w1:p9" }], glance: NO_GLANCE } }));
    expect(leftSession(useUiStore.getState().deskRoom)).toBe("w1:p9");
    expect(document.body.querySelector("[data-desk-thread-panel='w1:p9'] [data-desk-composer-input]")).not.toBeNull();
    expect(document.activeElement).toBe(deskBox);
  });

  it("reads what the session beside Hide Bot asks and answers it as the phone does, once (B14)", async () => {
    const row = { pane_id: "w1:p2", device_id: "local", identity_label: "fixer", agent_kind: "claude", mark: "turn", state: { working: false, asking: true } } as never;
    const card: DeskJob = { id: "pane:w1:p2", pane_id: "w1:p2", title: "fixer", agent_kind: "claude", project: { workspace_id: "w-repo", label: "repo" }, location: { kind: "checkout", label: "main" },
      state: "open", activity: "asking", queue_position: null, now: null, plan: null, question: "Delete the old captures?", summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: "question",
      mark: "turn", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 5, read: true, mission: null, workers: [], agent_id: null, outputs_more: false, thread: null, bot: null };
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    await act(async () => useShellStore.setState({ agents: [row], deskJobs: { jobs: [], workers: [], named: [card], records: [], moved: [], glance: NO_GLANCE } }));
    // On its conversation, where what it asks stands as a card.
    await act(async () => useUiStore.getState().setDeskRoom(() => openSession(DESK_ROOM_CLOSED, "w1:p2", { terminal: false })));
    expect(sent("pane_ask")).toEqual([{ device_id: "local", pane_id: "w1:p2" }]);
    // Until the screen is read, no card stands at the conversation's end: what the agent asked stays in its
    // words, and the card's question is not said again in a card of its own.
    expect(document.body.querySelector("[data-desk-ask], [data-desk-question]")).toBeNull();
    expect(document.body.textContent).not.toContain("Delete the old captures?");

    const ask = { kind: "question" as const, turn: "7", since_ms: null, text: "Delete the old captures?", choices: [{ id: "1", label: "Keep" }, { id: "2", label: "Delete" }], answerable: true };
    await act(async () => useShellStore.setState({ paneAsk: { device_id: "local", pane_id: "w1:p2", ask, reason: null } }));
    expect(document.body.querySelectorAll("[data-phone-ask-choice]")).toHaveLength(2);
    await press('[data-phone-ask-choice="2"]');
    await press("[data-phone-ask-send]");
    const [choice] = sent("pane_choice");
    // The ask goes back as the frame gave it, so the daemon answers only the ask the card drew.
    expect(choice).toMatchObject({ device_id: "local", pane_id: "w1:p2", choice: "2", ask });
    // A second press while it is on its way sends nothing more.
    await press("[data-phone-ask-send]");
    expect(sent("pane_choice")).toHaveLength(1);
    await act(async () => useShellStore.setState({ paneChoice: { request_id: String(choice!.request_id), ok: true, reason: null } }));
    expect(document.body.querySelector("[data-phone-ask-sent]")).not.toBeNull();

    // A choice refused stale reads the card again.
    await act(async () => useShellStore.setState({ paneAsk: { device_id: "local", pane_id: "w1:p2", ask: { ...ask, turn: "8" }, reason: null } }));
    await press('[data-phone-ask-choice="1"]');
    await press("[data-phone-ask-send]");
    const second = sent("pane_choice")[1]!;
    const asks = sent("pane_ask").length;
    await act(async () => useShellStore.setState({ paneChoice: { request_id: String(second.request_id), ok: false, reason: "stale" } }));
    expect(sent("pane_ask")).toHaveLength(asks + 1);
  });

  // Review round 1 F1: a session whose sleep closes its pane (Grok, Pi, omp) also gets the record the core
  // keeps of a gone pane; asleep, it stays a sleeping session to wake beside Desk, not an ended one to resume.
  it.each(["grok", "pi", "omp"])("keeps a %s session whose sleep closed its pane asleep beside Hide Bot when its record arrives", async (kind) => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    const liveRest = structuredClone(rest);
    liveRest.navigator!.workspaces![0]!.checkouts[0]!.tabs = [{ id: "t1", panes: [{ id: "w1:p2" }] }] as never;
    const row = { pane_id: "w1:p2", device_id: "local", identity_label: "fixer", agent_kind: kind, session_id: "session-2", mark: "going", state: { working: false, asking: false } } as never;
    await act(async () => {
      useShellStore.setState({ rest: liveRest, agents: [row] });
      useUiStore.getState().setDeskRoom((now) => openSession(now, "w1:p2"));
    });
    const asleepRest = structuredClone(rest);
    asleepRest.navigator!.sleeping_sessions = [{ sleep_id: "sleep-2", node_id: "local", session_id: "session-2", checkout_path: "/work/repo-fix", kind, identity_label: "fixer", group: "seen", phase: "sleeping", since_unix_ms: 1, wake_available: true, reason: null, checking: false }];
    await act(async () => useShellStore.setState({ agents: [], rest: asleepRest }));
    expect(document.body.querySelector("[data-thread-sleep-card]")).not.toBeNull();
    const record: DeskRecord = { pane_id: "w1:p2", session: { device_id: "local", agent: kind, session_id: "session-2" }, agent_kind: kind, title: "fixer", started_at_unix_ms: 1, ended_at_unix_ms: 2, line: "last progress", pull_requests: [], cwd: "/work/repo-fix", path: "/sessions/session-2.jsonl", project: "/work/repo-fix", thread: true };
    await act(async () => useShellStore.setState({ deskJobs: { ...useShellStore.getState().deskJobs!, records: [record] } }));
    expect({
      card: document.body.querySelector("[data-thread-sleep-card] [data-pane-sleep]")?.getAttribute("data-pane-sleep"),
      head: document.body.querySelector("[data-desk-session-head]")?.getAttribute("data-desk-session-head"),
      recordFoot: document.body.querySelector("[data-desk-session-record-foot]") !== null,
    }).toEqual({ card: "sleeping", head: "sleeping", recordFoot: false });
    await press("[data-agent-wake]");
    expect(sent("wake_sleeping_session")).toEqual([{ sleep_id: "sleep-2" }]);
    // Woken, its sleeping session goes: the record of the gone pane is what stands, as for any ended session.
    await act(async () => useShellStore.setState({ rest: structuredClone(rest) }));
    expect(document.body.querySelector("[data-desk-session-record-foot]")).not.toBeNull();
  });

  // Review round 2 F4: a work name is no identity. An ended session's record beside Desk stays ended though another
  // session of the same name sleeps in the same checkout, whether that one is another agent's or the same agent's.
  it.each(["codex", "pi"])("keeps an ended %s record ended beside a different sleeping Pi session of the same name", async (kind) => {
    await act(async () => useUiStore.getState().setScreen({ kind: "desk" }));
    await render(desk());
    const ended: DeskRecord = { pane_id: "old-pane", session: { device_id: "local", agent: kind, session_id: "ended-session-A" }, agent_kind: kind, title: "fixer", started_at_unix_ms: 1, ended_at_unix_ms: 2, line: null, pull_requests: [], cwd: "/work/repo-fix", path: "/sessions/ended-A.jsonl", project: "/work/repo-fix", thread: true };
    const asleepRest = structuredClone(rest);
    asleepRest.navigator!.sleeping_sessions = [{ sleep_id: "unrelated-sleep-B", node_id: "local", session_id: "sleeping-session-B", checkout_path: "/work/repo-fix", kind: "pi", identity_label: "fixer", group: "seen", phase: "sleeping", since_unix_ms: 3, wake_available: true, reason: null, checking: false }];
    await act(async () => {
      useShellStore.setState({ agents: [], rest: asleepRest, deskJobs: { jobs: [], workers: [], named: [], records: [ended], moved: [], glance: NO_GLANCE } });
      useUiStore.getState().setDeskRoom((now) => openSession(now, "old-pane"));
    });
    expect({
      card: document.body.querySelector("[data-thread-sleep-card]") !== null,
      head: document.body.querySelector("[data-desk-session-head]")?.getAttribute("data-desk-session-head"),
      wake: document.body.querySelector("[data-agent-wake]") !== null,
      recordFoot: document.body.querySelector("[data-desk-session-record-foot]") !== null,
    }).toEqual({ card: false, head: "ended", wake: false, recordFoot: true });
    expect(sent("wake_sleeping_session")).toEqual([]);
  });
});

/** The file channel's answer to `read`: one frame with `bytes` of a file `total` long. */
function answerBytes(read: Record<string, unknown>, bytes: number[], total: number) {
  const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: read.request_id, path: read.path, offset: 0, total, eof: true }));
  const frame = new Uint8Array(4 + header.length + bytes.length);
  new DataView(frame.buffer).setUint32(0, header.length, false);
  frame.set(header, 4);
  frame.set(bytes, 4 + header.length);
  receiveBytes(frame.buffer);
}

/** The tab strip reads its sizes from the design tokens, which jsdom has no stylesheet for. */
function stubTabStripTokens() {
  for (const [name, value] of [["--size-tab-preferred", "160"], ["--size-tab-title-min", "48"], ["--size-tab-selected-max", "240"], ["--size-tab-icon-identity", "16"], ["--size-control-sm", "24"]] as const) document.documentElement.style.setProperty(name, value);
}
