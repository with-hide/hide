// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { pairOn, pairingPage } from "./pairingPage";

// The phone's session with hided, its socket and the clock substituted (the
// pairing page's stand-in, pairingPage.ts): what a half-open session to a
// sleeping Mac looks like from the page is a socket that stays open and says
// nothing.
class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static CLOSING = 2;
  static CLOSED = 3;
  static all: FakeSocket[] = [];
  readyState = FakeSocket.CONNECTING;
  sent: { type: string; id?: number }[] = [];
  closed = false;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(readonly url: string) {
    FakeSocket.all.push(this);
  }
  send(data: string): void {
    this.sent.push(JSON.parse(data) as { type: string; id?: number });
  }
  close(): void {
    this.closed = true;
    this.readyState = FakeSocket.CLOSING;
  }
  open(): void {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }
  receive(frame: object): void {
    this.onmessage?.({ data: JSON.stringify(frame) });
  }
  pings(): number[] {
    return this.sent.filter((message) => message.type === "ping").map((message) => message.id ?? -1);
  }
}

const HELLO = { type: "hello", mac_name: "Mac", phone_id: "p", name: "iPhone", vapid_public_key: "k", notifications: "unasked" };

let visibility: "visible" | "hidden" = "visible";
/** The test's copy of the module, stopped after it: its page listeners stay on the document, and a stopped copy answers none. */
let current: { stop: () => void } | null = null;

function setVisibility(next: "visible" | "hidden"): void {
  visibility = next;
  document.dispatchEvent(new Event("visibilitychange"));
}

/** The phone suspends the page it left: its clock goes on and none of its timers run. */
function suspend(ms: number): void {
  setVisibility("hidden");
  vi.setSystemTime(Date.now() + ms);
}

/** Chromium's rule for a page hidden for a minute: a timer the fifth or later in a chain of timers runs once a minute. */
function slowChainedTimers(): void {
  const set = window.setTimeout;
  let depth = 0;
  window.setTimeout = ((run: () => void, ms: number) => {
    const at = depth + 1;
    return set(() => { depth = at; try { run(); } finally { depth = 0; } }, at >= 5 ? Math.max(ms, 60_000) : ms);
  }) as typeof window.setTimeout;
}

beforeEach(() => {
  FakeSocket.all = [];
  visibility = "visible";
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  // A retry's jitter at its middle: each retry waits exactly its step.
  vi.spyOn(Math, "random").mockReturnValue(0.5);
  pairingPage();
});

afterEach(() => {
  current?.stop();
  current = null;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  window.localStorage.clear();
  vi.resetModules();
});

/** A fresh copy of the module (it keeps its socket in module state) with its store, started and greeted. */
async function connectedPhone() {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  socket.receive(HELLO);
  expect(usePhone.getState().connected).toBe(true);
  return { socket, usePhone };
}

it("asks a quiet hided after 20 s, gives the socket up 10 s later, shows the unreachable state and retries", async () => {
  const { socket, usePhone } = await connectedPhone();
  await vi.advanceTimersByTimeAsync(19_999);
  expect(socket.pings()).toEqual([]);
  await vi.advanceTimersByTimeAsync(1);
  expect(socket.pings()).toHaveLength(1);
  expect(usePhone.getState().connected).toBe(true);
  await vi.advanceTimersByTimeAsync(9_999);
  expect(usePhone.getState().connected).toBe(true);
  await vi.advanceTimersByTimeAsync(1);
  // Not waiting for the browser's close of a half-open socket.
  expect(socket.closed).toBe(true);
  expect(usePhone.getState().connected).toBe(false);
  expect(usePhone.getState().unreachable).toBe(true);
  expect(FakeSocket.all).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(FakeSocket.all).toHaveLength(2);
  // The abandoned socket closing late changes nothing about the new one.
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(HELLO);
  socket.onclose?.();
  expect(usePhone.getState().connected).toBe(true);
  expect(usePhone.getState().unreachable).toBe(false);
});

it("stays connected while hided answers, whether with a pong or any other frame", async () => {
  const { socket, usePhone } = await connectedPhone();
  let answered = 0;
  for (let second = 0; second < 150; second += 1) {
    await vi.advanceTimersByTimeAsync(1_000);
    const pings = socket.pings();
    if (pings.length > answered) {
      answered = pings.length;
      socket.receive(second % 2 === 0 ? { type: "pong", id: pings[pings.length - 1] } : { type: "meta", push_mode: "app_closed", other_phones: 0 });
    }
  }
  expect(usePhone.getState().connected).toBe(true);
  expect(FakeSocket.all).toHaveLength(1);
  // 150 s of silence between answers costs one ping per 20 s of quiet, no more.
  expect(answered).toBeGreaterThanOrEqual(5);
  expect(answered).toBeLessThanOrEqual(8);
});

// A computer whose hello offers no silence limit (an older one, or a direct socket) keeps the ping however long the page was away.
it("asks at once on returning to the foreground and does not ask a page nobody looks at", async () => {
  const { socket, usePhone } = await connectedPhone();
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(120_000);
  expect(socket.pings()).toEqual([]);
  expect(usePhone.getState().connected).toBe(true);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(9_999);
  expect(usePhone.getState().connected).toBe(true);
  await vi.advanceTimersByTimeAsync(1);
  expect(usePhone.getState().connected).toBe(false);
  expect(usePhone.getState().unreachable).toBe(true);
});

/** A relay connection's hello: hided says how long it keeps a connection it hears nothing from (`SILENT_LIMIT` in `phone.rs`). */
const RELAY_HELLO = { ...HELLO, silent_limit_ms: 45_000 };

it("replaces at once a socket left silent as long as hided keeps one, without asking it first", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(45_000);
  setVisibility("visible");
  expect(socket.pings()).toEqual([]);
  expect(socket.closed).toBe(true);
  // The new socket is opened now, not after the retry's wait, and until an attempt fails nobody says the computer is off.
  expect(FakeSocket.all).toHaveLength(2);
  expect(usePhone.getState()).toMatchObject({ connected: false, unreachable: false });
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(RELAY_HELLO);
  socket.onclose?.();
  expect(usePhone.getState().connected).toBe(true);
  // The new socket stays: the old one's late close and any retry left behind open no third one and drop nothing.
  await vi.advanceTimersByTimeAsync(15_000);
  expect(FakeSocket.all).toHaveLength(2);
  expect(next.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
});

it("replaces a socket hided let go while the page was suspended when its close comes before the foreground event", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(60_000);
  socket.onclose?.();
  expect(FakeSocket.all).toHaveLength(2);
  expect(usePhone.getState()).toMatchObject({ connected: false, unreachable: false });
  setVisibility("visible");
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(RELAY_HELLO);
  expect(FakeSocket.all).toHaveLength(2);
  expect(usePhone.getState().connected).toBe(true);
});

it("calls the computer out of reach once the socket opened for a dropped one fails too", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(45_000);
  setVisibility("visible");
  FakeSocket.all[1]!.onclose?.();
  expect(usePhone.getState()).toMatchObject({ connected: false, unreachable: true });
});

it("keeps a phone that only listens to a busy list heard: it sends within hided's silence limit and is never replaced", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  const sends: number[] = [];
  let seen = socket.sent.length;
  for (let second = 1; second <= 120; second += 1) {
    await vi.advanceTimersByTimeAsync(1_000);
    // hided sends the list every second; the phone presses nothing.
    socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
    if (socket.sent.length > seen) { sends.push(second); seen = socket.sent.length; }
  }
  expect(sends.length).toBeGreaterThanOrEqual(5);
  const gaps = sends.map((at, index) => at - (index ? sends[index - 1]! : 0));
  expect(Math.max(...gaps)).toBeLessThanOrEqual(22);
  expect(FakeSocket.all).toHaveLength(1);
  expect(usePhone.getState().connected).toBe(true);
});

it("replaces a dropped socket when the page's own timer runs before the foreground event, as on a resume from suspension", async () => {
  const { socket } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(50_000);
  // Visible again, and the timer that was due while suspended fires before the page hears of it.
  visibility = "visible";
  await vi.advanceTimersByTimeAsync(20_000);
  expect(socket.pings()).toEqual([]);
  expect(socket.closed).toBe(true);
  expect(FakeSocket.all).toHaveLength(2);
});

it("does not count an unanswered ping as heard: a second return past the limit replaces the socket at once", async () => {
  const { socket } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(30_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  // The link is dead: the ping is never answered, and the page goes away again before the answer's wait ends.
  await vi.advanceTimersByTimeAsync(1_000);
  suspend(19_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  expect(socket.closed).toBe(true);
  expect(FakeSocket.all).toHaveLength(2);
});

it("asks a socket whose last answered send is just inside the limit", async () => {
  const { socket } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(44_999);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  expect(socket.closed).toBe(false);
  expect(FakeSocket.all).toHaveLength(1);
});

it("counts silence from the first frame sent, not from when a slow socket was made", async () => {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  // The relay and its handshake take 10 s before the first frame leaves; hided starts counting then.
  await vi.advanceTimersByTimeAsync(10_000);
  socket.open();
  socket.receive(RELAY_HELLO);
  suspend(36_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  expect(socket.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
});

it("settles a reply on its way as unsent when a dropped socket is replaced, and sends nothing of it again", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  const { patch } = await import("./store");
  patch({ pendingInput: { requestId: "r1", kind: "text" } });
  suspend(45_000);
  setVisibility("visible");
  expect(usePhone.getState().pendingInput).toBeNull();
  expect(usePhone.getState().inputError).not.toBeNull();
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(RELAY_HELLO);
  expect(next.sent.map((message) => message.type ?? "first")).not.toContain("input");
});

it("asks, and keeps, a socket that sent hided something within its silence limit, however slow its answer", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  suspend(30_000);
  // Sent 30 s ago is within hided's 45 s, so the foreground asks instead of replacing.
  setVisibility("visible");
  const [id] = socket.pings();
  expect(id).toBeDefined();
  await vi.advanceTimersByTimeAsync(9_000);
  socket.receive({ type: "pong", id });
  // The ping was a send: a second return 20 s later is within the limit again.
  suspend(20_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(2);
  socket.receive({ type: "pong", id: socket.pings()[1] });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(socket.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
  expect(FakeSocket.all).toHaveLength(1);
});

// The app's own browser over the app leaves the page hidden and running (mission-177).
it("keeps its link while something stands over it: a hidden page that still runs sends inside hided's silence limit", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  setVisibility("hidden");
  slowChainedTimers();
  let sentAt = Date.now();
  let longest = 0;
  for (let second = 0; second < 300; second += 1) {
    const before = socket.pings().length;
    await vi.advanceTimersByTimeAsync(1_000);
    if (socket.pings().length === before) continue;
    longest = Math.max(longest, Date.now() - sentAt);
    sentAt = Date.now();
    socket.receive({ type: "pong", id: socket.pings().at(-1) });
  }
  expect(longest).toBeGreaterThan(0);
  expect(longest).toBeLessThan(RELAY_HELLO.silent_limit_ms);
  expect(Date.now() - sentAt).toBeLessThan(RELAY_HELLO.silent_limit_ms);
  setVisibility("visible");
  socket.receive({ type: "pong", id: socket.pings().at(-1) });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(FakeSocket.all).toHaveLength(1);
  expect(socket.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
});

it("replaces a link that died while something stood over the page, before the person is back", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  setVisibility("hidden");
  // hided answers nothing: a late answer alone does not end the socket, hided's own limit does.
  await vi.advanceTimersByTimeAsync(44_000);
  expect(socket.pings().length).toBeGreaterThan(0);
  expect(socket.closed).toBe(false);
  await vi.advanceTimersByTimeAsync(25_000);
  expect(socket.closed).toBe(true);
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(RELAY_HELLO);
  setVisibility("visible");
  expect(usePhone.getState().connected).toBe(true);
  expect(FakeSocket.all).toHaveLength(2);
});

it("keeps a socket that answers the foreground check", async () => {
  const { socket, usePhone } = await connectedPhone();
  await vi.advanceTimersByTimeAsync(5_000);
  setVisibility("hidden");
  setVisibility("visible");
  const [id] = socket.pings();
  expect(id).toBeDefined();
  socket.receive({ type: "pong", id });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(usePhone.getState().connected).toBe(true);
  expect(socket.closed).toBe(false);
});

it("gives up a new socket that never says hello after 15 s and tries again", async () => {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  await vi.advanceTimersByTimeAsync(14_999);
  expect(socket.closed).toBe(false);
  await vi.advanceTimersByTimeAsync(1);
  expect(socket.closed).toBe(true);
  expect(usePhone.getState().unreachable).toBe(true);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(FakeSocket.all).toHaveLength(2);
});

it.each(["apns_registration", "fcm_registration"])("marks a computer that refuses the app's %s as outdated and keeps the session", async (request) => {
  const { socket, usePhone } = await connectedPhone();
  const { useAppPush } = await import("./appPush");
  expect(useAppPush.getState().outdated).toBe(false);
  socket.receive({ type: "refused_request", request, reason: "not_allowed" });
  expect(useAppPush.getState().outdated).toBe(true);
  expect(socket.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(FakeSocket.all).toHaveLength(1);
});

it("leaves the app's notifications alone when a computer refuses some other request", async () => {
  const { socket } = await connectedPhone();
  const { useAppPush } = await import("./appPush");
  socket.receive({ type: "refused_request", request: "start_sheet", reason: "not_allowed" });
  expect(useAppPush.getState().outdated).toBe(false);
});

// A computer that paces its sends by what the phone read (docs/relay-protocol/routing.md, Who paces what) is told every
// message, counted from the session's first; one whose hello does not ask is told nothing (an older computer).
it("confirms every message, one it cannot read too, to a computer whose hello paces by them", async () => {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  expect(socket.sent[0]).toMatchObject({ client_kind: "phone", acks: true });
  socket.receive({ ...HELLO, acks: true });
  socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
  socket.onmessage?.({ data: "not json" });
  socket.receive({ type: "pong", id: 1 });
  expect(socket.sent.filter((message) => message.type === "ack")).toEqual([1, 2, 3, 4].map((received) => ({ type: "ack", received })));
});

it("confirms nothing to a computer whose hello does not ask", async () => {
  const { socket } = await connectedPhone();
  socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
  expect(socket.sent.filter((message) => message.type === "ack")).toEqual([]);
});
