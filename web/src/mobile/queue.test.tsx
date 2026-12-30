// @vitest-environment jsdom
// The waiting line on the phone (PRD desk-queue D-11, B32, B33): a computer whose hello says `queue` sends the open detail's
// waiting words, takes ✕, 보내기, 이어 보내기, 모두 지우기 and 되돌리기 on them, and ■ while the agent works; one before it shows neither.
// And the words just sent, which stand in the conversation or that line from the press until the computer shows them (mission-186).
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { answersPing, freshPage, importPhoneApp, openOverBox, pageRoot, pairOn, phoneScreen, readable } from "./testPage";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

importPhoneApp();

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    if (!answersPing(this, data)) this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

function agent(over: Partial<PhoneAgent> = {}): PhoneAgent {
  return { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "리뷰 반영", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, ...over };
}

/** A phone paired and connected to a fake hided whose hello carries `hello`, with one agent listed and its detail open. */
async function openDetail(hello: Partial<Extract<ServerFrame, { type: "hello" }>>, listed = agent()) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  // In the document, so a click on send submits its form as a finger's does.
  document.body.append(container);
  const root = pageRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", ...hello });
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  // Its row stands in 쉬는 중, on the 에이전트 tab (mission-131).
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  const field = () => container.querySelector<HTMLInputElement | HTMLTextAreaElement>("[data-phone-reply]")!;
  const type = (text: string) =>
    act(async () => {
      const element = field();
      const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(prototype, "value")!.set!.call(element, text);
      element.dispatchEvent(new Event("input", { bubbles: true }));
    });
  // The page is not attached to a document here, so a click on Send does not submit its form by itself.
  const submit = () => act(async () => field().form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  const inputs = () => socket.sent.filter((message) => message.type === "input");
  const send = () => container.querySelector<HTMLButtonElement>("[data-phone-send]")!;
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
      container.remove();
    });
  return { container, socket, serve, field, type, submit, inputs, send, unmount };
}

// The conversation is the desktop's (`ThreadView`), which draws the rows its viewport reaches: a test window lays out none, so
// it is given one, as the desktop's conversation tests give it.
beforeEach(() => {
  watchResizes();
  layOutConversation();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const working = agent({ status_code: "working" });
const line = (id: number, text: string) => ({ id, text, files: [], sending: false });

it("waits a reply sent while the agent works over the bar, takes ✕ on a line, and stops the turn with ■", async () => {
  const { container, socket, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true, queue: true }, working);
  // ■ stands beside send while the agent works; send puts the words in the line.
  expect(container.querySelector("[data-phone-stop]")).not.toBeNull();
  expect(send().disabled).toBe(true);
  await type("테스트도 같이 돌려 줘");
  expect(send().disabled).toBe(false);
  await act(async () => send().click());
  const [reply] = inputs();
  expect(reply).toMatchObject({ text: "테스트도 같이 돌려 줘" });
  await serve({ type: "input_result", request_id: reply!.request_id as string, ok: true, reason: null, queued: true });
  expect(field().value).toBe("");
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(3, "테스트도 같이 돌려 줘")], max: 8, full: false } });
  expect(container.querySelector("[data-phone-queue='waiting']")?.textContent).toContain("Waiting · 1");
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(3, "테스트도 같이 돌려 줘")], max: 8, full: false, halted: true } });
  expect(container.querySelector("[data-phone-queue-halted]")?.textContent).toBe("Goes when the mission goes on");
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-remove='3']")!.click());
  expect(socket.sent.filter((message) => message.type === "queue")).toEqual([expect.objectContaining({ device_id: "local", pane_id: "w1:p1", action: "remove", id: 3 })]);

  await act(async () => container.querySelector<HTMLElement>("[data-phone-stop]")!.click());
  const stop = inputs().at(-1)!;
  expect(stop).toMatchObject({ device_id: "local", pane_id: "w1:p1", interrupt: true });
  // Until it is answered ■ is drawn taken, and another press is the same stop.
  expect(container.querySelector("[data-phone-stop]")!.getAttribute("aria-pressed")).toBe("true");
  await act(async () => container.querySelector<HTMLElement>("[data-phone-stop]")!.click());
  expect(inputs().filter((one) => one.interrupt)).toHaveLength(1);
  // Between the press and the keys the agent asked something: nothing was typed, and the bar says why.
  await serve({ type: "input_result", request_id: stop.request_id as string, ok: false, reason: "agent_asking" });
  expect(container.querySelector("[data-phone-input-error]")?.textContent).toBe("The agent is asking something: answer it first");
  expect(container.querySelector("[data-phone-stop]")!.getAttribute("aria-pressed")).toBeNull();
  await unmount();
});

it("offers 모두 지우기, 이어 보내기 and each line's 보내기 once paused, 보내기 waiting while the agent works, and 되돌리기 after a clear", async () => {
  const { container, socket, serve, unmount } = await openDetail({ answer: true, queue: true }, working);
  const queues = () => socket.sent.filter((message) => message.type === "queue").map(({ action, id }) => ({ action, id }));
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "paused", lines: [line(1, "하나"), line(2, "둘")], max: 8, full: false } });
  expect(container.querySelector("[data-phone-queue='paused']")?.textContent).toContain("Paused · 2");
  expect(container.querySelector("[data-phone-queue-later]")?.textContent).toBe("You can send it once the work ends");
  expect(container.querySelector<HTMLButtonElement>("[data-phone-queue-send='1']")!.disabled).toBe(true);
  // The agent rests: a line's 보내기 goes.
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...agent() }] }], devices: [], interface_language: "en", color_theme: null });
  expect(container.querySelector("[data-phone-queue-later]")).toBeNull();
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-send='2']")!.click());
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-resume]")!.click());
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-clear]")!.click());
  expect(queues()).toEqual([{ action: "send", id: 2 }, { action: "resume", id: undefined }, { action: "clear", id: undefined }]);
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [], max: 8, full: false, cleared: { count: 2, until_unix_ms: Date.now() + 10_000 } } });
  expect(container.querySelector("[data-phone-queue-cleared]")?.textContent).toContain("Cleared 2");
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-restore]")!.click());
  expect(queues().at(-1)).toEqual({ action: "restore", id: undefined });
  // A 되돌리기 the line could not hold keeps what was cleared and says why.
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(5, "새 말")], max: 8, full: false, cleared: { count: 2, until_unix_ms: Date.now() + 10_000, refused: "queue_full" } } });
  expect(container.querySelector("[data-phone-queue-restore-refused='queue_full']")?.textContent).toContain("The waiting line is full");
  // A line typed last that opened no turn: ▶ lets the next go.
  expect(container.querySelector("[data-phone-queue-resume]")).toBeNull();
  await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(5, "새 말")], max: 8, full: false, stalled: true } });
  await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-resume]")!.click());
  expect(queues().at(-1)).toEqual({ action: "resume", id: undefined });
  // A press hided could not hand to the core says why under the bar.
  await serve({ type: "queue_result", request_id: "x", ok: false, reason: "gone" });
  expect(container.querySelector("[data-phone-input-error]")?.textContent).toBe("This pane is no longer open.");
  await unmount();
});

it("keeps send and draws no line on a computer whose hello does not hold the waiting line", async () => {
  const { container, unmount } = await openDetail({ answer: true }, working);
  expect(container.querySelector("[data-phone-stop]")).toBeNull();
  expect(container.querySelector("[data-phone-send]")).not.toBeNull();
  await unmount();
});

// Words left in the terminal's input (docs/delivery.md, Words left in the terminal's input): a computer that reads them sends
// the open detail's `leftover`, which the strip over the reply shows; a reply held back for them stays in the field, a line
// saying why until the strip comes and none repeating it after, `그대로 보내기` sends the strip's words as `leftover`, and `터미널에서 고치기` opens the terminal. A
// computer before the strip sends none, and the bar stays as it was.
it("shows the words left in the terminal over the reply, keeps a reply held back for them, and sends them as they are", async () => {
  const { container, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true, queue: true });
  await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text: "어떤 걸 볼까요?", truncated: false, at_ms: 1 }], before: null, running: null });
  const strip = () => container.querySelector<HTMLElement>("[data-leftover-strip]");
  expect(strip()).toBeNull();
  await type("회원가입도 봐줘");
  await act(async () => send().click());
  const [reply] = inputs();
  await serve({ type: "input_result", request_id: reply!.request_id as string, ok: false, reason: "terminal_holds" });
  // Until the strip comes with the detail's next read, the line says why the reply stayed.
  expect(container.querySelector("[data-phone-input-error]")?.textContent).toContain("Not sent: words are left in the terminal input");
  await serve({ type: "leftover", device_id: "local", pane_id: "w1:p1", leftover: { text: "로그인 버그 고쳐줘", refused: true } });
  expect(field().value).toBe("회원가입도 봐줘");
  expect(container.querySelector("[data-phone-input-error]")).toBeNull();
  expect(strip()?.textContent).toContain("Not sent: words are left in the terminal input · 로그인 버그 고쳐줘");

  await act(async () => container.querySelector<HTMLElement>("[data-leftover-send]")!.click());
  expect(inputs().at(-1)).toMatchObject({ device_id: "local", pane_id: "w1:p1", leftover: "로그인 버그 고쳐줘" });
  expect(field().value).toBe("회원가입도 봐줘");
  await serve({ type: "input_result", request_id: inputs().at(-1)!.request_id as string, ok: true, reason: null });
  await serve({ type: "leftover", device_id: "local", pane_id: "w1:p1", leftover: null });
  expect(strip()).toBeNull();
  expect(field().value).toBe("회원가입도 봐줘");

  await serve({ type: "leftover", device_id: "local", pane_id: "w1:p1", leftover: { text: "로그인 버그 고쳐줘", refused: false } });
  expect(strip()?.textContent).toContain("Left in the terminal input · 로그인 버그 고쳐줘");
  // The way to the terminal stands in the strip opened.
  await openOverBox(container);
  await act(async () => container.querySelector<HTMLElement>("[data-leftover-terminal]")!.click());
  expect(container.querySelector("[data-phone-scrollback]")).not.toBeNull();
  // On the terminal its words stand beside the strip, which offers no way to the screen already shown.
  expect(container.querySelector("[data-leftover-terminal]")).toBeNull();
  await unmount();
});

it("stands the waiting words and the words left in the terminal folded to a line each, opens them at a press that keeps the keyboard, and folds them as the reply is entered", async () => {
  const { container, serve, type, send, field, unmount } = await openDetail({ answer: true, queue: true }, working);
  document.body.append(container);
  const stop = await phoneScreen();
  try {
    await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(1, "테스트도 같이 돌려 줘")], max: 8, full: false } });
    await serve({ type: "leftover", device_id: "local", pane_id: "w1:p1", leftover: { text: "로그인 버그 고쳐줘", refused: false } });
    const says = () => ["[data-phone-queue]", "[data-leftover-strip]"].map((place) => readable(container.querySelector(place)!));
    const folded = ["Waiting · 1 · 테스트도 같이 돌려 줘", "Left in the terminal input · 로그인 버그 고쳐줘Send as is"];
    expect(says()).toEqual(folded);
    await act(async () => field().focus());
    expect(says()).toEqual(folded);
    await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-fold]")!.click());
    expect([says(), document.activeElement === field()]).toEqual([[expect.stringContaining("테스트도 같이 돌려 줘"), expect.stringContaining("Fix in terminal")], true]);
    // Back in the words it folds again, and words sent then are in sight in the folded line too, with their ring.
    await act(async () => { field().blur(); field().focus(); });
    expect(says()).toEqual(folded);
    await type("PR도");
    await act(async () => send().click());
    expect([says()[0], container.querySelector<HTMLElement>("[data-phone-queue-fold] ~ [data-sending]")?.dataset.sending]).toEqual(["Waiting · 2 · PR도", "true"]);
  } finally {
    await unmount();
    stop();
  }
});

const said = (id: number, who: "you" | "agent", text: string) => ({ id, who, text, truncated: false, at_ms: id * 1000 });
const ASKED = [said(1, "you", "좋아요"), said(2, "agent", "고친 방법이 두 가지예요.")];
const talks = (messages: ReturnType<typeof said>[]): ServerFrame => ({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", messages, before: null, running: null });
/** The operator's messages the conversation draws, each with whether its ring turns: none on the record's own. */
const bubbles = (container: HTMLElement) => [...container.querySelectorAll<HTMLElement>('[data-desk-thread-line="user"]')].map((one) => [one.querySelector("[data-desk-thread-words]")?.textContent, one.querySelector<HTMLElement>("[data-sending]")?.dataset.sending ?? null]);

it("empties the field and draws the words with their ring at the press, and the record takes their place, whether it comes before the answer or after", async () => {
  const { container, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true, queue: true });
  await serve(talks(ASKED));
  await type("좋아요");
  await act(async () => send().click());
  expect([field().value, bubbles(container)]).toEqual(["", [["좋아요", null], ["좋아요", "true"]]]);
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  expect(bubbles(container)).toEqual([["좋아요", null], ["좋아요", "false"]]);
  await serve(talks([...ASKED, said(3, "you", "좋아요")]));
  expect(bubbles(container)).toEqual([["좋아요", null], ["좋아요", null]]);
  await type("PR도");
  await act(async () => send().click());
  await serve(talks([...ASKED, said(3, "you", "좋아요"), said(4, "agent", "네"), said(5, "you", "PR도")]));
  expect(bubbles(container)).toEqual([["좋아요", null], ["좋아요", null], ["PR도", null]]);
  // The answer that follows brings nothing back, whatever it says: the record holds the words.
  await serve({ type: "input_result", request_id: inputs()[1]!.request_id as string, ok: false, reason: "uncertain" });
  expect([field().value, bubbles(container).length, container.querySelector("[data-phone-input-error]")]).toEqual(["", 3, null]);
  await unmount();
});

it("sends the words written meanwhile in their order, each once the one before was taken, and brings what was not taken back before the words written since", async () => {
  const { container, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true });
  await serve(talks(ASKED));
  for (const text of ["하나", "둘", "셋"]) {
    await type(text);
    await act(async () => send().click());
  }
  expect([inputs().map((one) => one.text), bubbles(container).slice(1)]).toEqual([["하나"], [["하나", "true"], ["둘", "true"], ["셋", "true"]]]);
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  expect([inputs().map((one) => one.text), bubbles(container).slice(1)]).toEqual([["하나", "둘"], [["하나", "false"], ["둘", "true"], ["셋", "true"]]]);
  await type("쓰던 말");
  await serve({ type: "input_result", request_id: inputs()[1]!.request_id as string, ok: false, reason: "asleep" });
  expect([field().value, bubbles(container).slice(1)]).toEqual(["둘\n셋\n쓰던 말", [["하나", "false"]]]);
  expect(container.querySelector("[data-phone-input-error]")).not.toBeNull();
  expect(inputs()).toHaveLength(2);
  await unmount();
});

it("keeps why words were refused, and their files, for the agent they were written to while another screen is open, and what waited behind them", async () => {
  const { container, socket, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true, attachments: true });
  const connection = await import("./connection");
  const uploads = await import("./uploads");
  await serve(talks(ASKED));
  await act(async () => uploads.addFile(uploads.reserveFile(uploads.REPLY_BAR, "shot.txt", "file")!, { name: "shot.txt", bytes: new Uint8Array(3), kind: "file", thumb: null }));
  await serve({ type: "attach_ack", stage: String(socket.sent.find((one) => one.type === "attach_begin")!.stage), done: true });
  for (const text of ["하나", "둘"]) {
    await type(text);
    await act(async () => send().click());
  }
  await act(async () => connection.closeDetail());
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: false, reason: "asleep" });
  const store = await import("./store");
  expect(store.usePhone.getState().files.map((file) => file.box)).toEqual(["agent:local|w1:p1"]);
  await act(async () => connection.openDetail({ device_id: "local", pane_id: "w1:p1" }));
  await serve(talks(ASKED));
  expect(field().value).toBe("하나\n둘");
  expect(container.querySelector("[data-phone-input-error]")).not.toBeNull();
  expect(store.usePhone.getState().files.map((file) => file.box)).toEqual([uploads.REPLY_BAR]);
  await type("");
  expect(container.querySelector("[data-phone-input-error]")).toBeNull();
  await unmount();
});

it("gives words back to a one-line field of an older computer on one line, which can be sent", async () => {
  const { serve, type, send, inputs, field, unmount } = await openDetail({});
  await serve(talks(ASKED));
  for (const text of ["one", "two"]) {
    await type(text);
    await act(async () => send().click());
  }
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: false, reason: "asleep" });
  expect(field().value).toBe("one two");
  await act(async () => send().click());
  expect(inputs().at(-1)).toMatchObject({ text: "one two" });
  await unmount();
});

it("holds eight messages on their way, then keeps the next in the field until one was taken", async () => {
  const { container, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true });
  await serve(talks(ASKED));
  for (let at = 1; at <= 8; at += 1) {
    await type(`${at}`);
    await act(async () => send().click());
  }
  await type("아홉째");
  expect([send().disabled, field().value, bubbles(container).length]).toEqual([true, "아홉째", 9]);
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  expect(send().disabled).toBe(false);
  await act(async () => send().click());
  expect([field().value, bubbles(container).length]).toEqual(["", 10]);
  await unmount();
});

it("draws the message after a taken command in the conversation of an agent at rest", async () => {
  const { container, serve, type, send, inputs, unmount } = await openDetail({ answer: true, queue: true });
  await serve(talks(ASKED));
  await type("/model opus");
  await act(async () => send().click());
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  await type("이어서");
  await act(async () => send().click());
  expect(bubbles(container).slice(1)).toEqual([["/model opus", "false"], ["이어서", "true"]]);
  await unmount();
});

it("draws one message for words pressed before the conversation was read, though its first page answers them already", async () => {
  const { container, serve, type, send, inputs, unmount } = await openDetail({ answer: true });
  await type("좋아요");
  await act(async () => send().click());
  await serve(talks([said(1, "you", "좋아요"), said(2, "agent", "네")]));
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  expect(bubbles(container)).toEqual([["좋아요", null]]);
  await unmount();
});

it("sends words not taken again under the same request while they stand as they were", async () => {
  const { serve, type, send, inputs, field, unmount } = await openDetail({ answer: true });
  await serve(talks(ASKED));
  await type("이어서 해 줘");
  await act(async () => send().click());
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: false, reason: "uncertain" });
  expect(field().value).toBe("이어서 해 줘");
  await act(async () => send().click());
  expect(inputs()[1]).toEqual(inputs()[0]);
  await unmount();
});

it("puts a reply to an agent at work in the waiting line from the press, and follows the computer where it decides otherwise", async () => {
  const { container, serve, type, send, inputs, unmount } = await openDetail({ answer: true, queue: true }, working);
  await serve(talks(ASKED));
  const waits = () => [...container.querySelectorAll<HTMLElement>("[data-phone-queue-lines] > li")].map((one) => [one.dataset.phoneQueueLine ?? "sent", one.querySelector<HTMLElement>("[data-sending]")?.dataset.sending ?? null]);
  const queue = (...lines: ReturnType<typeof line>[]): ServerFrame => ({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines, max: 8, full: false } });
  await serve(queue(line(3, "먼저 온 말")));
  await type("테스트도");
  await act(async () => send().click());
  expect([waits(), bubbles(container).length, container.querySelector("[data-phone-queue-fold]")?.textContent]).toEqual([[["3", null], ["sent", "true"]], 1, "Waiting · 2 · 테스트도"]);
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null, queued: true });
  expect(waits()).toEqual([["3", null], ["sent", "false"]]);
  await serve(queue(line(3, "먼저 온 말"), line(4, "테스트도")));
  expect(waits()).toEqual([["3", null], ["4", null]]);
  // The agent rested as these were on their way, so they were typed at once: they stand in the conversation.
  await type("하나 더");
  await act(async () => send().click());
  await serve({ type: "input_result", request_id: inputs()[1]!.request_id as string, ok: true, reason: null });
  expect([waits().length, bubbles(container).at(-1)]).toEqual([2, ["하나 더", "false"]]);
  await unmount();
});

// What `later.test.ts` holds of when words go, as the screen says it: the ring while they wait for the link, then the two buttons.
it("draws words said with no link with their ring, and under ones that wait for the person 보내기 and 되돌리기", async () => {
  const rests = agent({ session: "s1", changed_at_unix_ms: 1_000 });
  const { container, socket, serve, type, send, field, unmount } = await openDetail({ answer: true, inputs: "run-1" }, rests);
  await serve({ ...talks(ASKED), session: "s1" } as ServerFrame);
  await act(async () => socket.onclose?.());
  await type("간단한 쪽으로요");
  expect(send().disabled).toBe(false);
  await act(async () => send().click());
  expect([field().value, bubbles(container).at(-1), container.querySelector("[data-sent-asks]")]).toEqual(["", ["간단한 쪽으로요", "true"], null]);
  const { usePhone, patch } = await import("./store");
  const { sent } = usePhone.getState();
  const asks = (over: object) => act(async () => patch({ sent: sent.map((one) => ({ ...one, state: "asks" as const, ...over })) }));
  await asks({});
  const button = (name: string) => container.querySelector<HTMLButtonElement>(`[data-sent-asks] [data-sent-${name}]`)!;
  // With no link there is nothing to send them over; they can come back.
  expect([bubbles(container).at(-1), button("send").textContent, button("send").disabled, button("back").textContent]).toEqual([["간단한 쪽으로요", "false"], "Send", true, "Take back"]);
  expect(container.querySelector("[data-sent-asks]")!.textContent).not.toContain("arrived");
  await asks({ wrote: "run-0" });
  expect(container.querySelector('[data-sent-asks="unsure"]')!.textContent).toContain("May already have arrived");
  await act(async () => button("back").click());
  expect([field().value, bubbles(container).length]).toEqual(["간단한 쪽으로요", 1]);
  await unmount();
});

it("says that too many messages wait where one more is written, and sends none", async () => {
  const { container, socket, serve, type, send, unmount } = await openDetail({ answer: true });
  await serve(talks(ASKED));
  await act(async () => socket.onclose?.());
  for (let at = 1; at <= 8; at += 1) {
    await type(`${at}`);
    await act(async () => send().click());
  }
  expect(container.querySelector("[data-phone-input-error]")).toBeNull();
  await type("아홉째");
  expect([send().disabled, container.querySelector("[data-phone-input-error]")?.textContent]).toEqual([true, "Too many messages are waiting to go. Once one is sent or taken back, you can send more."]);
  await unmount();
});

it("forgets why files came back once they are in again, or taken off a bar with no words", async () => {
  const { container, socket, serve, send, inputs, unmount } = await openDetail({ answer: true, attachments: true });
  const uploads = await import("./uploads");
  await serve(talks(ASKED));
  let answered = 0;
  /** The computer answers every upload frame it was sent, as it does, until each file is in. */
  const up = async () => {
    for (let frames = socket.sent.filter((one) => String(one.type).startsWith("attach_")); answered < frames.length; frames = socket.sent.filter((one) => String(one.type).startsWith("attach_"))) {
      const { type, stage, seq } = frames[answered++]!;
      await serve({ type: "attach_ack", stage: String(stage), ...(type === "attach_begin" ? { begun: true } : type === "attach_chunk" ? { seq: Number(seq) } : type === "attach_end" ? { done: true } : { cancelled: true }) });
    }
  };
  const line = () => container.querySelector("[data-phone-input-error]")?.textContent ?? null;
  await act(async () => uploads.addFile(uploads.reserveFile(uploads.REPLY_BAR, "shot.txt", "file")!, { name: "shot.txt", bytes: new Uint8Array(3), kind: "file", thumb: null }));
  const refused = async (reason: string) => {
    await up();
    await act(async () => send().click());
    await serve({ type: "input_result", request_id: inputs().at(-1)!.request_id as string, ok: false, reason });
  };
  // The first time the message waits for its file itself. This computer does not name where the conversation stands, so the person sends it.
  await refused("attachment_lost");
  expect(line()).toBeNull();
  await up();
  await act(async () => container.querySelector<HTMLElement>("[data-sent-send]")!.click());
  await serve({ type: "input_result", request_id: inputs().at(-1)!.request_id as string, ok: false, reason: "attachment_lost" });
  expect(line()).toContain("uploading");
  await up();
  expect(line()).toBeNull();
  await refused("asleep");
  expect(line()).not.toBeNull();
  await act(async () => container.querySelector<HTMLElement>("[data-phone-attach-remove]")!.click());
  expect(line()).toBeNull();
  await unmount();
});

it("lets the files that came back for an agent go with its pane, or with the reply they came back with", async () => {
  const { socket, serve, type, send, inputs, unmount } = await openDetail({ answer: true, attachments: true });
  const connection = await import("./connection");
  const uploads = await import("./uploads");
  const store = await import("./store");
  const list = (...rows: PhoneAgent[]) => serve({ type: "agents", groups: [{ group: "seen", count: rows.length, rows: rows.map((row) => ({ kind: "agent" as const, ...row })) }], devices: [], interface_language: "en", color_theme: null });
  const files = () => store.usePhone.getState().files.map((file) => file.box);
  const comesBack = async () => {
    await act(async () => connection.openDetail({ device_id: "local", pane_id: "w1:p1" }));
    await serve(talks(ASKED));
    await act(async () => uploads.addFile(uploads.reserveFile(uploads.REPLY_BAR, "shot.txt", "file")!, { name: "shot.txt", bytes: new Uint8Array(3), kind: "file", thumb: null }));
    for (const { stage } of socket.sent.filter((one) => one.type === "attach_cancel")) await serve({ type: "attach_ack", stage: String(stage), cancelled: true });
    const stage = String(socket.sent.findLast((one) => one.type === "attach_begin")!.stage);
    for (const part of [{ begun: true }, { seq: 0 }, { done: true }]) await serve({ type: "attach_ack", stage, ...part });
    await type("이거");
    await act(async () => send().click());
    await act(async () => connection.closeDetail());
    await serve({ type: "input_result", request_id: inputs().at(-1)!.request_id as string, ok: false, reason: "asleep" });
    expect(files()).toEqual(["agent:local|w1:p1"]);
  };
  await comesBack();
  await list(agent({ pane_id: "w1:p2", root_pane_id: "w1:p2" }));
  expect(files()).toEqual([]);
  await list(agent());
  await act(async () => store.setReplyDraft({ device_id: "local", pane_id: "w1:p1" }, { text: "" }));
  await comesBack();
  await act(async () => { for (let at = 0; at < store.REPLY_DRAFTS; at += 1) store.setReplyDraft({ device_id: "local", pane_id: `other-${at}` }, { text: "쓰던 말" }); });
  expect(files()).toEqual([]);
  await unmount();
});

it("keeps a reply typed over the terminal in its field until it is taken, and draws no message for it", async () => {
  const { container, serve, type, send, inputs, field, unmount } = await openDetail({ answer: true, queue: true });
  await serve(talks(ASKED));
  await act(async () => container.querySelector<HTMLElement>('[data-phone-view="terminal"]')!.click());
  await type("ls");
  await act(async () => send().click());
  expect([field().value, send().disabled]).toEqual(["ls", true]);
  await serve({ type: "input_result", request_id: inputs()[0]!.request_id as string, ok: true, reason: null });
  expect(field().value).toBe("");
  await act(async () => container.querySelector<HTMLElement>('[data-phone-view="conversation"]')!.click());
  expect(bubbles(container)).toEqual([["좋아요", null]]);
  await unmount();
});
