// @vitest-environment jsdom
// The app opens on the list this phone kept of a computer (mission-177 c1, c3): a page load after another, over a real IndexedDB
// implementation and the platform's cryptography, the session's socket the test's stand-in.
import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { freshPage, importAppFirst } from "./testPage";
import { PHONE_PROTOCOL } from "./phoneVersion";
import type { PhoneAgent } from "./protocol";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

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
  page.stop();
  page = null;
  for (const [target, type, listener] of listeners) target.removeEventListener(type, listener);
  listeners = [];
}

afterEach(async () => {
  await leave();
  // A computer refused in this test is one the next test's page keeps again.
  const { startKeeping } = await import("./keptStore");
  await Promise.all([A, B].map(startKeeping));
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
});

/** A load of the page: its own modules, the app drawn from its first moment. */
async function load() {
  await freshPage();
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

it("keeps what stands under the head through a launch, and closes notifications by the lists alone", async () => {
  const first = await load();
  await first.greet();
  await first.serve({ type: "meta", push_mode: "off", other_phones: 2 }, agents(agent("결제 수정")), NOTICES, { type: "pong", id: 0 });
  const others = () => q("header")!.textContent!.includes("2 other phones connected");
  expect(others()).toBe(true);
  await leave();
  closeStale.mockClear();

  const again = await load();
  expect(others()).toBe(true);
  await again.greet();
  expect(others()).toBe(true);
  await again.serve(agents(agent("결제 수정")), NOTICES);
  expect(closeStale).toHaveBeenCalled();
  await again.serve({ type: "meta", push_mode: "off", other_phones: 0 });
  expect(others()).toBe(false);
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
  await act(async () => { page.socket.readyState = 3; page.socket.onclose?.(); });
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2), { timeout: 3_000 });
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
  expect([q("[data-phone-views]"), q("[data-phone-scrollback]") !== null]).toEqual([null, true]);
  await act(async () => (q('[data-phone-back="true"]') as HTMLElement).click());
  await press("local|w1:p1");
  const looks = () => ({ tab: q('[data-phone-view="conversation"]')?.getAttribute("data-state"), terminal: q("[data-phone-scrollback]") !== null, reading: q("[data-desk-thread-reading]") !== null });
  expect(looks()).toEqual({ tab: "active", terminal: false, reading: true });
  const field = q("[data-phone-reply]");
  expect(field!.tagName, "the field of several lines from the start").toBe("TEXTAREA");
  await again.greet();
  await again.serve(agents(agent("결제 수정")), NOTICES);
  expect(looks(), "its list came, its conversation not yet").toEqual({ tab: "active", terminal: false, reading: true });
  await again.serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", messages: [{ id: 1, who: "agent", text: "다 고쳤어요", truncated: false, at_ms: 1 }], before: null });
  expect(looks()).toEqual({ tab: "active", terminal: false, reading: false });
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
