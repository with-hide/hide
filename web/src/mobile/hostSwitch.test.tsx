// @vitest-environment jsdom
// Switching computers on the phone (docs/ui-behavior/phone-app.md, the device sheet): a computer of the open bundle's phone protocol
// takes the open one's place on this page, with nothing of the old one carried over; another protocol loads the start page. The page
// runs as the app ships it, with the encrypted socket (proved by the phone e2e) and the app's Keychain and push bridge substituted.
import { IDBFactory } from "fake-indexeddb";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { freshPage, importAppFirst } from "./testPage";
import { PHONE_PROTOCOL } from "./phoneVersion";
import type { PhoneAgent, PhoneBot, PhoneMission, PhoneThreadRow } from "./protocol";
import { notice } from "../../test/notices";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

importAppFirst();

class FakeSocket {
  static all: FakeSocket[] = [];
  readyState = 0;
  sent: Record<string, unknown>[] = [];
  closed = false;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(readonly host: { room: string }, readonly versionMismatch: (protocol: number) => void) {
    FakeSocket.all.push(this);
  }
  send(data: string): void {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close(): void {
    this.closed = true;
    this.readyState = 3;
  }
  open(): void {
    this.readyState = 1;
    this.onopen?.();
  }
  receive(frame: object): void {
    this.onmessage?.({ data: JSON.stringify(frame) });
  }
}
vi.mock("./relaySocket", () => ({ RelaySocket: FakeSocket }));
/** The pairing a QR load reads, held until a test settles it; none by default, as a page opened without a QR. */
const pairing = vi.hoisted(() => ({ next: null as Promise<unknown> | null }));
vi.mock("./relayRuntime", async (actual) => ({ ...await actual<typeof import("./relayRuntime")>(), takePairing: () => pairing.next ?? Promise.resolve(null) }));

const A = "a".repeat(43);
const B = "b".repeat(43);
const FCM = { found: true, service: "fcm", token: "c".repeat(26) + ":APA91b" + "d".repeat(120), p256dh: "P".repeat(87), auth: "A".repeat(22) };
const listed: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "메모리 사용량 측정", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false };
const hello = (name: string) => ({ type: "hello", mac_name: name, phone_id: "phone-one", name: "Phone", vapid_public_key: "k", notifications: "on", answer: true, attachments: true });
const AGENTS = { type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null };

/** The page's address, which `history.pushState` moves as a browser does. */
let address: { protocol: string; pathname: string; search: string; hash: string; href: string; assign: ReturnType<typeof vi.fn>; replace: ReturnType<typeof vi.fn>; reload: ReturnType<typeof vi.fn> };
/** Registrations the app's push bridge holds back, by room, until a test lets them go. */
let held: Map<string, () => void>;
let enabled: string[];
/** Whether the app's push bridge fails the key it was asked for. */
let failing: boolean;
let root: Root;
let container: HTMLElement;
/** The window and document listeners a test's page added, removed after it, so an earlier page never answers a later test's Back. */
let listeners: [EventTarget, string, EventListenerOrEventListenerObject][];
/** The page's connection, ended after the test: a retry left running would open its socket in the next one. */
let page: { stop: () => void } | null;

beforeEach(() => {
  FakeSocket.all = [];
  listeners = [];
  page = null;
  for (const target of [window, document]) {
    const add = target.addEventListener.bind(target);
    vi.spyOn(target, "addEventListener").mockImplementation((type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions) => {
      listeners.push([target, type, listener]);
      add(type, listener, options);
    });
  }
  held = new Map();
  enabled = [];
  failing = false;
  pairing.next = null;
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.spyOn(window.navigator, "language", "get").mockReturnValue("en-US");
  address = { protocol: "capacitor:", pathname: "/p/5/", search: `?host=${A}`, hash: "", href: `capacitor://localhost/p/5/?host=${A}`, assign: vi.fn(), replace: vi.fn(), reload: vi.fn() };
  vi.stubGlobal("location", address);
  vi.spyOn(window.history, "pushState").mockImplementation((_state, _title, url) => {
    const next = new URL(String(url), "capacitor://localhost");
    address.pathname = next.pathname;
    address.search = next.search;
    address.href = next.href;
  });
  const native: Record<string, (options?: Record<string, unknown>) => unknown> = {
    "HideKeychain.list": () => ({ rooms: [A, B] }),
    "HideKeychain.read": (options) => ({ found: true, noiseKey: "n".repeat(43), credential: `credential-${String(options?.room).slice(0, 1)}` }),
    "HideKeychain.save": () => undefined,
    "HidePush.state": () => ({ permission: "granted" }),
    "HidePush.enable": (options) => {
      const room = String(options?.room);
      enabled.push(room);
      const hold = held.get(room);
      const answer = () => { if (failing) throw new Error("no_key"); return FCM; };
      return hold ? new Promise((resolve, reject) => held.set(room, () => { try { resolve(answer()); } catch (error) { reject(error as Error); } })) : answer();
    },
    "HidePush.registration": () => FCM,
    "HidePush.forget": () => undefined,
  };
  vi.stubGlobal("Capacitor", {
    isPluginAvailable: (name: string) => name === "HidePush",
    nativePromise: async (plugin: string, method: string, options?: Record<string, unknown>) => {
      const call = native[`${plugin}.${method}`];
      if (!call) throw Object.assign(new Error(`${plugin}.${method}`), { code: "unimplemented" });
      return call(options);
    },
    addListener: () => ({ remove: () => undefined }),
  });
  localStorage.clear();
  localStorage.setItem("hide.phone.hosts.app.v1", JSON.stringify([
    { room: A, name: "Mac A", protocol: PHONE_PROTOCOL, lastSeen: null },
    { room: B, name: "Mac B", protocol: PHONE_PROTOCOL, lastSeen: null },
  ]));
  localStorage.setItem("hide.phone.app-push", "on");
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  page?.stop();
  for (const [target, type, listener] of listeners) target.removeEventListener(type, listener);
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
});

/** A fresh page open on computer A, its list drawn, its agent's detail open with words typed in the reply. */
async function pageOnA() {
  await freshPage();
  const connection = await import("./connection");
  page = connection;
  const { usePhone, patch } = await import("./store");
  const hosts = await import("./hosts");
  const { App } = await import("./App");
  connection.start();
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(1));
  const a = FakeSocket.all[0]!;
  expect(a.host.room).toBe(A);
  const serve = (socket: FakeSocket, frame: object) => act(async () => socket.receive(frame));
  await act(async () => a.open());
  await serve(a, hello("Mac A"));
  await serve(a, AGENTS);
  await serve(a, { type: "automations", items: [] });
  await act(async () => root.render(<App />));
  // Its row stands in 쉬는 중, on the 에이전트 tab (mission-131).
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  const field = () => container.querySelector<HTMLTextAreaElement>("[data-phone-reply]");
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field()!, "A에게 쓰던 답장");
    field()!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect(field()!.value).toBe("A에게 쓰던 답장");
  // What a page keeps of a computer besides its list: an answer picked, a mission's draft, a read on its way.
  patch({ missionDrafts: { m1: "A의 결정 초안" }, answers: { "local|w1:p1|turn:1": { choice: "1", state: "sent" } }, pendingInput: { requestId: "r1", kind: "text" } });
  return { connection, usePhone, hosts, a, serve, field };
}

it("switches to a computer of the same version in place: the old one's socket ends, nothing of it stays, and the new one is entered", async () => {
  const { connection, usePhone, hosts, a, serve, field } = await pageOnA();
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  expect(b.host.room).toBe(B);
  // No page load: the address names the new computer on this bundle's page, so a reload or a shared link opens it.
  expect(address.assign).not.toHaveBeenCalled();
  expect(address.replace).not.toHaveBeenCalled();
  expect(address.pathname + address.search).toBe(`/p/5/?host=${B}`);
  expect(a.closed).toBe(true);
  const state = usePhone.getState();
  expect(state).toMatchObject({ screen: "app", macName: "Mac B", connected: false, groups: null, detail: null, missionDrafts: {}, answers: {}, pendingInput: null, notifications: "unasked" });
  // The head stays with the new name and the list says it is on its way; the old detail and its reply are gone.
  expect(container.querySelector("[data-phone-host-picker]")?.textContent).toContain("Mac B");
  expect(container.querySelector('[data-phone-list-state="connecting"]')).not.toBeNull();
  expect(container.querySelector('[data-phone-tabs="agents"]')).not.toBeNull();
  expect(field()).toBeNull();
  // A frame of the old computer that comes late reaches nothing.
  await serve(a, AGENTS);
  expect(usePhone.getState().groups).toBeNull();
  // The new computer greets and lists; its agent of the same name opens with an empty reply.
  await act(async () => b.open());
  expect(b.sent[0]).toEqual({ client_kind: "phone", token: "credential-b", acks: true, usage: true, pdf: true });
  await serve(b, hello("Mac B"));
  await serve(b, AGENTS);
  expect(usePhone.getState()).toMatchObject({ connected: true, macName: "Mac B" });
  expect(container.querySelector('[data-phone-list-state="connecting"]')).toBeNull();
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  expect(field()!.value).toBe("");
});

// Operator, 2026-12-22: words ■ took out of a conversation stand in the phone's box alone, so they outlive another computer opened here.
it("holds the words ■ took back in a bot's box through another computer and back, and shows the other one none of them", async () => {
  vi.stubGlobal("indexedDB", new IDBFactory());
  const { connection, usePhone, hosts, a, serve } = await pageOnA();
  const { boxKey, stopBot } = await import("./botThreads");
  const talk = { type: "bots", bots: [{ id: "hide", name: "Hide", conversation: { number: 9, rev: 1 } }], rows: [], asks: [] };
  const words = () => usePhone.getState().botDrafts[boxKey({ kind: "talk", bot: "hide" })]?.text;
  const calls = (socket: FakeSocket) => socket.sent.filter((one) => one.type === "bot_thread") as { request_id: string; call: object }[];
  await serve(a, { ...hello("Mac A"), bot_stop: true });
  await serve(a, talk);
  stopBot(9);
  await serve(a, { type: "bot_thread_result", request_id: calls(a)[0]!.request_id, ok: true, value: { back: "잘못 보냄", item: 7 } });
  await vi.waitFor(() => expect(calls(a).at(-1)!.call).toEqual({ stop_taken: { thread: 9, item: 7 } }));
  const open = async (room: string, name: string) => {
    await act(async () => connection.openAddress(hosts.hostLink({ room })));
    await vi.waitFor(() => expect(FakeSocket.all.at(-1)!.host.room).toBe(room));
    const socket = FakeSocket.all.at(-1)!;
    await act(async () => socket.open());
    await serve(socket, hello(name));
    await serve(socket, talk);
    const { readList } = await import("./keptStore");
    await readList({ room, credential: "" });
  };
  await open(B, "Mac B");
  expect(words()).toBeUndefined();
  await open(A, "Mac A");
  await vi.waitFor(() => expect(words()).toBe("잘못 보냄"));
});

it("saves this bundle's protocol for a computer saved at an older one once its hello comes, so the start page opens it without asking", async () => {
  localStorage.setItem("hide.phone.hosts.app.v1", JSON.stringify([
    { room: A, name: "Mac A", protocol: 4, lastSeen: null },
    { room: B, name: "Mac B", protocol: PHONE_PROTOCOL, lastSeen: null },
  ]));
  await pageOnA();
  const saved = () => (JSON.parse(localStorage.getItem("hide.phone.hosts.app.v1") ?? "[]") as { room: string; protocol: number }[]).find((host) => host.room === A);
  await vi.waitFor(() => expect(saved()?.protocol).toBe(PHONE_PROTOCOL));
});

it("shows a computer by the name its hello gives, so a phone paired before shows the new name on its next connect", async () => {
  localStorage.setItem("hide.phone.hosts.app.v1", JSON.stringify([
    { room: A, name: "mac-a.local", protocol: PHONE_PROTOCOL, lastSeen: null },
    { room: B, name: "mac-b.local", protocol: PHONE_PROTOCOL, lastSeen: null },
  ]));
  await freshPage();
  const connection = await import("./connection");
  page = connection;
  const { App } = await import("./App");
  connection.start();
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(1));
  const a = FakeSocket.all[0]!;
  const serve = (socket: FakeSocket, frame: object) => act(async () => socket.receive(frame));
  // The page draws before the open computer greets, with the names it saved.
  await act(async () => root.render(<App />));
  await act(async () => a.open());
  await serve(a, { ...hello("Mac A"), device_connect: true });
  await serve(a, AGENTS);
  const choice = (room: string) => container.querySelector(`[data-phone-computer-choice="${room}"] [data-phone-computer-name]`)?.textContent;
  // The device line folds open into every computer by name (mission-131).
  await act(async () => container.querySelector<HTMLElement>("[data-phone-device-fold-toggle]")!.click());
  await vi.waitFor(() => expect(choice(A)).toBe("Mac A"));
  // The other computer, watched under 모두, greets by its new name too: its row and its chip say it.
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  await serve(b, { ...AGENTS, groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed, pane_id: "w2:p1", root_pane_id: "w2:p1" }] }] });
  await vi.waitFor(() => expect(choice(B)).toBe("Mac B"));
  // Both rows rest in 쉬는 중, on the 에이전트 tab.
  await act(async () => container.querySelector<HTMLElement>('[data-phone-tab="agents"]')!.click());
  const chips = () => [...container.querySelectorAll("[data-phone-computer]")].map((tag) => tag.getAttribute("data-phone-computer")).sort();
  await vi.waitFor(() => expect(chips()).toEqual(["Mac A", "Mac B"]));
  const saved = () => (JSON.parse(localStorage.getItem("hide.phone.hosts.app.v1") ?? "[]") as { room: string; name: string }[]).map((host) => host.name);
  expect(saved()).toEqual(["Mac A", "Mac B"]);
});

// A thread mission's folded sessions must remain stable while the whole phone app opens its chip, including through Gathered.
it.each(["own", "other"] as const)("renders a thread mission page from %s computer's chip with folded sessions", async (computer) => {
  // jsdom has no CSS.escape; these fixture keys contain no CSS metacharacters.
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  const { connection, a, serve } = await pageOnA();
  await act(async () => connection.closeDetail());
  await serve(a, { ...hello("Mac A"), device_connect: true });
  let source = a;
  if (computer === "other") {
    await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
    source = FakeSocket.all[1]!;
    await act(async () => source.open());
    await serve(source, hello("Mac B"));
  }
  const conductor: PhoneAgent = { ...listed, pane_id: "w1:p2", root_pane_id: "w1:p2", title: "Conductor" };
  const worker: PhoneAgent = { ...conductor, pane_id: "w1:p3", root_pane_id: "w1:p3", title: "Build release" };
  const mission: PhoneMission = {
    id: "m-thread", title: "Thread release", device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
    landing_order: [], created_at_unix_ms: 1_000, started_at_unix_ms: 1_000, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: conductor },
    nodes: [{ key: "build", title: "Build release", kind: "change", depends_on: [], status: "working", blocked: null, delivery: "pr", pr: null, pr_state: null, base_pr: null, stage: null,
      attention: null, landing: null, agent_runtime: "running", worker_agent: "claude", agent: worker, escalation: null }],
  };
  const agents = { ...AGENTS, groups: [], folded: [conductor, worker] };
  const missions = { type: "missions", items: [mission], failed: false };
  const bot: PhoneBot = { id: "deploy", name: "Deploy", default: false, look: { animal: "fox", color: "teal" }, agent: "claude", model: null, effort: null, unread: false, turn: false, counts: { asking: 0, active: 1 }, more: false };
  const thread: PhoneThreadRow = { number: 12, bot: "deploy", at_unix_ms: 1_000, last_at_unix_ms: 1_000, last_reply_at_unix_ms: 1_000, agent: "claude", title: "Release", files: 0, replies: 1, sessions: 2, state: "working", wait: null, unread: false, mark: "waiting", mark_read: false, blocked: null, rev: 1, line: null, missions: [mission.id] };
  await serve(source, agents);
  await serve(source, missions);
  await serve(source, { type: "bots", bots: [bot], rows: [thread], asks: [] });
  await serve(source, { type: "notices", items: [notice("bot_thread_working", { kind: "bot", device: "local", bot: "deploy", thread: 12 }, "working")], omitted: 0, needs_you: 0 });
  const chip = () => container.querySelector<HTMLElement>('[data-phone-bot-work="12"] [data-phone-row-mission-open="m-thread"]');
  await vi.waitFor(() => expect(chip()).not.toBeNull());
  await act(async () => chip()!.click());
  if (computer === "other") {
    // The real address handler switches to B and waits for B's own frames, rather than carrying A's state over.
    await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(3));
    const opened = FakeSocket.all[2]!;
    expect(opened.host.room).toBe(B);
    await act(async () => opened.open());
    await serve(opened, hello("Mac B"));
    await serve(opened, agents);
    await serve(opened, missions);
  }
  expect(container.querySelector('[data-phone-mission-page="m-thread"] [data-phone-mission-title]')?.textContent).toBe("Thread release");
  expect(container.querySelector("[data-phone-mission-map]")?.textContent).toContain("Build release");
  await act(async () => container.querySelector<HTMLElement>("[data-phone-mission-map-toggle]")!.click());
  expect(container.querySelector('[data-phone-mission-view="steps"]')?.textContent).toContain("Build release");
});

it("loads the start page at the switched address only when the computer's join names another phone protocol", async () => {
  const { connection, hosts } = await pageOnA();
  await act(async () => connection.openAddress(hosts.missionLink({ room: B }, "m1")));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  expect(address.replace).not.toHaveBeenCalled();
  FakeSocket.all[1]!.versionMismatch(6);
  // The join's answer goes with it, so the start page opens bundle 6 rather than the stale saved protocol's again.
  expect(address.replace).toHaveBeenCalledWith(`/?host=${B}&mission=m1&protocol=6`);
});

it("goes through the start page for a computer this phone does not keep, and stays put for the open one", async () => {
  const { connection, hosts } = await pageOnA();
  const other = hosts.hostLink({ room: "z".repeat(43) });
  await act(async () => connection.openAddress(other));
  await vi.waitFor(() => expect(address.assign).toHaveBeenCalledWith(other));
  await act(async () => connection.openAddress(hosts.hostLink({ room: A })));
  expect(FakeSocket.all).toHaveLength(1);
  expect(address.assign).toHaveBeenCalledTimes(1);
});

it("registers the switched computer's notifications as a loaded page does, and never hands it the old computer's key", async () => {
  const { connection, hosts, a, serve } = await pageOnA();
  // A's registration is still being made when the operator switches.
  held.set(A, () => undefined);
  await serve(a, { type: "meta", push_mode: "app_closed", other_phones: 0 });
  await vi.waitFor(() => expect(enabled).toEqual([A]));
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  await act(async () => held.get(A)!());
  await serve(b, { type: "meta", push_mode: "app_closed", other_phones: 0 });
  await vi.waitFor(() => expect(enabled).toEqual([A, B]));
  const registrations = (socket: FakeSocket) => socket.sent.filter((message) => String(message.type).endsWith("_registration"));
  await vi.waitFor(() => expect(registrations(b)).toHaveLength(1));
  expect(registrations(a)).toHaveLength(0);
});

it("follows Back to the computer the page showed before, in place", async () => {
  const { connection, usePhone, hosts } = await pageOnA();
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  address.search = `?host=${A}`;
  await act(async () => window.dispatchEvent(new PopStateEvent("popstate")));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(3));
  expect(FakeSocket.all[2]!.host.room).toBe(A);
  expect(FakeSocket.all[1]!.closed).toBe(true);
  expect(usePhone.getState()).toMatchObject({ macName: "Mac A", groups: null, detail: null });
  expect(address.reload).not.toHaveBeenCalled();
});

it("sends the new computer nothing of the old one's uploads or replies, and its own files and replies go as new ones", async () => {
  const { connection, usePhone, hosts, a, serve } = await pageOnA();
  const uploads = await import("./uploads");
  usePhone.setState({ pendingInput: null });
  const attach = (socket: FakeSocket) => socket.sent.filter((message) => String(message.type).startsWith("attach_"));
  const inputs = (socket: FakeSocket) => socket.sent.filter((message) => message.type === "input");
  // On A: a reply sent and not answered, a file uploading with the window full, and a removed file's cancel waiting behind it.
  expect(connection.sendReply("같은 답장")).toBe(true);
  const big = uploads.reserveFile(uploads.REPLY_BAR, "big.png", "photo")!;
  await act(async () => uploads.addFile(big, { name: "big.png", bytes: new Uint8Array(uploads.CHUNK * 8), kind: "photo", thumb: null }));
  expect(attach(a).length).toBe(uploads.WINDOW);
  await act(async () => uploads.removeFile(big));
  const sentOnA = attach(a).length;
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  await serve(b, AGENTS);
  expect(attach(a).length).toBe(sentOnA);
  expect(attach(b)).toEqual([]);
  // A file picked on B starts uploading at once, and the same words on B are a new reply.
  await act(async () => connection.openDetail({ device_id: "local", pane_id: "w1:p1" }));
  const small = uploads.reserveFile(uploads.REPLY_BAR, "small.png", "photo")!;
  await act(async () => uploads.addFile(small, { name: "small.png", bytes: new Uint8Array(10), kind: "photo", thumb: null }));
  expect(attach(b)[0]).toMatchObject({ type: "attach_begin", name: "small.png" });
  await act(async () => { await uploads.removeFile(small); });
  expect(connection.sendReply("같은 답장")).toBe(true);
  expect(inputs(b)[0]!.request_id).not.toBe(inputs(a)[0]!.request_id);
});

it("reads the new computer's pictures when the old one's was still being read, and asks it for none of the old one's", async () => {
  const { connection, usePhone, hosts, a, serve } = await pageOnA();
  const { readPhoneStill } = await import("./stills");
  usePhone.setState({ pendingInput: null });
  const asked = (socket: FakeSocket) => socket.sent.filter((message) => message.type === "still_open").map((message) => message.still);
  // On A: one picture being read and one behind it in line.
  const old = Promise.allSettled([readPhoneStill("a-1"), readPhoneStill("a-2")]);
  expect(asked(a)).toEqual(["a-1"]);
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  void readPhoneStill("b-1").catch(() => undefined);
  expect(asked(b)).toEqual(["b-1"]);
  expect((await old).map((one) => one.status), "nobody waits on the computer that was left").toEqual(["rejected", "rejected"]);
});

it("reads a thread of the new computer whose number the old one's was still being read under, and answers a card's press of the old one no", async () => {
  const { connection, hosts, a, serve } = await pageOnA();
  const { readThread } = await import("./botThreads");
  const asked = (socket: FakeSocket) => socket.sent.filter((message) => message.type === "bot_thread").map((message) => message.call);
  readThread(12);
  const card = connection.phoneAutomationCall({ action: "edit", id: "a1", until: null });
  expect(asked(a)).toEqual([{ read: { thread: 12 } }]);
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  readThread(12);
  expect(asked(b)).toEqual([{ read: { thread: 12 } }]);
  expect(await card).toBe(false);
});

it("keeps the head and tabs in the app while another computer opened on one of its agents connects, then opens that agent", async () => {
  const { connection, hosts, serve } = await pageOnA();
  await act(async () => connection.closeDetail());
  await act(async () => connection.openAddress(hosts.hostLink({ room: B }, "local|w1:p1")));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  expect(container.querySelector("[data-phone-host-picker]")?.textContent).toContain("Mac B");
  expect(container.querySelector('[data-phone-tabs="agents"]')).not.toBeNull();
  expect(container.querySelector('[data-phone-list-state="connecting"]')).not.toBeNull();
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  await serve(b, AGENTS);
  expect(container.querySelector('[data-phone-detail="local|w1:p1"]')).not.toBeNull();
  expect(b.sent.some((message) => message.type === "open" && message.pane_id === "w1:p1")).toBe(true);
});

it("enters only the computer asked last when two are pressed before the saved list is read", async () => {
  const { connection, hosts } = await pageOnA();
  await act(async () => {
    connection.openAddress(hosts.hostLink({ room: B }));
    connection.openAddress(hosts.hostLink({ room: B }));
  });
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  expect(FakeSocket.all).toHaveLength(2);
  expect(window.history.pushState).toHaveBeenCalledTimes(1);
});

it.each([
  ["mission", "missions", { type: "missions", items: [], failed: false }],
  ["automation", "agents", { type: "automations", items: [] }],
] as const)("draws the list screen of a computer opened on its %s while its record is on the way, and says when it is out of reach", async (kind, tab, frame) => {
  const { connection, hosts, serve } = await pageOnA();
  const { patch } = await import("./store");
  const link = kind === "mission" ? hosts.missionLink({ room: B }, "x1") : hosts.automationLink({ room: B }, "x1");
  await act(async () => connection.openAddress(link));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  // The missions tab's list, or the 에이전트 list an automation's page opens over (mission-131).
  const tabs = () => container.querySelector(`[data-phone-tabs="${tab}"]`);
  expect(tabs()).not.toBeNull();
  expect(container.querySelector('[data-phone-list-state="connecting"]')).not.toBeNull();
  // Out of reach before its record came: the screen says so and stays.
  await act(async () => { b.readyState = 3; b.onclose?.(); });
  expect(container.querySelector('[data-phone-unreachable="true"]')).toBeNull();
  await act(async () => patch({ away: "reconnecting" }));
  expect(tabs()).not.toBeNull();
  expect(container.querySelector('[data-phone-unreachable="true"]')).not.toBeNull();
  // Its record came without the one asked for: the list stays, the waiting line goes.
  await act(async () => connection.stop());
  await act(async () => connection.openAddress(hosts.hostLink({ room: A })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(3));
  await act(async () => connection.openAddress(link));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(4));
  const again = FakeSocket.all[3]!;
  await act(async () => again.open());
  await serve(again, hello("Mac B"));
  await serve(again, AGENTS);
  await serve(again, frame);
  expect(tabs()).not.toBeNull();
  expect(container.querySelector('[data-phone-list-state="connecting"]')).toBeNull();
});

it("drops the View read in flight on the old computer: its late chunk shows and confirms nothing", async () => {
  const { connection, usePhone, hosts, a, serve } = await pageOnA();
  const { onLookTransfer } = await import("./lookTransfer");
  await act(async () => connection.openLook({ id: "v1", kind: "doc", name: "a.txt", unseen: true, at: 1 }));
  const requestId = usePhone.getState().detail!.look!.requestId!;
  await serve(a, { type: "look_head", request_id: requestId, view_id: "v1", mode: "text", size: 3, total: 3, truncated: false, chunks: 1 });
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const confirm = vi.fn();
  onLookTransfer({ type: "look_chunk", request_id: requestId, seq: 0, data: "YWJj" }, confirm);
  expect(confirm).not.toHaveBeenCalled();
});

it("keeps a notification failure of the old computer off the new one, and registers the new one when the switch is turned on across it", async () => {
  const { connection, hosts, serve } = await pageOnA();
  const { turnOnAppPush, useAppPush } = await import("./appPush");
  localStorage.removeItem("hide.phone.app-push");
  held.set(A, () => undefined);
  await act(async () => void turnOnAppPush());
  await vi.waitFor(() => expect(enabled).toEqual([A]));
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  await serve(b, hello("Mac B"));
  // B's meta comes while the choice is still off, then A's key is made: B is registered from its own.
  await serve(b, { type: "meta", push_mode: "app_closed", other_phones: 0 });
  await act(async () => held.get(A)!());
  await vi.waitFor(() => expect(b.sent.filter((message) => message.type === "fcm_registration")).toHaveLength(1));
  expect(enabled).toEqual([A, B]);
  expect(useAppPush.getState().failed).toBe(false);
});

it("does not say the notifications of the new computer failed when the old one's did after the switch", async () => {
  const { connection, hosts } = await pageOnA();
  const { turnOnAppPush, useAppPush } = await import("./appPush");
  failing = true;
  held.set(A, () => undefined);
  await act(async () => void turnOnAppPush());
  await vi.waitFor(() => expect(enabled).toEqual([A]));
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  await act(async () => held.get(A)!());
  await vi.waitFor(() => expect(useAppPush.getState().asking).toBe(false));
  expect(useAppPush.getState().failed).toBe(false);
});

it("opens the computer a notification names when the page's own load is still reading", async () => {
  await freshPage();
  const connection = await import("./connection");
  page = connection;
  const hosts = await import("./hosts");
  connection.start();
  connection.openAddress(hosts.hostLink({ room: B }, "local|w1:p1"));
  await vi.waitFor(() => expect(FakeSocket.all.length).toBeGreaterThan(0));
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  expect(FakeSocket.all.map((socket) => socket.host.room)).toEqual([B]);
  expect(connection.currentHost()?.room).toBe(B);
  expect((await import("./store")).usePhone.getState()).toMatchObject({ room: B, macName: "Mac B" });
});

it("attaches nothing to the new computer from a picker opened on the old one", async () => {
  const { connection, usePhone, hosts } = await pageOnA();
  const { pickFiles } = await import("./pickFiles");
  const picked = pickFiles();
  const field = document.querySelector<HTMLInputElement>('input[type="file"]')!;
  await act(async () => connection.openAddress(hosts.hostLink({ room: B })));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  Object.defineProperty(field, "files", { value: [new File(["x"], "a.txt")] });
  field.dispatchEvent(new Event("change"));
  expect(await picked).toEqual([]);
  expect(usePhone.getState().files).toEqual([]);
});

it("opens what a pressed address of the open computer asks in front of its detail", async () => {
  const { connection, usePhone, hosts } = await pageOnA();
  await act(async () => connection.openAddress(hosts.missionLink({ room: A }, "m1")));
  expect(usePhone.getState()).toMatchObject({ detail: null, tab: "missions", missionOpen: "m1" });
  await act(async () => connection.openAddress(hosts.hostLink({ room: A })));
  expect(usePhone.getState()).toMatchObject({ detail: null, tab: "agents", listScope: "all" });
  // A bot's tile in the 에이전트 tab's bot section opens its room (mission-131).
  await act(async () => connection.openAddress(hosts.botLink({ room: A }, "deploy")));
  expect(usePhone.getState()).toMatchObject({ detail: null, tab: "agents", botOpen: "deploy", listScope: "all" });
  expect(FakeSocket.all).toHaveLength(1);
});

// A QR load reads its pairing (the relay's WASM first) while a notification of another computer may already be opening it.
it.each(["the pairing is read after", "the pairing is read before", "the pairing fails after"] as const)(
  "keeps the notification's computer when %s it is opened, and never sends it the pairing's code",
  async (order) => {
    await freshPage();
    let settle!: (pair: unknown) => void;
    let refuse!: () => void;
    pairing.next = new Promise((resolve, reject) => { settle = resolve; refuse = () => reject(new Error("qr")); });
    const P = "p".repeat(43);
    const pair = { v: 2, room: P, noise_key: "n".repeat(43), name: "Mac P", code: "one-time-code" };
    address.search = `?host=${P}&connect=1`;
    const connection = await import("./connection");
    page = connection;
    const { usePhone } = await import("./store");
    const hosts = await import("./hosts");
    connection.start();
    connection.openAddress(hosts.hostLink({ room: B }));
    if (order === "the pairing is read before") await act(async () => settle(pair));
    await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(1));
    if (order === "the pairing is read after") await act(async () => settle(pair));
    if (order === "the pairing fails after") await act(async () => refuse());
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
    expect(FakeSocket.all.map((socket) => socket.host.room)).toEqual([B]);
    const b = FakeSocket.all[0]!;
    await act(async () => b.open());
    expect(b.sent[0]).toEqual({ client_kind: "phone", token: "credential-b", acks: true, usage: true, pdf: true });
    expect(connection.currentHost()?.room).toBe(B);
    expect(usePhone.getState()).toMatchObject({ screen: "app", room: B, macName: "Mac B", relayError: null });
    await act(async () => b.receive(hello("Mac B")));
    // B's hello is saved under B, and P is not a computer this phone keeps.
    const saved = JSON.parse(localStorage.getItem("hide.phone.hosts.app.v1")!) as { room: string; name: string }[];
    expect(saved.map((row) => [row.room, row.name])).toEqual([[A, "Mac A"], [B, "Mac B"]]);
  },
);

it("sends a computer reached by Back from a pairing page its own credential, never the pairing's code", async () => {
  await freshPage();
  const P = "p".repeat(43);
  pairing.next = Promise.resolve({ v: 2, room: P, noise_key: "n".repeat(43), name: "Mac P", code: "one-time-code" });
  address.search = `?host=${P}&connect=1`;
  const connection = await import("./connection");
  page = connection;
  connection.start();
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(1));
  const p = FakeSocket.all[0]!;
  await act(async () => p.open());
  expect(p.sent[0]).toEqual({ client_kind: "phone", pair: "one-time-code", acks: true, usage: true, pdf: true });
  address.search = `?host=${B}`;
  await act(async () => window.dispatchEvent(new PopStateEvent("popstate")));
  await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(2));
  const b = FakeSocket.all[1]!;
  await act(async () => b.open());
  expect(b.sent[0]).toEqual({ client_kind: "phone", token: "credential-b", acks: true, usage: true, pdf: true });
});
