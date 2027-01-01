import { Blob as NodeBlob } from "node:buffer";
// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AskBundle, AskUpdate, HideAskBridge } from "../hostAsk";
import { TooltipProvider } from "../components/ui/tooltip";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AskApp } from "./AskApp";
import { receiveVoiceFrame, useVoiceStore } from "../voice/dictation";

// Mission-156, E1 (the brief's decisions): the box has the keyboard at once, with the pick as its chip once there is one; an empty Enter
// sends nothing; Enter sends to the bot's hotkey conversation and keeps the window for the answer; ⌘Enter sends and
// opens it in Hide, hiding the window; Esc hides it; the chip's × sends with no attachment; a new press brings a new
// chip. The host, the socket and the core are stood in for at their boundaries.

const calls = vi.hoisted(() => ({
  sends: [] as unknown[],
  staged: [] as unknown[],
  /** How many files' stagings go before one is refused. */
  stagings: Infinity,
  dispatched: [] as unknown[],
  /** What the next sends answer, in order, then `{thread: 4}`; a function answers when the test says. */
  answers: [] as unknown[],
  page: null as unknown,
  opens: [] as unknown[],
  stops: [] as unknown[],
  /** What the next stop gives back to the box, as the core does when the bot had done nothing yet. */
  back: null as unknown,
  gone: false,
}));
vi.mock("../ws", async (original) => ({ ...(await original<typeof import("../ws")>()), connectShell: () => ({ dispatch: (event: unknown) => (calls.dispatched.push(event), true), sendBinary: () => undefined, open: () => true, close: () => undefined, drop: () => undefined }) }));
vi.mock("../deskThreadCall", async (original) => ({
  ...(await original<typeof import("../deskThreadCall")>()),
  configureDeskThreadCalls: () => null,
  callDeskThreads: async (call: { send?: unknown; read?: unknown; open?: unknown; stop?: unknown }) => {
    if (call.stop) {
      calls.stops.push(call.stop);
      return { ok: true, value: { back: calls.back, ...(calls.back ? { item: 9 } : {}), ...(calls.gone ? { thread_leaves: true } : {}) } };
    }
    if (call.open) {
      calls.opens.push(call.open);
      return { ok: true, value: call.open };
    }
    if (call.send) {
      calls.sends.push(call.send);
      const next = calls.answers.shift() ?? { ok: true, value: { thread: 4 } };
      return typeof next === "function" ? await (next as () => Promise<unknown>)() : next;
    }
    return calls.page ? { ok: true, value: calls.page } : { ok: false, code: "thread_not_found" };
  },
}));
vi.mock("../attachments", async (original) => ({
  ...(await original<typeof import("../attachments")>()),
  stageDeskFiles: (files: unknown[]) => {
    calls.staged.push(files);
    if (calls.staged.length > calls.stagings) return null;
    return { request_id: "r", stages: files.map((_, index) => `r-${index}`) };
  },
}));

// The microphone is the window's, which a test has none of: a fake one the test feeds (docs/ui-behavior/voice-input.md).
vi.mock("../voice/microphone", async (original) => ({
  ...(await original<typeof import("../voice/microphone")>()),
  microphoneSupported: () => true,
  openMicrophone: async () => ({ finish: async () => undefined, close: () => undefined }),
}));

const bundle: AskBundle = {
  v: 2,
  kind: "window",
  unit: "point",
  capturedAt: 0, readAt: 0,
  app: { name: "Slack", pid: 1 },
  window: { id: "w1", title: "#general", bounds: [0, 0, 800, 600], frame: "visible", url: null },
  focus: null,
  pieces: [{ role: "text", text: "배포 몇 시?", depth: 0, bounds: null, visible: true }],
  elements: [],
  image: { mime: "image/jpeg", data: btoa("jpeg"), width: 10, height: 10, area: [0, 0, 10, 10], scale: 1, source: "window", takenAt: 0, complete: true },
  completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "captured" },
};
const ready = (session: string, app = "Slack", pick = 0): AskUpdate => ({ session, pick, icon: null, preview: null, maxHeight: 640, tail: null, height: null, picking: true, folded: false, state: "ready", target: { kind: "window", app, title: "#general" }, bundle: { ...bundle, app: { name: app, pid: 1 } }, failure: null });

let push: (update: AskUpdate) => void = () => undefined;
let continued: (thread: number) => void = () => undefined;
let bridge: HideAskBridge & { resize: ReturnType<typeof vi.fn>; move: ReturnType<typeof vi.fn>; activity: ReturnType<typeof vi.fn>; drawn: ReturnType<typeof vi.fn>; endPicking: ReturnType<typeof vi.fn>; close: ReturnType<typeof vi.fn>; fold: ReturnType<typeof vi.fn>; openHide: ReturnType<typeof vi.fn>; pick: ReturnType<typeof vi.fn>; openPath: ReturnType<typeof vi.fn> };
let root: ReturnType<typeof createRoot> | null = null;
const saved = useShellStore.getState();

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  calls.sends = [];
  calls.staged = [];
  calls.stagings = Infinity;
  useUiStore.setState({ deskBoxes: {} });
  calls.dispatched = [];
  calls.answers = [];
  calls.page = null;
  calls.opens = [];
  calls.stops = [];
  calls.back = null;
  calls.gone = false;
  bridge = {
    onUpdate: (listener) => {
      push = listener;
      return () => undefined;
    },
    onContinue: (listener) => {
      continued = listener;
      return () => undefined;
    },
    drawn: vi.fn(),
    endPicking: vi.fn(),
    pick: vi.fn(),
    close: vi.fn(),
    fold: vi.fn(),
    openHide: vi.fn(),
    openSettings: vi.fn(),
    card: vi.fn(),
    setHeight: () => undefined,
    move: vi.fn(),
    resize: vi.fn(),
    activity: vi.fn(),
    probePaths: async () => [],
    openPath: vi.fn(),
  };
  useShellStore.setState({ connection: "live" });
});
afterEach(async () => {
  if (root) await act(async () => root!.unmount());
  root = null;
  document.body.innerHTML = "";
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
});

async function render(platform = "darwin") {
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<TooltipProvider><AskApp bridge={bridge} platform={platform} /></TooltipProvider>));
}
const box = () => document.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]")!;
async function type(text: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(box(), text);
    box().dispatchEvent(new Event("input", { bubbles: true }));
  });
}
async function press(key: string, over: KeyboardEventInit = {}) {
  await act(async () => {
    box().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...over }));
  });
}

it("draws the pick as the box's chip and sends nothing on an empty Enter", async () => {
  await render();
  await act(async () => push(ready("p1")));
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("Slack · whole app");
  await press("Enter");
  await type("   ");
  await press("Enter");
  expect(calls.sends).toEqual([]);
  expect(bridge.endPicking).not.toHaveBeenCalled();
});

it("sends a text-only pick (no image) without staging an empty file list (d2)", async () => {
  await render();
  const textOnly: AskBundle = {
    ...bundle,
    image: null,
    completeness: { ...bundle.completeness, image: "failed" },
  };
  await act(async () =>
    push({
      session: "p-no-img", pick: 0, icon: null, preview: null, maxHeight: 640, tail: null, height: null,
      picking: true,
      folded: false,
      state: "ready",
      target: { kind: "window", app: "Slack", title: "#general" },
      bundle: textOnly,
      failure: null,
    }),
  );
  await type("요약해 줘");
  await press("Enter");
  expect(calls.staged).toEqual([]);
  expect(calls.sends).toHaveLength(1);
  expect(calls.sends[0]).toMatchObject({ bot: "hide", text: "요약해 줘", source: "hotkey" });
  expect(calls.sends[0]).not.toHaveProperty("stages");
  expect((calls.sends[0] as { context: string }).context).toContain('"배포 몇 시?"');
});

// Operator, 2026-12-18: ⌘W in the small window closes it as an ordinary window's close does, Ctrl+W on Windows and Linux.
it("folds the window on ⌘W on macOS and Ctrl+W elsewhere, from the box or the conversation, and never closes it", async () => {
  for (const [platform, keys] of [["darwin", { metaKey: true }], ["win32", { ctrlKey: true }]] as const) {
    bridge.fold.mockClear();
    bridge.close.mockClear();
    await render(platform);
    await act(async () => push(ready("p1")));
    await press("w", { code: "KeyW", ...keys });
    await act(async () => box().blur());
    await act(async () => void document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "w", code: "KeyW", bubbles: true, cancelable: true, ...keys })));
    // The other system's modifier is a key like any other.
    await press("w", { code: "KeyW", ...(platform === "darwin" ? { ctrlKey: true } : { metaKey: true }) });
    expect([platform, bridge.fold.mock.calls.length, bridge.close.mock.calls.length]).toEqual([platform, 2, 0]);
    await act(async () => root!.unmount());
  }
});

/** A file of `bytes` as the system hands it to the box, read through its stream as a browser's is. */
function systemFile(name: string, bytes: number[]): File {
  const file = new File([new Uint8Array(bytes)], name);
  file.stream = () => new NodeBlob([new Uint8Array(bytes)]).stream() as ReadableStream<Uint8Array<ArrayBuffer>>;
  return file;
}
const tiles = () => [...document.querySelectorAll("[data-desk-composer-frame] [data-desk-attachment]")].map((tile) => [tile.getAttribute("data-desk-attachment"), tile.textContent]);

// Operator, 2026-12-18: the small window takes files as the bot room's box does.
it("takes a file by the room's paperclip and a drop on the card, and sends each with the words and the pick's picture", async () => {
  await render();
  await act(async () => push(ready("p1")));
  // The paperclip stands after 앱 붙이기, named as the room's.
  const named = (name: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].find((one) => one.getAttribute("aria-label") === name)!;
  expect(named("Picking").compareDocumentPosition(named("Attach")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const input = document.querySelector<HTMLInputElement>("[data-desk-composer] input[type=file]")!;
  Object.defineProperty(input, "files", { value: [systemFile("notes.txt", [1, 2, 3])], configurable: true });
  await act(async () => void input.dispatchEvent(new Event("change", { bubbles: true })));
  // A drop anywhere on the card lands in the box too.
  const drop = new Event("drop", { bubbles: true, cancelable: true });
  Object.defineProperty(drop, "dataTransfer", { value: { types: ["Files"], files: [systemFile("plan.md", [4])] } });
  await act(async () => void document.querySelector("[data-window-card]")!.dispatchEvent(drop));
  await vi.waitFor(() => expect(tiles().map(([state]) => state)).toEqual(["ready", "ready"]));
  expect(tiles().map(([, words]) => words)).toEqual([expect.stringContaining("notes.txt"), expect.stringContaining("plan.md")]);
  await type("이거 같이 봐 줘");
  await press("Enter");
  // The pick's picture first, then the files, staged at once and sent with the message as the room's are.
  expect((calls.staged[0] as { name: string }[]).map((one) => one.name)).toEqual(["Slack · whole app.jpg", "notes.txt", "plan.md"]);
  expect(calls.sends[0]).toMatchObject({ text: "이거 같이 봐 줘", source: "hotkey", stages: ["r-0", "r-1", "r-2"] });
  await vi.waitFor(() => expect(tiles()).toEqual([]));
});

it("sends the words with the picture and the read to the hotkey conversation on Enter, and keeps the window for the answer", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await type("이거 뭐야?");
  await press("Enter");
  expect(calls.sends).toHaveLength(1);
  expect(calls.sends[0]).toMatchObject({ bot: "hide", text: "이거 뭐야?", source: "hotkey", stages: ["r-0"] });
  expect((calls.sends[0] as { context: string }).context).toContain('"배포 몇 시?"');
  expect((calls.staged[0] as { name: string }[])[0]!.name).toBe("Slack · whole app.jpg");
  expect(bridge.endPicking).toHaveBeenCalledOnce();
  expect(bridge.close).not.toHaveBeenCalled();
  expect(box().value).toBe("");
  // The pick went with that message: the next one continues the conversation with nothing attached.
  expect(document.querySelector("[data-ask-target]")).toBeNull();
});

// Operator decision 2026-12-17 (Hide & Peek, feedback 6): the small window goes only when the operator folds or closes it.
it("sends and opens the conversation in Hide on ⌘Enter, Ctrl+Enter off macOS, leaving the window as it is", async () => {
  await render("linux");
  await act(async () => push(ready("p1")));
  await type("캘린더에 넣어줘");
  await press("Enter", { ctrlKey: true });
  expect(calls.sends[0]).toMatchObject({ text: "캘린더에 넣어줘", open: true });
  // Hide's main window is shown by the host beside the small window, which neither closes nor folds.
  expect(bridge.openHide).toHaveBeenCalledOnce();
  expect([bridge.close, bridge.fold].map((call) => call.mock.calls.length)).toEqual([0, 0]);
});

// Operator, 2026-12-17: with something picked Esc drops it and picking goes on; with nothing picked it hides the window.
it("drops the pick on Esc while picking, hides the window on the next, and keeps the words for the next press", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await type("쓰던 글");
  await press("Escape");
  expect([document.querySelector("[data-ask-target]"), bridge.close.mock.calls.length]).toEqual([null, 0]);
  await press("Escape");
  expect([bridge.pick.mock.calls.length, bridge.close.mock.calls.length, bridge.fold.mock.calls.length]).toEqual([0, 0, 1]);
  expect(bridge.openHide).not.toHaveBeenCalled();
  expect(calls.sends).toEqual([]);
  await act(async () => push(ready("p2", "KakaoTalk")));
  expect(box().value).toBe("쓰던 글");
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("KakaoTalk · whole app");
});

it("sends with no attachment once the chip's × was pressed, until the next press", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => document.querySelector<HTMLElement>("[data-ask-target-remove]")!.click());
  expect(document.querySelector("[data-ask-target]")).toBeNull();
  await type("이어서");
  await press("Enter");
  expect(calls.sends[0]).toEqual({ bot: "hide", text: "이어서", mentions: [], source: "hotkey", new_conversation: true, intent: expect.any(String) });
  expect(calls.staged).toEqual([]);
});

/** A card folded while a drag is under way, nothing picked. */
const folded = (session: string): AskUpdate => ({ session, pick: 0, icon: null, preview: null, maxHeight: 640, tail: null, height: null, picking: true, folded: true, state: "choosing", target: null, bundle: null, failure: null });
const cardShown = () => document.querySelector("[data-window-card]")!.parentElement!.classList.contains("opacity-0") === false;

// A drag under way folds the card until what it picks shows; the box keeps the keyboard and its words all along.
it("draws nothing while folded, keeps the same box and its words as it unfolds, and sends nothing meanwhile", async () => {
  useShellStore.setState({ rest: { ui_state: { theme: "light", color_theme: "neutral" } } as never });
  await render();
  await act(async () => push(folded("p1")));
  expect(cardShown()).toBe(false);
  const before = box();
  await type("ㅎ");
  await press("Enter");
  expect(calls.sends).toEqual([]);
  await act(async () => push({ ...ready("p1", "Slack", 1), state: "reading", bundle: null }));
  expect(cardShown()).toBe(true);
  // The same element: replaced, it would drop the syllable being composed.
  expect(box()).toBe(before);
  expect(document.activeElement).toBe(before);
  expect(box().value).toBe("ㅎ");
});

// Operator decision 2026-12-17: the press picks nothing; words sent before a click or a drag go alone, at once.
it("sends the words alone, with no attachment and no hint, while nothing is picked", async () => {
  await render();
  await act(async () => push({ ...folded("p1"), folded: false }));
  await type("이거 뭐야?");
  expect(document.querySelector("[data-desk-composer-hint]")).toBeNull();
  await press("Enter");
  expect(calls.sends[0]).toEqual({ bot: "hide", text: "이거 뭐야?", mentions: [], source: "hotkey", new_conversation: true, intent: expect.any(String) });
  expect(calls.staged).toEqual([]);
});

it("tells the host a press is drawn once its folded card is on the screen", async () => {
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (run: FrameRequestCallback) => frames.push(run));
  vi.stubGlobal("cancelAnimationFrame", () => undefined);
  const paint = () => act(async () => frames.splice(0).forEach((run) => run(0)));
  await render();
  await act(async () => push(folded("p1")));
  await paint();
  expect(bridge.drawn).not.toHaveBeenCalled();
  await paint();
  expect(bridge.drawn).toHaveBeenCalledExactlyOnceWith("p1");
});

it("brings a pick back with the words kept when the operator picks again after ×, and not for the same pick's late picture", async () => {
  await render();
  await act(async () => push({ ...ready("p1", "Slack", 1), state: "reading", bundle: null }));
  await type("이거 뭐야?");
  await act(async () => document.querySelector<HTMLElement>("[data-ask-target-remove]")!.click());
  await act(async () => push(ready("p1", "Slack", 1)));
  expect(document.querySelector("[data-ask-target]")).toBeNull();
  await act(async () => push(ready("p1", "KakaoTalk", 2)));
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("KakaoTalk · whole app");
  expect(box().value).toBe("이거 뭐야?");
  await press("Enter");
  expect(calls.sends).toHaveLength(1);
  expect((calls.staged[0] as { name: string }[])[0]!.name).toBe("KakaoTalk · whole app.jpg");
});

it("sends a message pressed while the pick is read once the read ends", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  expect(calls.sends).toEqual([]);
  expect(document.querySelector("[data-desk-composer-hint]")?.textContent).toBe("Sends once it is read");
  await act(async () => push(ready("p1")));
  expect(calls.sends[0]).toMatchObject({ text: "뭐야", stages: ["r-0"] });
});

// Review S1: a send waits on the pick it was pressed with; Esc, a new press or another target drops it.
it("drops a send that waited on a pick once a new press or another target took its place", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  await act(async () => push(ready("p2")));
  expect(calls.sends).toEqual([]);
  await act(async () => push({ ...ready("p3"), state: "reading", bundle: null }));
  await press("Enter");
  await act(async () => push({ ...ready("p3", "KakaoTalk", 1), state: "reading", bundle: null }));
  await act(async () => push(ready("p3", "KakaoTalk", 1)));
  expect(calls.sends).toEqual([]);
  expect(box().value).toBe("뭐야");
});

// Review S1: a send's answer leaves words typed while it was on its way.
it("keeps words typed while a send was on its way", async () => {
  let release: () => void = () => undefined;
  calls.answers.push(() => new Promise((resolve) => (release = () => resolve({ ok: true, value: { thread: 4, item: 2 } }))));
  await render();
  await act(async () => push(ready("p1")));
  await type("첫 질문");
  await press("Enter");
  await type("다음 질문");
  await act(async () => release());
  expect(box().value).toBe("다음 질문");
});

// Review S10: a send asked again after its answer was lost carries the same key; new words take a new one.
it("sends again under the same key after a lost answer, and under a new one for new words", async () => {
  calls.answers.push({ ok: false, code: "socket_closed" });
  await render();
  await act(async () => push(ready("p1")));
  await type("같은 질문");
  await press("Enter");
  await press("Enter");
  await type("다른 질문");
  await press("Enter");
  const keys = calls.sends.map((send) => (send as { intent: string }).intent);
  expect(keys[0]).toBe(keys[1]);
  expect(keys[2]).not.toBe(keys[1]);
});

// Review S7, S9: the conversation starts at the message this window sent, earlier ones left out, and the bot's
// question is answered here as a reply to that card.
it("draws the conversation from the message it sent and answers the bot's question there", async () => {
  useShellStore.setState({ deskThreads: { rows: [], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false, sources: [{ number: 4, bot: "hide", source: "hotkey", last_at_unix_ms: Date.now(), rev: 1, replies: 3, opener: { kind: "operator" }, agent: "claude", state: "done", title: "t" }] } as never });
  calls.page = {
    row: { number: 4 }, agent: "claude", model: null, effort: null, choice: {}, head: { item: 1, text: "옛 질문", mentions: [], attachments: [], at_unix_ms: 1 },
    items: [
      { kind: "user", id: 2, text: "옛 이어서", at_ms: 2, mentions: [], attachments: [] },
      { kind: "user", id: 7, text: "새 질문", at_ms: 7, mentions: [], attachments: [] },
      { kind: "ask", id: 8, question: "캘린더에 넣을까요?", choices: ["넣어 줘"], session: null, at_ms: 8, answer: null },
    ],
    more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, spawned: [], cards: [], gone_threads: [],
  };
  calls.answers.push({ ok: true, value: { thread: 4, item: 7 } });
  await render();
  await act(async () => push(ready("p1")));
  await type("새 질문");
  await press("Enter");
  await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
  const conversation = document.querySelector("[data-ask-conversation]")!;
  expect(conversation.textContent).toContain("새 질문");
  expect(conversation.textContent).not.toContain("옛");
  await act(async () => conversation.querySelector<HTMLElement>('[data-desk-ask-choice="0"]')!.click());
  expect(calls.sends.at(-1)).toEqual({ thread: 4, text: "넣어 줘", mentions: [], ask: 8, way: "choice" });
});

// Review S1: the answer to a send from before Esc and a new press touches nothing of the press in front.
it("leaves the next press's words, pick and window alone when an earlier send's answer comes late", async () => {
  let release: () => void = () => undefined;
  calls.answers.push(() => new Promise((resolve) => (release = () => resolve({ ok: true, value: { thread: 4, item: 2 } }))));
  await render();
  await act(async () => push(ready("p1")));
  await type("같은 글");
  await press("Enter", { metaKey: true });
  await act(async () => push(ready("p2", "KakaoTalk")));
  // Written anew for this press, with the same words.
  await type("");
  await type("같은 글");
  await act(async () => release());
  expect(box().value).toBe("같은 글");
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("KakaoTalk · whole app");
  expect(bridge.endPicking).not.toHaveBeenCalled();
  expect(bridge.openHide).not.toHaveBeenCalled();
});

// Verify round 1, finding 4: ⌘Enter on an empty box sends nothing, and opens the conversation drawn here in Hide.
/** The store holding the default bot's hotkey conversation #4, and its page as the core reads it. */
function withConversation() {
  useShellStore.setState({ deskThreads: { rows: [], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false, sources: [{ number: 4, bot: "hide", source: "hotkey", last_at_unix_ms: Date.now(), rev: 1, replies: 1, opener: { kind: "operator" }, agent: "claude", state: "done", wait: null, blocked: null, unread: false, title: "t", attachments: [] }] } as never });
  calls.page = {
    row: { number: 4 }, agent: "claude", model: null, effort: null, choice: {}, head: { item: 1, text: "질문", mentions: [], attachments: [], at_unix_ms: 1 },
    items: [], more: false, queued: [], queued_max: 8, queued_paused: false, queued_held: false, spawned: [], cards: [], gone_threads: [],
  };
}

it("opens the conversation in Hide on ⌘Enter with an empty box once there is one, and does nothing before", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await press("Enter", { metaKey: true });
  expect(bridge.openHide).not.toHaveBeenCalled();
  withConversation();
  // A press opened a new conversation; Hide's window hands this one to the window (`작은 창에서 이어가기`).
  await act(async () => continued(4));
  await settle();
  await press("Enter", { metaKey: true });
  expect(calls.sends).toHaveLength(0);
  // The windows come to that conversation by its number, whatever thread one shows now.
  expect(calls.opens).toEqual([{ thread: 4 }]);
  expect(bridge.openHide).toHaveBeenCalledOnce();
  expect([bridge.close, bridge.fold].map((call) => call.mock.calls.length)).toEqual([0, 0]);
});

// Review round 2, S13: a conversation no longer drawn (it left) is not opened, and a refused open keeps the window and
// says why.
it("keeps the window and says why when the conversation to open was refused", async () => {
  withConversation();
  calls.answers.push({ ok: true, value: { thread: 4, item: 1 } });
  await render();
  await act(async () => push(ready("p1")));
  await type("질문");
  await press("Enter");
  await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
  const open = vi.fn(async () => ({ ok: false, code: "thread_not_found" }));
  calls.opens = [];
  const before = bridge.close.mock.calls.length;
  // The open is refused by the core.
  const deskThreadCall = await import("../deskThreadCall");
  vi.spyOn(deskThreadCall, "callDeskThreads").mockImplementationOnce(open as never);
  await press("Enter", { metaKey: true });
  await act(async () => new Promise((resolve) => setTimeout(resolve, 0)));
  expect(open).toHaveBeenCalledWith({ open: { thread: 4 } });
  expect(bridge.openHide).not.toHaveBeenCalled();
  expect(bridge.close.mock.calls.length).toBe(before);
  expect(document.querySelector("[data-desk-composer-notice]")).not.toBeNull();
});

// Review round 2, S1, S10: another read of the same window drops a send that waited on the first; the same words and
// pick keep their key whether sent with Enter or ⌘Enter, and another pick takes a new one.
it("drops a waiting send when the same window is read again before its read ends", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  // The same window picked again: the host starts a new read under the same press and name.
  await act(async () => push({ ...ready("p1", "Slack", 1), state: "reading", bundle: null }));
  await act(async () => push(ready("p1", "Slack", 1)));
  expect(calls.sends).toEqual([]);
  expect(box().value).toBe("뭐야");
});

// A drag's start is a pick of its own, so the send that waited on the one before ends there, and one
// already on its way does not end the new pick.
it("sends nothing for the pick a drag left, and keeps the words and the new pick", async () => {
  await render();
  const dragged = (pick: number): AskUpdate => ({ ...ready("p1", "Slack", pick), state: "choosing", target: null, bundle: null, folded: true });
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  await act(async () => push(dragged(1)));
  await act(async () => push(ready("p1", "Slack", 1)));
  expect([calls.sends, box().value]).toEqual([[], "뭐야"]);
  const deskThreadCall = await import("../deskThreadCall");
  let answer!: (value: unknown) => void;
  const calling = vi.spyOn(deskThreadCall, "callDeskThreads").mockImplementation(() => new Promise((resolve) => (answer = resolve)) as never);
  for (const without of [false, true]) {
    if (without) await act(async () => document.querySelector<HTMLElement>("[data-ask-target-remove]")!.click());
    await type("뭐야");
    await press("Enter");
    await act(async () => push(dragged(without ? 5 : 3)));
    await act(async () => answer({ ok: true, value: { thread: 4, item: 9 } }));
    await act(async () => push(ready("p1", "Slack", without ? 5 : 3)));
  }
  expect(calling).toHaveBeenCalledTimes(2);
  calling.mockRestore();
  expect(bridge.endPicking).not.toHaveBeenCalled();
});

it("keys a send by its words and pick, never by Enter or ⌘Enter", async () => {
  calls.answers.push({ ok: false, code: "socket_closed" }, { ok: false, code: "socket_closed" });
  await render();
  await act(async () => push(ready("p1")));
  await type("같은 질문");
  await press("Enter");
  await press("Enter", { metaKey: true });
  await act(async () => push({ ...ready("p1", "Slack", 1), state: "reading", bundle: null }));
  await act(async () => push(ready("p1", "Slack", 1)));
  await press("Enter");
  const keys = calls.sends.map((send) => (send as { intent: string }).intent);
  expect(keys[1]).toBe(keys[0]);
  expect(keys[2]).not.toBe(keys[1]);
});

// Review round 2, S1: an answer to a send made before another pick of the same press leaves that pick's chip and the
// window alone.
it("leaves a new pick of the same press alone when an earlier send's answer comes", async () => {
  let release: () => void = () => undefined;
  calls.answers.push(() => new Promise((resolve) => (release = () => resolve({ ok: true, value: { thread: 4, item: 2 } }))));
  await render();
  await act(async () => push(ready("p1")));
  await type("첫 질문");
  await press("Enter");
  await act(async () => push({ ...ready("p1", "KakaoTalk", 1), state: "reading", bundle: null }));
  await act(async () => release());
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("KakaoTalk · whole app");
  expect(bridge.endPicking).not.toHaveBeenCalled();
});

// Review round 2, S1: the host ending the pick on its own (its Escape over the overlay) drops a waiting send and
// leaves the next press alone, before the page hears its window hide.
it("keeps a waiting send when picking ends with its pick still read, and sends it once the read ends", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null, picking: false }));
  expect(calls.sends).toEqual([]);
  expect(box().value).toBe("뭐야");
  await act(async () => push({ ...ready("p1"), picking: false }));
  expect(calls.sends[0]).toMatchObject({ text: "뭐야" });
});

// Verify round 2, finding 5: the page asks the host for a height only when it changes, since each ask moves the window.
it("asks the host for a height only when it changes", async () => {
  vi.stubGlobal("requestAnimationFrame", (run: FrameRequestCallback) => (run(0), 0));
  // The browser says the card's box changed; the card measures itself then.
  let resized: () => void = () => undefined;
  vi.stubGlobal("ResizeObserver", class { constructor(run: () => void) { resized = run; } observe() {} unobserve() {} disconnect() {} });
  const heights: number[] = [];
  bridge.setHeight = (height) => heights.push(height);
  await render();
  const page = document.querySelector<HTMLElement>("[data-window-card]")!;
  let tall = 200;
  Object.defineProperty(page, "offsetHeight", { get: () => tall });
  // Drawn smaller while it unfolds, which is not the height it asks for.
  page.getBoundingClientRect = () => ({ height: tall * 0.35 }) as DOMRect;
  resized();
  await type("한 글자씩");
  resized();
  tall = 260;
  resized();
  expect(heights.filter((height) => height === 200)).toHaveLength(1);
  expect(heights.at(-1)).toBe(260);
});

// Mission-156 round 2, node ask-window-look: the window draws Hide's appearance, and nothing before it knows it.
it("draws in Hide's own theme, and draws nothing until Hide told it", async () => {
  useShellStore.setState({ connection: "connecting", rest: null });
  await render();
  const shown = () => document.querySelector("[data-window-card]")!.parentElement!.classList.contains("opacity-0") === false;
  expect(shown()).toBe(false);
  await act(async () => useShellStore.setState({ connection: "live", rest: { ui_state: { theme: "light", color_theme: "neutral" } } as never }));
  expect(shown()).toBe(true);
  const root = document.documentElement.classList;
  expect([root.contains("light"), root.contains("dark"), root.contains("palette-hide")]).toEqual([true, false, false]);
  await act(async () => useShellStore.setState({ rest: { ui_state: { theme: "dark", color_theme: "hide" } } as never }));
  expect([root.contains("light"), root.contains("dark"), root.contains("palette-hide")]).toEqual([false, true, true]);
});

/** The default bot's hotkey conversation #4 holding `items`, as the core lists it and reads its page. */
function conversationOf(items: unknown[], queued: unknown[] = []) {
  withConversation();
  calls.page = { ...(calls.page as object), items, queued };
}
const OLD = [
  { kind: "user", id: 2, text: "지난 질문", at_ms: 2, mentions: [], attachments: [] },
  { kind: "reply", id: 3, agent: "claude", text: "지난 답", at_ms: 3, state: "done", thought_ms: null, mentions: [], missions: [] },
];
const settle = () => act(async () => new Promise((resolve) => setTimeout(resolve, 0)));

it("draws the conversation's last exchange from the press, folded or not, and keeps it on the next press", async () => {
  conversationOf([{ kind: "user", id: 1, text: "더 지난 질문", at_ms: 1, mentions: [], attachments: [] }, { ...OLD[1], id: 5 }, ...OLD]);
  await render();
  await act(async () => push({ ...ready("p1"), state: "choosing", target: null, bundle: null, folded: true }));
  await settle();
  const talk = () => document.querySelector("[data-ask-conversation]");
  expect(talk()!.textContent).toContain("지난 질문");
  expect(talk()!.textContent).toContain("지난 답");
  expect(talk()!.textContent).not.toContain("더 지난 질문");
  expect(box().placeholder).toBe("Continue the conversation");
  await act(async () => push(ready("p2")));
  expect(talk()!.textContent).toContain("지난 답");
});

it("draws the sent message as a bubble under its pick, its answer under the bot's one line, with the steps the room draws", async () => {
  const call = { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "t", title: "Bash", kind: "execute", status: "completed", rawInput: { command: "hide app read" } } };
  conversationOf([
    { kind: "user", id: 7, text: "이거 뭐야?", at_ms: 7, mentions: [], attachments: [{ name: "Slack · whole app.jpg", bytes: 3, path: "/state/attachments/6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b-0-Slack · whole app.jpg" }] },
    { kind: "reply", id: 8, agent: "claude", text: "배포 시간이에요.", at_ms: new Date(2026, 11, 22, 14, 14).getTime(), state: "done", thought_ms: 1200, lines: [call], mentions: [], missions: [] },
  ]);
  calls.answers.push({ ok: true, value: { thread: 4, item: 7 } });
  await render();
  await act(async () => push(ready("p1")));
  await type("이거 뭐야?");
  await press("Enter");
  await settle();
  const talk = document.querySelector("[data-ask-conversation]")!;
  const mine = talk.querySelector('[data-desk-message="me"]')!;
  expect(mine.querySelector("[data-ask-picked]")!.textContent).toBe("Slack · whole app");
  expect(mine.querySelector("[data-my-face], time")).toBeNull();
  // The answer is the bot's small face beside its words, with no name or time.
  const answer = talk.querySelector('[data-desk-message="bot"]')!;
  expect(answer.querySelector("[data-message-face] [data-bot-face]")).not.toBeNull();
  expect(answer.querySelector("[data-desk-message-head]")).toBeNull();
  // The call it made stands as the room's gray line.
  expect(talk.querySelector("[data-conversation-run]")).not.toBeNull();
});

// Operator 2026-12-18: the small window has no Views and Hide's window coming forward would cover what was asked over,
// so a link the conversation names goes to the default browser and a file to its default app, at once.
it("opens a link the conversation names in the default browser and a file it names in its default app", async () => {
  const page = "https://www.ydp.go.kr/kiosk";
  const file = "/Users/me/Downloads/guide.pdf";
  const opened = vi.fn();
  vi.stubGlobal("open", opened);
  bridge.probePaths = async (paths) => paths.map((path) => (path === file ? { real: path, kind: "file" as const } : null));
  // The page finds a path through the host the preload gave it, as it does in Hide's window.
  vi.stubGlobal("hideAsk", bridge);
  conversationOf([
    { kind: "reply", id: 3, agent: "claude", text: `안내문은 ${file} 에 있어요.`, at_ms: 3, state: "done", thought_ms: null, mentions: [], missions: [] },
    { kind: "user", id: 4, text: `이것도 봐 ${page}`, at_ms: 4, mentions: [], attachments: [] },
  ]);
  const talk = await goOn();
  await act(async () => talk.querySelector<HTMLElement>(`a[href="${page}"]`)!.click());
  expect(opened).toHaveBeenCalledWith(page, "_blank", "noopener,noreferrer");
  await vi.waitFor(() => expect(talk.querySelector("[data-desk-file-chip='outside']")).not.toBeNull());
  await act(async () => talk.querySelector<HTMLElement>("[data-desk-file-chip='outside']")!.click());
  expect(bridge.openPath).toHaveBeenCalledWith(file);
  expect(bridge.openHide).not.toHaveBeenCalled();
});

/** The conversation's row as the core says it. */
const rowSays = (over: object) => act(async () => useShellStore.setState(({ deskThreads }) => ({ deskThreads: { ...deskThreads, sources: deskThreads!.sources!.map((row) => ({ ...row, ...over })) } as never })));
/** A press over the conversation, its chip taken off. */
async function goOn() {
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => document.querySelector<HTMLElement>("[data-ask-target-remove]")!.click());
  await settle();
  return document.querySelector("[data-ask-conversation]")!;
}

// Review round 1, O1: the working line stands for a turn the core says is on, and a turn that was stopped has none.
it("says it is working only while the core says a turn is on", async () => {
  conversationOf([], [{ id: 9, text: "다음 질문", at_ms: 9, mentions: [] }]);
  calls.answers.push({ ok: true, value: { thread: 4, item: 9 } });
  await render();
  await rowSays({ state: "waiting" });
  await act(async () => push(ready("p1")));
  await type("다음 질문");
  await press("Enter");
  await settle();
  const talk = document.querySelector("[data-ask-conversation]")!;
  expect(talk.textContent).toContain("다음 질문");
  const line = () => talk.querySelector("[data-working-line]")?.getAttribute("data-working-line");
  expect(line()).toBe("loading");
  await rowSays({ state: "thinking" });
  expect(line()).toBe("thinking");
  await rowSays({ state: "stopped" });
  expect(line()).toBeUndefined();
});

// Review round 1, S2: an answer draws the cards it asked with, which stand before it in the page, so going on from it
// starts at them; else its own line pointed at nothing and the question could not be answered here.
it("goes on from an answer with the question it asked, or the approval, still to be answered", async () => {
  const asked = { kind: "ask", id: 3, question: "캘린더에 넣을까요?", choices: ["넣어 줘"], session: null, at_ms: 3, answer: null };
  const approval = { kind: "approval", id: 4, card: "command", command: "send-mail", folder: null, reason: null, state: "refused", options: [], chosen: null, refusal: null };
  conversationOf([OLD[0], asked, approval, { ...OLD[1], id: 5, text: "일정이 보여요.", lines: [{ kind: "item", at: 0, id: 4 }, { kind: "item", at: 0, id: 3 }] }]);
  const talk = await goOn();
  expect(talk.textContent).toContain("일정이 보여요.");
  expect(talk.textContent).toContain("send-mail");
  expect(talk.textContent).toContain("지난 질문");
  await act(async () => talk.querySelector<HTMLElement>('[data-desk-ask-choice="0"]')!.click());
  expect(calls.sends.at(-1)).toMatchObject({ thread: 4, text: "넣어 줘", ask: 3 });
});

// Review round 1, S3: a message that waited keeps the number it was accepted with and stands after a reply numbered
// later, so what follows is read by its place.
it("keeps a message that waited, and the one sent after it, after the answer it goes on from", async () => {
  const user = (id: number, text: string) => ({ kind: "user", id, text, at_ms: id, mentions: [], attachments: [] });
  conversationOf([user(2, "지난 질문"), { ...OLD[1], id: 4 }], [{ id: 3, text: "기다리던 말", at_ms: 3, mentions: [] }]);
  const talk = await goOn();
  expect(talk.textContent).toContain("지난 답");
  expect(talk.textContent).toContain("기다리던 말");
  calls.answers.push({ ok: true, value: { thread: 4, item: 5 } });
  await type("이어서");
  await press("Enter");
  conversationOf([user(2, "지난 질문"), { ...OLD[1], id: 4 }, user(3, "기다리던 말"), user(5, "이어서")]);
  await rowSays({ rev: 2 });
  await settle();
  expect([...talk.querySelectorAll('[data-desk-message="me"]')].map((one) => one.textContent)).toEqual([expect.stringContaining("지난 질문"), expect.stringContaining("기다리던 말"), expect.stringContaining("이어서")]);
});

// The page read before the send has not the message yet; one it outgrew has no such item any more.
it("draws on from the exchange it started at, and all of a page that exchange has left", async () => {
  conversationOf(OLD);
  calls.answers.push({ ok: true, value: { thread: 4, item: 7 } });
  await render();
  await act(async () => push(ready("p1")));
  await type("새 질문");
  await press("Enter");
  await settle();
  const talk = () => document.querySelector("[data-ask-conversation]")!;
  expect(talk().textContent).toContain("지난 질문");
  conversationOf([{ kind: "user", id: 40, text: "한참 뒤의 말", at_ms: 40, mentions: [], attachments: [] }, { ...OLD[1], id: 41, text: "한참 뒤의 답" }]);
  await rowSays({ rev: 2 });
  await settle();
  expect(talk().textContent).toContain("한참 뒤의 말");
  expect(talk().textContent).toContain("한참 뒤의 답");
});

// Review round 1, M2 and M4: a row with no time of its own is not `방금`, and the card ends where the host says the display does.
it("draws a notice with no head, and takes no more height than the host allows", async () => {
  conversationOf([OLD[0], { kind: "notice", id: 4, notice: "turn_failed", agent: "claude", detail: "x" }]);
  const talk = await goOn();
  expect(talk.querySelectorAll("[data-desk-message-head]")).toHaveLength(0);
  await act(async () => push({ ...ready("p2"), maxHeight: 300 }));
  expect(Number.parseFloat(document.querySelector<HTMLElement>("[data-window-card]")!.style.maxHeight)).toBe(300);
});

it("opens macOS's settings from a pick that Accessibility kept from being read", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "failed", bundle: null, failure: "permission" }));
  await act(async () => document.querySelector<HTMLElement>("[data-ask-settings]")!.click());
  expect(bridge.openSettings).toHaveBeenCalledOnce();
});

// Operator, 2026-12-15: the pick shows as the picture the press took, at once, while its text is still read.
it("shows the press's picture of the pick while its text is read and after, and still sends what was pressed meanwhile", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  const picture = () => document.querySelector<HTMLImageElement>("[data-ask-target] [data-ask-picture] img")?.src;
  expect(picture()).toBeUndefined();
  await type("뭐야");
  await press("Enter");
  // The picture comes in under the same pick, which the waiting send keeps.
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null, preview: bundle.image, icon: "data:image/png;base64,aWNvbg==" }));
  expect(picture()).toBe(`data:image/jpeg;base64,${btoa("jpeg")}`);
  expect(document.querySelector("[data-ask-target-detail]")!.textContent).toBe("Reading");
  expect(document.querySelector<HTMLImageElement>("[data-ask-target-icon]")!.src).toContain("aWNvbg==");
  expect(calls.sends).toEqual([]);
  await act(async () => push(ready("p1")));
  expect(calls.sends[0]).toMatchObject({ text: "뭐야", stages: ["r-0"] });
});

it("names a pick that had no picture, in the box and over the message it went with", async () => {
  conversationOf([{ kind: "user", id: 7, text: "요약해 줘", at_ms: 7, mentions: [], attachments: [] }]);
  calls.answers.push({ ok: true, value: { thread: 4, item: 7 } });
  await render();
  await act(async () => push({ ...ready("p1"), bundle: { ...bundle, image: null, completeness: { ...bundle.completeness, image: "failed" } } }));
  expect(document.querySelector("[data-ask-picture]")).toBeNull();
  expect(document.querySelector("[data-ask-target]")!.textContent).toBe("Slack · whole app");
  await type("요약해 줘");
  await press("Enter");
  await settle();
  expect(document.querySelector('[data-desk-message="me"] [data-ask-picked]')!.textContent).toBe("Slack · whole app");
});

// The card's head moves the window by its handle, ↗ opens as ⌘Enter does and leaves the window, – folds it into its
// pill and × closes it; the box is the bot room's own with its agent bar, and the keys stand under it.
it("moves the window by its handle alone, names its conversation, opens with ↗ as ⌘Enter does and folds with –", async () => {
  withConversation();
  calls.answers.push({ ok: true, value: { thread: 4, item: 1 } });
  await render();
  await act(async () => push(ready("p1")));
  const head = document.querySelector<HTMLElement>("[data-ask-handle]")!;
  const open = document.querySelector<HTMLButtonElement>("[data-ask-open]")!;
  await act(async () => {
    head.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    head.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    open.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  });
  expect(bridge.move.mock.calls).toEqual([["start"], ["end"]]);
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("t");
  await type("질문");
  expect(open.disabled).toBe(false);
  await act(async () => open.click());
  await settle();
  expect(calls.sends).toEqual([expect.objectContaining({ text: "질문", open: true })]);
  expect(bridge.openHide).toHaveBeenCalled();
  expect([bridge.close, bridge.fold].map((call) => call.mock.calls.length)).toEqual([0, 0]);
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-fold]")!.click());
  expect([bridge.close, bridge.fold].map((call) => call.mock.calls.length)).toEqual([0, 1]);
  // The head holds its four buttons in this order, and no ×: – and Esc fold the window.
  expect([...document.querySelectorAll("[data-ask-handle] button")].map((button) => button.getAttribute("aria-label"))).toEqual(["Past conversations", "New conversation", "Open in Hide", "Fold"]);
});

it("is the bot room's box with 앱 붙이기, its paperclip and its agent bar over the default bot's own settings, with no mentions and no keys under it", async () => {
  const claude = { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "", models: [], efforts: [] };
  const codex = { ...claude, id: "codex", label: "Codex" };
  useShellStore.setState({ desk: { selection: { agent: "claude", model: null, effort: null }, agents: [claude, codex], bots: [{ id: "hide", selection: { agent: "codex", model: null, effort: null } }] } as never });
  await render();
  await act(async () => push(ready("p1")));
  expect(document.querySelector("[data-desk-agent-bar] [data-desk-bar='agent']")?.textContent).toContain("Codex");
  // The bot's own agent, which the hotkey conversation runs on, stands before the box's pick for the room's next post.
  await act(async () => useShellStore.setState({ desk: { selection: { agent: "claude", model: null, effort: null }, agents: [claude, codex], bots: [{ id: "hide", agent: "claude", model: null, effort: null, selection: { agent: "codex", model: null, effort: null } }] } as never }));
  expect(document.querySelector("[data-desk-agent-bar] [data-desk-bar='agent']")?.textContent).toContain("Claude Code");
  expect(document.querySelector("[data-desk-composer-attach]")).not.toBeNull();
  // 앱 붙이기 is an icon in the paperclip's place, named by its label (operator option A, 2026-12-18); picking is on, so it
  // stands pressed, named for picking, and turns it off; no keys stand under the box (operator, 2026-12-18).
  const button = (name: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].find((one) => one.getAttribute("aria-label") === name) ?? null;
  const attach = button("Picking")!;
  expect([attach.getAttribute("aria-pressed"), attach.textContent]).toEqual(["true", ""]);
  expect(document.querySelector("[data-window-card] > div")!.className).toContain("border-primary");
  await act(async () => attach.click());
  expect(bridge.pick).toHaveBeenCalledOnce();
  expect(document.querySelector("[data-ask-keys]")).toBeNull();
  await act(async () => push({ ...ready("p1"), picking: false }));
  expect([button("Attach app")?.getAttribute("aria-pressed"), button("Picking")]).toEqual(["false", null]);
  expect(document.querySelector("[data-desk-composer-send]")).not.toBeNull();
});

it("tells the host whether the hotkey conversation works and what it does, asks or holds an unread answer, on each change", async () => {
  withConversation();
  await render();
  await act(async () => push(ready("p1")));
  expect(bridge.activity).toHaveBeenLastCalledWith({ working: false, doing: null, asking: null, unread: false, thread: 4, about: null, talking: true });
  await act(async () => useShellStore.setState({ deskLive: { threads: { "4": { text: "", lines: [], lines_cut: 0, mentions: [], missions: [] } } } as never }));
  expect(bridge.activity).toHaveBeenLastCalledWith({ working: true, doing: "Thinking", asking: null, unread: false, thread: 4, about: null, talking: true });
  const section = useShellStore.getState().deskThreads!;
  await act(async () => useShellStore.setState({ deskThreads: { ...section, asks: [{ id: "desk:4:9", thread: 4, title: "t", since_unix_ms: 1, ask: { kind: "bot", line: "" } }] } as never }));
  expect(bridge.activity).toHaveBeenLastCalledWith({ working: true, doing: null, asking: "desk:4:9", unread: false, thread: 4, about: 4, talking: true });
  // The answer ended unread: the pill says so until it is read.
  await act(async () => useShellStore.setState({ deskLive: { threads: {} } as never, deskThreads: { ...section, asks: [], sources: (section.sources ?? []).map((row) => ({ ...row, unread: true })) } as never }));
  expect(bridge.activity).toHaveBeenLastCalledWith({ working: false, doing: null, asking: null, unread: true, thread: 4, about: 4, talking: true });
  const told = bridge.activity.mock.calls.length;
  await act(async () => useShellStore.setState({ connection: "live" }));
  expect(bridge.activity.mock.calls.length).toBe(told);
  // Its list of past conversations in the conversation's place shows none, so the screen mini asks for it (review S2);
  // Hide still speaks of the one that answered.
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-history]")!.click());
  expect(bridge.activity).toHaveBeenLastCalledWith({ working: false, doing: null, asking: null, unread: true, thread: null, about: 4, talking: true });
  // A new conversation is chosen in none yet: the size chosen by the window's edges stands at its height only with one.
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-new]")!.click());
  expect(bridge.activity).toHaveBeenLastCalledWith(expect.objectContaining({ thread: null, talking: false }));
});

/** What the host says once it brought the window back from its pill: its press with no pick (`AskHost.back`). */
const cameBack = (session: string): AskUpdate => ({ ...ready(session), state: "choosing", target: null, bundle: null, picking: false });

// Operator, 2026-12-18: the words a stop gives back come back to the box of the conversation they were sent from, here
// the small window's, before what was typed since, as in the room.
it("takes the words a stop gives back into its own box, before what was typed since", async () => {
  withConversation();
  await render();
  await act(async () => push(cameBack("p1")));
  await act(async () => useShellStore.setState({ deskLive: { threads: { "4": { text: "", lines: [], lines_cut: 0, mentions: [], missions: [] } } } as never }));
  await type("이어서");
  calls.back = { text: "질문", mentions: [], kept: [] };
  await act(async () => document.querySelector<HTMLButtonElement>("[data-desk-composer-stop]")!.click());
  expect(box().value).toBe("질문\n이어서");
  expect(Object.keys(useUiStore.getState().deskBoxes)).toEqual([]);
});

// Operator, 2026-12-22: a message ■ took back is out of its conversation, so its files come back with it, and a new
// conversation that held only that message is gone: the window is on a new one again, its words and files in the box.
it("is on a new conversation with the words and files back when ■ took its only message, and sends them again", async () => {
  withConversation();
  await render();
  await act(async () => push(cameBack("p1")));
  await act(async () => useShellStore.setState({ deskLive: { threads: { "4": { text: "", lines: [], lines_cut: 0, mentions: [], missions: [] } } } as never }));
  calls.back = { text: "질문", mentions: [], kept: [{ name: "a.md", bytes: 1, path: "/p/a.md" }] };
  calls.gone = true;
  await act(async () => document.querySelector<HTMLButtonElement>("[data-desk-composer-stop]")!.click());
  await act(async () => useShellStore.setState({ deskLive: null, deskThreads: { ...useShellStore.getState().deskThreads!, sources: [] } as never }));
  expect(box().value).toBe("질문");
  expect(document.querySelector("[data-desk-attachment-remove='a.md']")).not.toBeNull();
  expect(Object.keys(useUiStore.getState().deskBoxes)).toEqual([]);
  await act(async () => document.querySelector<HTMLButtonElement>("[data-desk-composer-send]")!.click());
  expect(calls.sends.at(-1)).toMatchObject({ text: "질문", new_conversation: true, kept: ["/p/a.md"] });
  expect(document.querySelector("[data-desk-attachment-remove='a.md']")).toBeNull();
});

// Operator, 2026-12-18: Esc in a floating window reads as "put it away", and putting it away must never cost the work:
// only the box's ■ stops the bot, and Esc hides the window wherever the keyboard is, answering or not.
it("stops the answer on ■ alone, and folds the window on Esc from the box or elsewhere, the work going on", async () => {
  withConversation();
  await render();
  await act(async () => push(cameBack("p1")));
  expect(document.querySelector("[data-desk-composer-stop]")).toBeNull();
  await act(async () => useShellStore.setState({ deskLive: { threads: { "4": { text: "", lines: [], lines_cut: 0, mentions: [], missions: [] } } } as never }));
  // ■ stands in send's place, the room's own, with no `esc` beside it.
  expect([document.querySelector("[data-desk-composer-send]"), document.querySelector("[data-desk-composer-esc]")]).toEqual([null, null]);
  await act(async () => document.querySelector<HTMLButtonElement>("[data-desk-composer-stop]")!.click());
  expect(calls.stops).toEqual([{ thread: 4 }]);
  // Esc with the caret in the box while the bot answers: the window folds, nothing stops.
  await press("Escape");
  expect([calls.stops.length, bridge.fold.mock.calls.length, bridge.close.mock.calls.length]).toEqual([1, 1, 0]);
  // The conversation pressed: the keyboard left the box, and Esc folds the window all the same.
  await act(async () => box().blur());
  await act(async () => void document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));
  // Idle, the same.
  await act(async () => useShellStore.setState({ deskLive: { threads: {} } as never }));
  await press("Escape");
  expect([calls.stops.length, bridge.fold.mock.calls.length, bridge.close.mock.calls.length]).toEqual([1, 3, 0]);
});

it("takes what went out of the box wherever the window is when the answer comes, so ↗ sends nothing again, and keeps words written since", async () => {
  withConversation();
  const answers: ((value: unknown) => void)[] = [];
  const later = () => new Promise((resolve) => answers.push(resolve));
  const taken = { ok: true, value: { thread: 4, item: 1 } };
  calls.answers.push(later, later, later);
  await render();
  await act(async () => push(ready("p1")));
  await type("질문");
  await press("Enter");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-fold]")!.click());
  // Back from the pill before the core took it: the words went with the press.
  await act(async () => push(cameBack("p1")));
  expect(box().value).toBe("");
  await act(async () => answers[0]!(taken));
  await settle();
  expect(box().value).toBe("");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-open]")!.click());
  await settle();
  expect(calls.sends).toHaveLength(1);
  expect(calls.opens).toEqual([{ thread: 4 }]);
  // Back, and written in before the answer: those words are the next message's.
  await act(async () => push(ready("p2")));
  await type("둘째");
  await press("Enter");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-fold]")!.click());
  await act(async () => push(cameBack("p2")));
  await type("셋째");
  await act(async () => answers[1]!(taken));
  await settle();
  expect(box().value).toBe("셋째");
  // Refused after it came back: the words are there again, before those typed since, and the box says why.
  await press("Enter");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-fold]")!.click());
  await act(async () => push(cameBack("p2")));
  await type("넷째");
  await act(async () => answers[2]!({ ok: false, code: "queue_full" }));
  await settle();
  expect(box().value).toBe("셋째\n넷째");
  expect(document.querySelector("[data-desk-composer-notice]")?.textContent).toBeTruthy();
});

it("gives a refused send's words back to its own conversation, not the one shown since", async () => {
  withConversation();
  let answer: (value: unknown) => void = () => undefined;
  calls.answers.push(() => new Promise((resolve) => { answer = resolve; }));
  await render();
  await act(async () => push(ready("p1")));
  await type("질문");
  await press("Enter");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-new]")!.click());
  await type("다른 말");
  await act(async () => answer({ ok: false, code: "queue_full" }));
  await settle();
  expect(box().value).toBe("다른 말");
  expect(Object.values(useUiStore.getState().deskBoxes).map((one) => one.draft.text)).toEqual(["질문"]);
});

it("gives the words back when its picture cannot be staged again after Hide let the first staging go", async () => {
  withConversation();
  calls.answers.push({ ok: false, code: "unknown_stage" });
  calls.stagings = 1;
  await render();
  await act(async () => push(ready("p1")));
  await type("질문");
  await press("Enter");
  await settle();
  expect([calls.staged.length, box().value]).toEqual([2, "질문"]);
});

it("keeps the conversation's agent open until the words it was opened for are taken", async () => {
  withConversation();
  let answer: (value: unknown) => void = () => undefined;
  calls.answers.push(() => new Promise((resolve) => { answer = resolve; }));
  await render();
  await act(async () => push(ready("p1")));
  await type("질문");
  await press("Enter");
  expect(box().value).toBe("");
  expect(told("desk_typing")).toEqual([{ thread: 4, typing: true }]);
  await act(async () => answer({ ok: true, value: { thread: 4, item: 1 } }));
  await settle();
  expect(told("desk_typing").at(-1)).toEqual({ thread: 4, typing: false });
});

it("opens the hotkey conversation's agent ahead once words are typed, and lets it go when the box empties or the window hides", async () => {
  withConversation();
  await render();
  await act(async () => push(ready("p1")));
  const told = () => calls.dispatched.filter((event) => (event as { kind: string }).kind === "desk_typing").map((event) => (event as { payload: unknown }).payload);
  await type("질");
  expect(told()).toEqual([{ thread: 4, typing: true }]);
  await type("");
  expect(told().at(-1)).toEqual({ thread: 4, typing: false });
  await type("다시");
  Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
  await act(async () => document.dispatchEvent(new Event("visibilitychange")));
  expect(told().at(-1)).toEqual({ thread: 4, typing: false });
  Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
});

/** Two agents, Claude running the bot and Codex beside it. */
function twoAgents() {
  const claude = { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "", models: [{ id: "m1", label: "One" }, { id: "m2", label: "Two" }], efforts: [] };
  const codex = { ...claude, id: "codex", label: "Codex", model_list: "idle", models: [] };
  useShellStore.setState({ desk: { selection: { agent: "claude", model: null, effort: null }, agents: [claude, codex], bots: [{ id: "hide", agent: "claude", model: null, effort: null, selection: { agent: "claude", model: null, effort: null } }] } as never });
}
const bar = () => document.querySelector<HTMLElement>("[data-desk-agent-bar] [data-desk-bar='agent']")!;
/** Another agent chosen in the bar, as a press on its line. */
async function choose(label: string) {
  // The press gives the box the keyboard on its next frame, which would close a menu opened before it.
  await act(async () => new Promise((resolve) => requestAnimationFrame(() => resolve(undefined))));
  bar().focus();
  await act(async () => bar().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
  await act(async () => document.body.querySelector<HTMLElement>(`[data-desk-agent-line='${label}/default']`)!.click());
  // The core keeps it as the conversation's own, which the next read says.
  if (calls.page) calls.page = { ...(calls.page as object), next: { agent: label, model: null, effort: null, profile: null } };
}
const picks = () => calls.sends.map((one) => (one as { pick?: { agent: string } }).pick?.agent);
const told = (kind: string) => calls.dispatched.filter((event) => (event as { kind: string }).kind === kind).map((event) => (event as { payload: unknown }).payload);

it("requests the hotkey conversation's models without sending or changing the room", async () => {
  withConversation();
  twoAgents();
  calls.page = { ...(calls.page as object), next: { agent: "codex", model: null, effort: null, profile: null } };
  await render();
  await act(async () => push(ready("p1")));
  await settle();
  const model = document.querySelector<HTMLElement>("[data-desk-bar=model]")!;
  await act(async () => model.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
  expect(told("desk_models")).toEqual([]);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-model-list] [role=menuitem]")!.click());
  expect(told("desk_models")).toEqual([{ agent: "codex", profile: null }]);
  expect(told("desk_select")).toEqual([]);
  expect(calls.sends).toEqual([]);
});

it("shows the hotkey conversation's own choice in its bar and sends it with the message, never touching the bot or the room", async () => {
  withConversation();
  twoAgents();
  calls.page = { ...(calls.page as object), next: { agent: "codex", model: null, effort: null, profile: null } };
  await render();
  await act(async () => push(ready("p1")));
  await settle();
  expect(bar().textContent).toContain("Codex");
  await type("질문");
  await press("Enter");
  await settle();
  expect(calls.sends).toEqual([expect.objectContaining({ text: "질문", pick: { agent: "codex", model: null, effort: null, profile: null } })]);
  expect(calls.sends.some((one) => "bot_edit" in (one as object))).toBe(false);
  expect(told("desk_select")).toEqual([]);
});

it("sends each message to what the bar showed at Enter: the agent it ran on when the choice moved while the pick was read, and one just chosen before the core said so", async () => {
  withConversation();
  twoAgents();
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await settle();
  // Nothing was ever chosen here: Enter on what the conversation runs on, and the conversation's choice moves while
  // the pick is still read (chosen in another window).
  expect(bar().textContent).toContain("Claude Code");
  await type("첫째");
  await press("Enter");
  calls.page = { ...(calls.page as object), next: { agent: "codex", model: null, effort: null, profile: null } };
  await rowSays({ rev: 2 });
  await settle();
  expect(bar().textContent).toContain("Codex");
  await act(async () => push(ready("p1")));
  await settle();
  expect(picks()).toEqual(["claude"]);
  // Chosen here, and sent before the core's word comes back: where the bar shows.
  await choose("claude");
  calls.page = { ...(calls.page as object), next: { agent: "codex", model: null, effort: null, profile: null } };
  expect(bar().textContent).toContain("Claude Code");
  await type("둘째");
  await press("Enter");
  await settle();
  expect(picks()).toEqual(["claude", "claude"]);
  expect(told("desk_select")).toEqual([{ thread: 4, agent: "claude", model: null, effort: null, profile: "default" }]);
});

it("keeps a choice made before the conversation exists, for the messages after its first", async () => {
  withConversation();
  const { deskThreads } = useShellStore.getState();
  useShellStore.setState({ deskThreads: { ...deskThreads, sources: [] } as never });
  twoAgents();
  await render();
  await act(async () => push(ready("p1")));
  await type("첫째");
  await press("Enter");
  await settle();
  // Its first message went, and its row has not come in yet.
  await choose("codex");
  expect(told("desk_select")).toEqual([]);
  await act(async () => useShellStore.setState({ deskThreads }));
  await settle();
  // The conversation is there now, and is told.
  expect(told("desk_select")).toEqual([expect.objectContaining({ thread: 4, agent: "codex" })]);
  expect(bar().textContent).toContain("Codex");
  await type("둘째");
  await press("Enter");
  await settle();
  expect(picks()).toEqual(["claude", "codex"]);
});

it("opens no agent ahead while the bar shows another than the conversation runs on, and none once the window hid", async () => {
  withConversation();
  twoAgents();
  const seen = async (value: string) => {
    Object.defineProperty(document, "visibilityState", { value, configurable: true });
    await act(async () => document.dispatchEvent(new Event("visibilitychange")));
  };
  await render();
  await act(async () => push(ready("p1")));
  await settle();
  await choose("codex");
  await type("질");
  await seen("hidden");
  expect(told("desk_typing")).toEqual([]);
  await seen("visible");
  await settle();
  expect(told("desk_typing")).toEqual([]);
  // Back on the agent it runs on, with the words still there: opened, and let go as the window hides.
  await choose("claude");
  expect(told("desk_typing")).toEqual([{ thread: 4, typing: true }]);
  await seen("hidden");
  expect(told("desk_typing").at(-1)).toEqual({ thread: 4, typing: false });
  await seen("visible");
});

// A message its agent cannot take now (signed out here) waits on the conversation: the window says so under the box, in
// the room's words, and opens the conversation in Hide, where the room offers the fix, so nothing waits unseen.
it("says under the box that its conversation waits for its agent, and opens it in Hide from there", async () => {
  withConversation();
  const state = useShellStore.getState().deskThreads!;
  useShellStore.setState({ deskThreads: { ...state, sources: (state.sources ?? []).map((row) => ({ ...row, state: "stopped", blocked: "signed_out" })) } as never });
  await render();
  await act(async () => push(ready("p1")));
  const line = document.querySelector("[data-ask-held-open]")?.parentElement;
  expect(line?.textContent).toContain("Claude Code is signed out · what you write goes once you sign in");
  await act(async () => (document.querySelector("[data-ask-held-open]") as HTMLButtonElement).click());
  expect(calls.opens).toEqual([{ thread: 4 }]);
  expect(bridge.openHide).toHaveBeenCalledOnce();
  expect(bridge.close).not.toHaveBeenCalled();
});

it("says nothing of a wait while its conversation's agent takes its messages", async () => {
  withConversation();
  await render();
  await act(async () => push(ready("p1")));
  expect(document.querySelector("[data-ask-held-open]")).toBeNull();
});

// Loaded ahead at the app's start, the page can hear of its conversation (on Claude Code) before Hide lists that agent:
// it still draws, with no agent named in its bar, so the first press is drawn; the bar names it once it is listed.
it("draws a press while its conversation's agent is not listed yet, and names the agent once it is", async () => {
  withConversation();
  useShellStore.setState({ desk: { selection: { agent: null, model: null, effort: null }, agents: [], bots: [] } as never });
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  expect(box()).not.toBeNull();
  expect(bridge.drawn).toHaveBeenCalledWith("p1");
  const claude = { id: "claude", label: "Claude Code", state: "ready", signed_in: true, models: [], efforts: [] };
  await act(async () => useShellStore.setState({ desk: { selection: { agent: null, model: null, effort: null }, agents: [claude], bots: [] } as never }));
  expect(document.body.textContent).toContain("Claude Code");
});

// Operator decision 2026-12-17 (Doop `Hide & Peek 작은 창 · 이어지는 흐름`): a bot keeps many Hide & Peek conversations.
it("starts a new conversation on + and ⌘N with a line back to the one before, and continues one picked from the clock's list", async () => {
  withConversation();
  calls.answers.push({ ok: true, value: { thread: 9, item: 2 } });
  await render();
  await act(async () => push(ready("p1")));
  // Moved within 30 minutes: the press continues it.
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("t");
  await press("n", { metaKey: true });
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("New conversation");
  expect(document.querySelector("[data-ask-conversation]")).toBeNull();
  expect(document.querySelector("[data-ask-previous]")?.textContent).toContain("Just now");
  await type("새 질문");
  await press("Enter");
  await settle();
  expect(calls.sends[0]).toMatchObject({ text: "새 질문", new_conversation: true });
  expect(calls.sends[0]).not.toHaveProperty("thread");
  // The clock lists the conversations; a press continues one, which the next message goes to.
  // A list its cap cut says how many older ones it left out (review O7).
  await act(async () => useShellStore.setState({ deskThreads: { ...useShellStore.getState().deskThreads!, sources_more: { hide: 3 } } as never }));
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-history]")!.click());
  expect(document.querySelectorAll("[data-ask-history-row]")).toHaveLength(1);
  expect(document.querySelector("[data-ask-history-more]")?.textContent).toBe("3 older conversations left this list");
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-history-row='4']")!.click());
  expect(document.querySelector("[data-ask-history-list]")).toBeNull();
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("t");
  calls.answers.push({ ok: true, value: { thread: 4, item: 3 } });
  await type("이어서");
  await press("Enter");
  await settle();
  expect(calls.sends[1]).toMatchObject({ text: "이어서", thread: 4 });
  expect(calls.sends[1]).not.toHaveProperty("new_conversation");
});

it("opens a new conversation at a press when the last one moved more than 30 minutes ago, with a line back to it", async () => {
  withConversation();
  useShellStore.setState(({ deskThreads }) => ({ deskThreads: { ...deskThreads!, sources: deskThreads!.sources!.map((row) => ({ ...row, last_at_unix_ms: Date.now() - 2 * 60 * 60_000 })) } }));
  await render();
  await act(async () => push(ready("p1")));
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("New conversation");
  const back = document.querySelector<HTMLButtonElement>("[data-ask-previous='4']")!;
  expect(back.textContent).toContain("Earlier conversation");
  await act(async () => back.click());
  expect(document.querySelector("[data-ask-talk-title]")!.textContent).toBe("t");
  expect(document.querySelector("[data-ask-previous]")).toBeNull();
});

// Operator, 2026-12-18: sized by its edges away from the desk Hide, and standing at the height chosen.
it("is sized by its outer edges away from Hide, and stands at the height the operator chose", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), tail: { side: "down", x: 340 } }));
  const grabs = () => [...document.querySelectorAll("[data-window-grab]")].map((one) => one.getAttribute("data-window-grab"));
  expect(grabs()).toEqual(["left", "top", "top-left"]);
  const corner = document.querySelector<HTMLElement>('[data-window-grab="top-left"]')!;
  await act(async () => {
    corner.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    corner.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
  });
  expect(bridge.resize.mock.calls).toEqual([["start", "top-left"], ["end", "top-left"]]);
  // The height the operator chose, which the card takes as its own.
  const chosen = 480;
  await act(async () => push({ ...ready("p1"), tail: { side: "up", x: 340 }, height: chosen }));
  expect(grabs()).toEqual(["left", "bottom", "bottom-left"]);
  expect(document.querySelector<HTMLElement>("[data-window-card]")!.style.height).toBe(`${chosen}px`);
});

it("closes the list of past conversations on Esc before anything else, and keeps the window", async () => {
  withConversation();
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => document.querySelector<HTMLButtonElement>("[data-ask-history]")!.click());
  expect(document.querySelector("[data-ask-history-list]")).not.toBeNull();
  await press("Escape");
  expect(document.querySelector("[data-ask-history-list]")).toBeNull();
  // The pick still stands: Esc took the list alone.
  expect(document.querySelector("[data-ask-target]")).not.toBeNull();
  expect([bridge.close, bridge.fold].map((call) => call.mock.calls.length)).toEqual([0, 0]);
});

it("dictates in its box as the room's does: the desktop's chord listens, ↵ fills the box unsent, esc cancels and keeps the window", async () => {
  // The small window is a desktop page: its preload gives it `hideAsk`, so it reads the desktop's chord.
  vi.stubGlobal("hideAsk", bridge);
  // jsdom lays nothing out: the words just filled are measured as no rects.
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 1 } }));
  expect(document.querySelector("[data-voice-button]")).not.toBeNull();
  const voice = () => (calls.dispatched as { kind: string }[]).map((event) => event.kind).filter((kind) => kind.startsWith("voice_"));
  expect(voice()).toEqual(["voice_model_read"]);
  await type("이 에러");
  await press("KeyS", { code: "KeyS", metaKey: true, shiftKey: true });
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  const session = useVoiceStore.getState().session!;
  expect(session).toMatchObject({ box: "ask", phase: "listening" });
  await act(async () => receiveVoiceFrame({ type: "voice_phrase", payload: { session: session.id, index: 0, text: "무슨 뜻이야" } }));
  expect(document.querySelector("[data-voice-words]")!.textContent).toBe("무슨 뜻이야");
  const frame = document.querySelector<HTMLElement>("[data-desk-composer-frame]")!;
  await act(async () => {
    frame.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await new Promise((done) => setTimeout(done, 0));
  });
  await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session: session.id, text: "무슨 뜻이야", capped: false } }));
  expect(box().value).toBe("이 에러 무슨 뜻이야");
  expect(calls.sends).toEqual([]);
  // The chord again, then esc: the box keeps its words and the window stays.
  await press("KeyS", { code: "KeyS", metaKey: true, shiftKey: true });
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  expect(useVoiceStore.getState().session?.phase).toBe("listening");
  await act(async () => {
    document.querySelector<HTMLElement>("[data-desk-composer-frame]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  expect(useVoiceStore.getState().session).toBeNull();
  expect(box().value).toBe("이 에러 무슨 뜻이야");
  expect(bridge.close).not.toHaveBeenCalled();
  expect(voice()).toEqual(["voice_model_read", "voice_start", "voice_stop", "voice_start", "voice_cancel"]);
});
