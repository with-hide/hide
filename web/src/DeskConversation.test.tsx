// @vitest-environment jsdom
// A bot's lasting conversation in the room (contract B1, B4 to B8, B14, B21 to B24): its messages, the threads started
// from them as lines, and the two boxes. What the operator types is the first promise: nothing the bot does moves it.
import { Blob as NodeBlob } from "node:buffer";
import { configureAttachments } from "./attachments";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import type { DeskItem } from "./desk";
import { botBox, EMPTY_BOX, startBox, threadBox } from "./deskBoxes";
import { questionQuote } from "./deskQuote";
import { blankMission } from "./blankRows";
import { DOUBLE_TAP_MS } from "./keys";
import { letGoTrays } from "./deskComposer";
import { DESK_ROOM_CLOSED, openBot, openThread } from "./deskRoom";
import { DeskScreen } from "./DeskScreen";
import type { DeskThreadCall } from "./deskThreadCall";
import { forgetThreads } from "./keptThreads";
import { clientI18n } from "./i18n/translator";
import { useTalkStore } from "./voice/talk";
import type { DeskAgent, DeskBot, DeskCheck, DeskJob, DeskLiveTurn, DeskSection, DeskThreadAsk, DeskThreadPage, DeskThreadRow, DeskThreadsSection, Mission, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { layOutConversation, watchResizes } from "./components/desk/thread-test-layout";
import { keySystem } from "./host";
import { useUiStore } from "./ui";

const calls = vi.hoisted(() => ({ made: [] as unknown[], answer: (call: unknown): unknown => call }));
vi.mock("./deskThreadCall", async (load) => ({
  ...(await load<typeof import("./deskThreadCall")>()),
  callDeskThreads: (call: unknown) => {
    calls.made.push(call);
    return Promise.resolve(calls.answer(call));
  },
}));
Element.prototype.scrollIntoView = () => {};

const BOT = "b1";
/** ⌘ on macOS, Ctrl elsewhere: the field's own modifier on the system the test runs on. */
const FIELD: KeyboardEventInit = keySystem() === "mac" ? { metaKey: true } : { ctrlKey: true };
const TALK = 4_503_599_627_370_498;
const CENTRE = "[data-desk-chat-column]";
const SIDE = "[data-hide-bot-thread='7']";
const START = { conversation: TALK, item: 2 };

const agent = (id: string, label: string, signed_in = true): DeskAgent => ({ id, label, state: "ready", detail: null, signed_in, login_command: `${id} login`, models: [], efforts: [] });
const BOT_ROW = { id: BOT, name: "마케팅", default: false, look: { animal: "fox", color: "slate" }, look_picked: true, photo: null, agent: "claude", model: null, effort: null, selection: { agent: "claude", model: null, effort: null }, project: null, words: "", memory: true, memory_problem: null, threads: 1, running: 0 } as DeskBot;
const DESK = { selection: { agent: "claude", model: null, effort: null }, agents: [agent("claude", "Claude Code"), agent("codex", "Codex"), agent("grok", "Grok", false)], settings: { enabled: true, location: "desk", threads_cap: null }, lane: { view_width: null, session_width: null }, bots: [BOT_ROW] } as unknown as DeskSection;

const me = (id: number, text: string, at_ms = Date.now()): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [] });
const bot = (id: number, text: string, at_ms = Date.now()): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
const row = (number: number, title: string, extra: Partial<DeskThreadRow> = {}): DeskThreadRow => ({
  number, bot: BOT, opener: { kind: "operator" }, origin: { conversation: TALK, item: 2, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: number, last_at_unix_ms: number, last_reply_at_unix_ms: number, agent: "claude",
  title, text: title, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: number, ...extra,
});

describe("a bot's lasting conversation", () => {
  let container: HTMLDivElement;
  let root: Root;
  let shell: ReturnType<typeof useShellStore.getState>;
  let ui: ReturnType<typeof useUiStore.getState>;
  let talk: DeskItem[];
  let rows: DeskThreadRow[];
  let talkRow: Partial<DeskThreadRow>;
  let side: Partial<DeskThreadPage>;
  const events: { kind: string; payload?: unknown }[] = [];
  const actions = createActions((event) => { events.push(event as never); return true; });

  const section = (asks: DeskThreadAsk[] = []): DeskThreadsSection => ({
    rows, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: asks.length, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks, unreadable: false,
    bots: [{ bot: BOT, rows_rev: 1, conversation: talk.length === 0 ? null : { ...row(TALK, "마케팅"), origin: undefined, source: "conversation", ...talkRow }, unread: false, turn: false, counts: { asking: asks.length, reads: 0, active: 0 }, more: false, desk: TALK, parts: [], listed: 0, opened: { room: 0, automation: 0, outside: 0 }, outside: [], outside_unread: false }], sources: [], resting: [], reads: [],
  });
  const page = (number: number): DeskThreadPage => {
    const frame = { agent: "claude" as const, model: null, effort: null, more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [] };
    const [head, ...items] = talk as [Extract<DeskItem, { kind: "user" }>, ...DeskItem[]];
    if (number === TALK) return { profile: null, ...frame, row: section().bots![0]!.conversation!, head: { item: head.id, text: head.text, mentions: [], attachments: [], at_unix_ms: head.at_ms, author: { kind: "operator" } }, items, threads: rows };
    return { ...frame, agent: rows.find((one) => one.number === number)!.agent, row: rows.find((one) => one.number === number)!, head: { item: 1, text: "첫 장면을 정한다", mentions: [], attachments: [], at_unix_ms: 1, author: { kind: "bot", id: BOT, name: "마케팅" } }, start: { item: 2, text: "같이 정하면 좋겠어요", mentions: [], attachments: [], at_unix_ms: 1, author: { kind: "bot", id: BOT, name: "마케팅" }, agent: "claude" }, items: [bot(2, "처음 10초를 생각해 봤어요")], profile: null, ...side };
  };
  // The machine's own clock, which goes on while a test moves the screen's by hand.
  const ownTimeout = globalThis.setTimeout;
  const settle = () => act(async () => { await new Promise((resolve) => ownTimeout(resolve, 0)); });
  /** Scrolls up by hand, so the conversation stops following its foot. */
  const readUp = async (scroller: HTMLElement, to: number) => {
    Object.defineProperty(scroller, "scrollHeight", { configurable: true, value: 5000 });
    Object.defineProperty(scroller, "clientHeight", { configurable: true, value: 500 });
    await act(async () => {
      scroller.scrollTop = 4500;
      scroller.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true }));
      scroller.scrollTop = to;
      scroller.dispatchEvent(new Event("scroll"));
    });
  };
  const draw = async (asks: DeskThreadAsk[] = [], live: Record<string, DeskLiveTurn> = {}, resting: DeskThreadAsk[] = []) => {
    await act(async () => useShellStore.setState({ deskThreads: { ...section(asks), resting }, deskLive: { threads: live } }));
    await settle();
  };
  const open = async () => {
    useShellStore.setState({ connection: "live", rest: null, desk: DESK, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } }, deskMentions: { sessions: [], projects: [], threads: [] } });
    useUiStore.setState({ screen: { kind: "desk" }, deskBoxes: {}, deskRoom: openBot(DESK_ROOM_CLOSED, BOT), deskNarrow: false });
    await draw();
    await act(async () => root.render(<TooltipProvider><DeskScreen actions={actions} /></TooltipProvider>));
    await settle();
  };
  const find = (selector: string) => document.body.querySelector<HTMLElement>(selector);
  const press = async (selector: string) => {
    const element = find(selector);
    if (!element) throw new Error(`missing ${selector}`);
    await act(async () => element.click());
    await settle();
  };
  const input = (at: string) => find(`${at} [data-desk-composer-input]`)!;
  const type = (at: string, text: string) => act(async () => { input(at).textContent = text; input(at).dispatchEvent(new Event("input", { bubbles: true })); });
  const enter = async (at: string, modifiers: KeyboardEventInit = {}) => {
    await act(async () => { input(at).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...modifiers })); });
    await settle();
  };
  const sends = () => calls.made.flatMap((call) => ("send" in (call as DeskThreadCall) ? [(call as Extract<DeskThreadCall, { send: unknown }>).send] : []));
  const lines = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-line]")].map((line) => line.dataset.deskLine);
  const box = (key: string) => useUiStore.getState().deskBoxes[key];

  const hold = () => {
    const answer = calls.answer;
    let release!: (value: unknown) => void;
    const waiting = new Promise((resolve) => { release = resolve; });
    calls.answer = (call) => ("send" in (call as DeskThreadCall) ? waiting : answer(call));
    return async (value: unknown = { ok: true, value: { thread: 7 } }) => {
      calls.answer = answer;
      await act(async () => release(value));
      await settle();
    };
  };

  beforeEach(async () => {
    layOutConversation();
    shell = useShellStore.getState();
    ui = useUiStore.getState();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    await clientI18n.changeLanguage("ko");
    talk = [me(1, "구성 좀 잡아 줘"), bot(2, "같이 정하면 좋겠어요")];
    rows = [];
    talkRow = {};
    side = {};
    events.length = 0;
    calls.made.length = 0;
    calls.answer = (call) => {
      const one = call as DeskThreadCall;
      if ("read" in one && "thread" in one.read) return { ok: true, value: page(one.read.thread) };
      if ("send" in one) return { ok: true, value: { thread: one.send.thread ?? (one.send.start ? 7 : TALK) } };
      return { ok: false, code: "thread_not_found" };
    };
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    letGoTrays(() => true);
    forgetThreads();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  describe("while the operator types", () => {
    /** The caret inside a half-composed syllable, as an input method holds it: the very text node, its offset and the box focused. */
    const compose = async (text: string) => {
      await act(async () => input(CENTRE).focus());
      await type(CENTRE, text);
      await act(async () => input(CENTRE).dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "게" })));
      const node = input(CENTRE).firstChild!;
      document.getSelection()!.collapse(node, text.length);
      return () => ({ box: input(CENTRE), node: input(CENTRE).firstChild, caret: [document.getSelection()!.anchorNode, document.getSelection()!.anchorOffset], focused: document.activeElement, words: input(CENTRE).textContent });
    };

    it("leaves the syllable, the caret, the scroll and the right side alone as the bot opens a thread, asks in it and ends it", async () => {
      await open();
      const held = await compose("사람들이 제일 궁금해하는 게");
      const before = held();
      const scroller = find("[data-desk-chat-scroll]")!;
      await readUp(scroller, 900);
      const right = () => find("[data-desk-room]")!.dataset.deskRoom;
      const stood = right();

      rows = [row(7, "첫 장면 정하기", { state: "thinking", mark: "going", working_line: "댓글 불러오는 중" })];
      await draw([], { 7: { text: "", started_at_ms: Date.now(), step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: Date.now() } });
      expect(lines()).toEqual(["7"]);
      expect(held()).toEqual(before);

      rows = [row(7, "첫 장면 정하기", { state: "asking", mark: "turn", rev: 2 })];
      await draw([{ id: "desk:7:3", thread: 7, bot: BOT, title: "첫 장면 정하기", since_unix_ms: Date.now(), ask: { kind: "bot", line: "어느 쪽으로 시작할까요?" }, menu: { replies: 0, unread: false, running: 0 } }]);
      expect(find("[data-desk-line='7'] [data-desk-line-words]")?.textContent).toBe("어느 쪽으로 시작할까요?");
      expect(held()).toEqual(before);

      rows = [row(7, "첫 장면 정하기", { unread: true, mark: "done", summary: "실제 사례로 시작", rev: 3 })];
      await draw();
      expect(held()).toEqual(before);
      expect(scroller.scrollTop, "the scroll stays where it was read").toBe(900);
      expect([right(), useUiStore.getState().deskRoom.thread], "nothing opens at the right by itself").toEqual([stood, null]);
      expect(box(botBox(BOT))?.draft.text).toBe("사람들이 제일 궁금해하는 게");
    });

    // Operator 2026-12-22, option A: the bot's step and its session's name in one grey read as two owners.
    it("says its session's work in place of its bot's step, whose dot, time and name stay, and the step again once the session rests", async () => {
      const turn = { 7: { text: "", started_at_ms: Date.now() - 125_000, sent_at_ms: Date.now() - 125_000, step: null, lines: [], lines_cut: 0, mentions: [], missions: [] } };
      const busy = { state: "thinking", mark: "going", working_line: "명령 실행 중" } as const;
      const session = { job: "j1", pane_id: "w1:p1", title: "코드 리뷰", agent_kind: "claude", mark: "going", started_at_unix_ms: 1 } as const;
      const name = () => find("[data-desk-line='7'] [data-desk-line-open]")?.getAttribute("aria-label");
      rows = [row(7, "첫 장면 정하기", { ...busy, child_work: { sessions: [session] } })];
      await open();
      await draw([], turn);
      expect(find("[data-desk-line='7'] [data-desk-line-words]")).toBeNull();
      expect(find("[data-desk-line='7'] [data-desk-thread-child-name]")?.textContent).toBe("코드 리뷰");
      expect(find("[data-desk-line='7'] [data-desk-line-mark]")?.getAttribute("data-desk-line-mark")).toBe("going");
      expect(find("[data-desk-line='7'] [data-desk-line-end='worked']")?.textContent).toBe("2분");
      expect(name()).toBe("#7 첫 장면 정하기, 명령 실행 중");

      rows = [row(7, "첫 장면 정하기", { ...busy, rev: 2 })];
      await draw([], turn);
      expect(find("[data-desk-line='7'] [data-desk-line-words]")?.textContent).toBe("명령 실행 중");
      expect(name()).toBe("#7 첫 장면 정하기");
    });

    it("leaves a session's read question to that session's line, and nothing else the thread says", async () => {
      const session = { job: "j1", pane_id: "w1:p1", title: "코드 리뷰", agent_kind: "claude", mark: "turn", started_at_unix_ms: 1, ask: "question" } as const;
      const asks = (id: string, ask: DeskThreadAsk["ask"]): DeskThreadAsk => ({ id, thread: 7, bot: BOT, title: "첫 장면 정하기", since_unix_ms: 1, ask, menu: { replies: 0, unread: false, running: 0 } });
      const read = asks("desk:7:3", { kind: "session", name: "코드 리뷰", pane_id: "w1:p1", line: "어느 파일부터 볼까요?" });
      const words = () => find("[data-desk-line='7'] [data-desk-line-words]")?.textContent;
      const held: Partial<DeskThreadRow> = { state: "asking", mark: "turn", mark_read: true, child_work: { sessions: [session] } };
      rows = [row(7, "첫 장면 정하기", held)];
      await open();
      await draw([], {}, [read]);
      expect(words()).toBeUndefined();
      expect(find("[data-desk-line='7'] [data-desk-thread-child-hold]")?.textContent).toBe("· 답 기다림");
      // Another question of the thread waits meanwhile.
      await draw([asks("desk:7:5", { kind: "bot", line: "제목은 이대로 갈까요?" })], {}, [read]);
      expect(words()).toBe("제목은 이대로 갈까요?");
      // Its bot's device dropped.
      rows = [row(7, "첫 장면 정하기", { ...held, rev: 2, device_bots: [{ id: BOT, name: "마케팅", device_id: "mini", device: "맥미니", unreachable: "not_connected" }], reconnecting: { device_id: "mini", device: "맥미니" } })];
      await draw([], {}, [read]);
      expect(words()).toContain("맥미니");
      // The session's line gone, the question stands again.
      rows = [row(7, "첫 장면 정하기", { ...held, rev: 3, child_work: undefined })];
      await draw([], {}, [read]);
      expect(words()).toContain("어느 파일부터 볼까요?");
    });

    it("keeps the two boxes as they stand when the thread open beside it asks or ends", async () => {
      rows = [row(7, "첫 장면 정하기")];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
      expect(document.activeElement, "the thread pressed takes the cursor").toBe(input(SIDE));
      await press(`${CENTRE} [data-desk-composer-dimmed]`);
      const held = await compose("그리고 영상 길이는");
      const before = held();
      side = { items: [bot(2, "생각해 봤어요"), { kind: "ask", id: 3, question: "어느 쪽?", choices: ["가", "나"], session: null, at_ms: 1, answer: null }] };
      rows = [row(7, "첫 장면 정하기", { state: "asking", mark: "turn", rev: 2 })];
      await draw();
      expect(find(`${SIDE} [data-desk-ask-card='waiting']`), "its card came").not.toBeNull();
      expect(held()).toEqual(before);
      expect(find(`${SIDE} [data-desk-composer-dimmed]`), "its box stays dimmed").not.toBeNull();
    });
  });

  it("slides in and lights only the line of a thread that came under a message already drawn, and not one the operator opened", async () => {
    rows = [row(6, "지난 스레드")];
    await open();
    expect(document.body.querySelector("[data-desk-line='6']")?.className).not.toContain("animate-line-arrive");
    rows = [...rows, row(7, "봇이 연 것"), row(8, "내가 연 것", { origin: { ...START, opened_by: "operator", asked_in: "conversation" } })];
    await draw();
    const arrives = (number: number) => find(`[data-desk-line='${number}']`)!.className.includes("animate-line-arrive");
    expect([arrives(6), arrives(7), arrives(8)]).toEqual([false, true, false]);
  });

  it("stands a line under its own message, folds finished ones from four on, and marks the one open at the right", async () => {
    talk = [...talk, me(3, "다음 편도"), bot(4, "맡아 둘게요")];
    rows = [1, 2, 3].map((n) => row(n, `past ${n}`));
    rows.push(row(7, "첫 장면 정하기", { state: "thinking", mark: "going" }), row(8, "다음 편", { origin: { conversation: TALK, item: 4, opened_by: "bot", asked_in: "conversation" } }));
    await open();
    expect(find("[data-scroll-anchor='2'] [data-desk-lines]")?.dataset.deskLines).toBe("4");
    expect(find("[data-scroll-anchor='4'] [data-desk-line='8']")).not.toBeNull();
    // A line says its replies and how long ago after its number, as the reply bar did (operator 2026-12-18).
    expect(find("[data-desk-line='8'] [data-desk-line-replies]")?.textContent).toBe("답글 1");
    expect(find("[data-desk-line='8'] [data-desk-line-end]")?.dataset.deskLineEnd).toBe("ago");
    expect(lines()).toEqual(["7", "8"]);
    expect(find("[data-desk-lines-more]")?.textContent).toBe("지난 스레드 3개 더 보기");
    await press("[data-desk-lines-more]");
    expect(lines()).toEqual(["1", "2", "3", "7", "8"]);
    await press("[data-desk-line='7'] [data-desk-line-open]");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 7, box: "side" });
    expect([...document.body.querySelectorAll("[data-desk-line-selected]")].map((one) => one.closest<HTMLElement>("[data-desk-line]")?.dataset.deskLine)).toEqual(["7"]);
  });

  // Doop 16 and 18 (mission-168): my words stand at the right as a bubble with no face or name, their tools over the
  // bubble with 답하기 first, and a thread opened from them hangs at the bubble's right; the bot's answers in a row
  // stand under one head, the later one's time left for the hover.
  it("draws my messages as bubbles at the right, their tools over them and their threads' lines at their right, and the bot's answers in a row under one head", async () => {
    const now = Date.now();
    talk = [...talk, me(3, "썸네일도 바꾸고 싶어", now), bot(4, "30초짜리로 만들게요", now), bot(5, "세로 버전도 만들게요", now + 60_000)];
    rows = [row(9, "썸네일 문구 후보", { origin: { conversation: TALK, item: 3, opened_by: "operator", asked_in: "conversation" } })];
    await open();
    const mine = [...document.body.querySelectorAll<HTMLElement>(`${CENTRE} [data-desk-message-mine]`)];
    expect(mine.map((one) => one.querySelector("[data-desk-user-words]")?.textContent)).toEqual([(talk[0] as Extract<DeskItem, { kind: "user" }>).text, "썸네일도 바꾸고 싶어"]);
    for (const one of mine) {
      expect(one.querySelector("[data-message-face], [data-desk-message-head]")).toBeNull();
      expect(one.querySelector<HTMLElement>("[data-desk-user-words]")?.dataset.deskUserWords).toBe("mine");
    }
    expect(mine[1]!.querySelector<HTMLElement>("[data-desk-post-tools]")?.dataset.deskPostTools).toBe("bubble");
    // A short word stays in the conversation (operator 2026-12-24): 답하기 leads with its word, 스레드 열기 comes after the copy.
    const tools = [...mine[1]!.querySelectorAll<HTMLElement>("[data-desk-post-tool]")];
    expect(tools.map((one) => one.dataset.deskPostTool)).toEqual(["quote", "copy", "start", "more"]);
    expect(tools.map((one) => one.textContent)).toEqual(["답하기", "", "", ""]);
    const line = find("[data-desk-line='9']")!;
    expect(line.closest("[data-desk-message-mine]")).toBe(mine[1]);
    expect(line.dataset.deskLineSide).toBe("right");
    // Doop 23 A: my words are its title, so the line draws none, nor a branch; its title stays in its name. It reads
    // 답글 n, then #n, then the time.
    expect(line.querySelector("[data-desk-line-title], [data-desk-line-branch]")).toBeNull();
    expect(line.querySelector("[data-desk-line-open]")?.getAttribute("aria-label")).toBe("#9 썸네일 문구 후보");
    const facts = [...line.querySelectorAll<HTMLElement>("[data-desk-line-replies], [data-desk-line-number], [data-desk-line-end]")].map((one) => Object.keys(one.dataset)[0]);
    expect(facts).toEqual(["deskLineReplies", "deskLineNumber", "deskLineEnd"]);
    // Open at the right, it stands on the fill alone, never in a ring's box.
    await press("[data-desk-line='9'] [data-desk-line-open]");
    const lit = find("[data-desk-line='9'] [data-desk-line-selected]")!;
    expect(lit.className).toContain("bg-accent");
    expect(lit.className).not.toContain("ring");
    // The bot's lines keep their branch at the left.
    const answers = [...document.body.querySelectorAll<HTMLElement>(`${CENTRE} [data-desk-message='bot']`)].filter((one) => one.textContent?.includes("버전") || one.textContent?.includes("30초"));
    expect(answers.map((one) => [one.dataset.deskMessageGrouped ?? "head", one.querySelector("[data-message-face='column']") !== null])).toEqual([["head", true], ["true", false]]);
  });

  // R-27: a day's line stands over the first message of each day.
  it("says each day over its first message", async () => {
    const yesterday = new Date(2026, 0, 2, 15).getTime();
    talk = [me(1, "어제 말", yesterday), bot(2, "어제 답", yesterday + 60_000), me(3, "오늘 말")];
    await open();
    const days = [...document.body.querySelectorAll<HTMLElement>(`${CENTRE} [data-desk-thread-day]`)].map((one) => one.textContent);
    expect(days).toHaveLength(2);
    expect(days[1]).toBe("오늘");
  });

  describe("the box", () => {
    // Contract B4, R-5: ↵ speaks here, ⌘↵ goes straight into a thread of its own.
    it("sends ↵ to the conversation and ⌘↵ into a new thread, staying here both times", async () => {
      await open();
      await type(CENTRE, "사람들이 뭘 궁금해해?");
      await enter(CENTRE);
      await type(CENTRE, "댓글 모아 줘");
      await enter(CENTRE, FIELD);
      expect(sends()).toEqual([
        { bot: BOT, source: "conversation", text: "사람들이 뭘 궁금해해?", mentions: [], intent: expect.any(String) },
        { bot: BOT, start: "new", text: "댓글 모아 줘", mentions: [], intent: expect.any(String) },
      ]);
      expect(useUiStore.getState().deskRoom.thread).toBeNull();
      expect(box(botBox(BOT))?.draft.text ?? "").toBe("");
    });

    // R-4, Q-19: a thread's box and a new thread's have one way to send.
    it("sends ⌘↵ in a thread's box exactly as ↵", async () => {
      rows = [row(7, "첫 장면 정하기")];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await type(SIDE, "실제 사례로 가자");
      await enter(SIDE, FIELD);
      expect(sends()).toEqual([{ thread: 7, text: "실제 사례로 가자", intent: expect.any(String), mentions: [] }]);
    });

    it.each([
      ["conversation", CENTRE, {}, botBox(BOT)],
      ["shortcut", CENTRE, FIELD, botBox(BOT)],
      ["reply", SIDE, {}, threadBox(7)],
      ["reply shortcut", SIDE, FIELD, threadBox(7)],
    ] as const)("keeps a changed chip with the same words in the %s box", async (_, at, modifier, key) => {
      rows = [row(7, "첫 장면")];
      await open();
      if (at === SIDE) await press("[data-desk-line='7'] [data-desk-line-open]");
      const chip = { kind: "session" as const, id: "w1:p1", name: "fixer" };
      const draft = { text: "@session(w1:p1 fixer)", mentions: [chip] };
      await act(async () => useUiStore.getState().setDeskBox(key, { draft }));
      const finish = hold();
      await enter(at, modifier);
      expect(sends()[0]?.mentions).toEqual([chip]);
      const changed = { ...draft, mentions: [{ ...chip, id: "w1:p2" }] };
      await act(async () => useUiStore.getState().setDeskBox(key, { draft: changed }));
      await finish();
      expect(box(key)?.draft).toEqual(changed);
    });

    it("keeps new spaces and the new quote while a shortcut opens a thread", async () => {
      await open();
      const quote = { item: 1, who: null, at_ms: 1, line: "처음" };
      const key = botBox(BOT);
      await type(CENTRE, "그대로");
      await act(async () => useUiStore.getState().setDeskBox(key, { quote }));
      const finish = hold();
      await enter(CENTRE, FIELD);
      await type(CENTRE, "그대로  ");
      await act(async () => useUiStore.getState().setDeskBox(key, { quote: { ...quote, item: 2 } }));
      await finish();
      expect(box(key)).toMatchObject({ draft: { text: "그대로  " }, quote: { item: 2 } });
      expect(useUiStore.getState().deskRoom.thread).toBeNull();
    });

    it.each([CENTRE, SIDE])("retries from %s with the same key even after leaving the room", async (at) => {
      rows = [row(7, "첫 장면")];
      await open();
      if (at === SIDE) await press("[data-desk-line='7'] [data-desk-line-open]");
      await type(at, "한 번");
      const finish = hold();
      await enter(at);
      await finish({ ok: false, code: "socket_closed" });
      await act(async () => root.render(null));
      await act(async () => root.render(<TooltipProvider><DeskScreen actions={actions} /></TooltipProvider>));
      await settle();
      await enter(at);
      expect(sends()[0]?.intent).toEqual(expect.any(String));
      expect(sends()[1]).toEqual(sends()[0]);
      await type(at, "한 번");
      await enter(at);
      expect(sends()[2]?.intent).not.toBe(sends()[0]?.intent);
    });

    // Contract B21, B22 (drawings 03, 04; operator 2026-12-18): the box the cursor is not in keeps its size, dimmed, and
    // each keeps its own words and caret.
    it("dims at its size beside an open thread's, keeps what was being written, and goes on at the caret on a press", async () => {
      rows = [row(7, "첫 장면 정하기")];
      await open();
      await act(async () => input(CENTRE).focus());
      await type(CENTRE, "영상 길이는 8분");
      document.getSelection()!.collapse(input(CENTRE).firstChild!, 2);
      await act(async () => document.dispatchEvent(new Event("selectionchange")));
      await press("[data-desk-line='7'] [data-desk-line-open]");
      expect(document.body.querySelectorAll("[data-desk-composer-send]"), "both boxes stand whole").toHaveLength(2);
      expect([find(`${CENTRE} [data-desk-composer-dimmed]`) !== null, find(`${SIDE} [data-desk-composer-dimmed]`) !== null]).toEqual([true, false]);
      expect(input(CENTRE).textContent).toBe("영상 길이는 8분");
      expect(find(`${CENTRE} [data-desk-composer-to]`)?.textContent).toBe("마케팅에게 말하기");
      expect(find(`${SIDE} [data-desk-composer-to]`)?.textContent).toBe("#7 첫 장면 정하기에 답하기");
      // Answering one of its questions, the band says where the words go, so the line under it does not say it again.
      await act(async () => useUiStore.getState().setDeskBox(threadBox(7), { quote: questionQuote({ id: "desk:7:24", text: "이슈로 남길까요?", at_unix_ms: 5 }) }));
      expect(find(`${SIDE} [data-answer-band]`)).not.toBeNull();
      expect(find(`${SIDE} [data-desk-composer-to]`)).toBeNull();
      await act(async () => useUiStore.getState().setDeskBox(threadBox(7), { quote: null }));
      expect(find(`${SIDE} [data-desk-composer-to]`)?.textContent).toBe("#7 첫 장면 정하기에 답하기");
      await type(SIDE, "실제 사례로");
      await press(`${CENTRE} [data-desk-composer-dimmed]`);
      expect(document.activeElement).toBe(input(CENTRE));
      expect(document.getSelection()!.anchorOffset).toBe(2);
      expect(input(SIDE).textContent).toBe("실제 사례로");
      expect(find(`${SIDE} [data-desk-composer-dimmed]`)).not.toBeNull();
      // The keyboard reaching the dimmed box (a press on its words, Tab) gives it the cursor where it landed.
      await act(async () => input(SIDE).focus());
      expect([useUiStore.getState().deskRoom.box, find(`${CENTRE} [data-desk-composer-dimmed]`) !== null]).toEqual(["side", true]);
      await press(`${SIDE} [data-desk-thread-back]`);
      expect(document.activeElement, "closed, the cursor is in the conversation").toBe(input(CENTRE));
      expect(box(threadBox(7))?.draft.text, "the thread's words stay for its next open").toBe("실제 사례로");
    });

    it("returns a stopped message to the conversation before newer writing and leaves the reply alone", async () => {
      talkRow = { state: "thinking", mark: "going" };
      await open();
      await draw([], { [TALK]: { text: "", started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 } });
      await act(async () => useUiStore.getState().setDeskBox(threadBox(7), { draft: { text: "답글", mentions: [] } }));
      const answer = calls.answer;
      let finish!: (back: unknown) => void;
      calls.answer = (call) => "stop" in (call as DeskThreadCall) ? new Promise((resolve) => { finish = resolve; }) : answer(call);
      await press(CENTRE + " [data-desk-composer-stop]");
      expect(calls.made).toContainEqual({ stop: { thread: TALK } });
      await type(CENTRE, "다음");
      expect(calls.made.some((call) => "stop_taken" in (call as DeskThreadCall))).toBe(false);
      await act(async () => finish({ ok: true, value: { back: { text: "처음", mentions: [], kept: [{ name: "a.md", bytes: 1, path: "/p/a.md" }] }, item: 5 } }));
      expect(box(botBox(BOT))?.draft.text).toBe("처음\n다음");
      expect(calls.made, "the core hears the box holds them").toContainEqual({ stop_taken: { thread: TALK, item: 5 } });
      expect(find(CENTRE + " [data-desk-attachment-remove='a.md']")).not.toBeNull();
      expect(box(threadBox(7))?.draft.text).toBe("답글");
    });

    // Operator, 2026-12-22: a message ■ took back stands in the box alone. A thread that held only it is gone with it, so
    // its words go to the box they were written in: the new thread's under its message, or the bot's conversation's.
    it.each([
      ["the new thread's box under the message it started from", "thread" as const, startBox({ conversation: TALK, item: 2 }), { conversation: TALK, item: 2 }],
      ["its bot's box when it was posted straight into a thread", "conversation" as const, botBox(BOT), null],
    ])("puts the words of a thread that left with its first message into %s", async (_, asked_in, key, start) => {
      rows = [row(7, "첫 장면 정하기", { state: "thinking", mark: "going", origin: { conversation: TALK, item: 2, opened_by: "operator", asked_in } })];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await draw([], { 7: { text: "", started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 } });
      const answer = calls.answer;
      calls.answer = (call) => ("stop" in (call as DeskThreadCall) ? { ok: true, value: { back: { text: "잘못 보냄", mentions: [], kept: [] }, item: 1, thread_leaves: true } } : answer(call));
      await act(async () => {
        useUiStore.getState().setDeskBox(threadBox(7), { draft: { text: "이어 쓰던 말", mentions: [] }, kept: [{ name: "b.md", bytes: 1, path: "/p/b.md" }] });
        useUiStore.getState().setDeskBox(key, { draft: { text: "먼저 있던 말", mentions: [] } });
      });
      await press(`${SIDE} [data-desk-composer-stop]`);
      // What the leaving thread's own box held follows its words, before what stood there.
      expect(box(key)?.draft.text).toBe("잘못 보냄\n이어 쓰던 말\n먼저 있던 말");
      expect(box(key)?.kept.map((file) => file.name)).toEqual(["b.md"]);
      expect(box(threadBox(7))).toBeUndefined();
      expect([useUiStore.getState().deskRoom.thread, useUiStore.getState().deskRoom.start]).toEqual([null, start]);
    });

    it("puts nothing in the box and tells the core nothing when the answer to ■ was lost", async () => {
      rows = [row(7, "첫 장면 정하기", { state: "thinking", mark: "going" })];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await draw([], { 7: { text: "", started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 } });
      const answer = calls.answer;
      calls.answer = (call) => ("stop" in (call as DeskThreadCall) ? { ok: false, code: "socket_closed" } : answer(call));
      await press(`${SIDE} [data-desk-composer-stop]`);
      expect(box(threadBox(7))).toBeUndefined();
      expect(calls.made.some((call) => "stop_taken" in (call as DeskThreadCall))).toBe(false);
    });

    it("stops a running thread from its dimmed box without taking the cursor there", async () => {
      rows = [row(7, "첫 장면 정하기", { state: "thinking", mark: "going" })];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await draw([], { 7: { text: "", started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 } });
      await press(`${CENTRE} [data-desk-composer-dimmed]`);
      calls.answer = (call) => ("stop" in (call as DeskThreadCall) ? { ok: true, value: { back: null } } : { ok: false, code: "thread_not_found" });
      await press(`${SIDE} [data-desk-composer-stop]`);
      expect(calls.made.at(-1)).toEqual({ stop: { thread: 7 } });
      expect(find(`${SIDE} [data-desk-composer-dimmed]`)).not.toBeNull();
      expect(useUiStore.getState().deskRoom.box).toBe("centre");
    });
  });

  // Contract B6 (drawings 06 to 08).
  describe("a new thread from a message", () => {
    const start = async () => {
      await act(async () => { find(`${CENTRE} [data-desk-post-menu='2']`)!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
      await settle();
      await press("[data-menu-item='start']");
    };

    it("opens empty at the right with the cursor in its box, and leaves no trace until something is written", async () => {
      await open();
      await start();
      expect(find("[data-hide-bot-start='2']")).not.toBeNull();
      expect(find("[data-hide-bot-start] [data-desk-origin]")?.textContent).toContain("같이 정하면 좋겠어요");
      expect(document.activeElement).toBe(input("[data-hide-bot-start]"));
      expect(find("[data-desk-line-draft]")).toBeNull();
      await type("[data-hide-bot-start]", "제목 세 개만 뽑아 줘");
      expect(find("[data-desk-line-draft='2'] [data-desk-line-words]")?.textContent).toBe("쓰던 말 · 제목 세 개만 뽑아 줘");
      // Closed and pressed again, the words are there; 지우기 lets it go.
      await press("[data-hide-bot-start] [data-desk-thread-back]");
      expect(find("[data-hide-bot-start]")).toBeNull();
      await press("[data-desk-line-draft='2'] [data-desk-line-open]");
      expect(input("[data-hide-bot-start]").textContent).toBe("제목 세 개만 뽑아 줘");
      await press("[data-desk-line-draft='2'] [data-desk-line-action='clear']");
      expect([find("[data-desk-line-draft]"), find("[data-hide-bot-start]"), box(startBox(START))]).toEqual([null, null, undefined]);
      expect(sends()).toEqual([]);
    });

    const at = "[data-hide-bot-start]";
    const receipt = () => ({ bot: BOT, start: START, text: "", mentions: [], intent: sends()[0]!.intent });
    const lostStart = async () => {
      rows = [row(7, "첫 장면")];
      await open();
      await start();
      await type(at, "이전 지시");
      const lose = hold();
      await enter(at);
      await lose({ ok: false, code: "socket_closed" });
    };

    it("forgets a first press that never left the window, sending only the corrected words on reconnect", async () => {
      rows = [row(7, "제목")];
      await open();
      await start();
      await type(at, "이전 지시");
      const real = await vi.importActual<typeof import("./deskThreadCall")>("./deskThreadCall");
      const before = real.configureDeskThreadCalls(() => false);
      const answer = calls.answer;
      try {
        calls.answer = (call) => real.callDeskThreads(call as DeskThreadCall);
        await enter(at);
      } finally {
        real.configureDeskThreadCalls(before);
        calls.answer = answer;
      }
      expect(box(startBox(START))?.pending).toBeNull();
      await type(at, "고친 지시");
      await enter(at);
      expect(sends().map((one) => one.text)).toEqual(["이전 지시", "고친 지시"]);
      expect(sends()[1]?.intent).not.toBe(sends()[0]?.intent);
      expect(input(SIDE).textContent).toBe("");
    });

    it("asks about a lost start without repeating it and sends the edit from the press only after a definite miss", async () => {
      await lostStart();
      await type(at, "두 번째 지시");
      const lookup = hold();
      await enter(at);
      expect(sends()[1]).toEqual(receipt());
      await type(at, "더 쓴 말");
      await enter(at);
      expect(sends()).toHaveLength(2);
      await lookup({ ok: false, code: "message_size" });
      expect(sends()[2]?.text).toBe("두 번째 지시");
      expect(sends()[2]?.intent).not.toBe(sends()[0]?.intent);
      expect(input(SIDE).textContent).toBe("더 쓴 말");
    });

    it("drops an erased start on leaving even when its first answer was lost", async () => {
      await lostStart();
      await type(at, "");
      await press(at + " [data-desk-thread-back]");
      expect(box(startBox(START))).toBeUndefined();
      expect(find("[data-desk-line='7']")).not.toBeNull();
      await start();
      await type(at, "다른 지시");
      await enter(at);
      expect(sends()[1]?.text).toBe("다른 지시");
      expect(sends()[1]?.intent).not.toBe(sends()[0]?.intent);
    });

    it("holds the first key through unknown receipt failures, releasing only the original edit on a later receipt", async () => {
      await lostStart();
      await type(at, "고친 지시");
      for (const code of ["socket_closed", "desk_threads_unreadable", "desk_thread_unavailable", "not_connected", "invalid_request"]) {
        const finish = hold();
        await enter(at);
        await finish({ ok: false, code });
        expect(sends().at(-1)).toEqual(receipt());
        expect(input(at).textContent).toBe("고친 지시");
        expect(find(at + " [data-desk-composer-notice]")?.textContent).toBe("보냈는지 확인하지 못했어요");
      }
      const found = hold();
      await enter(at);
      await type(at, "확인 중에 쓴 말");
      await found();
      expect(input(SIDE).textContent).toBe("확인 중에 쓴 말");
      expect(sends().slice(1)).toEqual(Array(6).fill(receipt()));
    });

    // PR 4011 review round 5, n4.
    it("keeps the agent picked for the next message when the emptied start is left", async () => {
      rows = [row(7, "첫 장면 정하기")];
      await open();
      await start();
      await type(at, "제목 세 개만");
      await act(async () => useUiStore.getState().setDeskBox(startBox(START), { next: "codex" }));
      await type(at, "");
      await act(async () => useUiStore.getState().setDeskRoom((room) => openThread(room, 7, BOT)));
      await settle();
      expect(box(startBox(START))).toMatchObject({ draft: { text: "", mentions: [] }, pending: null, next: "codex" });
      expect(find("[data-desk-line-draft]"), "a pick alone draws no line").toBeNull();
    });

    it("does nothing with a late miss after the operator clears the start during its lookup", async () => {
      await lostStart();
      await type(at, "두 번째 지시");
      const lookup = hold();
      await enter(at);
      await press("[data-desk-line-draft='2'] [data-desk-line-action='clear']");
      await start();
      await type(at, "두 번째 지시");
      await lookup({ ok: false, code: "message_size" });
      expect(sends()).toHaveLength(2);
      expect(input(at).textContent).toBe("두 번째 지시");
    });

    it("sends once under one key however often it is tried, and becomes the thread where it stands", async () => {
      await open();
      await start();
      await type("[data-hide-bot-start]", "제목 세 개만 뽑아 줘");
      const answer = calls.answer;
      calls.answer = (call) => ("send" in (call as DeskThreadCall) ? { ok: false, code: "socket_closed" } : answer(call));
      await enter("[data-hide-bot-start]");
      expect(input("[data-hide-bot-start]").textContent, "a refused send keeps the words").toBe("제목 세 개만 뽑아 줘");
      calls.answer = answer;
      rows = [row(7, "영상 제목 정하기", { origin: { ...START, opened_by: "operator", asked_in: "conversation" } })];
      await enter("[data-hide-bot-start]", FIELD);
      const [lost, again] = sends();
      expect(lost).toEqual({ bot: BOT, start: START, text: "제목 세 개만 뽑아 줘", mentions: [], intent: expect.any(String) });
      expect(again).toEqual(lost);
      await draw();
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 7, start: null });
      expect([box(startBox(START)), find("[data-desk-line-draft]")]).toEqual([undefined, null]);
      expect(lines()).toEqual(["7"]);
    });

    // Review round 2, S1: the core answers a key it took with the thread it made then; words edited since are kept for it.
    it("keeps words edited after a lost answer in the thread the first send made", async () => {
      rows = [row(7, "영상 제목 정하기", { origin: { ...START, opened_by: "operator", asked_in: "conversation" } })];
      await open();
      await start();
      await type("[data-hide-bot-start]", "제목 세 개만 뽑아 줘");
      const answer = calls.answer;
      calls.answer = (call) => ("send" in (call as DeskThreadCall) ? { ok: false, code: "socket_closed" } : answer(call));
      await enter("[data-hide-bot-start]");
      calls.answer = answer;
      await type("[data-hide-bot-start]", "답을 잃은 뒤 새로 고친 말");
      await enter("[data-hide-bot-start]");
      expect(sends()[1]).toEqual(receipt());
      expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 7, start: null });
      expect(box(threadBox(7))?.draft.text).toBe("답을 잃은 뒤 새로 고친 말");
      expect(box(startBox(START))).toBeUndefined();
    });

    // Review round 2, S1 again: the first unanswered send is kept as sent, so a second lost answer still counts as edited.
    it("asks again without sending either edit when the receipt itself is lost", async () => {
      rows = [row(7, "영상 제목 정하기", { origin: { ...START, opened_by: "operator", asked_in: "conversation" } })];
      await open();
      await start();
      const answer = calls.answer;
      const lost = (call: unknown) => ("send" in (call as DeskThreadCall) ? { ok: false, code: "socket_closed" } : answer(call));
      calls.answer = lost;
      await type("[data-hide-bot-start]", "처음 말");
      await enter("[data-hide-bot-start]");
      await type("[data-hide-bot-start]", "고친 말");
      await enter("[data-hide-bot-start]");
      calls.answer = answer;
      await enter("[data-hide-bot-start]");
      expect(sends()).toEqual([sends()[0], receipt(), receipt()]);
      expect(box(threadBox(7))?.draft.text).toBe("고친 말");
    });

    it("sends edited words under a new key after a definite refusal and keeps the next edit", async () => {
      rows = [row(7, "영상 제목 정하기")];
      await open();
      await start();
      const at = "[data-hide-bot-start]";
      await type(at, "처음 말");
      const refuse = hold();
      await enter(at);
      await refuse({ ok: false, code: "desk_posts_full" });
      await type(at, "고친 말");
      const finish = hold();
      await enter(at);
      expect(sends()[1]?.text).toBe("고친 말");
      expect(sends()[1]?.intent).not.toBe(sends()[0]?.intent);
      await type(at, "답을 기다리며 더 쓴 말");
      await finish();
      expect(box(threadBox(7))?.draft.text).toBe("답을 기다리며 더 쓴 말");
    });

    it("moves to the reply before the history read returns and leaves new typing there", async () => {
      rows = [row(7, "영상 제목 정하기")];
      await open();
      await start();
      const at = "[data-hide-bot-start]";
      await type(at, "처음 말");
      const lost = hold();
      await enter(at);
      await lost({ ok: false, code: "socket_closed" });
      const answer = calls.answer;
      let give!: () => void;
      calls.answer = (call) => {
        const one = call as DeskThreadCall;
        if ("read" in one && "thread" in one.read && one.read.thread === 7) return new Promise((resolve) => { give = () => resolve(answer(call)); });
        return answer(call);
      };
      await type(at, "고친 말");
      await enter(at);
      expect(sends()[1]).toEqual(receipt());
      expect(input(SIDE).textContent).toBe("고친 말");
      await type(SIDE, "기록을 읽는 동안 더 쓴 말");
      await act(async () => give());
      await settle();
      expect(box(threadBox(7))?.draft.text).toBe("기록을 읽는 동안 더 쓴 말");
    });

    it("takes only the original paths on a retry with a different file of the same name", async () => {
      rows = [row(7, "파일")];
      await open();
      await start();
      const at = "[data-hide-bot-start]";
      const first = { name: "report.txt", path: "/kept/original/report.txt", bytes: 1 };
      const other = { ...first, path: "/kept/other/report.txt" };
      const replacement = { ...first, path: "/kept/revised/report.txt" };
      const kept = (files: typeof first[]) => act(async () => useUiStore.getState().setDeskBox(startBox(START), { kept: files }));
      await type(at, "보고서를 읽어 줘");
      await kept([first, other]);
      const lost = hold();
      await enter(at);
      await lost({ ok: false, code: "socket_closed" });
      await kept([replacement, other]);
      await enter(at);
      expect(sends()[1]).toEqual(receipt());
      expect(box(threadBox(7))?.kept).toEqual([replacement]);
      expect(box(threadBox(7))?.draft.text).toBe("");
    });

    it("keeps a file-only start's replacement across two lost answers and a cached acceptance", async () => {
      configureAttachments({ dispatch: () => true, sendBinary: () => undefined });
      rows = [row(7, "파일")];
      await open();
      await start();
      const at = "[data-hide-bot-start]";
      const drop = async (byte: number) => {
        const bytes = new Uint8Array([byte]);
        const file = new File([bytes], "report.txt");
        file.stream = () => new NodeBlob([bytes]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
        const event = new Event("drop", { bubbles: true, cancelable: true });
        Object.defineProperty(event, "dataTransfer", { value: { types: ["Files"], files: [file] } });
        await act(async () => { input(at).dispatchEvent(event); });
        await vi.waitFor(() => expect(find(at + ' [data-desk-attachment="ready"]')).not.toBeNull());
      };
      await drop(1);
      for (let attempt = 0; attempt < 2; attempt++) {
        const lost = hold();
        await enter(at);
        await lost({ ok: false, code: "socket_closed" });
        if (attempt === 0) {
          await press(at + ' [data-desk-attachment-remove="report.txt"]');
          await drop(2);
        }
      }
      await enter(at);
      expect(sends()).toEqual([sends()[0], receipt(), receipt()]);
      expect(find(SIDE + ' [data-desk-attachment-remove="report.txt"]')).not.toBeNull();
    });

    it("ignores an old window's answer after clearing the start and opening it again", async () => {
      rows = [row(7, "첫 장면")];
      await open();
      await start();
      const at = "[data-hide-bot-start]";
      await type(at, "다시");
      const finish = hold();
      await enter(at);
      await press("[data-desk-line-draft='2'] [data-desk-line-action='clear']");
      await start();
      await type(at, "다시");
      await finish();
      expect(box(startBox(START))?.draft.text).toBe("다시");
      await enter(at);
      expect(sends()[1]?.intent).not.toBe(sends()[0]?.intent);
    });

    it("leaves a reply already written on the thread another window revealed", async () => {
      rows = [row(7, "첫 장면")];
      await open();
      await start();
      await type("[data-hide-bot-start]", "처음");
      const finish = hold();
      await enter("[data-hide-bot-start]");
      await act(async () => useUiStore.getState().setDeskBox(threadBox(7), { draft: { text: "답글", mentions: [] } }));
      await finish();
      expect(input(SIDE).textContent).toBe("답글");
    });

    it("comes back as the message's unsent thread on 취소 while it waits for a seat, and one the bot opened does not", async () => {
      rows = [row(7, "내가 연 것", { state: "waiting", mark: "waiting", wait: 1, replies: 0, origin: { ...START, opened_by: "operator", asked_in: "conversation" } }), row(8, "봇이 연 것", { state: "waiting", mark: "waiting", wait: 2, replies: 0 })];
      await open();
      const answer = calls.answer;
      calls.answer = (call) => ("cancel" in (call as DeskThreadCall) ? { ok: true, value: { text: "제목 뽑아 줘", mentions: [], kept: [] } } : answer(call));
      await press("[data-desk-line='8'] [data-desk-line-action='cancel']");
      expect(box(startBox(START))).toBeUndefined();
      await press("[data-desk-line='7'] [data-desk-line-action='cancel']");
      rows = [];
      await draw();
      expect(box(startBox(START))?.draft.text).toBe("제목 뽑아 줘");
      expect(find("[data-desk-line-draft='2']")).not.toBeNull();
    });
  });

  // Contract B23 (drawing 08): a thread's head leads to the message it started from, the thread and the cursor staying.
  it("lights the message a thread started from on 대화에서 보기, the thread staying open", async () => {
    rows = [row(7, "첫 장면 정하기")];
    await open();
    await press("[data-desk-line='7'] [data-desk-line-open]");
    await press(`${SIDE} [data-desk-thread-start='show']`);
    expect(find(`${CENTRE} [data-scroll-anchor='2']`)?.dataset.deskQuoted).toBe("true");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 7, box: "side" });
  });

  it("draws a long conversation's messages near the view alone, and one gone to outside it, lit where it stands", async () => {
    layOutConversation({ viewport: 400 });
    talk = Array.from({ length: 80 }, (_, at) => (at % 2 ? bot(at + 1, `답 ${at + 1}`) : me(at + 1, `물음 ${at + 1}`)));
    await open();
    const drawn = () => [...document.body.querySelectorAll<HTMLElement>(`${CENTRE} li[data-index]`)].map((one) => Number(one.dataset.scrollAnchor));
    expect(drawn()).toContain(80);
    expect(drawn()).not.toContain(10);
    expect(drawn().length).toBeLessThan(30);

    await act(async () => useUiStore.getState().setDeskRoom((now) => ({ ...now, seek: { thread: TALK, item: 10, exact: true, at: 1 } }) as typeof now));
    await settle();
    expect(find(`${CENTRE} li[data-scroll-anchor="10"]`)?.dataset.deskQuoted).toBe("true");
  });

  it("draws the messages measured together once, however many they are", async () => {
    let tall = 40;
    layOutConversation({ viewport: 400, row: () => tall });
    const { laidOut } = watchResizes();
    talk = Array.from({ length: 80 }, (_, at) => (at % 2 ? bot(at + 1, `답 ${at + 1}`) : me(at + 1, `물음 ${at + 1}`)));
    await open();
    await laidOut();
    const field = find(`${CENTRE} [data-desk-chat-field]`)!;
    const drawn = document.body.querySelectorAll(`${CENTRE} li[data-index]`).length;
    const heights = new Set<string>();
    const watch = new MutationObserver(() => heights.add(field.style.height));
    watch.observe(field, { attributes: true, attributeFilter: ["style"] });
    const before = Number.parseFloat(field.style.height);
    tall = 41;
    await laidOut();
    watch.disconnect();
    // One height, all the drawn messages' growth in it, never one after another.
    expect(drawn).toBeGreaterThan(5);
    expect(Number.parseFloat([...heights][0]!)).toBe(before + drawn);
  });

  it("leaves the messages being read where they are as a line comes in under the first one, far above them", async () => {
    layOutConversation({ viewport: 400 });
    let under = 60;
    const offsetTop = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetTop")!.get!;
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) { return this.hasAttribute("data-desk-chat-field") ? under : offsetTop.call(this); });
    talk = Array.from({ length: 80 }, (_, at) => me(at + 1, `물음 ${at + 1}`));
    await open();
    const scroller = find("[data-desk-chat-scroll]")!;
    await readUp(scroller, 1500);

    under = 110;
    rows = [row(7, "첫 장면 정하기", { origin: { conversation: TALK, item: 1, opened_by: "bot", asked_in: "conversation" } })];
    await draw();
    expect(scroller.scrollTop).toBe(1550);
  });

  it("opens the thread a message quotes on a press on its quote", async () => {
    rows = [row(7, "첫 장면 정하기")];
    talk = [...talk, me(3, "> [마케팅 · 10:01](#thread-7-item-2)\n> 처음 10초를 생각해 봤어요\n\n이걸로 가자")];
    await open();
    await press(`${CENTRE} [data-desk-quote='2']`);
    expect(useUiStore.getState().deskRoom.thread).toBe(7);
  });

  // Contract B14: a failure a retry can fix is retried on its line, its last message picked by the core.
  it("sends a stopped thread's last message again from its line", async () => {
    rows = [row(7, "배경 음악 후보", { state: "stopped" })];
    side = { items: [bot(2, "찾는 중"), me(3, "잔잔한 걸로"), bot(4, "")] };
    await open();
    await press("[data-desk-line='7'] [data-desk-line-action='retry']");
    expect(calls.made.at(-1), "the core picks the message and keeps who wrote it").toEqual({ retry: { thread: 7 } });
    expect(sends()).toEqual([]);
    expect(useUiStore.getState().deskRoom.thread, "the line's button opens nothing").toBeNull();
  });

  // mission-164: an agent a definition file adds has no row in Settings › Agents and no adapter the page knows, so the
  // command that signs it in is the one the core says of it, as it is for every agent.
  it("offers the sign-in command the core says of an agent a definition file adds", async () => {
    rows = [row(7, "구독자 변화", { agent: "echo", state: "stopped", blocked: "signed_out" })];
    await open();
    await act(async () => { useShellStore.setState({ desk: { ...DESK, agents: [...DESK.agents, { ...agent("echo", "Echo Agent", false), login_command: "echo-agent sign-in" }] } }); });
    await press("[data-desk-line='7'] [data-desk-line-open]");
    expect(find(`${SIDE} [data-desk-talk-sign-in-command='echo'] code`)?.textContent).toBe("echo-agent sign-in");
    expect(find(`${SIDE} [data-desk-thread-agent-settings]`), "no dead end in Settings").toBeNull();
  });

  // Drawing 12, Q-5 widened (operator 2026-12-15): a blocked box is never a dead end, in the conversation and in a thread.
  // It says why, offers the fix (signed out: the agent's sign-in, its command to copy where no project can start it), goes
  // on with another agent that can start now, and still takes words, which wait and go once by either way.
  describe("a box whose agent is signed out", () => {
    const blockedThread = async () => {
      rows = [row(7, "구독자 변화", { agent: "codex", state: "stopped", blocked: "signed_out" })];
      await open();
      await press("[data-desk-line='7'] [data-desk-line-open]");
    };
    /** The agents 이어 가기 offers, opened from the keyboard. */
    const goOn = async (at: string) => {
      await act(async () => find(`${at} [data-desk-talk-continue]`)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
      await settle();
    };

    it("offers the sign-in in a thread's box, and a send that waits", async () => {
      await blockedThread();
      expect(find(`${SIDE} [data-desk-composer-notice]`)?.textContent).toBe("Codex 로그인이 풀렸어요 · 써 둔 말은 풀리면 가요");
      expect(input(SIDE).getAttribute("aria-placeholder"), "the box says the same before a press").toBe("써 두면 풀린 뒤에 가요");
      expect(find(`${SIDE} [data-desk-talk-sign-in-command='codex'] code`)?.textContent, "no project to start it in: its command to copy").toBe("codex login");
      expect(find(`${SIDE} [data-desk-composer-send]`)?.dataset.deskComposerSend).toBe("waits");
      expect(find(`${SIDE} [data-desk-composer-send]`)?.getAttribute("aria-label")).toBe("보내 두기 · 풀리면 가요");
      expect(document.activeElement, "the other box unfolds").toBe(input(CENTRE));

      // Words written there wait: a plain reply goes, and the core holds it until the way is open.
      // It keeps its own form, never folded, so it is written in where it stands.
      await act(async () => input(SIDE).focus());
      await type(SIDE, "나머지 두 곳도 봐 줘");
      await enter(SIDE);
      expect(sends()).toEqual([{ thread: 7, text: "나머지 두 곳도 봐 줘", intent: expect.any(String), mentions: [] }]);
    });

    it("goes on in a thread's box with another agent from the next message", async () => {
      await blockedThread();
      await goOn(SIDE);
      expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-talk-continue-with]")].map((one) => one.dataset.deskTalkContinueWith), "the agents that can start now").toEqual(["claude"]);
      // With nothing written and nothing waiting there is nothing to send: the box keeps the pick, says so, and its next
      // message goes with that agent (verify round 2, S2).
      await press("[data-desk-talk-continue-with='claude']");
      expect(sends()).toEqual([]);
      expect(find(`${SIDE} [data-desk-composer-notice]`)).toBeNull();
      const hint = find(`${SIDE} [data-desk-composer-hint]`);
      expect(hint?.textContent).toBe("다음 말부터 Claude Code로 이어 가요");
      expect(hint?.classList.contains("text-muted-foreground")).toBe(true);
      expect(find(`${SIDE} [data-desk-composer-send]`)?.dataset.deskComposerSend).not.toBe("waits");
      expect(document.activeElement, "the box goes on as any other, with the cursor in it").toBe(input(SIDE));
      await type(SIDE, "여기부터 봐 줘");
      const finish = hold();
      await enter(SIDE);
      await type(SIDE, "여기부터 봐 줘 ");
      await finish();
      expect(sends().at(-1)).toEqual({ thread: 7, text: "여기부터 봐 줘", mentions: [], continue_with: "claude", intent: expect.any(String) });
      expect(box(threadBox(7))?.draft.text).toBe("여기부터 봐 줘 ");
      expect(box(threadBox(7))?.next).toBeNull();
    });

    it("sends what already waits at once with another agent, leaving the quote for the operator's next words", async () => {
      await blockedThread();
      const quote = { item: 2, at_ms: 1, who: null, line: "이어가기" };
      await act(async () => useUiStore.getState().setDeskBox(threadBox(7), { quote }));
      side = { queued: [{ id: 9, text: "기다리던 말", mentions: [], attachments: [], at_unix_ms: 1 }] as never };
      rows = rows.map((one) => ({ ...one, rev: one.rev + 1 }));
      await draw();
      await goOn(SIDE);
      await press("[data-desk-talk-continue-with='claude']");
      expect(sends().at(-1)).toEqual({ thread: 7, text: "", mentions: [], continue_with: "claude", intent: expect.any(String) });
      expect(box(threadBox(7))?.quote).toBe(quote);
    });

    it("goes on in the conversation's own box with another agent", async () => {
      talkRow = { blocked: "signed_out" };
      await open();
      await goOn(CENTRE);
      await press("[data-desk-talk-continue-with='codex']");
      await type(CENTRE, "이어서 하자");
      await enter(CENTRE);
      expect(sends().at(-1)).toEqual({ bot: BOT, source: "conversation", text: "이어서 하자", mentions: [], continue_with: "codex", intent: expect.any(String) });
    });
  });

  // The core picks the message, never one a reply answered before the turn that failed (`Runtime::desk_thread_retry`).
  it("leaves which message goes again on the conversation's 다시 시도 to the core", async () => {
    talk.push(me(3, "표로 정리"), { kind: "reply", id: 4, agent: "claude", text: "표예요", at_ms: 0, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }, { kind: "notice", id: 5, notice: "turn_failed", agent: "claude", detail: null });
    await open();
    await press(CENTRE + " [data-desk-notice-action='retry']");
    expect(calls.made).toContainEqual({ retry: { thread: TALK } });
    expect(sends()).toEqual([]);
  });

  const question = (thread: number, item: number, words: string, extra: Partial<DeskCheck> = {}, choices: string[] = []): DeskCheck => ({ id: `desk:${thread}:${item}`, thread, title: `스레드 ${thread}`, since_unix_ms: item, folds: true, what: { kind: "question", question: words, choices, item, writes: true }, ...extra });
  const waits = async (...checks: DeskCheck[]) => {
    const { bots, ...rest } = section();
    await act(async () => useShellStore.setState({ deskThreads: { ...rest, bots: [{ ...bots![0]!, checks }] } }));
    await settle();
  };
  const opened = () => find("[data-desk-check]")?.dataset.deskCheck;
  const waiting = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-check-row]")].map((line) => line.dataset.deskCheckRow);

  // Review round 1, O5: a mission this window holds no record of, or has nothing to answer in, still stands with its press.
  it("keeps a mission's question and its way there when its own card has nothing to draw", async () => {
    rows = [row(7, "모바일")];
    await open();
    await waits({ id: "desk:7:24:mission-9", thread: 7, title: "모바일", since_unix_ms: 24, folds: true, what: { kind: "mission", mission: "mission-9", title: "예고편", line: "몇 초로 할까요?" } });
    expect(find("[data-desk-check-card]")).toBeNull();
    expect(find("[data-desk-check]")?.textContent).toContain("몇 초로 할까요?");
    expect(find("[data-desk-check-act='mission']")).not.toBeNull();
  });

  // Past its agent's limit a retry stops there again, so another agent comes first while one can start.
  it("says when a thread's agent has usage again and goes on with another agent before a retry", async () => {
    rows = [row(9, "검사")];
    await open();
    const stopped = (opens: number, extra: { fixed?: boolean } = {}): DeskCheck => ({ id: "desk:9:26", thread: 9, title: "검사", since_unix_ms: 26, folds: true, what: { kind: "stopped", limit: { agent: "codex", opens_at_unix_ms: opens, ...extra } } });
    const acts = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-check] [data-desk-talk-continue], [data-desk-check] [data-desk-check-act]")].map((one) => one.textContent);
    const agents = [agent("claude", "Claude Code"), agent("codex", "Codex")];
    await act(async () => useShellStore.setState({ desk: { ...DESK, agents } }));
    await waits(stopped(Date.now() + 3 * 86_400_000));
    expect(find("[data-desk-check-question]")?.textContent).toMatch(/^Codex 사용 한도를 다 썼어요 · .+에 풀려요$/);
    expect(acts()).toEqual(["다른 에이전트로 이어 가기", "다시 시도"]);
    const trigger = find("[data-desk-check] [data-desk-talk-continue]")!;
    await act(async () => { trigger.focus(); trigger.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
    await settle();
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-talk-continue-with]")].map((one) => one.dataset.deskTalkContinueWith), "never the one that stopped").toEqual(["claude"]);
    await press("[data-desk-talk-continue-with='claude']");
    expect(sends()).toEqual([{ thread: 9, text: "", mentions: [], intent: "limit:26:claude", continue_with: "claude" }]);

    // An automation runs on its bot's own agent; with nobody else to go on, and once the time passed, the retry is what is left.
    await waits(stopped(Date.now() + 3 * 86_400_000, { fixed: true }));
    expect(acts()).toEqual(["다시 시도"]);
    await waits(stopped(Date.now() - 3_600_000));
    expect(acts()).toEqual(["다시 시도"]);
    expect(find("[data-desk-check-question]")?.textContent).toBe("Codex 사용 한도가 풀릴 때가 지났어요. 다시 시도할까요?");
  });

  it("opens a thread at the question whose name was pressed, and one that stopped or whose guest asks where it was read", async () => {
    rows = [row(7, "모바일"), row(8, "릴리스"), row(9, "검사")];
    side = { items: [bot(24, "이슈로 남길까요?"), me(25, "잠깐만"), bot(26, "기다릴게요")] };
    await open();
    // Each thread holds messages 24 to 26, so a number that names none of its messages would light one of them.
    const read = (id: string, thread: number, extra: Partial<DeskCheck> = {}): DeskCheck => ({ id, thread, title: "릴리스", since_unix_ms: 25, folds: true, what: { kind: "question", question: "언제 낼까요?", choices: [], writes: true }, ...extra });
    await waits(question(7, 24, "이슈로 남길까요?"), read("desk:8:24", 8), read("desk:80:24", 80, { in_thread: 8 }), { id: "desk:9:26", thread: 9, title: "검사", since_unix_ms: 26, folds: true, what: { kind: "stopped" } });
    const opens = async (id: string, thread: number) => {
      if (opened() !== id) await press(`[data-desk-check-row='${id}']`);
      await press(`[data-desk-check-open='${thread}']`);
      const panel = `[data-hide-bot-thread='${thread}']`;
      expect(find(`${panel} [data-scroll-anchor='26']`), id).not.toBeNull();
      return find(`${panel} [data-desk-quoted='true']`)?.dataset.scrollAnchor ?? null;
    };
    expect(await opens("desk:7:24", 7)).toBe("24");
    expect(await opens("desk:9:26", 9), "a stop's number is when").toBeNull();
    expect(await opens("desk:80:24", 8), "a guest's own number is its seat's").toBeNull();
    expect(await opens("desk:8:24", 8), "a reply read as a question").toBe("24");
  });

  it("keeps the keyboard in the part when the button it was on is gone", async () => {
    rows = [row(7, "모바일"), row(8, "릴리스")];
    await open();
    await waits(question(7, 24, "이슈로 남길까요?"), question(8, 25, "언제 낼까요?"));
    const line = find("[data-desk-check-row='desk:8:25']")!;
    await act(async () => line.focus());
    await press("[data-desk-check-row='desk:8:25']");
    expect((document.activeElement as HTMLElement).dataset.deskCheckOpen, "the opened question, on what answers nothing").toBe("8");
    await waits(question(7, 24, "이슈로 남길까요?"));
    expect((document.activeElement as HTMLElement).dataset.deskCheckOpen, "answered, the next one").toBe("7");
  });

  // Decisions 6 to 8, 18 and 22 (mission-181): everything that waits on the operator stands over the main box.
  it("opens the oldest of what waits over the main box, the rest a line each, and answers each where it was asked", async () => {
    rows = [row(7, "모바일"), row(8, "릴리스")];
    await open();
    await waits(question(7, 24, "이슈로 남길까요?", {}, ["남기기", "그만두기"]), question(8, 25, "언제 낼까요?"), { id: "desk:9:26", thread: 9, title: "검사", since_unix_ms: 26, folds: true, what: { kind: "stopped" } });
    expect(find("[data-desk-checks]")?.dataset.deskChecks).toBe("3");
    expect([opened(), ...waiting()]).toEqual(["desk:7:24", "desk:8:25", "desk:9:26"]);
    expect(find("[data-desk-talk-foot]"), "no copy at the conversation's foot").toBeNull();

    await press("[data-desk-check-act='choice-0']");
    expect(sends()).toEqual([{ thread: 7, text: "남기기", mentions: [], from_conversation: true, ask: 24, way: "choice" }]);
    await press("[data-desk-check-row='desk:9:26']");
    expect([opened(), ...waiting()]).toEqual(["desk:9:26", "desk:7:24", "desk:8:25"]);
    await press("[data-desk-check-act='retry']");
    expect(calls.made.at(-1)).toEqual({ retry: { thread: 9, since: 26 } });

    await press("[data-desk-check-row='desk:8:25']");
    await press("[data-desk-check-open='8']");
    expect(useUiStore.getState().deskRoom).toMatchObject({ tab: "threads", thread: 8 });

    await press("[data-desk-checks-head]");
    expect(events.filter((event) => event.kind === "desk_lane").at(-1)?.payload).toEqual({ checks_fold: { bot: BOT, folded: true } });
    await act(async () => useShellStore.setState({ desk: { ...DESK, lane: { ...DESK.lane, bot_sides: { [BOT]: { checks_folded: true } } } } }));
    expect(find("[data-desk-checks-list]")).toBeNull();
    expect(find("[data-desk-checks-head]")?.textContent).toContain("확인할 것 3");
  });

  // The next question's first button comes under the finger that answered the one before: a double tap answered it unread.
  describe("a question that takes an answered one's place", () => {
    const first = question(7, 24, "지울까요?", {}, ["지우기", "남기기"]);
    const next = question(8, 25, "언제 낼까요?", {}, ["화요일", "금요일"]);
    const last = question(9, 26, "어디에 둘까요?", {}, ["문서함", "메모"]);
    const answered = () => sends().map((sent) => sent.thread);
    const choose = () => press("[data-desk-check-act='choice-0']");
    const pass = (ms: number) => act(async () => { vi.advanceTimersByTime(ms); });
    // The hold's clock moves by hand alone, so a slow runner cannot end it early.
    const answerFirst = async (...rest: DeskCheck[]) => {
      await open();
      await waits(first, ...rest);
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      onTestFinished(() => { vi.useRealTimers(); });
      await choose();
      expect(answered(), "the first to open is not held").toEqual([7]);
      await waits(...rest);
    };

    it("takes no press for the length of a double tap", async () => {
      await answerFirst(next, last);
      expect(opened()).toBe("desk:8:25");
      await choose();
      await pass(DOUBLE_TAP_MS - 1);
      await choose();
      expect(answered()).toEqual([7]);
      await pass(1);
      await choose();
      expect(answered()).toEqual([7, 8]);
    });

    it("is not new when folded and opened again, nor when pressed open", async () => {
      await answerFirst(next, last);
      await pass(DOUBLE_TAP_MS);
      const fold = (folded: boolean) => act(async () => useShellStore.setState({ desk: { ...useShellStore.getState().desk!, lane: { ...DESK.lane, bot_sides: { [BOT]: { checks_folded: folded } } } } }));
      await fold(true);
      await fold(false);
      await choose();
      expect(answered()).toEqual([7, 8]);
      await press("[data-desk-check-row='desk:9:26']");
      await choose();
      expect(answered()).toEqual([7, 8, 9]);
    });

    it("holds a mission's own card and its choices too", async () => {
      const mission: Mission = { ...blankMission(), id: "mission-9", title: "예고편", status: "running", conductor: { thread: { thread: 8 }, pane_id: "hide:thread:8", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, decision: "몇 초로 할까요?", question: { key: 3, why: null, options: ["15초", "30초"], recommend: 1, node: null, asked_at_unix_ms: 25 }, asks: [{ kind: "decision", since_unix_ms: 25 }] };
      const asks: DeskCheck = { id: "desk:8:25:mission-9", thread: 8, title: "릴리스", since_unix_ms: 25, folds: true, what: { kind: "mission", mission: "mission-9", title: "예고편", line: "몇 초로 할까요?" } };
      const picked = () => events.filter((event) => event.kind === "mission_answer").map((event) => event.payload);
      await open();
      await act(async () => useShellStore.setState({ rest: { missions: { items: [mission] } } as unknown as SnapshotRest }));
      await waits(first, asks);
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      onTestFinished(() => { vi.useRealTimers(); });
      await choose();
      await waits(asks);
      const option = "[data-desk-check-card='mission-9'] [data-thread-mission-option='1']";
      await press(option);
      expect(picked()).toEqual([]);
      await pass(DOUBLE_TAP_MS);
      await press(option);
      expect(picked()).toEqual([{ mission: "mission-9", key: 3, option: 1 }]);
    });
  });

  it("puts a question being answered away and back by itself, the main box keeping its words", async () => {
    await open();
    await waits(question(7, 24, "이슈로 남길까요?"), question(8, 25, "언제 낼까요?"));
    await type(CENTRE, "쓰던 말");
    await press("[data-desk-check-act='write']");
    expect(find(`${CENTRE} [data-desk-composer-frame] [data-answer-band='7']`)?.textContent).toContain("이슈로 남길까요?");
    expect(input(CENTRE).textContent).toBe("쓰던 말");
    await press("[data-desk-check-dismiss]");
    expect(find("[data-answer-band]"), "a question put away is answered no more").toBeNull();
    expect(events.filter((event) => event.kind === "desk_ask_fold").map((event) => event.payload)).toEqual([{ ids: ["desk:7:24"], status: "dismissed" }]);
    await waits(question(8, 25, "언제 낼까요?"));
    expect(find("[data-desk-check-away]")?.textContent).toContain("이슈로 남길까요?");
    expect(opened()).toBe("desk:8:25");
    await press("[data-desk-check-undo]");
    expect(events.filter((event) => event.kind === "desk_ask_fold").at(-1)?.payload).toEqual({ ids: ["desk:7:24"], status: "open" });
  });

  // Operator, 2026-12-24 (mockup `bot-checks-tidy`): a line is put away without opening it, and several in one press.
  it("puts any line away where it stands, all of them in one press, and brings back what was put away in one press", async () => {
    await open();
    const [first, second, third] = [question(7, 24, "이슈로 남길까요?"), question(8, 25, "언제 낼까요?"), question(9, 26, "누가 쓸까요?")];
    const approval: DeskCheck = { id: "desk:6:20", thread: 6, title: "정리", since_unix_ms: 20, folds: false, what: { kind: "approval", card: "command" } };
    const folds = () => events.filter((event) => event.kind === "desk_ask_fold").map((event) => event.payload);
    const dismissers = () => [...document.body.querySelectorAll<HTMLElement>("[data-desk-check-dismiss]")];
    await waits(approval, first!, second!, third!);
    expect(dismissers(), "the approval, which stands until answered, has none").toHaveLength(3);
    await act(async () => dismissers()[1]!.click());
    expect(folds()).toEqual([{ ids: ["desk:8:25"], status: "dismissed" }]);
    await waits(approval, first!, third!);
    expect([opened(), ...waiting()], "what was open stays open").toEqual(["desk:6:20", "desk:7:24", "desk:9:26"]);
    expect(find("[data-desk-check-away]")?.textContent).toContain("언제 낼까요?");

    await press("[data-desk-checks-dismiss-all]");
    expect(folds().at(-1), "one event").toEqual({ ids: ["desk:7:24", "desk:9:26"], status: "dismissed" });
    await waits(approval);
    expect([opened(), ...waiting()]).toEqual(["desk:6:20"]);
    expect(find("[data-desk-checks-dismiss-all]"), "one that can go has its × alone").toBeNull();
    expect(find("[data-desk-check-away]")?.textContent).toContain("3개 치웠어요");
    await press("[data-desk-check-undo]");
    expect(folds().at(-1)).toEqual({ ids: ["desk:7:24", "desk:8:25", "desk:9:26"], status: "open" });
    await waits(approval, first!, second!, third!);
    expect(find("[data-desk-check-away]")).toBeNull();
    expect(find("[data-desk-checks]")?.dataset.deskChecks).toBe("4");
  });

  it("answers a question in the operator's own words from the main box", async () => {
    await open();
    await waits(question(7, 24, "이슈로 남길까요?"), question(8, 25, "언제 낼까요?"));
    await press("[data-desk-check-act='write']");
    await type(CENTRE, "응, 남겨 줘");
    // ⌘↵ opens a new thread for a message, never for an answer.
    await enter(CENTRE, FIELD);
    expect(sends()).toEqual([{ thread: 7, text: "> [질문에 답함](#item-24)\n> 이슈로 남길까요?\n\n응, 남겨 줘", mentions: [], from_conversation: true, intent: expect.any(String), ask: 24, way: "direct" }]);
    await waits(question(8, 25, "언제 낼까요?"));
    expect(find("[data-answered-here='7']")?.textContent).toContain("#7 질문에 답함");
    expect(box(botBox(BOT))?.quote ?? null).toBeNull();
    // The answer is thread 7's message: here it stands only until the conversation goes on.
    talk.push(me(3, "다음 일"));
    talkRow = { rev: 2 };
    await draw();
    expect(find("[data-answered-here]")).toBeNull();
  });

  it("stands its own questions there too, each a line where it was asked, and names the one its box answers", async () => {
    const ask = (id: number, words: string): DeskItem => ({ kind: "ask", id, question: words, choices: [], session: null, at_ms: id, answer: null });
    // A card's request stands alone on its first line, which is all a line of one row says; opened, it keeps its lines.
    const who = "누가 쓸까요?\n\n제가 쓰면 오늘 끝나요.";
    talk.push(ask(3, "어느 요일이 좋아요?"), ask(4, who));
    await open();
    await waits(question(TALK, 3, "어느 요일이 좋아요?"), question(TALK, 4, who));
    expect(find(`[data-desk-check-row='desk:${TALK}:4']`)?.getAttribute("aria-label")).toBe("누가 쓸까요?");
    expect(find("[data-desk-check-words]")?.textContent).toBe("누가 쓸까요?");
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-ask-card='over']")][1]!.textContent).toMatch(/누가 쓸까요\?$/u);
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-ask-card]")].map((card) => card.dataset.deskAskCard)).toEqual(["over", "over"]);
    expect(find("[data-desk-checks]")?.textContent, "the conversation's number is Hide's own").not.toContain(`#${TALK}`);
    await press(`[data-desk-check-row='desk:${TALK}:4']`);
    expect(find("[data-desk-check-question]")?.textContent).toBe(who);
    await press("[data-desk-check-act='write']");
    await type(CENTRE, "내가 쓸게");
    await enter(CENTRE);
    expect(sends()).toMatchObject([{ bot: BOT, source: "conversation", ask: 4, way: "direct" }]);
    await waits();
    expect(find("[data-desk-checks]")).toBeNull();
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-ask-card]")].map((card) => card.dataset.deskAskCard), "a card the core no longer lists is whole again").toEqual(["waiting", "waiting"]);
  });

  describe("a bot called with @ in the room", () => {
    const CALLED = "b2";
    const TWO = { ...DESK, bot_talk: true, bots: [BOT_ROW, { ...BOT_ROW, id: CALLED, name: "개발", look: { animal: "penguin", color: "teal" } }] } as unknown as DeskSection;
    const called = (extra: Partial<DeskThreadRow> = {}) => row(7, "출시 전 점검", { lead: CALLED, participants: [{ bot: CALLED, role: "lead", state: "done" }], text: "@개발 점검해 줘", preview: { kind: "text", text: "출시해도 돼요." }, origin: { conversation: TALK, item: 3, opened_by: "operator", asked_in: "conversation" }, in_room: {}, ...extra });
    const answer = (id: number, text: string): DeskItem => ({ ...(bot(id, text) as Extract<DeskItem, { kind: "reply" }>), bot: CALLED, automation_threads: [7] });
    const openTwo = async () => {
      await open();
      await act(async () => useShellStore.setState({ desk: TWO }));
      await draw();
    };
    const message = (selector: string) => find(selector)?.closest<HTMLElement>("li");

    it("stands after my message as its own while it works, and its answer takes that place with the thread's one line and no head of its name", async () => {
      talk.push(me(3, "@개발 점검해 줘"));
      rows = [called({ state: "thinking", mark: "going", replies: 0, working_line: "인증서를 보는 중" })];
      await openTwo();
      const waiting = find("[data-desk-called='7']")!;
      expect(waiting.querySelector("[data-desk-message-head]")?.textContent).toContain("개발");
      expect(waiting.querySelector("[data-desk-called-says]")?.textContent).toBe("인증서를 보는 중");
      expect(waiting.querySelector("[data-desk-line='7'] [data-desk-line-words]"), "the message says it, so its line does not").toBeNull();
      expect(find("[data-desk-message-mine] [data-desk-line]"), "nothing of it stands under my bubble").toBeNull();
      expect(lines()).toEqual(["7"]);

      rows = [called({ state: "stopped", replies: 0, rev: 2 })];
      await draw();
      expect(find("[data-desk-called-says='stop']")?.textContent, "the message names its bot already").toBe("답을 끝내지 못했어요");
      expect(find("[data-desk-line='7'] [data-desk-line-action='retry']")).not.toBeNull();

      // ■ before its first word leaves a reply with none.
      rows = [called({ replies: 1, rev: 3, unread: true, mark: "done", preview: { kind: "text", text: "" } })];
      await draw();
      expect(find("[data-desk-called='7'] [data-desk-called-says='none']")?.textContent).toBe("답 없이 끝났어요");
      expect(find("[data-desk-line='7'] [data-desk-line-words]"), "said once").toBeNull();

      // The row names the answer a moment before the page that holds it is read.
      rows = [called({ rev: 4, preview: { kind: "text", text: "" }, in_room: { answers: [{ item: 4, reply: 2 }], current: true } })];
      await draw();
      expect(find("[data-desk-called-says]"), "nothing, rather than that none came").toBeNull();

      talk.push(answer(4, "출시해도 돼요."));
      rows = [called({ rev: 2, summary: "출시해도 된다고 했어요", in_room: { answers: [{ item: 4, reply: 2 }], current: true } })];
      talkRow = { rev: 2 };
      await draw();
      expect(find("[data-desk-called='7']")).toBeNull();
      expect(find("[data-desk-result-head]")).toBeNull();
      expect(find("[data-desk-called-ask]"), "right after what it answers").toBeNull();
      expect(message("[data-desk-line='7']")?.textContent).toContain("출시해도 돼요.");
      expect(message("[data-desk-line='7']")?.querySelector("[data-desk-message-head]")?.textContent).toContain("개발");
      expect(find("[data-desk-line='7'] [data-desk-line-words]"), "the answer is right over it").toBeNull();

      rows = [called({ rev: 3, summary: "더 짧게 고쳤어요", unread: true, mark: "done", in_room: { answers: [{ item: 4, reply: 2 }] } })];
      await draw();
      expect(find("[data-desk-line='7'] [data-desk-line-words]")?.textContent).toBe("개발 · 더 짧게 고쳤어요");
    });

    it("says my words over an answer that came after other talk, and keeps one line under the newest of two", async () => {
      talk.push(me(3, "@개발 점검해 줘"), answer(4, "볼게요."), me(5, "오늘 일정은?"), answer(6, "다 봤어요."));
      rows = [called({ in_room: { answers: [{ item: 4, reply: 2 }, { item: 6, reply: 5 }], current: true } })];
      await openTwo();
      const quotes = [...document.body.querySelectorAll("[data-desk-called-ask]")];
      expect(quotes.map((one) => one.textContent)).toEqual(["나 · 점검해 줘"]);
      expect(quotes[0]!.closest("li")?.textContent).toContain("다 봤어요.");
      expect(lines()).toEqual(["7"]);
      expect(message("[data-desk-line='7']")?.textContent).toContain("다 봤어요.");
    });

    it("goes on with the called bot in its thread, its answer quoted there, while the room's box still speaks to the room's bot", async () => {
      talk.push(me(3, "@개발 점검해 줘"), answer(4, "출시해도 돼요."));
      rows = [called({ in_room: { answers: [{ item: 4, reply: 2 }], current: true } })];
      await openTwo();
      expect(input(CENTRE).getAttribute("aria-placeholder")).toBe("마케팅에게 말하기 · @로 다른 봇 부르기");
      await act(async () => message("[data-desk-line='7']")!.querySelector<HTMLElement>("[data-desk-post-tool='quote']")!.click());
      await settle();
      expect(useUiStore.getState().deskRoom.thread).toBe(7);
      expect(box(threadBox(7))?.quote).toMatchObject({ item: 2, who: "개발", line: "출시해도 돼요." });
      expect(box(botBox(BOT))?.quote ?? null).toBeNull();
    });

    it("draws the room's own bot answering for several it called, and says under the box who takes a message before it goes", async () => {
      talk.push(me(3, "@개발 @운영 1.6 준비 어때?"));
      const THREE = { ...TWO, thread_bots: 5, bots: [...TWO.bots, { ...BOT_ROW, id: "b3", name: "운영" }] } as unknown as DeskSection;
      const guests = (state: "working" | "done") => [{ bot: BOT, role: "lead" as const, state: "done" as const }, { bot: CALLED, role: "guest" as const, state }, { bot: "b3", role: "guest" as const, state }];
      const shared = (extra: Partial<DeskThreadRow>) => called({ lead: undefined, text: "@개발 @운영 1.6 준비 어때?", ...extra });
      rows = [shared({ state: "working", mark: "going", replies: 0, participants: guests("working"), talk: { used: 2, total: 6, starter: BOT } })];
      await open();
      await act(async () => useShellStore.setState({ desk: THREE }));
      await draw();
      const waiting = find("[data-desk-called='7']")!;
      expect(waiting.querySelector("[data-desk-message-head]")?.textContent).toContain("마케팅");
      expect(waiting.querySelector("[data-desk-called-says]")?.textContent).toBe("개발, 운영이 함께하는 중");

      // Stopped here and concluded in the thread alone: the message says that no answer came, its line how the talk went on.
      const ended = { replies: 4, participants: guests("done"), talk: { used: 2, total: 6, starter: BOT, ended: 9 } };
      rows = [shared({ ...ended, rev: 2 })];
      talkRow = { rev: 2 };
      await draw();
      expect(find("[data-desk-called='7'] [data-desk-called-says='none']")?.textContent).toBe("답 없이 끝났어요");
      expect(find("[data-desk-line='7'] [data-desk-line-words]")?.textContent).toBe("개발, 운영과 함께함");

      talk.push({ ...answer(4, "내보낼 수 있어요."), bot: BOT } as DeskItem);
      rows = [shared({ ...ended, rev: 3, in_room: { answers: [{ item: 4, reply: 9 }], current: true } })];
      talkRow = { rev: 3 };
      await draw();
      expect(find("[data-desk-called='7']")).toBeNull();
      expect(message("[data-desk-line='7']")?.textContent).toContain("내보낼 수 있어요.");
      expect(find("[data-desk-line='7'] [data-desk-line-words]")?.textContent).toBe("개발, 운영과 함께함");
      expect(find(`[data-desk-line='7'] [data-desk-talk-face='${BOT}']`)).not.toBeNull();

      const mention = (id: string, name: string) => ({ kind: "bot" as const, id, name });
      const write = (text: string, ...mentions: ReturnType<typeof mention>[]) => act(async () => useUiStore.getState().setDeskBox(botBox(BOT), { draft: { text, mentions } }));
      const hint = () => find("[data-desk-composer-hint]")?.textContent ?? null;
      expect(hint()).toBeNull();
      await write("@개발 봐 줘", mention(CALLED, "개발"));
      expect(hint()).toBe("개발이 받아요");
      await write("@개발 @운영 봐 줘", mention(CALLED, "개발"), mention("b3", "운영"));
      expect(hint()).toBe("마케팅이 받아서 둘에게 나눠 줘요");
    });

    it("keeps a deleted thread's answer under its bot's name with no line, and names a deleted bot as one", async () => {
      talk.push(me(3, "@개발 점검해 줘"), me(5, "응"), answer(4, "출시해도 돼요."));
      await openTwo();
      expect(lines()).toEqual([]);
      const last = () => [...document.body.querySelectorAll("[data-desk-message-head]")].at(-1)?.textContent;
      expect(last()).toContain("개발");
      await act(async () => useShellStore.setState({ desk: { ...TWO, bots: [BOT_ROW] } as never }));
      expect(last()).toContain("지워진 봇");
    });
  });


  // Decisions 11 and 23.
  it("heads a message that tells threads' results with their names, which open them, and keeps the line where one started", async () => {
    rows = [row(7, "모바일 목록"), row(8, "릴리스", { origin: undefined })];
    const result = (id: number, thread: number, letter_kind: string): DeskItem => ({ kind: "letter", id, thread, agent_id: "", pane_id: "", name: `#${thread}`, letter_kind, line: "끝냈어요", letter_id: `l${id}`, at_ms: 2, agent_kind: null, mark: null });
    talk.push(result(4, 7, "report"), result(5, 8, "report"), { ...(bot(3, "둘 다 끝났어요") as Extract<DeskItem, { kind: "reply" }>), automation_threads: [7, 8] }, result(6, 8, "request"));
    await open();
    expect([...document.body.querySelectorAll<HTMLElement>("[data-desk-item='letter']")].map((one) => one.dataset.deskLetterKind), "what brought a result is not drawn beside it, a bot's call is").toEqual(["request"]);
    const head = find("[data-desk-result-head]")!;
    expect(head.closest("[data-scroll-anchor]")?.getAttribute("data-scroll-anchor")).toBe("3");
    expect([...head.querySelectorAll("button")].map((one) => one.textContent)).toEqual(["모바일 목록#7", "릴리스#8"]);
    expect(lines(), "its line stands once, under the message it started from").toEqual(["7"]);
    await press("[data-desk-result-thread='8']");
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 8 });
  });

  it("shows a late refusal in the box that sent it after a trip to another thread", async () => {
    rows = [row(7, "첫째"), row(8, "둘째")];
    await open();
    const visit = async (n: number) => {
      await act(async () => useUiStore.getState().setDeskRoom((room) => openThread(room, n, BOT)));
      await settle();
    };
    await visit(7);
    await type(SIDE, "새 답글");
    const finish = hold();
    await enter(SIDE);
    await visit(8);
    await finish({ ok: false, code: "desk_queued_full" });
    expect(find("[data-desk-composer-notice]")).toBeNull();
    await visit(7);
    expect(input(SIDE).textContent).toBe("새 답글");
    expect(find(SIDE + " [data-desk-composer-notice]")?.textContent).toBe("대기 줄이 찼어요");
  });

  // PR 4011 review round 5, n1 and n2: a press that never left said an attachment was refused, and a refusal stayed under a
  // box whose words the operator had cleared.
  it("says the connection is gone when a press never left, and lets the refusal go with the words it kept", async () => {
    await open();
    await type(CENTRE, "썸네일 문구 세 개만");
    calls.answer = (call) => ("send" in (call as DeskThreadCall) ? { ok: false, code: "not_connected" } : { ok: true, value: page(TALK) });
    await enter(CENTRE);
    const notice = () => find(CENTRE + " [data-desk-composer-notice]")?.textContent ?? null;
    expect([input(CENTRE).textContent, notice()]).toEqual(["썸네일 문구 세 개만", "Hide 연결이 끊겼어요 · 다시 연결되면 보내 주세요"]);
    await type(CENTRE, "썸네일 문구 네 개만");
    expect(notice(), "the words it is about are still there").toBe("Hide 연결이 끊겼어요 · 다시 연결되면 보내 주세요");
    await type(CENTRE, "");
    expect([notice(), box(botBox(BOT))]).toEqual([null, undefined]);
  });

  it("remembers the agent picked while an earlier message awaits its answer", async () => {
    talkRow = { blocked: "signed_out" };
    await open();
    await type(CENTRE, "먼저");
    const finish = hold();
    await enter(CENTRE);
    await act(async () => find(CENTRE + " [data-desk-talk-continue]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await settle();
    await press("[data-desk-talk-continue-with='codex']");
    await finish({ ok: true, value: { thread: TALK } });
    expect(find(CENTRE + " [data-desk-composer-hint]")?.textContent).toBe("다음 말부터 Codex로 이어 가요");
    await type(CENTRE, "이어서");
    await enter(CENTRE);
    expect(sends()[1]).toMatchObject({ text: "이어서", continue_with: "codex" });
  });

  it("keeps an agent selected during a file read for the send after the read", async () => {
    configureAttachments({ dispatch: () => true, sendBinary: () => undefined });
    talkRow = { blocked: "signed_out" };
    await open();
    let finish!: () => void;
    const file = new File(["a"], "a.txt");
    file.stream = () => new ReadableStream<Uint8Array<ArrayBuffer>>({
      start(controller) { finish = () => { controller.enqueue(new Uint8Array([97])); controller.close(); }; },
    });
    const event = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "dataTransfer", { value: { types: ["Files"], files: [file] } });
    await act(async () => { input(CENTRE).dispatchEvent(event); });
    await act(async () => find(CENTRE + " [data-desk-talk-continue]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await settle();
    await press("[data-desk-talk-continue-with='codex']");
    expect(sends()).toHaveLength(0);
    await act(async () => finish());
    await vi.waitFor(() => expect(find(CENTRE + ' [data-desk-attachment="ready"]')).not.toBeNull());
    await enter(CENTRE);
    expect(sends()[0]).toMatchObject({ continue_with: "codex", stages: [expect.any(String)] });
  });

  it("uses the same Japanese word for login on the blocked box and its action", async () => {
    await clientI18n.changeLanguage("ja");
    talkRow = { blocked: "signed_out" };
    await open();
    expect(find(CENTRE + " [data-desk-composer-notice]")?.textContent).toContain("ログイン");
  });

  it("says a message the core could not save is to be sent again", async () => {
    rows = [row(7, "첫 장면 정하기")];
    await open();
    await press("[data-desk-line='7'] [data-desk-line-open]");
    calls.answer = (call) => ("send" in (call as DeskThreadCall) ? { ok: false, code: "desk_thread_unsaved" } : { ok: true, value: page(7) });
    await type(SIDE, "다시");
    await enter(SIDE);
    expect(find(`${SIDE} [data-desk-composer-notice]`)?.textContent).toBe("메시지를 저장하지 못했어요. 다시 보내 주세요");
  });

  it("says the conversation cannot be read until it is restored, where its messages and its box would be", async () => {
    calls.answer = (call) => ("read" in (call as DeskThreadCall) ? { ok: false, code: "desk_conversation_unreadable" } : { ok: false, code: "desk_conversation_unreadable" });
    await open();
    expect(find(`${CENTRE} [data-desk-talk-unread]`)?.textContent).toBe("이 봇의 대화를 읽을 수 없어요. 기록을 복구한 뒤 Hide를 다시 시작하세요.");
    expect(find(`${CENTRE} [data-desk-composer-notice]`)?.textContent).toBe("이 봇의 대화를 읽을 수 없어요. 기록을 복구한 뒤 Hide를 다시 시작하세요.");
  });

  // R-78: a page not read yet says it is reading, and one that cannot be read says so.
  it("says a thread's page is being read, and that it could not be", async () => {
    rows = [row(7, "첫 장면 정하기")];
    await open();
    let give: (answer: unknown) => void = () => undefined;
    const answer = calls.answer;
    calls.answer = (call) => ("read" in (call as DeskThreadCall) ? new Promise((resolve) => { give = resolve; }) : answer(call));
    await press("[data-desk-line='7'] [data-desk-line-open]");
    expect(find(`${SIDE} [data-desk-thread-scroll]`)?.textContent).toBe("스레드를 읽는 중…");
    await act(async () => give({ ok: false, code: "thread_unreadable" }));
    await settle();
    expect(find(`${SIDE} [data-desk-thread-scroll]`)?.textContent).toMatch(/읽지 못했/);
  });

  // The operator's report of 2026-12-17: an answer that ended went off the screen while the window read its stored copy, and came back.
  it("keeps the answer in place, the same words on the same line, from its last written word to its stored copy", async () => {
    await open();
    const ANSWER = "안녕하세요! 편하게 말씀해 주세요.";
    talk = [...talk, me(3, "안녕")];
    talkRow = { rev: 2 };
    await draw([], { [TALK]: { text: ANSWER, started_at_ms: 1, step: null, lines: [], lines_cut: 0, mentions: [], missions: [], sent_at_ms: 1 } });
    const drawn = () => [...document.body.querySelectorAll<HTMLElement>(`${CENTRE} [data-conversation-text]`)].filter((one) => one.textContent?.includes(ANSWER));
    const before = drawn();
    expect(before).toHaveLength(1);
    const line = before[0]!.closest("li")!;
    // Watched through every change, so a frame the answer was off the conversation fails however short it was.
    let missing = 0;
    const watch = new MutationObserver(() => { if (drawn().length !== 1) missing += 1; });
    watch.observe(find(CENTRE)!, { childList: true, subtree: true, characterData: true });
    // The core stores the reply and ends the live turn under one lock: the stored copy is a read away.
    let give: (answer: unknown) => void = () => undefined;
    const answer = calls.answer;
    calls.answer = (call) => ("read" in (call as DeskThreadCall) ? new Promise((resolve) => { give = resolve; }) : answer(call));
    talk = [...talk, bot(4, ANSWER)];
    talkRow = { rev: 3 };
    await draw([], {});
    expect(drawn()).toHaveLength(1);
    calls.answer = answer;
    await act(async () => give(answer({ read: { thread: TALK } })));
    await settle();
    watch.disconnect();
    expect(drawn()).toHaveLength(1);
    expect(missing).toBe(0);
    // Not drawn again: the line the operator was reading stays the very element.
    expect(drawn()[0]!.closest("li")).toBe(line);
  });

  // mission-180: a room or thread already read is on screen from the first paint of a return, read again behind it.
  describe("come back to", () => {
    const NEW = "그 사이에 온 답이에요";
    const reading = () => find("[data-desk-talk-unread]")?.dataset.deskTalkUnread ?? null;
    const words = (at: string) => find(`${at} [data-scroll-anchor='2']`)?.textContent ?? null;
    const leave = () => act(async () => root.render(null));
    const back = async () => {
      await act(async () => root.render(<TooltipProvider><DeskScreen actions={actions} /></TooltipProvider>));
      await settle();
    };
    /** Every read asked from now on waits until `answer` is called with what it answers, the core's own when none is given. */
    const holdReads = () => {
      const core = calls.answer;
      const waiting: ((answer?: unknown) => void)[] = [];
      calls.answer = (call) => ("read" in (call as DeskThreadCall) ? new Promise((resolve) => { waiting.push((answer) => resolve(answer ?? core(call))); }) : core(call));
      return async (answer?: unknown) => {
        calls.answer = core;
        await act(async () => { for (const give of waiting.splice(0)) give(answer); });
        await settle();
      };
    };
    const openOn = async (core: string) => {
      useShellStore.setState({ daemon: { core_instance: core } as never });
      await open();
    };

    it("stands on the messages it was left with before its read answers, then on what came meanwhile", async () => {
      await openOn("a");
      await leave();
      talk = [...talk, bot(3, NEW)];
      const answer = holdReads();
      await back();
      expect([reading(), words(CENTRE)], "drawn while its read is out").toEqual([null, expect.stringContaining("같이 정하면 좋겠어요")]);
      expect(find(CENTRE)?.textContent).not.toContain(NEW);
      await answer();
      expect(find(`${CENTRE} [data-scroll-anchor='3']`)?.textContent).toContain(NEW);
    });

    it("keeps the lines pages brought, one its last page did not carry too, and reads them again when a row changed while it was away", async () => {
      const old = row(5, "오래된 스레드");
      const core = calls.answer;
      calls.answer = (call) => {
        const one = call as DeskThreadCall;
        if ("list" in one) return { ok: true, value: { rows: [{ ...old, title: "바뀐 제목", rev: 2 }], more: false } };
        const answer = core(call) as { ok: boolean; value: DeskThreadPage };
        if (!("read" in one)) return answer;
        return { ...answer, value: "before" in one.read && one.read.before !== undefined ? { ...answer.value, items: [me(1, "더 예전 말")], threads: [], more: false } : { ...answer.value, items: [bot(2, "답")], threads: [old], more: true } };
      };
      await openOn("a");
      await press("[data-desk-thread-earlier]");
      expect(lines()).toEqual(["5"]);
      await leave();
      const answer = holdReads();
      await act(async () => useShellStore.setState((now) => ({ deskThreads: { ...now.deskThreads!, bots: now.deskThreads!.bots!.map((one) => ({ ...one, rows_rev: 2 })) } })));
      await back();
      expect([reading(), lines()]).toEqual([null, ["5"]]);
      expect(find("[data-desk-line='5'] [data-desk-line-open]")?.getAttribute("aria-label")).toContain("바뀐 제목");
      await answer();
    });

    it("takes a kept page off when its read is refused, until the link comes back", async () => {
      rows = [row(7, "첫 장면")];
      await openOn("a");
      await press("[data-desk-line='7'] [data-desk-line-open]");
      expect(words(SIDE)).toContain("처음 10초");
      await leave();
      const refuse = holdReads();
      await back();
      expect(words(SIDE), "kept").toContain("처음 10초");
      await refuse({ ok: false, code: "desk_threads_unreadable" });
      expect([words(SIDE), words(CENTRE)], "nothing old stays under a refusal").toEqual([null, null]);
      expect(reading()).toBe("desk_threads_unreadable");
      await act(async () => useShellStore.setState({ connection: "reconnecting" }));
      await act(async () => useShellStore.setState({ connection: "live" }));
      await settle();
      expect([reading(), words(SIDE) !== null], "read again once the link is back").toEqual([null, true]);
    });

    it("closes a thread deleted meanwhile", async () => {
      rows = [row(7, "첫 장면")];
      await openOn("a");
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await leave();
      const gone = holdReads();
      await back();
      expect(words(SIDE), "it stands until its read answers").toContain("처음 10초");
      await gone({ ok: false, code: "thread_not_found" });
      expect(find(SIDE)).toBeNull();
    });

    it.each([
      ["another core run", () => ({ daemon: { core_instance: "b" } as never })],
      ["a sweep", () => ({ deskThreads: { ...section(), sweep_rev: 1 } })],
      ["a dropped link", () => ({ connection: "reconnecting" as const })],
    ])("draws no kept page after %s", async (_, change) => {
      await openOn("a");
      await leave();
      await act(async () => useShellStore.setState(change()));
      const answer = holdReads();
      await back();
      expect([reading(), words(CENTRE)]).toEqual(["reading", null]);
      await answer();
      expect(words(CENTRE)).toContain("같이 정하면 좋겠어요");
    });

    it("replaces a page another core run answered whole, joining none of its earlier messages to its own", async () => {
      const core = calls.answer;
      calls.answer = (call) => {
        const one = call as DeskThreadCall;
        const answer = core(call) as { ok: boolean; value: DeskThreadPage };
        if (!("read" in one)) return answer;
        return { ...answer, value: "before" in one.read && one.read.before !== undefined ? { ...answer.value, items: [me(2, "다른 코어의 옛 말")], more: false } : { ...answer.value, items: [bot(9, "답")], more: true } };
      };
      await openOn("a");
      await press("[data-desk-thread-earlier]");
      expect(words(CENTRE)).toContain("다른 코어의 옛 말");
      await act(async () => useShellStore.setState({ connection: "reconnecting" }));
      await act(async () => useShellStore.setState({ connection: "live", daemon: { core_instance: "b" } as never }));
      await settle();
      expect([words(CENTRE), find(`${CENTRE} [data-scroll-anchor='9']`) !== null]).toEqual([null, true]);
    });

    it("comes back with the earlier messages the operator had read back to", async () => {
      const core = calls.answer;
      calls.answer = (call) => {
        const one = call as DeskThreadCall;
        const answer = core(call) as { ok: boolean; value: DeskThreadPage };
        if (!("read" in one)) return answer;
        return { ...answer, value: "before" in one.read && one.read.before !== undefined ? { ...answer.value, items: [me(2, "예전에 한 말")], more: false } : { ...answer.value, items: [bot(9, "답")], more: true } };
      };
      await openOn("a");
      await press("[data-desk-thread-earlier]");
      await leave();
      const answer = holdReads();
      await back();
      expect(words(CENTRE)).toContain("예전에 한 말");
      await answer();
      expect([words(CENTRE), find(`${CENTRE} [data-scroll-anchor='9']`) !== null]).toEqual([expect.stringContaining("예전에 한 말"), true]);
    });

    it("reads aloud no answer that landed while it was away, and marks no card of the kept page read", async () => {
      const card = { id: "job", agent_id: null, pane_id: null, title: "빌드", agent_kind: "claude", project: { workspace_id: "w", label: "w" }, location: { kind: "checkout", label: "main" }, state: "queued", activity: "working", queue_position: 1, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false, reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: false, mission: null, workers: [] } as unknown as DeskJob;
      rows = [row(7, "첫 장면")];
      side = { items: [bot(2, "세션을 열게요"), { kind: "job", id: 3, job_id: "job" } as unknown as DeskItem], spawned: [{ job_id: "job", pane_id: null, card }], cards: [card] };
      vi.spyOn(document, "hasFocus").mockReturnValue(true);
      // Only the card and the box it stands in have a size: a message's own text measured would ask jsdom for text rects.
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        const size = this.dataset.deskJobId !== undefined || this.dataset.deskThreadScroll !== undefined ? 10 : 0;
        return { top: 0, bottom: size, left: 0, right: size, width: size, height: size, x: 0, y: 0 } as DOMRect;
      });
      const frame = () => act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
      const marked = () => events.filter((event) => event.kind === "desk_job_read").length;
      await openOn("a");
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await frame();
      expect(marked(), "read where it is shown").toBe(1);
      await leave();
      events.length = 0;
      talk = [...talk, bot(3, NEW, Date.now() + 1000)];
      const answer = holdReads();
      await act(async () => useTalkStore.setState({ talk: { id: 1, box: botBox(BOT), converting: false, held: 0, awaiting: true, reading: null, voice: false } }));
      await back();
      await frame();
      expect(marked()).toBe(0);
      await answer();
      await frame();
      expect(find(CENTRE)?.textContent).toContain(NEW);
      expect([marked(), useTalkStore.getState().talk?.awaiting]).toEqual([1, true]);
      await act(async () => useTalkStore.setState({ talk: null }));
    });

    it("goes to a message asked for once its read answered, not on the kept page that lacks it", async () => {
      rows = [row(7, "첫 장면")];
      await openOn("a");
      await press("[data-desk-line='7'] [data-desk-line-open]");
      await leave();
      side = { items: [bot(2, "처음 10초를 생각해 봤어요"), me(3, "좋아"), bot(4, NEW)] };
      const answer = holdReads();
      await act(async () => actions.openDeskThread(7, BOT, { item: 4 }));
      await back();
      const lit = () => find(`${SIDE} [data-desk-quoted='true']`)?.dataset.scrollAnchor ?? null;
      expect(lit()).toBeNull();
      await answer();
      expect(lit()).toBe("4");
    });
  });

  // Drawing 13: a room too narrow for both shows the thread over the conversation, and ✕ brings the conversation back.
  it("covers the conversation with the thread in a narrow room, its box put away with it", async () => {
    rows = [row(7, "첫 장면 정하기")];
    await open();
    await act(async () => useUiStore.setState((now) => ({ deskNarrow: true, deskBoxes: { [botBox(BOT)]: { ...EMPTY_BOX, draft: { text: "8분 안쪽으로", mentions: [] } } }, deskRoom: openThread(now.deskRoom, 7) })));
    await settle();
    expect(input(SIDE)).not.toBeNull();
    expect(find(`${CENTRE} [data-desk-composer-frame]`)).toBeNull();
    await press(`${SIDE} [data-desk-thread-back]`);
    expect(input(CENTRE).textContent).toBe("8분 안쪽으로");
  });
});
