// @vitest-environment jsdom
import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { pr } from "./prFixture";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, ON_VIEW, pageRoot, pairOn } from "./testPage";

// A screen under another, on the whole app: it keeps what was written in it and what it had read, and until it is on view again it
// asks the computer for nothing, holds no timer and draws nothing. And which presses the phone answers with a tap.

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static last: FakeSocket;
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() { FakeSocket.last = this; }
  send(data: string) { this.sent.push(JSON.parse(data) as Record<string, unknown>); }
  close() {}
}

const AGENT = "local|a";
const row = (title: string): PhoneAgent & { kind: "agent" } => ({
  kind: "agent", device_id: "local", pane_id: "a", root_pane_id: "a", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude",
  title, place: "shop", device_label: null, changed_at_unix_ms: Date.now() - 5_000, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false,
});
const agents = (title: string): ServerFrame => ({ type: "agents", groups: [{ group: "working", count: 1, rows: [row(title)] }], devices: [], interface_language: "en", color_theme: null });
const PULL = pr(7, { agents: [{ device_id: "local", pane_id: "a" }] as never });

importPhoneApp();
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

async function open() {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.body.appendChild(document.createElement("div"));
  await pairOn(connection);
  const socket = FakeSocket.last;
  const serve = (...frames: ServerFrame[]) => act(async () => { for (const frame of frames) socket.onmessage?.({ data: JSON.stringify(frame) }); });
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "p", name: null, vapid_public_key: "key", notifications: "off", answer: true } as ServerFrame, agents("Tidy the guide"), { type: "missions", items: [], failed: false }, { type: "prs", projects: [], items: [PULL], feedback: null });
  await act(async () => pageRoot(container).render(<App />));
  const on = <T extends HTMLElement = HTMLElement>(selector: string) => container.querySelector<T>(`${ON_VIEW} ${selector}`);
  const click = (selector: string) => act(async () => on(selector)!.click());
  const said = (text: string): ServerFrame => ({ type: "conversation", device_id: "local", pane_id: "a", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text, truncated: false, at_ms: 1 }], before: null });
  return { container, socket, serve, on, click, said, connection, store };
}

it("keeps an agent's words and conversation under the pull request opened from it, and brings both back at once", async () => {
  const { container, socket, serve, on, click, said, store } = await open();
  const read = () => (store.usePhone.getState().detail?.conversation as { messages: { text: string }[] } | null)?.messages.map((one) => one.text);
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  await act(async () => {
    const field = on<HTMLTextAreaElement>("[data-phone-reply]")!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "one more thing");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await click("[data-phone-detail-pr]");
  expect(on("[data-phone-detail]")).toBeNull();
  const kept = container.querySelector('[data-phone-page="under"] [data-phone-detail]')!;
  expect(kept.closest("[inert]")).not.toBeNull();
  expect(kept.closest("[aria-hidden=true]")).not.toBeNull();

  socket.sent = [];
  await click("[data-phone-back]");
  // The same page, with its words, before the computer has said anything again; and it is read again.
  expect(on("[data-phone-detail]")).toBe(kept);
  expect(read()).toEqual(["The guide is tidy."]);
  expect(on<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("one more thing");
  expect(socket.sent.map((message) => message.type)).toEqual(["open"]);
});

it("does not hold a sheet open under the screen a notification opened over it", async () => {
  const { on, click, connection } = await open();
  await click("[data-phone-host-picker]");
  const sheet = () => document.querySelector('[data-slot="sheet-content"][data-state="open"]');
  expect(sheet()).not.toBeNull();
  await act(async () => connection.openNoticed({ device_id: "local", pane_id: "a" }));
  expect(on("[data-phone-detail]")).not.toBeNull();
  await click("[data-phone-back]");
  expect(on("[data-phone-host-picker]")).not.toBeNull();
  expect(sheet()).toBeNull();
});

it("asks nothing, holds no timer and draws nothing for a covered screen while the computer goes on", async () => {
  const { container, socket, serve, click, said } = await open();
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  await click("[data-phone-detail-pr]");
  socket.sent = [];
  let drawn = 0;
  const watch = new MutationObserver((records) => { drawn += records.length; });
  const under = [...container.querySelectorAll('[data-phone-page="under"]')];
  expect(under.map((page) => page.getAttribute("data-phone-page-key"))).toEqual([`agent:${AGENT}`, "list:agents"]);
  for (const page of under) watch.observe(page, { childList: true, subtree: true, characterData: true, attributes: true });
  for (let n = 0; n < 20; n += 1) await serve(agents(`Tidy the guide ${n}`), said(`Line ${n}`), { type: "missions", items: [], failed: false });
  // The agent's running clock, the list's times: seconds pass for none of them.
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 1_200)); });
  drawn += watch.takeRecords().length;
  watch.disconnect();
  expect(drawn).toBe(0);
  expect(socket.sent).toEqual([]);
});

it("taps for words sent, an answer, a merge and a start, and for nothing else the page sends", async () => {
  const calls: unknown[][] = [];
  const { connection, store } = await open();
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  vi.stubGlobal("Capacitor", { PluginHeaders: [{ name: "HideApp", methods: [{ name: "tapFelt" }] }], nativePromise: (...call: unknown[]) => { calls.push(call); return Promise.resolve({}); } });
  const key = { device_id: "local", pane_id: "a" };
  const taps = async (press: () => unknown) => { calls.length = 0; await act(async () => void press()); return calls.filter((call) => call[1] === "tapFelt").length; };
  const id = { request_id: "r" };
  const { send } = connection;
  expect({
    reply: await taps(() => { connection.openDetail(key); connection.sendReply("go on"); }),
    choice: await taps(() => send({ type: "input", ...id, ...key, turn: "1", kind: "permission", choice: "1" } as never)),
    approval: await taps(() => send({ type: "bot_thread", ...id, call: { approval: { thread: 1, id: 2 } } })),
    post: await taps(() => send({ type: "bot_thread", ...id, call: { send: { bot: "hide", text: "hi" } } } as never)),
    mission: await taps(() => send({ type: "answer_mission", ...id, mission: "m", key: 1, option: 1 })),
    merge: await taps(() => send({ type: "merge_pr", ...id, pr: "p", head: "h" })),
    start: await taps(() => send({ type: "start_agent", ...id, text: "t", target: "c", kind: "claude" } as never)),
  }).toEqual({ reply: 1, choice: 1, approval: 1, post: 1, mission: 1, merge: 1, start: 1 });
  expect({
    key: await taps(() => send({ type: "input", ...id, ...key, key: "Enter" })),
    stop: await taps(() => send({ type: "input", ...id, ...key, interrupt: true } as never)),
    open: await taps(() => connection.openDetail(key)),
    read: await taps(() => send({ type: "bot_thread", ...id, call: { read: { thread: 1 } } })),
    back: await taps(() => connection.closeDetail()),
    tab: await taps(() => store.pressTab("missions")),
  }).toEqual({ key: 0, stop: 0, open: 0, read: 0, back: 0, tab: 0 });
  // Words that could not go out are felt as nothing.
  FakeSocket.last.readyState = 3;
  expect(await taps(() => send({ type: "merge_pr", ...id, pr: "p", head: "h" }))).toBe(0);
});
