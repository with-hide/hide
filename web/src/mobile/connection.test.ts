// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { freshPage, importPhoneApp, openPairing, pairOn } from "./testPage";

// The phone's session with hided, its socket and the clock substituted (the
// pairing page's stand-in, testPage.ts): what a half-open session to a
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

importPhoneApp(() => import("./connection"));

beforeEach(() => {
  FakeSocket.all = [];
  visibility = "visible";
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  // A retry's jitter at its middle: each retry waits exactly its step.
  vi.spyOn(Math, "random").mockReturnValue(0.5);
});

afterEach(() => {
  current?.stop();
  current = null;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  window.localStorage.clear();
});

/** A fresh page of the connection with its store, started and greeted. */
async function connectedPhone() {
  await freshPage();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  socket.receive(HELLO);
  expect(usePhone.getState().connected).toBe(true);
  return { connection, socket, usePhone };
}

it("asks a quiet hided after 20 s, gives the socket up 10 s later and retries", async () => {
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
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "retrying" });
  expect(FakeSocket.all).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(FakeSocket.all).toHaveLength(2);
  // The abandoned socket closing late changes nothing about the new one.
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive(HELLO);
  socket.onclose?.();
  expect(usePhone.getState().connected).toBe(true);
});

/** Another socket for each retry: `take` answers it, or the relay closes it at once as it does while the computer is off. */
async function through(ms: number, take: (socket: FakeSocket) => boolean): Promise<void> {
  let seen = FakeSocket.all.length;
  for (let at = 0; at < ms; at += 100) {
    await vi.advanceTimersByTimeAsync(100);
    for (; seen < FakeSocket.all.length; seen += 1) {
      const next = FakeSocket.all[seen]!;
      if (take(next)) { next.open(); next.receive(HELLO); } else { next.readyState = FakeSocket.CLOSED; next.onclose?.(); }
    }
  }
}

// mission-177 c2: one state, counted from the loss itself, whatever the retries in between do.
it("says nothing of a loss that ends within 5 s, reconnecting after 5 s, and off or asleep after 30 s", async () => {
  const { outOfReach } = await import("./store");
  const { socket, usePhone } = await connectedPhone();
  const said = ["connected"];
  usePhone.subscribe((state) => { const word = state.connected ? "connected" : state.away; if (said.at(-1) !== word) said.push(word); });
  socket.onclose?.();
  await through(2_000, () => true);
  expect(said).toEqual(["connected", "retrying", "connected"]);
  expect(outOfReach(usePhone.getState())).toBe(false);

  FakeSocket.all.at(-1)!.onclose?.();
  await through(4_900, () => false);
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "retrying" });
  await through(100, () => false);
  expect(usePhone.getState().away).toBe("reconnecting");
  await through(24_900, () => false);
  expect(usePhone.getState().away).toBe("reconnecting");
  await through(100, () => false);
  expect(usePhone.getState().away).toBe("unreachable");
  await through(12_000, () => true);
  expect(said).toEqual(["connected", "retrying", "connected", "retrying", "reconnecting", "unreachable", "connected"]);
  // The next loss counts from its own start.
  FakeSocket.all.at(-1)!.onclose?.();
  expect(usePhone.getState().away).toBe("retrying");
});

it("counts a loss only while the page is looked at, so coming back never opens on a line", async () => {
  const { socket, usePhone } = await connectedPhone();
  setVisibility("hidden");
  socket.onclose?.();
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "retrying" });
  setVisibility("visible");
  await vi.advanceTimersByTimeAsync(4_999);
  expect(usePhone.getState().away).toBe("retrying");
  await vi.advanceTimersByTimeAsync(1);
  expect(usePhone.getState().away).toBe("reconnecting");
  // Left again while the line stood, it comes back to the dot.
  setVisibility("hidden");
  expect(usePhone.getState().away).toBe("retrying");
});

it("counts nothing on a pairing page that waits for its press, however often the app is left and opened", async () => {
  await freshPage();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await openPairing(connection);
  setVisibility("hidden");
  setVisibility("visible");
  await vi.advanceTimersByTimeAsync(40_000);
  expect(usePhone.getState()).toMatchObject({ screen: "pair", away: "retrying" });
  expect(FakeSocket.all).toHaveLength(0);
});

it("says a computer that takes no phones is off at once, since it said so itself", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive({ type: "refused", reason: "mobile_off" });
  socket.onclose?.();
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "unreachable" });
  await vi.advanceTimersByTimeAsync(1_000);
  FakeSocket.all.at(-1)!.open();
  expect(usePhone.getState().away).toBe("unreachable");
});

it("stays connected while hided answers, whether with a pong or any other frame", async () => {
  const { socket, usePhone } = await connectedPhone();
  let answered = 0;
  for (let second = 0; second < 150; second += 1) {
    await vi.advanceTimersByTimeAsync(1_000);
    const pings = socket.pings();
    // Every other time the pong stands behind a list, longer than the phone waits for a computer that says nothing.
    if (pings.length > answered && answered % 2 === 1) {
      socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
      await vi.advanceTimersByTimeAsync(11_000);
    }
    if (pings.length > answered) {
      answered = pings.length;
      socket.receive({ type: "pong", id: pings.at(-1) });
    }
  }
  expect(usePhone.getState().connected).toBe(true);
  expect(FakeSocket.all).toHaveLength(1);
  // 150 s of silence between answers costs one ping per 20 s of quiet, no more.
  expect(answered).toBeGreaterThanOrEqual(5);
  expect(answered).toBeLessThanOrEqual(8);
});

// What the phone sends asks for room by pings of its own; none of them gives a computer that says nothing longer to answer.
it("gives up a computer that says nothing ten seconds after the first ping it left unanswered, whatever is pressed meanwhile", async () => {
  const { connection, socket, usePhone } = await connectedPhone();
  const press = (thread: number) => connection.send({ type: "bot_seen", thread, rev: 1 } as never);
  await vi.advanceTimersByTimeAsync(1);
  for (let id = 0; id < 3; id += 1) press(id);
  expect(socket.pings()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(9_000);
  for (let id = 3; id < 20; id += 1) expect(press(id)).toBe(true);
  expect(usePhone.getState().connected).toBe(true);
  // No more is on its way than has a place, and none of what waits goes to the next connection.
  expect(socket.sent.length).toBeLessThanOrEqual(7);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(usePhone.getState().connected).toBe(false);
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
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "retrying" });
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

it.each([["before", false], ["after", false], ["before", true], ["after", true]] as const)("uploads a photo picked %s the page is seen again, when the picker hid it past hided's silence limit (the relay closed the socket meanwhile: %s)", async (order, closed) => {
  const { socket, usePhone } = await connectedPhone();
  const uploads = await import("./uploads");
  socket.receive({ ...RELAY_HELLO, attachments: true });
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(60_000);
  if (closed) { socket.readyState = FakeSocket.CLOSED; socket.onclose?.(); }
  const pick = () => uploads.addFile(uploads.reserveFile(uploads.REPLY_BAR, "a.jpg", "photo")!, { name: "a.jpg", bytes: new Uint8Array(3), kind: "photo", thumb: null });
  if (order === "before") pick();
  setVisibility("visible");
  if (order === "after") pick();
  const next = FakeSocket.all[1]!;
  next.open();
  next.receive({ ...RELAY_HELLO, attachments: true });
  const [begun] = next.sent.filter((message) => message.type === "attach_begin") as unknown as { stage: string }[];
  next.receive({ type: "attach_ack", stage: begun!.stage, begun: true });
  next.receive({ type: "attach_ack", stage: begun!.stage, seq: 0 });
  next.receive({ type: "attach_ack", stage: begun!.stage, done: true });
  expect(usePhone.getState().files.map((file) => [file.name, file.state])).toEqual([["a.jpg", "ready"]]);
  expect(usePhone.getState().fileNotices).toEqual({});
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
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(50_000);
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
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(30_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  // The link is dead: the ping is never answered, and the page goes away again before the answer's wait ends.
  await vi.advanceTimersByTimeAsync(1_000);
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(19_000);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  expect(socket.closed).toBe(true);
  expect(FakeSocket.all).toHaveLength(2);
});

it("asks a socket whose last answered send is just inside the limit", async () => {
  const { socket } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(44_999);
  setVisibility("visible");
  expect(socket.pings()).toHaveLength(1);
  expect(socket.closed).toBe(false);
  expect(FakeSocket.all).toHaveLength(1);
});

it("counts silence from the first frame sent, not from when a slow socket was made", async () => {
  await freshPage();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  // The relay and its handshake take 10 s before the first frame leaves; hided starts counting then.
  await vi.advanceTimersByTimeAsync(10_000);
  socket.open();
  socket.receive(RELAY_HELLO);
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(36_000);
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
  setVisibility("hidden");
  await vi.advanceTimersByTimeAsync(45_000);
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

it("keeps its link while the app's own browser covers the page, and asks nothing once the page is left another way", async () => {
  const { socket, usePhone } = await connectedPhone();
  socket.receive(RELAY_HELLO);
  const webPage = await import("./webPage");
  const under = vi.spyOn(webPage, "underWebPage").mockReturnValue(true);
  setVisibility("hidden");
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
  under.mockReturnValue(false);
  setVisibility("visible");
  socket.receive({ type: "pong", id: socket.pings().at(-1) });
  expect(FakeSocket.all).toHaveLength(1);
  expect(usePhone.getState().connected).toBe(true);

  // The home screen, or another tab of a browser: hided hears nothing and lets the phone go (B33).
  setVisibility("hidden");
  const asked = socket.pings().length;
  await vi.advanceTimersByTimeAsync(300_000);
  expect(socket.pings()).toHaveLength(asked);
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
  await freshPage();
  const connection = await import("./connection");
  current = connection;
  const { usePhone } = await import("./store");
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  await vi.advanceTimersByTimeAsync(14_999);
  expect(socket.closed).toBe(false);
  await vi.advanceTimersByTimeAsync(1);
  expect(socket.closed).toBe(true);
  // Out of reach since Connect was pressed, not since this socket was given up.
  expect(usePhone.getState()).toMatchObject({ connected: false, away: "reconnecting" });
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

// A computer that paces its sends by what the phone read (docs/relay-protocol/routing.md, Who paces what) is told the count of its
// messages from the session's first, at every third envelope; one whose hello does not ask is told nothing (an older computer).
it("confirms every message, one it cannot read too, to a computer whose hello paces by them", async () => {
  await freshPage();
  const connection = await import("./connection");
  current = connection;
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  expect(socket.sent[0]).toMatchObject({ client_kind: "phone", acks: true });
  socket.receive({ ...HELLO, acks: true });
  socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
  socket.onmessage?.({ data: "not json" });
  expect(socket.sent.filter((message) => message.type === "ack")).toEqual([{ type: "ack", received: 3 }]);
  // Two more leave the computer room for its largest message, so nothing says so, however long they are the last.
  for (const id of [1, 2]) socket.receive({ type: "pong", id });
  await vi.advanceTimersByTimeAsync(1_000);
  expect(socket.sent.filter((message) => message.type === "ack")).toHaveLength(1);
  socket.receive({ type: "pong", id: 3 });
  expect(socket.sent.filter((message) => message.type === "ack").at(-1)).toEqual({ type: "ack", received: 6 });
});

// The relay and hided each hold eight envelopes of a phone and end its connection at the next (docs/relay-protocol/routing.md, Who
// paces what). A mobile link hands over what waited in one burst: the answers of a whole upload window and what else a busy
// computer said. The stand-in computer reads nothing while the phone answers that burst, and lets the phone go at a ninth envelope.
it("keeps its connection and its upload when a computer's answers and lists arrive in one burst", async () => {
  await freshPage();
  const connection = await import("./connection");
  const { usePhone } = await import("./store");
  const uploads = await import("./uploads");
  current = connection;
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  socket.receive({ ...HELLO, acks: true, attachments: true });
  const id = uploads.reserveFile(uploads.REPLY_BAR, "a.bin", "file")!;
  uploads.addFile(id, { name: "a.bin", bytes: new Uint8Array(uploads.CHUNK * 20), kind: "file", thumb: null });
  const begin = socket.sent.find((message) => message.type === "attach_begin") as unknown as { stage: string };
  await vi.advanceTimersByTimeAsync(1_000);
  let unread = 0;
  const send = socket.send.bind(socket);
  socket.send = (data) => {
    send(data);
    unread += 1;
    if (unread > 8) socket.onclose?.();
  };
  socket.receive({ type: "attach_ack", stage: begin.stage, begun: true });
  for (let seq = 0; seq < 3; seq += 1) socket.receive({ type: "attach_ack", stage: begin.stage, seq });
  for (let list = 0; list < 3; list += 1) socket.receive({ type: "meta", push_mode: "app_closed", other_phones: list });
  await vi.advanceTimersByTimeAsync(100);
  expect(usePhone.getState().connected).toBe(true);
  expect(usePhone.getState().files[0]).toMatchObject({ state: "uploading", sent: uploads.CHUNK * 3 });
  // Room is left for a ping and a request, and less than three envelopes it read are unconfirmed.
  expect(unread).toBeLessThanOrEqual(6);
  expect(socket.sent.filter((message) => message.type === "ack").at(-1)).toEqual({ type: "ack", received: 6 });
});

// Operator 2026-12-22: a computer that let the phone go waits to hear that its refusal was read, and only then stops waiting for it.
it("confirms a refusal, the first word of a computer that let it go while it was away", async () => {
  vi.resetModules();
  const connection = await import("./connection");
  current = connection;
  await pairOn(connection);
  const socket = FakeSocket.all[0]!;
  socket.open();
  socket.receive({ type: "refused", reason: "revoked" });
  expect(socket.sent.filter((message) => message.type === "ack")).toEqual([{ type: "ack", received: 1 }]);
});

it("confirms nothing to a computer whose hello does not ask", async () => {
  const { socket } = await connectedPhone();
  socket.receive({ type: "meta", push_mode: "app_closed", other_phones: 0 });
  expect(socket.sent.filter((message) => message.type === "ack")).toEqual([]);
});
