// @vitest-environment jsdom
// The waiting line on the phone (PRD desk-queue D-11, B32, B33): a computer whose hello says `queue` sends the open detail's
// waiting words, takes ✕, 보내기, 이어 보내기, 모두 지우기 and 되돌리기 on them, and ■ while the agent works; one before it shows neither.
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, pageRoot, pairOn, phoneScreen, readable } from "./testPage";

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
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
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
  await act(async () => container.querySelector<HTMLElement>("[data-leftover-terminal]")!.click());
  expect(container.querySelector("[data-phone-scrollback]")).not.toBeNull();
  // On the terminal its words stand beside the strip, which offers no way to the screen already shown.
  expect(container.querySelector("[data-leftover-terminal]")).toBeNull();
  await unmount();
});

it("folds the waiting words and the words left in the terminal to a line each while the reply has the keyboard, and opens them at a press", async () => {
  const { container, serve, field, unmount } = await openDetail({ answer: true, queue: true }, working);
  document.body.append(container);
  const stop = await phoneScreen();
  try {
    await serve({ type: "queue", device_id: "local", pane_id: "w1:p1", queue: { state: "waiting", lines: [line(1, "테스트도 같이 돌려 줘")], max: 8, full: false } });
    await serve({ type: "leftover", device_id: "local", pane_id: "w1:p1", leftover: { text: "로그인 버그 고쳐줘", refused: false } });
    const says = () => ["[data-phone-queue]", "[data-leftover-strip]"].map((place) => readable(container.querySelector(place)!));
    const whole = says();
    expect(whole).toEqual([expect.stringContaining("테스트도 같이 돌려 줘"), expect.stringContaining("Fix in terminal")]);
    await act(async () => field().focus());
    expect(says()).toEqual([expect.not.stringContaining("테스트도 같이 돌려 줘"), "Left in the terminal input · 로그인 버그 고쳐줘Send as is"]);
    await act(async () => container.querySelector<HTMLElement>("[data-phone-queue-fold]")!.click());
    expect([says(), document.activeElement === field()]).toEqual([whole, true]);
  } finally {
    stop();
    await unmount();
  }
});
