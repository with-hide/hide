// @vitest-environment jsdom
// The app opens on the list this phone kept of a computer (mission-177 c1, c3), and a conversation on its copy, with the line over what
// was said since (mission-186): a page load after another, over a real IndexedDB
// implementation and the platform's cryptography, the session's socket the test's stand-in.
import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import { importAppFirst } from "./testPage";
import { PHONE_PROTOCOL } from "./phoneVersion";
import type { PhoneAgent, PhoneItem, PhoneThreadPage, PhoneThreadRow } from "./protocol";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  Element.prototype.scrollIntoView = () => undefined;
});

class FakeSocket {
  static all: FakeSocket[] = [];
  readyState = 0;
  sent: string[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(readonly host: { room: string }) { FakeSocket.all.push(this); }
  send(data: string): void { this.sent.push(data); }
  close(): void { this.readyState = 3; }
}
vi.mock("./relaySocket", () => ({ RelaySocket: FakeSocket, directMayRetry: () => undefined }));
vi.mock("./relayRuntime", async (actual) => ({ ...await actual<typeof import("./relayRuntime")>(), hostedPhone: () => true, takePairing: () => Promise.resolve(null) }));
const closeStale = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("./push", async (actual) => ({ ...await actual<typeof import("./push")>(), closeStaleNotifications: closeStale, syncPush: () => Promise.resolve() }));

const A = "a".repeat(43);
const B = "b".repeat(43);
const agent = (title: string, over: Partial<PhoneAgent> = {}): PhoneAgent => ({ device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title, place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false, ...over });
const agents = (...rows: PhoneAgent[]) => ({ type: "agents", groups: [{ group: "working", count: rows.length, rows: rows.map((row) => ({ kind: "agent", ...row })) }], devices: [], interface_language: "ko", color_theme: null });
const mission = (id: string) => ({ id, title: "결제 고치기", device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null, landing_order: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, stale: false, conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [] });
const missions = (...ids: string[]) => ({ type: "missions", items: ids.map(mission), failed: false });
const NOTICES = { type: "notices", items: [], omitted: 0, needs_you: 0 };
const HELLO = { type: "hello", mac_name: "맥북", phone_id: "p", name: "Phone", vapid_public_key: "k", notifications: "on", answer: true };

let root: Root;
let container: HTMLElement;
let page: { stop: () => void } | null = null;
let listeners: [EventTarget, string, EventListenerOrEventListenerObject][];
const address = { protocol: "https:", host: "app.withhide.dev", pathname: `/p/${PHONE_PROTOCOL}/`, search: `?host=${A}`, hash: "", href: `https://app.withhide.dev/p/${PHONE_PROTOCOL}/?host=${A}`, assign: vi.fn(), replace: vi.fn(), reload: vi.fn() };

const save = (...rooms: string[]) => localStorage.setItem("hide.phone.hosts.v1", JSON.stringify(rooms.map((room) => ({ room, name: room === A ? "맥북" : "맥미니", noiseKey: "n".repeat(43), credential: `credential-${room[0]}`, protocol: PHONE_PROTOCOL, lastSeen: 1 }))));

importAppFirst();

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("indexedDB", new IDBFactory());
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("location", address);
  vi.spyOn(window.history, "replaceState").mockImplementation(() => undefined);
  FakeSocket.all = [];
  address.search = `?host=${A}`;
  listeners = [];
  for (const target of [window, document]) {
    const add = target.addEventListener.bind(target);
    vi.spyOn(target, "addEventListener").mockImplementation((type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions) => { listeners.push([target, type, listener]); add(type, listener, options); });
  }
  closeStale.mockClear();
  save(A);
});

/** Leaves the page as the app being closed does: what waits is written and its connection ends. */
async function leave(): Promise<void> {
  if (!page) return;
  const { sweepKept } = await import("./keptStore");
  window.dispatchEvent(new Event("pagehide"));
  // The storage's own queue: what was asked before this has landed. Only the saved computers' records stay.
  await sweepKept([A, B]);
  await act(async () => root.unmount());
  container.remove();
  // A load of the page starts with none of the last one's styles: the editor's would gather in one sheet, which every reading of a style walks.
  for (const style of document.querySelectorAll("style")) style.remove();
  for (const key of Object.getOwnPropertySymbols(document)) if (key.description === "styleSet") Reflect.deleteProperty(document, key);
  page.stop();
  page = null;
  for (const [target, type, listener] of listeners) target.removeEventListener(type, listener);
  listeners = [];
}

afterEach(async () => {
  await leave();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
  vi.resetModules();
});

/** A load of the page: its own modules, the app drawn from its first moment. */
async function load() {
  vi.resetModules();
  const connection = await import("./connection");
  const store = await import("./store");
  const { App } = await import("./App");
  page = connection;
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
  store.patch({ screen: "starting" });
  const before = FakeSocket.all.length;
  await act(async () => root.render(<App />));
  await act(async () => {
    connection.start();
    await vi.waitFor(() => expect(FakeSocket.all.length).toBeGreaterThan(before));
  });
  const socket = FakeSocket.all[before]!;
  const serve = (...frames: object[]) => act(async () => { for (const frame of frames) socket.onmessage?.({ data: JSON.stringify(frame) }); });
  const greet = async (hello: object = HELLO) => { socket.readyState = 1; await act(async () => socket.onopen?.()); await serve(hello); };
  return { connection, store, socket, serve, greet };
}

const titles = () => [...container.querySelectorAll("[data-phone-agent]")].map((row) => row.getAttribute("aria-label"));
const q = (selector: string) => container.querySelector(selector);

it("draws the last list before the computer answers, with the dot alone, and changes its values in place", async () => {
  const first = await load();
  expect(q('[data-phone-list-state="connecting"]'), "nothing is kept yet").not.toBeNull();
  await first.greet();
  await first.serve(agents(agent("결제 수정"), agent("문서 정리", { pane_id: "w1:p2", root_pane_id: "w1:p2" })), missions("m1"), NOTICES);
  await leave();
  closeStale.mockClear();

  const again = await load();
  expect(titles()).toEqual([expect.stringContaining("결제 수정"), expect.stringContaining("문서 정리")]);
  expect(q('[data-phone-list-state="connecting"]')).toBeNull();
  expect(q("[data-phone-unreachable]")).toBeNull();
  expect(container.querySelectorAll("[data-phone-link-dot]")).toHaveLength(1);
  // What this phone kept says nothing of which notifications still stand, not even once the socket is up.
  await again.greet();
  expect(q("[data-phone-link-dot]")).toBeNull();
  expect(closeStale).not.toHaveBeenCalled();
  const row = q('[data-phone-agent="local|w1:p1"]');
  await again.serve(agents(agent("결제 수정 끝"), agent("문서 정리", { pane_id: "w1:p2", root_pane_id: "w1:p2" })), missions("m1"), NOTICES);
  expect(q('[data-phone-agent="local|w1:p1"]')).toBe(row);
  expect(row!.getAttribute("aria-label")).toContain("결제 수정 끝");
  expect(closeStale).toHaveBeenCalled();
  await act(async () => (q('[data-phone-tab="missions"]') as HTMLElement).click());
  expect(container.textContent).toContain("결제 고치기");
});

it("keeps a page the address asked for waiting when the kept list is from before it", async () => {
  const first = await load();
  await first.greet();
  await first.serve(agents(agent("결제 수정")), missions("m1"), NOTICES);
  await leave();

  address.search = `?host=${A}&mission=m2`;
  const again = await load();
  // The tab it is on, never a blank page nor the agents list.
  expect(q('[data-phone-tabs="missions"]')).not.toBeNull();
  await again.greet();
  await again.serve(agents(agent("결제 수정")), missions("m1", "m2"), NOTICES);
  expect(again.store.usePhone.getState().missionOpen).toBe("m2");
  expect(q('[data-phone-tabs="missions"]')).toBeNull();
});

it("keeps the hint to add a machine through a launch, and closes notifications by the lists alone", async () => {
  const first = await load();
  await first.greet();
  await first.serve({ type: "meta", push_mode: "off", other_phones: 0, machines: [{ machine: "mini-node", name: "Mac mini" }] }, agents(agent("결제 수정")), NOTICES, { type: "pong", id: 0 });
  const hinted = () => q("[data-phone-add-hint]") !== null;
  expect(hinted()).toBe(true);
  await leave();
  closeStale.mockClear();

  const again = await load();
  expect(hinted()).toBe(true);
  await again.greet();
  expect(hinted()).toBe(true);
  await again.serve(agents(agent("결제 수정")), NOTICES);
  expect(closeStale).toHaveBeenCalled();
  await again.serve({ type: "meta", push_mode: "off", other_phones: 0 });
  expect(hinted()).toBe(false);
});

const BOTS = { type: "bots", bots: [], rows: [], omitted: 0 };
const AUTOMATIONS = { type: "automations", items: [], zone: "UTC" };
const PONG = { type: "pong", id: 0 };

it("lets go of what the computer did not say again once it said everything it says at first, on the screen and on disk", async () => {
  const { readList } = await import("./keptStore");
  const first = await load();
  await first.greet();
  await first.serve(agents(agent("결제 수정")), AUTOMATIONS, BOTS, NOTICES);
  await leave();
  const again = await load();
  const held = () => { const { automations, bots, groups, unheard } = again.store.usePhone.getState(); return { automations: automations !== null, bots: bots !== null, groups: groups !== null, unheard: [...unheard].sort() }; };
  expect(held()).toEqual({ automations: true, bots: true, groups: true, unheard: ["agents", "automations", "bots", "notices"] });
  await again.greet();
  // Asked right behind the hello, so its answer comes behind the first lists.
  expect(again.socket.sent.map((text) => JSON.parse(text) as object)).toContainEqual({ type: "ping", id: 0 });
  await again.serve(agents(agent("결제 수정")), NOTICES);
  expect(held(), "nothing goes while its first lists may still be coming").toMatchObject({ automations: true, bots: true });
  await again.serve(PONG);
  expect(held()).toEqual({ automations: false, bots: false, groups: true, unheard: [] });
  await leave();
  expect((await readList({ room: A, credential: "credential-a" })).map((text) => (JSON.parse(text) as { type: string }).type).sort()).toEqual(["agents", "notices"]);
});

const NOW = Math.floor(Date.now() / 1000);
const usage = (limits: object) => ({ type: "usage", preferences: { pinned: [{ agent: "claude", window: "weekly" }], hidden: [] }, agents: [{ agent: "claude", limits }] });
const read = (percent: number) => ({ state: "reading", freshness: "fresh", observed_at_ms: NOW * 1000, value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: percent, resets_at_s: NOW + 86_400 } }] } });
const LOOKS_CODE = { ...HELLO, look_code: true };
const rings = () => q("[data-phone-usage]")?.getAttribute("aria-label") ?? null;

// The operator asked for no flash (mission-177): a Hide that has just started knows no usage yet, says nothing of it, then says `loading`.
it("keeps the usage rings through a restart of the computer's Hide until a reading or its absence says otherwise", async () => {
  const { readList } = await import("./keptStore");
  const page = await load();
  await page.greet();
  await page.serve(LOOKS_CODE, agents(agent("결제 수정")), NOTICES, usage(read(40)), PONG);
  const before = rings();
  expect(before).toContain("40");
  // The phone's network comes back with the computer's Hide, so it connects at once rather than on its clock.
  await act(async () => { page.socket.readyState = 3; page.socket.onclose?.(); window.dispatchEvent(new Event("online")); });
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const next = FakeSocket.all[1]!;
  next.readyState = 1;
  const say = (...frames: object[]) => act(async () => { for (const frame of frames) next.onmessage?.({ data: JSON.stringify(frame) }); });
  await act(async () => next.onopen?.());
  await say(LOOKS_CODE, agents(agent("결제 수정")), NOTICES, PONG);
  expect(rings(), "it said nothing of usage").toBe(before);
  await say(usage({ state: "loading" }));
  expect(rings(), "it has not read it yet").toBe(before);
  await leave();
  expect((await readList({ room: A, credential: "credential-a" })).find((text) => text.includes('"usage"')), "the copy on disk is still the reading").toContain("40");
  const again = await load();
  expect(rings()).toBe(before);
  await again.greet(LOOKS_CODE);
  await again.serve(usage(read(55)));
  expect(rings()).toContain("55");
  await again.serve(usage({ state: "unavailable", cause: "signed_out", last_checked_at_ms: null }));
  expect(rings()).toBeNull();
});

it("opens a kept row on the look it will have, and the answer fills it in without touching the reply being written", async () => {
  const first = await load();
  await first.greet();
  await first.serve(agents(agent("결제 수정"), agent("원격 일", { device_id: "mini", device_label: "Mac mini", pane_id: "remote:mini:pane:w1:p1", root_pane_id: "remote:mini:pane:w1:p1" })), NOTICES);
  await leave();
  const again = await load();
  const press = (row: string) => act(async () => (q(`[data-phone-agent="${row}"]`) as HTMLElement).click());
  // A connected device's agent has its terminal alone, now and once the computer answers.
  await press("mini|remote:mini:pane:w1:p1");
  expect([q("[data-phone-view]"), q("[data-phone-scrollback]") !== null]).toEqual([null, true]);
  await act(async () => (q('[data-phone-back="true"]') as HTMLElement).click());
  await press("local|w1:p1");
  const looks = () => ({ other: q("[data-phone-view]")?.getAttribute("data-phone-view"), terminal: q("[data-phone-scrollback]") !== null, reading: q("[data-desk-thread-reading]") !== null });
  expect(looks()).toEqual({ other: "terminal", terminal: false, reading: true });
  const field = q("[data-phone-reply]");
  expect(field!.tagName, "the field of several lines from the start").toBe("TEXTAREA");
  await again.greet();
  await again.serve(agents(agent("결제 수정")), NOTICES);
  expect(looks(), "its list came, its conversation not yet").toEqual({ other: "terminal", terminal: false, reading: true });
  await again.serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text: "다 고쳤어요", truncated: false, at_ms: 1 }], before: null });
  expect(looks()).toEqual({ other: "terminal", terminal: false, reading: false });
  expect(q('[data-phone-conversation="1"]'), "the one message it sent").not.toBeNull();
  expect(q("[data-phone-reply]")).toBe(field);
});

it.each(["removed on this phone", "refused by the computer"])("keeps nothing of a computer %s", async (how) => {
  const first = await load();
  await first.greet();
  await first.serve(agents(agent("결제 수정")), missions("m1"), NOTICES);
  const { writeKept } = await import("./keptList");
  const { readList } = await import("./keptStore");
  writeKept();
  const by = { room: A, credential: "credential-a" };
  expect(await readList(by)).toHaveLength(3);
  const { hostStore } = await import("./hosts");
  if (how.startsWith("removed")) await hostStore().forget(A);
  else {
    await first.serve({ type: "refused", reason: "revoked" });
    await vi.waitFor(async () => expect((await hostStore().list())[0]!.credential).toBeNull());
  }
  await vi.waitFor(async () => expect(await readList(by)).toEqual([]));
});

it("opens on every computer's kept rows on 모든 기기, each standing until its own computer answers", async () => {
  save(A, B);
  const { keepFrame, writeKept } = await import("./keptList");
  const kept = (room: string, title: string) => keepFrame({ room, credential: `credential-${room[0]}` }, agents(agent(title)) as never);
  kept(A, "맥북의 일");
  kept(B, "맥미니의 일");
  writeKept();
  localStorage.setItem("hide.phone.hosts.v1", JSON.stringify((JSON.parse(localStorage.getItem("hide.phone.hosts.v1")!) as object[]).map((host) => ({ ...host, deviceConnect: true }))));
  await load();
  await vi.waitFor(async () => { await act(async () => { await Promise.resolve(); }); expect(titles()).toHaveLength(2); });
  expect(titles().join(" ")).toContain("맥북의 일");
  expect(titles().join(" ")).toContain("맥미니의 일");
  expect(q("[data-phone-host-lines]")).toBeNull();
  // The other computer answers with an empty list: its row goes, the open one's stays.
  const other = FakeSocket.all.find((socket) => socket.host.room === B)!;
  await act(async () => { for (const frame of [HELLO, { ...agents(), groups: [] }]) other.onmessage?.({ data: JSON.stringify(frame) }); });
  expect(titles()).toEqual([expect.stringContaining("맥북의 일")]);
});

describe("a conversation opens on what this phone kept of it", () => {
  let laidOut: () => Promise<void>;
  beforeEach(() => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }));
    ({ laidOut } = watchResizes());
    layOutConversation();
  });

  const PANE = { device_id: "local", pane_id: "w1:p1" };
  const working = (over: Partial<PhoneAgent> = {}) => agents(agent("결제 수정", { session: "one", turn: { phase: "working", started_at_unix_ms: Date.now() - 60_000, left: { background: 0, children: 0, subagents: 0 } }, ...over }));
  type Said = ["agent" | "me", string];
  /** The session's page as a computer sends it, its words numbered from `first`, which each reading changes. */
  const spoken = (first: number, words: Said[], over: object = {}) => ({ type: "conversation", ...PANE, state: "ok", mode: "reset", before: null, parts: {}, sessions: {}, session: "one", updates: words.map(([who, text], at) => ({ id: first + at, update: { sessionUpdate: who === "me" ? "user_message_chunk" : "agent_message_chunk", messageId: text, content: { type: "text", text } } })), ...over });
  const ASK = { type: "ask", ...PANE, ask: { kind: "question", turn: "7", since_ms: Date.now(), text: "PR도 올릴까요?", choices: [{ id: "1", label: "네" }], answerable: true } };
  const press = async (selector: string) => { await act(async () => (q(selector) as HTMLElement).click()); };
  /** The dot beside the title of the conversation's own head; the list under it stays as it was left. */
  const dot = () => q("[data-phone-detail] [data-phone-link-dot], [data-phone-bot-room] [data-phone-link-dot]");
  const settled = async (text: string) => { await vi.waitFor(async () => { await laidOut(); expect(container.textContent).toContain(text); }); };
  /** The words on screen from the top, `—` where the line of the new ones stands. */
  const talk = () => [...container.querySelectorAll('[data-conversation-new-words], [data-desk-thread-line="agent"], [data-desk-thread-line="user"], [data-desk-item="reply"], [data-desk-message="me"]')].map((one) => (one.matches("[data-conversation-new-words]") ? "—" : one.textContent!.replace(/^.*?(?=말 )/s, ""))).filter((one, at, all) => one !== all[at - 1]);
  const FIRST: Said[] = [["me", "말 하나"], ["agent", "말 둘"]];
  /** One load of the app that opened the session, and was closed with it on screen. */
  const opened = async (words: Said[] = FIRST) => {
    const first = await load();
    await first.greet({ ...HELLO, answer: true });
    await first.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await first.serve(spoken(1, words), ASK);
    expect(q("[data-phone-ask]")).not.toBeNull();
    await leave();
  };

  it("draws a session's last words with no link and nothing it runs or asks, then goes on from them under one line", async () => {
    await opened();
    const again = await load();
    await press('[data-phone-agent="local|w1:p1"]');
    await settled("말 둘");
    expect(talk()).toEqual(["말 하나", "말 둘"]);
    expect([q("[data-phone-ask]"), q("[data-conversation-working]"), q("[data-desk-thread-reading]")]).toEqual([null, null, null]);

    // The link is up and the computer has not answered this open: the dot says so.
    await again.greet({ ...HELLO, answer: true });
    await again.serve(working(), NOTICES);
    expect(talk()).toEqual(["말 하나", "말 둘"]);
    expect(dot()).not.toBeNull();
    await again.serve(spoken(1000, [...FIRST, ["me", "말 셋"], ["agent", "말 넷"], ["agent", "말 다섯"]]));
    await settled("말 다섯");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 셋", "—", "말 넷", "말 다섯"]);
    expect(dot()).toBeNull();
    expect(q("[data-conversation-working]")).not.toBeNull();
    // What is said while it is on screen moves the line nowhere.
    await again.serve(spoken(1005, [["agent", "말 여섯"]], { mode: "append" }));
    await settled("말 여섯");
    expect(talk().indexOf("—")).toBe(3);

    // Seen, they are new no more.
    await press('[data-phone-back="true"]');
    await press('[data-phone-agent="local|w1:p1"]');
    await settled("말 여섯");
    await again.serve(spoken(2000, [...FIRST, ["me", "말 셋"], ["agent", "말 넷"], ["agent", "말 다섯"], ["agent", "말 여섯"]]));
    await laidOut();
    expect(talk()).not.toContain("—");
  });

  it("draws no line over the operator's own words alone", async () => {
    await opened();
    const again = await load();
    await again.greet();
    await again.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await again.serve(spoken(1000, [...FIRST, ["me", "말 셋"]]));
    await settled("말 셋");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 셋"]);
  });

  it("draws nothing of a session the pane no longer runs, known as it opens or only once the list comes", async () => {
    await opened();
    const again = await load();
    await press('[data-phone-agent="local|w1:p1"]');
    await settled("말 둘");
    await again.greet();
    await again.serve(working({ session: "two" }), NOTICES);
    expect(container.textContent).not.toContain("말 둘");
    await again.serve(spoken(1, [["agent", "말 다른 것"]], { session: "two" }));
    await settled("말 다른 것");
    expect(talk()).toEqual(["말 다른 것"]);
    await leave();

    // The kept list says another session yet: its copy is not the pane's.
    const { keepFrame, writeKept } = await import("./keptList");
    keepFrame({ room: A, credential: "credential-a" }, working({ session: "three" }) as never);
    writeKept();
    await load();
    await press('[data-phone-agent="local|w1:p1"]');
    await act(async () => { await (await import("./keptStore")).sweepKept([A]); });
    await laidOut();
    expect(container.textContent).not.toContain("말 다른 것");
  });

  it("draws no question and no call of a copy that had not ended when it was left", async () => {
    const call = (id: number, toolCallId: string, title: string, status: string, over: object = {}) => ({ id, update: { sessionUpdate: "tool_call", toolCallId, title, kind: "execute", status, ...over } });
    const ask = call(5, "c3", "AskUserQuestion", "pending", { _meta: { hide: { question: [{ text: "물어본 것?", choices: ["네"] }] } } });
    const said = spoken(1, FIRST);
    const first = await load();
    await first.greet();
    await first.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await first.serve({ ...said, updates: [...said.updates, call(3, "c1", "ls", "pending"), { id: 4, update: { sessionUpdate: "tool_call_update", toolCallId: "c1", status: "completed" } }, ask, call(6, "c2", "sleep 9", "in_progress")] });
    await settled("물어본 것?");
    await leave();
    // The turn has ended since, as the last list says: the copy is still of the middle of it.
    const { keepFrame, writeKept } = await import("./keptList");
    keepFrame({ room: A, credential: "credential-a" }, agents(agent("결제 수정", { session: "one", turn: { phase: "resting", left: { background: 0, children: 0, subagents: 0 } } })) as never);
    writeKept();
    await load();
    await press('[data-phone-agent="local|w1:p1"]');
    await settled("말 하나");
    expect(container.textContent).not.toContain("물어본 것?");
    // The words last seen stay in view, with nothing drawn as running.
    expect(container.textContent).toContain("말 둘");
    expect(q("[data-conversation-working]")).toBeNull();
    const { drawnTalk } = await import("./keptTalk");
    const { conversation } = (await import("./store")).usePhone.getState().detail!;
    if (!conversation || conversation === "none") throw new Error("no copy");
    expect(conversation.updates).toHaveLength(6);
    expect(drawnTalk(conversation).updates.map((one) => one.id)).toEqual([1, 2, 3, 4]);
  });

  it("keeps none of a computer that does not name its sessions, and one it could not read this time", async () => {
    const { readTalk, dropTalk } = await import("./keptStore");
    const by = { room: A, credential: "credential-a" };
    await opened();
    const again = await load();
    await again.greet();
    await again.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await again.serve({ type: "conversation", ...PANE, state: "none" });
    await leave();
    expect(await readTalk(by, PANE)).toContain("말 둘");
    await dropTalk(by, PANE);
    const older = await load();
    await older.greet();
    await older.serve(working({ session: undefined }), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await older.serve(spoken(1, FIRST, { session: undefined }));
    await leave();
    expect(await readTalk(by, PANE)).toBeNull();
  });

  // With every place of its sends taken no ping can go on the way back, and the one still out stands for it.
  it.each([["held", 0], ["held, with all its places taken", 8]])("stands the line over what came while the app was put away, on the link that %s", async (_, sends) => {
    const page = await load();
    await page.greet();
    await page.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await page.serve(spoken(1, FIRST));
    const seen = vi.spyOn(document, "visibilityState", "get");
    const go = (state: DocumentVisibilityState) => act(async () => { seen.mockReturnValue(state); document.dispatchEvent(new Event("visibilitychange")); });
    const pong = () => ({ ...page.socket.sent.map((text) => JSON.parse(text) as { type: string }).findLast(({ type }) => type === "ping"), type: "pong" });
    for (let sent = 0; sent < sends; sent += 1) page.connection.send({ type: "voice_model_warm" }, false);
    await go("hidden");
    await go("visible");
    await page.serve(spoken(3, [["agent", "말 셋"]], { mode: "append" }), pong());
    await settled("말 셋");
    expect(talk()).toEqual(["말 하나", "말 둘", "—", "말 셋"]);
    // Nothing came the next time: a word said afterwards is no news.
    await go("hidden");
    await go("visible");
    await page.serve(pong(), spoken(4, [["agent", "말 넷"]], { mode: "append" }));
    await settled("말 넷");
    expect(talk()).toEqual(["말 하나", "말 둘", "—", "말 셋", "말 넷"]);
  });

  const at = Date.now() - 600_000;
  const row = (rev: number): PhoneThreadRow => ({ number: 40, bot: "hide", at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: at, agent: "claude", title: "Hide", files: 0, replies: 1, sessions: 0, state: "working", wait: null, blocked: null, unread: false, mark: "going", mark_read: false, rev, line: null }) as PhoneThreadRow;
  const bots = (rev: number) => ({ type: "bots", rows: [], asks: [], resting: [], omitted: 0, agents: [], bots: [{ id: "hide", name: "Hide", default: true, look: null, agent: "claude", model: null, effort: null, unread: false, turn: true, counts: { asking: 0, active: 0 }, more: false, rows_rev: 1, conversation: { number: 40, rev, row: row(rev) }, listed: 0 }] });
  const mine = (id: number, text: string): PhoneItem => ({ kind: "user", id, text, at_ms: at + id, mentions: [], files: [] });
  const reply = (id: number, text: string): PhoneItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at + id, state: "done", sessions: [], missions: [] });
  const card: PhoneItem = { kind: "ask", id: 4, question: "카드로 물어봐요?", choices: ["네"], session: null, at_ms: at + 4, answer: null, replaced: false };
  const room = (rev: number, items: PhoneItem[]): PhoneThreadPage => ({ row: row(rev), head: { item: 1, text: "", mentions: [], files: [], at_unix_ms: at, is_start: true }, items, more: false, queued: [{ id: 90, text: "기다리는 말" }] }) as PhoneThreadPage;

  /** The computer's answer to the last read of a conversation. */
  const answer = (page: Awaited<ReturnType<typeof load>>, value: PhoneThreadPage) => {
    const reads = page.socket.sent.map((text) => JSON.parse(text) as { type: string; request_id: string; call?: { read?: object } }).filter((one) => one.type === "bot_thread" && one.call?.read);
    return page.serve({ type: "bot_thread_result", request_id: reads.at(-1)!.request_id, ok: true, value });
  };

  it.each(["dropped", "went silent"])("counts a copy's age from when the computer was last heard, when the link %s", async (how) => {
    const { readTalk, KEPT_MS } = await import("./keptStore");
    const by = { room: A, credential: "credential-a" };
    const page = await load();
    await page.greet();
    await page.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await page.serve(spoken(1, FIRST));
    const now = Date.now();
    if (how === "dropped") await act(async () => { page.socket.readyState = 3; page.socket.onclose?.(); });
    // The page stays open for six days with nothing heard, and is left then.
    const clock = vi.spyOn(Date, "now").mockReturnValue(now + KEPT_MS - 86_400_000);
    await leave();
    expect(await readTalk(by, PANE)).toContain("말 둘");
    clock.mockReturnValue(now + KEPT_MS + 60_000);
    expect(await readTalk(by, PANE)).toBeNull();
  });

  it("reads a copy of another shape as none", async () => {
    const { keepTalk } = await import("./keptStore");
    const by = { room: A, credential: "credential-a" };
    const page = await load();
    await page.greet();
    await page.serve(working(), NOTICES);
    await leave();
    const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    for (const text of ['{"shape":2,"talk":[]}', "not json"]) {
      await keepTalk(by, PANE, text);
      await load();
      await press('[data-phone-agent="local|w1:p1"]');
      await act(async () => { await (await import("./keptStore")).sweepKept([A]); });
      expect(q("[data-desk-thread-reading]")).not.toBeNull();
      await leave();
    }
    expect(warned.mock.calls).toEqual([["phone.kept_failed", { reason: "SyntaxError" }]]);
  });

  it.each([["moved", 2], ["did not move", 1]])("knows a bot's new words by what the computer says after a lost link, when its conversation %s", async (_, rev) => {
    const said = [mine(2, "말 하나"), reply(3, "말 둘")];
    const page = await load();
    await page.greet();
    await page.serve(agents(agent("결제 수정")), bots(1), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await answer(page, { ...room(1, said), queued: [] });
    await settled("말 둘");
    const seen = vi.spyOn(document, "visibilityState", "get");
    const go = (state: DocumentVisibilityState) => act(async () => { seen.mockReturnValue(state); document.dispatchEvent(new Event("visibilitychange")); });
    await go("hidden");
    await act(async () => { page.socket.readyState = 3; page.socket.onclose?.(); });
    await go("visible");
    await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
    const socket = FakeSocket.all[1]!;
    const back = { ...page, socket, serve: (...frames: object[]) => act(async () => { for (const frame of frames) socket.onmessage?.({ data: JSON.stringify(frame) }); }) };
    socket.readyState = 1;
    await act(async () => socket.onopen?.());
    await back.serve(HELLO);
    await back.serve(agents(agent("결제 수정")), bots(rev), NOTICES);
    const came = [mine(5, "말 셋"), reply(6, "말 넷")];
    // Its first lists are here once it answers the ping sent behind its hello.
    await back.serve(PONG);
    if (rev === 1) await back.serve(bots(2));
    await answer(back, { ...room(2, [...said, ...came]), queued: [] });
    await settled("말 넷");
    // With no move the computer had nothing new as the person came back: what it says from then on is said before their eyes.
    expect(talk()).toEqual(rev === 1 ? ["말 하나", "말 둘", "말 셋", "말 넷"] : ["말 하나", "말 둘", "말 셋", "—", "말 넷"]);
  });

  it("stands the line over what came while the terminal stood, once the computer answers the way back", async () => {
    const page = await load();
    await page.greet();
    await page.serve(working(), NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await page.serve(spoken(1, FIRST));
    const go = (tab: string) => act(async () => { page.connection.setTab(tab as never); });
    // Nothing was said meanwhile, and the computer says so: a word said afterwards is no news.
    await go("terminal");
    await go("conversation");
    await page.serve({ type: "pong", id: 1 }, spoken(3, [], { mode: "append" }), spoken(3, [["agent", "말 셋"]], { mode: "append" }));
    await settled("말 셋");
    expect(talk()).not.toContain("—");
    // 볼 것 asks the computer for nothing on the way back, so what stands is all there is.
    await go("looks");
    await go("conversation");
    expect(page.store.usePhone.getState().detail).toMatchObject({ awaits: undefined, seen: undefined });
    await go("terminal");
    await go("conversation");
    await page.serve({ type: "pong", id: 2 }, spoken(4, [["agent", "말 넷"]], { mode: "append" }));
    await settled("말 넷");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 셋", "—", "말 넷"]);
  });

  it("stands words on their way at the end of a session's copy, keeps none of them, and draws no line over them", async () => {
    const { readTalk } = await import("./keptStore");
    const by = { room: A, credential: "credential-a" };
    // The agent answered the same words long before these were sent, which its row's last change tells.
    const resting = agents(agent("결제 수정", { session: "one", changed_at_unix_ms: 5_000, turn: { phase: "resting", left: { background: 0, children: 0, subagents: 0 } } }));
    const timed = (frame: ReturnType<typeof spoken>) => ({ ...frame, updates: frame.updates.map((one, index) => ({ ...one, update: { ...one.update, _meta: { hide: { at_ms: (index + 1) * 1_000 } } } })) });
    const before = await load();
    await before.greet();
    await before.serve(resting, NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await before.serve(timed(spoken(1, FIRST)));
    await settled("말 둘");
    await leave();
    const again = await load();
    await again.greet({ ...HELLO, answer: true });
    await again.serve(resting, NOTICES);
    await press('[data-phone-agent="local|w1:p1"]');
    await settled("말 둘");
    await act(async () => { again.connection.sendMessage("말 가는 중"); });
    await settled("말 가는 중");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 가는 중"]);
    expect(q('[data-phone-reply]')).toHaveProperty("value", "");
    // The record brings what was said meanwhile, the same words among it from long before: the bubble still stands at the end.
    await again.serve(timed(spoken(1000, [...FIRST, ["me", "말 가는 중"], ["agent", "말 셋"]])));
    await settled("말 셋");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 가는 중", "—", "말 셋", "말 가는 중"]);
    await press('[data-phone-back="true"]');
    await act(async () => { await (await import("./keptStore")).sweepKept([A]); });
    expect((await readTalk(by, PANE))!.match(/말 가는 중/g)!.length, "the record's own alone").toBe(2);

    // Opened again, what was said here and is in the record now is no news.
    await press('[data-phone-agent="local|w1:p1"]');
    await again.serve(spoken(2000, [...FIRST, ["me", "말 가는 중"], ["agent", "말 셋"], ["me", "말 가는 중 "]]));
    await laidOut();
    expect(talk()).not.toContain("—");
  });

  it("does so in a bot's conversation too", async () => {
    const { readTalk } = await import("./keptStore");
    const by = { room: A, credential: "credential-a" };
    const said = [mine(2, "말 하나"), reply(3, "말 둘")];
    const quiet = (rev: number, items: PhoneItem[]): PhoneThreadPage => ({ ...room(rev, items), queued: [] });
    const first = await load();
    await first.greet();
    await first.serve(agents(agent("결제 수정")), bots(1), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await answer(first, quiet(1, said));
    await settled("말 둘");
    await leave();
    const again = await load();
    await again.greet();
    await again.serve(agents(agent("결제 수정")), bots(1), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await settled("말 둘");
    const { sendBot } = await import("./botThreads");
    await act(async () => { sendBot({ kind: "talk", bot: "hide" }, "말 가는 중"); });
    await settled("말 가는 중");
    const { sent } = again.store.usePhone.getState();
    expect(sent.map((one) => [one.text, one.after])).toEqual([["말 가는 중", { id: 3, line: 3, at }]]);
    if (!sent[0]!.line) expect(talk()).toEqual(["말 하나", "말 둘", "말 가는 중"]);
    await leave();
    expect(await readTalk(by, { thread: 40 })).not.toContain("말 가는 중");
    const back = await load();
    await back.greet();
    await back.serve(agents(agent("결제 수정")), bots(2), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await answer(back, quiet(2, [...said, mine(5, "말 가는 중")]));
    await settled("말 가는 중");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 가는 중"]);
  });

  // The words last seen are said again before the computer answered: what is on screen already is not them (review round 4, S2).
  describe.each(["taken", "refused"])("the same words said again, and %s", (outcome) => {
    const taken = outcome === "taken";
    const inputs = (page: Awaited<ReturnType<typeof load>>) => page.socket.sent.map((text) => JSON.parse(text) as { type: string; request_id: string; text?: string; call?: { send?: object } });
    const again = () => [...container.querySelectorAll('[data-desk-message="me"]')].filter((one) => one.textContent!.includes("말 계속")).length;

    it.each(["the terminal", "a copy", "a copy that ends with them"])("stand at the end of a session come back to from %s", async (from) => {
      const copy = from !== "the terminal";
      // The agent works since before the first of them, so its last change says nothing of either.
      const row = agents(agent("결제 수정", { session: "one", changed_at_unix_ms: 1_000, turn: { phase: "resting", left: { background: 0, children: 0, subagents: 0 } } }));
      const talked = (first: number, words: Said[], before = 0) => { const frame = spoken(first, words); return { ...frame, updates: frame.updates.map((one, index) => ({ ...one, update: { ...one.update, messageId: `m${before + index}`, _meta: { hide: { at_ms: (before + index + 1) * 2_000 } } } })) }; };
      const WORDS: Said[] = from.endsWith("them") ? [["agent", "말 둘"], ["me", "말 계속"]] : [["agent", "말 하나"], ["me", "말 계속"], ["agent", "말 둘"]];
      let page = await load();
      const open = async () => { await page.greet({ ...HELLO, answer: true }); await page.serve(row, NOTICES); await press('[data-phone-agent="local|w1:p1"]'); };
      await open();
      await page.serve(talked(1, WORDS));
      await settled("말 둘");
      if (copy) {
        await leave();
        page = await load();
        await open();
        await settled("말 둘");
      } else for (const tab of ["terminal", "conversation"] as const) await act(async () => { page.connection.setTab(tab); });
      expect(page.store.usePhone.getState().detail?.awaits).toBe(copy ? "copy" : "view");
      await act(async () => { page.connection.sendMessage("말 계속"); });
      await laidOut();
      expect(again()).toBe(2);
      // The computer's answer, from before it took the new words.
      await page.serve(copy ? talked(100, WORDS) : spoken(4, [], { mode: "append" }));
      await laidOut();
      expect(again(), "the bubble stays").toBe(2);
      await page.serve({ type: "input_result", request_id: inputs(page).filter((one) => one.type === "input" && one.text).at(-1)!.request_id, ok: taken, reason: taken ? null : "failed" });
      await laidOut();
      expect([again(), (q("[data-phone-reply]") as HTMLTextAreaElement).value, q("[data-phone-input-error]") !== null]).toEqual(taken ? [2, "", false] : [1, "말 계속", true]);
      if (!taken) return;
      // Its record then takes the bubble's place.
      await page.serve(copy ? talked(100, [...WORDS, ["me", "말 계속"], ["agent", "말 끝"]]) : { ...talked(4, [["me", "말 계속"], ["agent", "말 끝"]], 3), mode: "append" });
      await settled("말 끝");
      expect(again()).toBe(2);
      expect(page.store.usePhone.getState().sent).toEqual([]);
    });

    it("stand at the end of a bot's copy", async () => {
      const said = [reply(2, "말 하나"), mine(3, "말 계속"), reply(4, "말 둘")];
      const quiet = (rev: number, items: PhoneItem[]): PhoneThreadPage => ({ ...room(rev, items), queued: [] });
      // At rest, so its words go to the conversation; its row last moved before all of them.
      const rested = (rev: number) => { const frame = bots(rev); const [bot] = frame.bots; return { ...frame, bots: [{ ...bot!, turn: false, conversation: { ...bot!.conversation, row: { ...row(rev), state: "done", mark: "done" } } }] }; };
      const open = async () => { const page = await load(); await page.greet(); await page.serve(agents(agent("결제 수정")), rested(1), NOTICES); await press('[data-phone-bot="hide"] button'); return page; };
      const first = await open();
      await answer(first, quiet(1, said));
      await settled("말 둘");
      await leave();
      const page = await open();
      await settled("말 둘");
      const { sendBot } = await import("./botThreads");
      await act(async () => { sendBot({ kind: "talk", bot: "hide" }, "말 계속"); });
      await laidOut();
      expect(again()).toBe(2);
      await answer(page, quiet(1, said));
      await laidOut();
      expect(again(), "the bubble stays").toBe(2);
      const { request_id } = inputs(page).filter((one) => one.type === "bot_thread" && one.call?.send).at(-1)!;
      await page.serve(taken ? { type: "bot_thread_result", request_id, ok: true, value: { thread: 40 } } : { type: "bot_thread_result", request_id, ok: false, code: "failed" });
      await laidOut();
      expect([again(), page.store.usePhone.getState().botDrafts["bot:hide"]?.text ?? ""]).toEqual(taken ? [2, ""] : [1, "말 계속"]);
      if (!taken) return;
      await page.serve(rested(2));
      await answer(page, quiet(2, [...said, mine(5, "말 계속"), reply(6, "말 끝")]));
      await settled("말 끝");
      expect(again()).toBe(2);
      expect(page.store.usePhone.getState().sent).toEqual([]);
    });
  });

  it("waits for all that queued on a link that held before it says a bot said nothing new", async () => {
    const said = [mine(2, "말 하나"), reply(3, "말 둘")];
    const page = await load();
    await page.greet();
    await page.serve(agents(agent("결제 수정")), bots(1), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await answer(page, { ...room(1, said), queued: [] });
    await settled("말 둘");
    const seen = vi.spyOn(document, "visibilityState", "get");
    const go = (state: DocumentVisibilityState) => act(async () => { seen.mockReturnValue(state); document.dispatchEvent(new Event("visibilitychange")); });
    await go("hidden");
    await go("visible");
    // Two frames of its list waited: the first says nothing moved, the second that something did.
    await page.serve({ ...bots(1) }, bots(2));
    await page.serve({ type: "pong", id: 1 });
    await answer(page, { ...room(2, [...said, reply(4, "말 셋")]), queued: [] });
    await settled("말 셋");
    expect(talk()).toEqual(["말 하나", "말 둘", "—", "말 셋"]);
  });

  it("does so for a thread a reload opens by its address, and never for a thread that began at another time", async () => {
    const thread = (began: number): PhoneThreadRow => ({ ...row(1), number: 7, title: "서명 확인", state: "done", mark: "done", at_unix_ms: began });
    const listed = (began: number) => ({ ...bots(1), rows: [thread(began)] });
    address.search = `?host=${A}&bot=hide&thread=7`;
    const first = await load();
    await first.greet();
    await first.serve(agents(agent("결제 수정")), listed(at), NOTICES);
    await answer(first, { ...room(1, [mine(2, "말 하나"), reply(3, "말 둘")]), row: thread(at), queued: [] });
    await settled("말 둘");
    await leave();
    const again = await load();
    await settled("말 둘");
    await again.greet();
    await again.serve(agents(agent("결제 수정")), listed(at + 5), NOTICES);
    await leave();
    // The kept list names a thread begun since under the same number.
    await load();
    await act(async () => { await (await import("./keptStore")).sweepKept([A]); });
    await laidOut();
    expect(q('[data-phone-bot-thread="7"]')).not.toBeNull();
    expect(container.textContent).not.toContain("말 둘");
  });

  it("does the same for a bot's conversation, its waiting card and its running turn left out", async () => {
    const said = [mine(2, "말 하나"), reply(3, "말 둘"), card];
    const first = await load();
    await first.greet();
    await first.serve(agents(agent("결제 수정")), bots(1), NOTICES);
    await press('[data-phone-bot="hide"] button');
    await answer(first, room(1, said));
    await settled("카드로 물어봐요?");
    expect(container.textContent).toContain("기다리는 말");
    await leave();

    const again = await load();
    await press('[data-phone-bot="hide"] button');
    await settled("말 둘");
    expect(talk()).toEqual(["말 하나", "말 둘"]);
    expect(container.textContent).not.toMatch(/카드로 물어봐요|기다리는 말/);
    expect(q("[data-conversation-working]")).toBeNull();
    await again.greet();
    await again.serve(agents(agent("결제 수정")), bots(2), NOTICES);
    expect(dot()).not.toBeNull();
    await answer(again, room(2, [...said, mine(5, "말 셋"), reply(6, "말 넷")]));
    await settled("말 넷");
    // The card that waited all along is no news; it stands again since the computer says so.
    expect(container.textContent).toContain("카드로 물어봐요?");
    expect(talk()).toEqual(["말 하나", "말 둘", "말 셋", "—", "말 넷"]);
    expect(dot()).toBeNull();

    await press('[data-phone-back="bots"]');
    await press('[data-phone-bot="hide"] button');
    await answer(again, room(2, [...said, mine(5, "말 셋"), reply(6, "말 넷"), mine(7, "말 다섯")]));
    await settled("말 다섯");
    expect(talk()).not.toContain("—");
  });
});
