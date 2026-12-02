// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// The phone's socket to hided with only the browser's WebSocket and clock
// substituted: what a half-open socket to a sleeping Mac looks like from the
// page is a socket that stays open and says nothing.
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

beforeEach(() => {
  FakeSocket.all = [];
  visibility = "visible";
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  window.localStorage.setItem("hide.phone.credential", "c".repeat(64));
});

afterEach(() => {
  current?.stop();
  current = null;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  window.localStorage.clear();
  vi.resetModules();
});

/** A fresh copy of the module (it keeps its socket in module state) with its store, started and greeted. */
async function connectedPhone() {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  connection.start();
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
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(45_000);
  setVisibility("visible");
  expect(socket.pings()).toEqual([]);
  expect(socket.closed).toBe(true);
  // The new socket is opened now, not after the retry's wait.
  expect(FakeSocket.all).toHaveLength(2);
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

it("asks, and keeps, a socket that sent hided something within its silence limit, however slow its answer", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(30_000);
  // Sent 30 s ago is within hided's 45 s, so the foreground asks instead of replacing.
  setVisibility("visible");
  const [id] = socket.pings();
  expect(id).toBeDefined();
  await vi.advanceTimersByTimeAsync(9_000);
  socket.receive({ type: "pong", id });
  // The ping was a send: a second return 20 s later is within the limit again.
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(20_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(2);
  socket.receive({ type: "pong", id: socket.pings()[1] });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(socket.closed).toBe(false);
  expect(usePhone.getState().connected).toBe(true);
  expect(FakeSocket.all).toHaveLength(1);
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
  const { usePhone } = await import("./store");
  connection.start();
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
