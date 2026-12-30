// @vitest-environment jsdom
import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { pr } from "./prFixture";
import type { PhoneAgent, ServerFrame } from "./protocol";
import { answersPing, freshPage, importPhoneApp, openHead, ON_VIEW, pageRoot, pairOn } from "./testPage";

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
  send(data: string) { if (!answersPing(this, data)) this.sent.push(JSON.parse(data) as Record<string, unknown>); }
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
  /** Opens the pull request from the agent's title. */
  const openPull = async () => { const sheet = await openHead(on("main")!); await act(async () => sheet.querySelector<HTMLElement>("[data-phone-head-pr]")!.click()); };
  const said = (text: string): ServerFrame => ({ type: "conversation", device_id: "local", pane_id: "a", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text, truncated: false, at_ms: 1 }], before: null });
  return { container, socket, serve, on, click, openPull, said, connection, store };
}

it("keeps an agent's words and conversation under the pull request opened from it, and brings both back at once", async () => {
  const { openPull, container, socket, serve, on, click, said, store } = await open();
  const read = () => (store.usePhone.getState().detail?.conversation as { messages: { text: string }[] } | null)?.messages.map((one) => one.text);
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  await act(async () => {
    const field = on<HTMLTextAreaElement>("[data-phone-reply]")!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "one more thing");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await openPull();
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

it("goes back from an agent opened in a conversation to that conversation, as it stood", async () => {
  const { on, click, said, serve, socket, connection } = await open();
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  const first = on("[data-phone-detail]")!;
  await act(async () => connection.openDetail({ device_id: "local", pane_id: "b" }));
  expect(on("[data-phone-detail]")!.dataset.phoneDetail).toBe("local|b");
  socket.sent = [];
  await click("[data-phone-back]");
  expect(on("[data-phone-detail]")).toBe(first);
  expect(socket.sent).toMatchObject([{ type: "open", pane_id: "a" }]);
  await click("[data-phone-back]");
  expect(on("[data-phone-tabs]")).not.toBeNull();
  // One a notification opened over it stands in its place, and goes back to the list under it.
  await click(`[data-phone-agent="${AGENT}"]`);
  await act(async () => connection.openNoticed({ device_id: "local", pane_id: "b" }));
  await click("[data-phone-back]");
  expect(on("[data-phone-tabs]")).not.toBeNull();
});

it("asks for the page before what it holds in the computer's own numbers, past the ones it held already", async () => {
  const { openPull, click, serve, socket, connection, store } = await open();
  const page = (from: number, to: number, first: number, mode: "reset" | "older", before: number | null): ServerFrame => ({ type: "conversation", device_id: "local", pane_id: "a", state: "ok", mode, parts: {}, sessions: {}, before,
    updates: Array.from({ length: to - from }, (_, at) => ({ id: first + at, update: { sessionUpdate: "agent_message_chunk", messageId: `w${from + at}`, content: { type: "text", text: `word ${from + at}` } } })) });
  const held = () => { const conversation = store.usePhone.getState().detail!.conversation; return conversation && conversation !== "none" ? conversation.updates.length : 0; };
  const asked = () => socket.sent.filter((message) => message.type === "older").map((message) => message.before);
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(page(20, 30, 1000, "reset", 1000));
  await act(async () => connection.loadOlder());
  await serve(page(10, 20, 990, "older", 990));
  await openPull();
  await click("[data-phone-back]");
  // Three more were said while it was covered: the newest page starts at another message under the same number.
  await serve(page(23, 33, 1000, "reset", 1000));
  expect(held()).toBe(23);
  await act(async () => connection.loadOlder());
  expect(asked()).toEqual([1000, 1000]);
  // That page was held already, all but what stands before it: the one before is asked for at once.
  await serve(page(13, 23, 990, "older", 990));
  expect(asked()).toEqual([1000, 1000, 990]);
  await serve(page(3, 13, 980, "older", null));
  expect(held()).toBe(30);
});

it("takes a reply's words out of the field when the computer took them while another screen stood over it, and keeps one it refused", async () => {
  const { openPull, on, click, socket, serve, store } = await open();
  const write = (words: string) => act(async () => {
    const field = on<HTMLTextAreaElement>("[data-phone-reply]")!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, words);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const field = () => on<HTMLTextAreaElement>("[data-phone-reply]")!.value;
  const covered = async (words: string, ok: boolean) => {
    await write(words);
    await act(async () => on("form[data-phone-composer]")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    const sent = socket.sent.filter((message) => message.type === "input").at(-1)!;
    expect(sent.text).toBe(words);
    await openPull();
    await serve({ type: "input_result", request_id: String(sent.request_id), ok, reason: ok ? null : "busy" } as ServerFrame);
    await click("[data-phone-back]");
  };
  await click(`[data-phone-agent="${AGENT}"]`);
  await covered("deploy it", true);
  expect(field()).toBe("");
  expect(store.usePhone.getState().replyDrafts).toEqual({});
  await covered("and tell me", false);
  expect(field()).toBe("and tell me");
});

it("sends a reply pressed again after its screen was covered under the same request, and clears it by that request's answer", async () => {
  const { openPull, on, click, socket, serve, connection, store } = await open();
  const key = { device_id: "local", pane_id: "a" };
  await click(`[data-phone-agent="${AGENT}"]`);
  await act(async () => { store.setReplyDraft(key, { text: "deploy it" }); connection.sendReply("deploy it"); });
  await openPull();
  await click("[data-phone-back]");
  // Nothing has answered it yet, and the detail that closed no longer waits for it.
  expect(store.usePhone.getState().pendingInput).toBeNull();
  await act(async () => { connection.sendReply("deploy it"); });
  const sent = socket.sent.filter((message) => message.type === "input").map((message) => message.request_id);
  expect(sent).toHaveLength(2);
  expect(new Set(sent).size).toBe(1);
  await serve({ type: "input_result", request_id: String(sent[0]), ok: true, reason: null });
  expect(on<HTMLTextAreaElement>("[data-phone-reply]")!.value).toBe("");
});

it("settles each agent's reply by its own answer when two wait at once, the same words to both being two replies", async () => {
  const { click, socket, serve, connection, store } = await open();
  const keys = ["a", "b"].map((pane_id) => ({ device_id: "local", pane_id }));
  for (const key of keys) {
    await act(async () => { connection.openDetail(key); store.setReplyDraft(key, { text: "go on" }); connection.sendReply("go on"); });
    await click("[data-phone-back]");
  }
  const sent = socket.sent.filter((message) => message.type === "input").map((message) => String(message.request_id));
  expect(new Set(sent).size).toBe(2);
  await serve({ type: "input_result", request_id: sent[0]!, ok: true, reason: null });
  expect(Object.keys(store.usePhone.getState().replyDrafts)).toEqual(["local|b"]);
  await serve({ type: "input_result", request_id: sent[1]!, ok: true, reason: null });
  expect(store.usePhone.getState().replyDrafts).toEqual({});
});

it("holds the replies written last, and none for another computer", async () => {
  const { store } = await open();
  const drafts = () => Object.keys(store.usePhone.getState().replyDrafts);
  const pane = (n: number) => ({ device_id: "local", pane_id: `p${n}` });
  for (let n = 0; n < store.REPLY_DRAFTS + 2; n += 1) store.setReplyDraft(pane(n), { text: `words ${n}` });
  expect(drafts()).toHaveLength(store.REPLY_DRAFTS);
  expect(drafts().slice(0, 1)).toEqual(["local|p2"]);
  // Written to again, it is the newest and the next oldest goes.
  store.setReplyDraft(pane(2), { text: "words 2 and more" });
  store.setReplyDraft(pane(99), { text: "new" });
  expect(drafts()).toContain("local|p2");
  expect(drafts()).not.toContain("local|p3");
  store.resetForHost("all");
  expect(drafts()).toEqual([]);
});

it("closes a find left open as another screen covers it, so going back raises no keyboard", async () => {
  const { openPull, on, click, serve, said } = await open();
  await serve({ type: "hello", mac_name: "Mac", phone_id: "p", name: null, vapid_public_key: "key", notifications: "off", answer: true, find: true } as ServerFrame);
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  await act(async () => (await openHead(on("main")!)).querySelector<HTMLElement>("[data-phone-find-open]")!.click());
  expect(document.activeElement).toBe(on("[data-phone-find-term]"));
  await openPull();
  await click("[data-phone-back]");
  expect(on("[data-phone-find]")).toBeNull();
  expect(document.activeElement).toBe(document.body);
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
  const { openPull, container, socket, serve, click, said } = await open();
  await click(`[data-phone-agent="${AGENT}"]`);
  await serve(said("The guide is tidy."));
  await openPull();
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
    waiting: await taps(() => send({ type: "bot_thread", ...id, call: { deliver: { thread: 1, id: 2 } } })),
    mission: await taps(() => send({ type: "answer_mission", ...id, mission: "m", key: 1, option: 1 })),
    merge: await taps(() => send({ type: "merge_pr", ...id, pr: "p", head: "h" })),
    start: await taps(() => send({ type: "start_agent", ...id, text: "t", target: "c", kind: "claude" } as never)),
  }).toEqual({ reply: 1, choice: 1, approval: 1, post: 1, waiting: 1, mission: 1, merge: 1, start: 1 });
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
