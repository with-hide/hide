// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../components/ui/tooltip";
import { useShellStore } from "../store";
import { readMiniView, type HideMiniBridge, type MiniView } from "./hostMini";
import { MiniApp } from "./MiniApp";

// Mission-156 takeover, T1-T2: the mini asks before anything moves, answers a thread's request as the thread's card
// does, settles when the request was answered on another screen, says 화면 쓰는 중 with 멈추기, then what Hide did.
// The host, the socket and the core are stood in for at their boundaries.

const calls = vi.hoisted(() => ({ sends: [] as unknown[], opens: [] as unknown[], page: null as unknown, refuse: false }));
vi.mock("../ws", async (original) => ({ ...(await original<typeof import("../ws")>()), connectShell: () => ({ dispatch: () => true, sendBinary: () => undefined, open: () => true, close: () => undefined, drop: () => undefined }) }));
vi.mock("../deskThreadCall", async (original) => ({
  ...(await original<typeof import("../deskThreadCall")>()),
  configureDeskThreadCalls: () => null,
  callDeskThreads: async (call: { send?: unknown; open?: unknown }) => {
    if (call.open) return (calls.opens.push(call.open), { ok: true, value: call.open });
    if (call.send) return (calls.sends.push(call.send), calls.refuse ? { ok: false, code: "thread_not_found" } : { ok: true, value: { thread: 4 } });
    return calls.page ? { ok: true, value: calls.page } : { ok: false, code: "thread_not_found" };
  },
}));

let show: (view: MiniView) => void = () => undefined;
let bridge: HideMiniBridge & { settle: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn>; expand: ReturnType<typeof vi.fn>; shown: ReturnType<typeof vi.fn>; small: ReturnType<typeof vi.fn> };
let root: ReturnType<typeof createRoot> | null = null;
const saved = useShellStore.getState();

const card = (answer: unknown = null) => ({ kind: "ask", id: 9, question: "화면 잠깐 써도 될까요? 카카오톡 ‘검색’ 버튼을 직접 눌러야 해요", choices: ["허락", "직접 할게요"], session: null, at_ms: 9, answer, screen: "s-1" });
function threadPage(answer: unknown = null, rev = 1) {
  useShellStore.setState({ deskThreads: { rows: [], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false, sources: [{ number: 4, bot: "hide", source: "hotkey", rev, replies: 1, opener: { kind: "operator" }, agent: "claude", state: "asking", title: "캘린더에 일정 넣기" }] } as never });
  calls.page = {
    row: { number: 4 }, agent: "claude", model: null, effort: null, choice: {}, head: { item: 1, text: "검색 눌러줘", mentions: [], attachments: [], at_unix_ms: 1 },
    items: [card(answer)], more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, spawned: [], cards: [], gone_threads: [],
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  calls.sends = [];
  calls.opens = [];
  calls.page = null;
  calls.refuse = false;
  bridge = {
    onView: (listener) => ((show = listener), () => undefined),
    settle: vi.fn(),
    stop: vi.fn(),
    expand: vi.fn(),
    small: vi.fn(),
    shown: vi.fn(),
    card: vi.fn(),
  };
  useShellStore.setState({ connection: "live", rest: { ui_state: { theme: "dark" } } as never });
});
afterEach(async () => {
  if (root) await act(async () => root!.unmount());
  root = null;
  document.body.innerHTML = "";
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

async function render(view: MiniView) {
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<TooltipProvider><MiniApp bridge={bridge} platform="darwin" /></TooltipProvider>));
  await act(async () => show(view));
  await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
}
const press = async (selector: string) => act(async () => document.querySelector<HTMLElement>(selector)!.click());
const text = (selector: string) => document.querySelector(selector)?.textContent;

const asking: MiniView = { kind: "asking", id: "s-1", threadId: 4, line: "카카오톡 ‘검색’ 버튼을 직접 눌러야 해요", asked: "thread" };

it("asks with the step's line and answers the thread's question as its card, leaving the run to the core's answer", async () => {
  threadPage();
  await render(asking);
  expect(text("[data-mini-title]")).toBe("May Hide use your screen?");
  expect(text("[data-mini-line]")).toBe("카카오톡 ‘검색’ 버튼을 직접 눌러야 해요");
  expect(text("[data-mini-allow]")).toBe("허락");
  await press("[data-mini-allow]");
  expect(calls.sends).toEqual([{ thread: 4, text: "허락", mentions: [], ask: 9, way: "choice" }]);
  // The host runs the step on the core's answer, never on the mini's own press (review O3).
  expect(bridge.settle).not.toHaveBeenCalled();
  // The host learns the page drew the request, 멈추기 within reach (review S8).
  expect(bridge.shown).toHaveBeenCalledWith("s-1", "asking");
});

it("offers nothing to press until hided says where the request was asked, nor on a card answered elsewhere", async () => {
  threadPage();
  await render({ ...asking, asked: "pending" });
  expect(document.querySelector<HTMLButtonElement>("[data-mini-allow]")!.disabled).toBe(true);
  await act(async () => show({ ...asking }));
  expect(document.querySelector<HTMLButtonElement>("[data-mini-allow]")!.disabled).toBe(false);
  threadPage({ choice: 1, text: "직접 할게요", at_ms: 10, message: 11, author: { kind: "operator" } }, 2);
  await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
  expect(document.querySelector<HTMLButtonElement>("[data-mini-allow]")!.disabled).toBe(true);
  expect(bridge.settle).not.toHaveBeenCalled();
});

it("gives the buttons back when the card's answer is refused", async () => {
  threadPage();
  calls.refuse = true;
  await render(asking);
  await press("[data-mini-allow]");
  expect(calls.sends).toHaveLength(1);
  expect(document.querySelector<HTMLButtonElement>("[data-mini-allow]")!.disabled).toBe(false);
});

it("answers a request only the mini asks here alone: a pane's, or a thread's that refused the question", async () => {
  for (const view of [{ ...asking, threadId: null, asked: "mini" as const }, { ...asking, asked: "mini" as const }]) {
    bridge.settle.mockClear();
    await render(view);
    await press("[data-mini-allow]");
    expect(calls.sends).toEqual([]);
    expect(bridge.settle).toHaveBeenCalledWith("s-1", true);
    await act(async () => root!.unmount());
    root = null;
  }
});

it("says it is using the screen with 멈추기, then what it did, and opens the conversation from the arrow", async () => {
  threadPage();
  await render({ kind: "using", id: "s-1", threadId: 4, line: "x" });
  expect(text("[data-mini-title]")).toBe("Using your screen");
  // The host runs the step only once this view, 멈추기 in it, is drawn (review S8).
  expect(bridge.shown).toHaveBeenLastCalledWith("s-1", "using");
  expect(text("[data-mini-line]")).toBe("캘린더에 일정 넣기");
  await press("[data-mini-stop]");
  expect(bridge.stop).toHaveBeenCalledOnce();
  await act(async () => show({ kind: "done", id: "s-1", threadId: 4, line: "x", outcome: "unconfirmed", action: "click", label: "검색" }));
  expect(text("[data-mini-title]")).toBe("Pressed “검색”");
  await press("[data-mini-expand]");
  expect(calls.opens).toEqual([{ thread: 4 }]);
  expect(bridge.expand).toHaveBeenCalledOnce();
});

// What Hide did with the mouse is said as done; whether it did what was meant is the agent's read (review S3).
it("says a press or a scroll Hide made as done, and a stop or a failure as such", async () => {
  threadPage();
  await render({ kind: "done", id: "s-1", threadId: 4, line: "x", outcome: "unconfirmed", action: "scroll", label: "목록" });
  expect(document.querySelector("[data-mini]")!.getAttribute("data-mini")).toBe("done");
  await act(async () => show({ kind: "done", id: "s-2", threadId: 4, line: "x", outcome: "stopped", action: "click", label: "검색" }));
  expect(document.querySelector("[data-mini]")!.getAttribute("data-mini")).toBe("stopped");
});

it("reads only a view of the contract's shape", () => {
  expect(readMiniView({ kind: "idle" })).toEqual({ kind: "idle" });
  expect(readMiniView(asking)).toEqual(asking);
  expect(readMiniView({ ...asking, id: "" })).toBeNull();
  expect(readMiniView({ ...asking, threadId: 0 })).toBeNull();
  expect(readMiniView({ ...asking, asked: "later" })).toBeNull();
  expect(readMiniView({ kind: "done", id: "s", threadId: null, line: "", outcome: "won", action: "click", label: "" })).toBeNull();
  // The real keyboard is not used in this round: no view says it typed.
  expect(readMiniView({ kind: "done", id: "s", threadId: null, line: "", outcome: "unconfirmed", action: "type", label: "" })).toBeNull();
});

// Mission-156 round 2, node ask-window-look: the mini draws Hide's own theme, as the small ask window does.
it("draws in the theme Hide keeps, and nothing the host counts as drawn until Hide told it", async () => {
  useShellStore.setState({ connection: "live", rest: null });
  threadPage();
  await render(asking);
  const line = () => document.querySelector("[data-window-card]")!.closest(".opacity-0");
  expect(line()).not.toBeNull();
  expect(bridge.shown).not.toHaveBeenCalled();
  await act(async () => useShellStore.setState({ rest: { ui_state: { theme: "light" } } as never }));
  expect(document.documentElement.classList.contains("light")).toBe(true);
  expect(document.documentElement.classList.contains("dark")).toBe(false);
  expect(line()).toBeNull();
  expect(bridge.shown).toHaveBeenCalledWith("s-1", "asking");
});

const confirm = { text: "첫 줄\n\n둘째 줄", note: "", yes: "보내기" };
const line = "카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?";

it("asks about a step that is hard to undo with its whole text and its own word, and answers as the thread's card", async () => {
  threadPage();
  Object.assign((calls.page as { items: object[] }).items[0]!, { question: `${line}\n\n${confirm.text}`, choices: ["보내기", "직접 할게요"] });
  await render({ ...asking, line, confirm });
  expect(text("[data-mini-title]")).toBe(line);
  expect(text("[data-ask-words]")).toBe(confirm.text);
  expect([text("[data-mini-allow]"), text("[data-mini-myself]")]).toEqual(["보내기", "직접 할게요"]);
  await press("[data-mini-allow]");
  expect(calls.sends).toEqual([{ thread: 4, text: "보내기", mentions: [], ask: 9, way: "choice" }]);
  // Pressed again, or before it is known where it is asked, it sends nothing.
  await press("[data-mini-allow]");
  expect(calls.sends).toHaveLength(1);
});

it("says what could not be read, in the card itself", async () => {
  threadPage();
  await render({ ...asking, asked: "mini", threadId: null, line, confirm: { text: "", note: "글을 전부 읽지 못했어요.", yes: "보내기" } });
  expect([text("[data-mini-title]"), text("[data-ask-note]")]).toEqual([line, "글을 전부 읽지 못했어요."]);
  expect(document.querySelector("[data-ask-words]")).toBeNull();
  await press("[data-mini-myself]");
  expect(bridge.settle).toHaveBeenCalledWith("s-1", false);
});

// Doop page `Hide & Peek 최종 UI (12-17)`, 03 ②: unfolded from the folded small window's pill, the card grows up from its
// corner and offers the small window and Hide's window where the expand arrow stood.
it("offers the small window and Hide's window on a card unfolded from the pill", async () => {
  threadPage();
  await render({ ...asking, asked: "mini", threadId: null, line, confirm: { text: "안녕하세요", note: "", yes: "보내기" }, at: "hide" });
  expect(document.querySelector("[data-mini-expand]")).toBeNull();
  expect(document.querySelector("[data-mini] ")!.closest(".items-end")).not.toBeNull();
  await press("[data-mini-small]");
  await press("[data-mini-open]");
  expect([bridge.small.mock.calls.length, bridge.expand.mock.calls.length]).toEqual([1, 1]);
  await act(async () => show({ ...asking, asked: "mini", threadId: null, line, confirm: { text: "안녕하세요", note: "", yes: "보내기" } }));
  expect([document.querySelector("[data-mini-small]"), document.querySelector("[data-mini-expand]") !== null]).toEqual([null, true]);
});

it("says a confirmed step was pressed, asks the person to check one that may have been, or says why nothing was pressed", async () => {
  threadPage();
  await render({ kind: "using", id: "s-1", threadId: 4, line, final: "send" });
  // Nothing of the screen is used and nothing can be stopped halfway.
  expect([text("[data-mini-title]"), document.querySelector("[data-mini-stop]")]).toEqual(["Sending", null]);
  const ended = async (view: object) => {
    await act(async () => show({ kind: "done", id: "s-1", threadId: 4, line, action: "send", label: "전송", ...view } as MiniView));
    return [document.querySelector("[data-mini]")!.getAttribute("data-mini"), text("[data-mini-title]")];
  };
  expect(await ended({ outcome: "done" })).toEqual(["done", "Pressed send"]);
  expect(await ended({ outcome: "unconfirmed" })).toEqual(["asking", "Check that it was sent"]);
  expect(await ended({ outcome: "failed", why: "room" })).toEqual(["failed", "Not sent: the room or document changed"]);
  expect(await ended({ outcome: "failed", why: "by_hand" })).toEqual(["failed", "Please press it yourself"]);
  expect(await ended({ outcome: "failed", why: "unrecorded" })).toEqual(["failed", "Not sent: it could not be pressed"]);
});

it("reads no confirmation that is not whole, so none is shown without its words", () => {
  expect(readMiniView({ ...asking, confirm })).toEqual({ ...asking, confirm });
  for (const bad of [{ text: "x", note: "" }, { ...confirm, yes: "" }, { ...confirm, text: "가".repeat(20_001) }, "x"]) expect(readMiniView({ ...asking, confirm: bad })).toBeNull();
  expect(readMiniView({ kind: "using", id: "s", threadId: null, line: "", final: "click" })).toBeNull();
  expect(readMiniView({ kind: "done", id: "s", threadId: null, line: "", outcome: "failed", action: "send", label: "", why: "x" })).toBeNull();
});
