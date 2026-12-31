// @vitest-environment jsdom
// The find over a session's conversation on the phone (docs/ui-behavior/phone-app.md): the bar, the count the computer gives, the
// hit lit where the phone holds it and the conversation the computer brings around one it does not.
import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import { answersPing, freshPage, importPhoneApp, openHead, pageRoot, pairOn } from "./testPage";
import type { PhoneAgent, PhoneThreadUpdate, ServerFrame } from "./protocol";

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

const listed: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "메모리 사용량 측정", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };

async function openDetail(hello: Partial<Extract<ServerFrame, { type: "hello" }>>) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  const root = pageRoot(container);
  await pairOn(connection);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", answer: true, ...hello });
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  // Its row stands in 쉬는 중, on the 에이전트 tab (mission-131).
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  const of = (type: string) => socket.sent.filter((message) => message.type === type);
  return { container, serve, of, connection, unmount: () => act(async () => root.unmount()) };
}

beforeEach(() => {
  // jsdom has neither.
  vi.stubGlobal("CSS", { escape: (words: string) => words });
  Element.prototype.scrollIntoView = () => undefined;
  watchResizes();
  layOutConversation();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const said = (id: number, text: string): PhoneThreadUpdate => ({ id, update: { sessionUpdate: id % 2 ? "user_message_chunk" : "agent_message_chunk", messageId: `m${id}`, content: { type: "text", text }, _meta: { hide: { at_ms: 1_000 * id } } } }) as PhoneThreadUpdate;
const read = (updates: PhoneThreadUpdate[], found?: { index: number; id: number }): ServerFrame => ({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, parts: {}, sessions: {}, updates, ...(found ? { found } : {}) });
const LIVE = [said(101, "Fix the expiry bug"), said(102, "Fixed.")];

async function finding() {
  const page = await openDetail({ find: true });
  const q = (selector: string) => page.container.querySelector<HTMLElement>(selector);
  const click = (selector: string) => act(async () => q(selector)!.click());
  const openFind = async () => { const sheet = await openHead(page.container); await act(async () => sheet.querySelector<HTMLElement>("[data-phone-find-open]")!.click()); };
  await page.serve(read(LIVE));
  await openFind();
  const search = async (words: string) => {
    await act(async () => {
      const field = q("[data-phone-find-term]") as HTMLInputElement;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, words);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => q("[data-phone-find]")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  };
  const found = (term: string, total: number, over: Record<string, unknown> = {}) => page.serve({ type: "found", device_id: "local", pane_id: "w1:p1", term, total, truncated: false, ...over } as ServerFrame);
  const asked = () => page.of("find").map((ask) => Object.fromEntries(Object.entries(ask).filter(([key]) => key !== "type")));
  /** The count, and the message lit with the words in it. */
  const shown = () => [q("[data-phone-find-count]")?.textContent ?? null, q("[data-desk-thread-found]")?.textContent ?? q("[data-markdown-lit]")?.closest("[data-desk-thread-message]")?.textContent ?? null];
  return { ...page, q, click, openFind, search, found, asked, shown };
}

it("offers no find on a computer that has none, nor over the terminal", async () => {
  const older = await openDetail({});
  await older.serve(read(LIVE));
  expect((await openHead(older.container)).querySelector("[data-phone-find-open]")).toBeNull();
  await older.unmount();
  const { container, q, connection, unmount } = await finding();
  await act(async () => connection.setTab("terminal"));
  expect(q("[data-phone-find]")).toBeNull();
  expect((await openHead(container)).querySelector("[data-phone-find-open]")).toBeNull();
  await unmount();
});

it("shows the newest hit where it stands, brings the conversation around one further back, and goes back to the newest page", async () => {
  const { q, click, search, found, asked, shown, serve, of, unmount } = await finding();
  try {
    await search("expiry");
    expect([asked(), shown()[0]]).toEqual([[{ term: "expiry" }], "Searching…"]);
    await found("expiry", 2);
    expect(shown()).toEqual(["1/2", expect.stringContaining("Fix the expiry bug")]);
    await click('[data-phone-find-step="older"]');
    expect(asked().at(-1)).toEqual({ show: 2 });
    await serve(read([said(41, "When does the expiry run out?"), said(42, "At midnight.")], { index: 2, id: 41 }));
    expect(shown()).toEqual(["2/2", expect.stringContaining("When does the expiry run out?")]);
    // The words found stay to be read once the bar closes, with the way back to where the session is now.
    await click("[data-phone-find-close]");
    expect([asked().at(-1), q("[data-phone-conversation]")!.textContent]).toEqual([{ term: "" }, expect.stringContaining("At midnight.")]);
    await click("[data-thread-latest]");
    expect(asked().at(-1)).toEqual({ latest: true });
    await serve(read(LIVE));
    expect([q("[data-thread-latest]"), of("find")]).toEqual([null, expect.any(Array)]);
  } finally {
    await unmount();
  }
});

it("searches a term again that found nothing or whose record changed, and says why a search stopped short", async () => {
  const { search, found, asked, shown, unmount } = await finding();
  try {
    await search("midnight");
    await found("midnight", 0);
    expect(shown()).toEqual(["0/0", null]);
    await search("midnight");
    await found("other", 5);
    expect(shown()[0], "another term's answer").toBe("Searching…");
    await found("midnight", 0, { unavailable: "unavailable" });
    expect(shown()[0]).toBe("0/0 · the rest could not be read");
    expect(asked()).toEqual([{ term: "midnight" }, { term: "midnight" }]);
  } finally {
    await unmount();
  }
});

it("keeps the tray over the reply while the find has the keyboard, so the conversation does not move under it", async () => {
  const { container, serve, q, click, openFind, unmount } = await finding();
  try {
    document.body.append(container);
    const tray = () => q("[data-phone-over-box] [data-desk-thread-asks]") !== null;
    await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...listed, open_asks: [{ id: "q1", text: "Run the tests again?", at_unix_ms: 1 }] }] }], devices: [], interface_language: "en", color_theme: null });
    await click("[data-phone-find-close]");
    expect(tray()).toBe(true);
    await openFind();
    expect([document.activeElement === q("[data-phone-find-term]"), tray()]).toEqual([true, true]);
  } finally {
    await unmount();
    container.remove();
  }
});
