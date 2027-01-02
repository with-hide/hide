// @vitest-environment jsdom
// The phone's bots (PRD Hide Bot 2 B35-B37, B40, B46; mission-131, mission-135; docs/ui-behavior/phone-app.md, The phone app): three tabs, the
// 에이전트 tab's bot section above its agent rows and none against a Hide that sends no bots, the tiles with their dots, a
// thread's question as one line of 내 차례 that
// opens the thread at its card, a card answered by a choice or in the operator's own words, a box that keeps its words when
// the computer is out of reach, and a tapped notice that opens the line it rang for. A room and a thread are the desktop's own
// parts (`ThreadLines`, `DeskChat`), read here by the desktop's marks. A bot with no `conversation` is an older computer's, whose
// room is its list of posts (contract B25).
import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { pr, project } from "./prFixture";
import type { PhoneAgent, PhoneBot, PhoneBotAsk, PhoneMission, PhoneThreadPage, PhoneThreadRow, ServerFrame } from "./protocol";
import type { DeskAgent } from "../snapshot";
import { answersPing, freshPage, importPhoneApp, openHead, openPairing, pageRoot, phoneScreen, readable, onView } from "./testPage";
import { notice } from "../../test/notices";

// Talk mode is hidden in the product for now (`TALK_OFFERED`, operator 2026-12-20); the phone's talk tests keep it offered.
const talkOffer = vi.hoisted(() => ({ on: true }));
vi.mock("../voice/talkOffer", () => ({ get TALK_OFFERED() { return talkOffer.on; } }));

// jsdom draws no canvas and scrolls nothing into sight.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  Element.prototype.scrollIntoView = () => undefined;
  Element.prototype.scrollTo = () => undefined;
});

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

const NOW = Date.UTC(2026, 11, 3, 6, 0);

function bot(id: string, over: Partial<PhoneBot> = {}): PhoneBot {
  return { id, name: id === "hide" ? "Hide" : `Bot ${id}`, default: id === "hide", look: id === "hide" ? null : { animal: "fox", color: "teal" }, agent: "claude", model: "Opus 5.5", effort: "High", unread: false, turn: false, counts: { asking: 0, active: 0 }, more: false, ...over };
}

function row(number: number, over: Partial<PhoneThreadRow> = {}): PhoneThreadRow {
  return { number, bot: "deploy", at_unix_ms: NOW - 60_000, last_at_unix_ms: NOW - 30_000, last_reply_at_unix_ms: NOW - 30_000, agent: "claude", title: "Check the 1.3.1 signing", files: 0, replies: 1, sessions: 0, state: "asking", wait: null, unread: false, mark: "turn", mark_read: false, blocked: null, rev: 3, line: { kind: "text", text: "Make a new signing key?" }, ...over };
}

const ASK: PhoneBotAsk = { id: "desk:12:40", thread: 12, bot: "deploy", title: "Check the 1.3.1 signing", since_unix_ms: NOW - 30_000, ask: { kind: "bot", line: "Make a new signing key?" } };

function page(): PhoneThreadPage {
  return {
    row: row(12),
    head: { item: 38, text: "Check the 1.3.1 signing", mentions: [], files: [], at_unix_ms: NOW - 60_000 },
    items: [{ kind: "ask", id: 40, question: "Make a new signing key?", choices: ["Yes, a new one", "Keep the old one"], session: null, at_ms: NOW - 30_000, answer: null, replaced: false }],
    more: false,
    queued: [],
  };
}

const BOTS: ServerFrame = { type: "bots", bots: [bot("hide"), bot("deploy", { turn: true, counts: { asking: 1, active: 0 } }), bot("notes", { unread: true })], rows: [row(12)], asks: [ASK] };

/** The notice list a computer's core sends beside its bots frame: each thread that asks, in 내 차례, counted. */
function askedList(asks: readonly PhoneBotAsk[]): ServerFrame {
  return {
    type: "notices",
    items: asks.map((ask) => notice("bot_thread_asks", { kind: "bot", device: "local", bot: ask.bot, thread: ask.thread }, "needs_you")),
    omitted: 0,
    needs_you: asks.length,
  };
}

function olderRoomFrame(rev: number, asks: PhoneBotAsk[]): ServerFrame {
  return {
    type: "bots",
    bots: [bot("deploy", { rows_rev: rev, more: true, turn: asks.length > 0 })],
    rows: [row(20, { state: "done", mark: "done" })],
    omitted: 1,
    asks,
  };
}

it.each([false, true])("applies the shared bot ask read state in the phone (native question: %s)", async (native) => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    const ask: PhoneBotAsk = { ...ASK, ask: { kind: "session", name: "Signing", line: "Which key?" } };
    const unread = row(12, { unread: true, rev: 3 });
    await serve({ ...BOTS, rows: [unread], asks: [ask] });
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), row: unread, items: [
      { kind: "reply", id: 40, agent: "claude", text: "Which key should Signing use?", at_ms: NOW, state: "done", sessions: [], missions: [] },
    ] } satisfies PhoneThreadPage });
    expect(FakeSocket.instances.at(-1)!.sent).toContainEqual({ type: "bot_seen", thread: 12, through: 40 });

    const read = row(12, { unread: false, mark_read: !native, rev: 4 });
    await serve({ ...BOTS, rows: [read], asks: native ? [ask] : [] });
    // Back goes where the thread was opened from, the 에이전트 tab's list (mission-131, mission-135).
    await click('[data-phone-back="thread"]');
    expect(q('[data-phone-tab="agents"]')!.getAttribute("aria-current")).toBe("page");
    expect(q("[data-phone-bot-ask]") !== null).toBe(native);
    expect(q('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBe(native ? "1" : null);
    // The bot's room shows the thread in the same read state.
    await click('[data-phone-bot="deploy"] button');
    expect(q('[data-desk-line="12"] [data-desk-line-mark]')?.hasAttribute("data-mark-read")).toBe(!native);
  } finally {
    await unmount();
  }
});

// Operator 2026-12-22, option A: the phone's one line and its list's row say the mission's work in place of the bot's step,
// and keep a question the operator read, a session's too, which the mission's words say nothing of.
it("says a thread's mission in place of its bot's step on its line and in the list, and a question read over both", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    const busy = row(12, { state: "thinking", mark: "going", working_line: "Running a command", missions: ["m7"] });
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    await serve({ ...BOTS, rows: [{ ...busy, missions: [] }], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    const words = () => q('[data-desk-line="12"] [data-desk-line-words]')?.textContent;
    expect(words()).toBe("Running a command");
    await serve({ ...BOTS, rows: [busy], asks: [] });
    expect(words()).toMatch(/^Mission/);
    expect(q('[data-desk-line="12"] [data-desk-line-open]')!.getAttribute("aria-label")).toMatch(/, Running a command$/);
    const read: PhoneBotAsk = { ...ASK, ask: { kind: "session", name: "Signing", line: "Which key?" } };
    const resting = { ...BOTS, rows: [{ ...busy, state: "asking", mark: "turn", mark_read: true }], asks: [], resting: [read] } as ServerFrame;
    await serve(resting);
    expect(words()).toContain("Which key?");

    await click("[data-desk-head-now]");
    const listed = () => q('[data-phone-bot-item="12"] [data-desk-thread-row-words]')?.textContent;
    expect(listed()).toContain("Which key?");
    await serve({ ...BOTS, rows: [busy], asks: [] });
    expect(listed()).toMatch(/^Mission/);
    expect(q('[data-phone-bot-item="12"] [data-desk-thread-row-open]')!.getAttribute("aria-label")).toMatch(/, Running a command$/);
  } finally {
    await unmount();
  }
});

// mission-175 d1, the desktop's test of the same name in `DeskScreen.test.tsx`: the phone reads the same two lists.
it.each([
  { from: "another device", asker: { id: "core:mini:bot:b2", name: "Build" }, on: { device_id: "mini", device: "Mac mini" }, line: "Build on Mac mini" },
  { from: "this computer", asker: { id: "notes", name: "Bot notes" }, on: null, line: "Bot notes" },
])("names the guest of $from that asks on its question card and on the thread's line, waiting and read", async ({ asker, on, line }) => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    const device = on ? { ...asker, ...on } : null;
    const held = row(12, { participants: [{ bot: "deploy", role: "lead", state: "done" }, { bot: asker.id, role: "guest", state: "done" }], ...(device ? { device_bots: [device] } : {}) });
    const ask: PhoneBotAsk = { ...ASK, asker: asker.id, ...(device ? { device_bot: device } : {}) };
    const lists = (asks: PhoneBotAsk[], resting: PhoneBotAsk[]) => serve({ ...BOTS, rows: [held], asks, resting } as ServerFrame);
    await lists([ask], []);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    const said = () => q('[data-desk-line="12"]')!.textContent;
    expect(said()).toContain(`${line} @me: Make a new signing key?`);
    await lists([], [ask]);
    expect(said()).toContain(`${line} · Make a new signing key?`);
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const asked = page();
    await answer({ ok: true, value: { ...asked, row: held, items: asked.items.map((item) => ({ ...item, bot: asker.id })) } as PhoneThreadPage });
    const head = () => q('[data-desk-ask-card="waiting"]')!.getAttribute("aria-label");
    expect(head()).toBe(`${asker.name} asks you`);
    await lists([ask], []);
    expect(head()).toBe(`${asker.name} asks you`);
  } finally {
    await unmount();
  }
});

it("tells a computer that reads open threads which one its page shows, and marks none itself", async () => {
  const { serve, click, answer, unmount } = await connect(false, { thread_look: true });
  const told = () => FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_viewing" || message.type === "bot_seen");
  try {
    await serve({ ...BOTS, rows: [row(12, { unread: true })] });
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), row: row(12, { unread: true }) } satisfies PhoneThreadPage });
    expect(told()).toEqual([{ type: "bot_viewing", thread: 12 }]);
    await click('[data-phone-back="thread"]');
    expect(told().at(-1)).toEqual({ type: "bot_viewing", thread: null });
    expect(told()).toHaveLength(2);
  } finally {
    await unmount();
  }
});

// mission-150 T2, the phone's part (operator 2026-12-10): a row whose press the computer laid to open a bot's thread (`opens`, or a
// 1.4.2 Mac's `bot_conductor`, which `rowOpens` alone reads) wears that bot's face in its logo's place, and the press, unread as the
// row is, opens that thread's page instead of the row's detail: the phone then tells the computer it shows that thread
// (`bot_viewing`, the `phone_viewing` threads hided hands the core), which reads the row (`thread_look.rs`,
// `a_conductor_whose_press_opens_its_thread_is_read_when_the_thread_is`). Any other row keeps its logo.
it.each(["opens", "bot_conductor"] as const)("opens the thread a row's press is laid to open (%s) and tells the computer it shows it", async (field) => {
  const { q, serve, click, answer, unmount } = await connect(false, { thread_look: true });
  const told = () => FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_viewing" || message.type === "open");
  try {
    const finished = (pane: string, over: Partial<PhoneAgent> = {}): PhoneAgent => ({ device_id: "local", pane_id: pane, root_pane_id: pane, group: "done", mark: "unread", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: NOW - 60_000, line: null, status_code: "done", demand: "none", emphasized: true, holds_notification: false, ...over });
    await serve(BOTS);
    await serve({ type: "agents", groups: [{ group: "done", count: 2, rows: [{ kind: "agent", ...finished("w1:p4", { [field]: { bot: "deploy", thread: 12 } }) }, { kind: "agent", ...finished("w1:p5") }] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="agents"]');
    expect(q('[data-phone-row="local|w1:p4"] [data-phone-conductor-bot="deploy"] [data-bot-face]')).not.toBeNull();
    expect(q('[data-phone-row="local|w1:p5"] [data-phone-conductor-bot]')).toBeNull();
    await click('[data-phone-agent="local|w1:p4"]');
    await answer({ ok: true, value: page() satisfies PhoneThreadPage });
    expect(told(), "the thread's page, never the row's detail").toEqual([{ type: "bot_viewing", thread: 12 }]);
  } finally {
    await unmount();
  }
});

it("refreshes a thread outside the bots frame and updates its older room row after reading", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    const unread = row(12, { unread: true });
    const read = row(12, { mark_read: true, rev: 5 });
    const reply = { ...page(), row: unread, items: [
      { kind: "reply", id: 40, agent: "claude", text: "Which key should Signing use?", at_ms: NOW, state: "done", sessions: [], missions: [] },
    ] } satisfies PhoneThreadPage;
    await serve(olderRoomFrame(3, [ASK]));
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    await click("[data-phone-bot-more]");
    await answer({ ok: true, value: { rows: [unread], more: false } });
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const initial = calls().length;
    // A newer frame racing the page read queues one refresh, even if two revisions arrive.
    await serve(olderRoomFrame(4, [ASK]));
    await serve(olderRoomFrame(5, []));
    expect(calls()).toHaveLength(initial);
    await answer({ ok: true, value: reply });
    expect(FakeSocket.instances.at(-1)!.sent).toContainEqual({ type: "bot_seen", thread: 12, through: 40 });
    expect(calls()).toHaveLength(initial + 1);
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
    await answer({ ok: true, value: { ...reply, row: read } });
    await click('[data-phone-back="thread"]');
    expect(q('[data-desk-line="12"] [data-desk-line-mark]')?.hasAttribute("data-mark-read")).toBe(false);
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: 13, since: 3 } });
    await answer({ ok: true, value: { rows: [read], more: false } });
    expect(q('[data-desk-line="12"] [data-desk-line-mark]')?.hasAttribute("data-mark-read")).toBe(true);
    await click('[data-phone-back="bots"]');
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-ask]")).toBeNull();
  } finally {
    await unmount();
  }
});

it.each([0, 1, 2])("refreshes a cached room row when the read arrives after going back (%s busy replies)", async (failures) => {
  const { q, serve, click, calls, answer, unmount } = await connect(failures > 0);
  try {
    const unread = row(12, { unread: true, rev: 3 });
    const read = row(12, { mark_read: true, rev: 5 });
    await serve(olderRoomFrame(3, [ASK]));
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    await click("[data-phone-bot-more]");
    await answer({ ok: true, value: { rows: [unread], more: false } });
    await click('[data-desk-line="12"] [data-desk-line-open]');
    await answer({ ok: true, value: { ...page(), row: unread, items: [
      { kind: "reply", id: 40, agent: "claude", text: "Which key should Signing use?", at_ms: NOW, state: "done", sessions: [], missions: [] },
    ] } satisfies PhoneThreadPage });
    expect(FakeSocket.instances.at(-1)!.sent).toContainEqual({ type: "bot_seen", thread: 12, through: 40 });
    await click('[data-phone-back="thread"]');
    expect(q('[data-desk-line="12"] [data-desk-line-mark]')?.hasAttribute("data-mark-read")).toBe(false);
    await serve(olderRoomFrame(5, []));
    const refresh = { list: { bot: "deploy", before: 13, since: 3 } };
    expect(calls().at(-1)!.call).toEqual(refresh);
    for (let rejected = 0; rejected < failures; rejected++) {
      const callCount = calls().length;
      await answer({ ok: false, code: "busy" });
      await act(async () => vi.advanceTimersByTimeAsync(1000));
      if (rejected === 1) {
        expect(calls()).toHaveLength(callCount);
        await click("[data-phone-bot-room-retry]");
      }
      expect(calls()).toHaveLength(callCount + 1);
      expect(calls().at(-1)!.call).toEqual(refresh);
    }
    await answer({ ok: true, value: { rows: [read], more: false } });
    expect(q('[data-desk-line="12"] [data-desk-line-mark]')?.hasAttribute("data-mark-read")).toBe(true);
    expect(q("[data-phone-bot-room-retry]")).toBeNull();
    await click('[data-phone-back="bots"]');
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-ask]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("keeps a newer cached room mark when an older thread detail arrives late", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    const unread = row(12, { unread: true, rev: 3 });
    const read = row(12, { mark_read: true, rev: 5 });
    const mark = () => q('[data-desk-line="12"] [data-desk-line-mark]');
    await serve(olderRoomFrame(3, [ASK]));
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    await click("[data-phone-bot-more]");
    await answer({ ok: true, value: { rows: [unread], more: false } });
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const detail = calls().at(-1)!;
    expect(detail.call).toEqual({ read: { thread: 12 } });

    // The detail is still in flight when the thread is read on the computer.
    await click('[data-phone-back="thread"]');
    expect(mark()?.hasAttribute("data-mark-read")).toBe(false);
    await serve(olderRoomFrame(5, []));
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: 13, since: 3 } });
    await answer({ ok: true, value: { rows: [read], more: false } });
    expect(mark()?.hasAttribute("data-mark-read")).toBe(true);

    await serve({ type: "bot_thread_result", request_id: detail.request_id, ok: true, value: { ...page(), row: unread } });
    expect(mark()?.hasAttribute("data-mark-read")).toBe(true);
  } finally {
    await unmount();
  }
});

/** Presses `row` of the sheet the title of the bot's page on view opens. */
async function pressHead(row: string) {
  const sheet = await openHead([...document.querySelectorAll("[data-phone-bot-thread], [data-phone-bot-room]")].find(onView)!);
  await act(async () => sheet.querySelector<HTMLElement>(row)!.click());
}

async function connect(fakeTimers = false, hello: { find?: boolean; thread_look?: boolean; attachments?: boolean; sent_files?: boolean; spoken?: boolean; bot_approval?: boolean; bot_stop?: boolean; ask_fold?: boolean; ask_fold_many?: boolean; switch?: boolean } = {}) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.useFakeTimers({ toFake: fakeTimers ? ["Date", "setTimeout", "clearTimeout"] : ["Date"], now: NOW });
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = pageRoot(container);
  await openPairing(connection);
  // The sockets this test's app opened, each read by its own handle.
  const opened: FakeSocket[] = [];
  let socket!: FakeSocket;
  const send = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  // The computer's core lists each question its bots frame carries in 내 차례 and sends that list after it, as hided does.
  const serve = async (frame: ServerFrame) => {
    await send(frame);
    if (frame.type === "bots") await send(askedList(frame.asks ?? []));
  };
  const open = async () => {
    const before = FakeSocket.instances.length;
    await act(async () => connection.pairNow());
    socket = FakeSocket.instances[before]!;
    opened.push(socket);
    await act(async () => socket.onopen?.());
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", ...hello });
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
  };
  await open();
  await act(async () => root.render(<App />));
  const all = (selector: string) => [...container.querySelectorAll<HTMLElement>(selector)].filter(onView);
  const q = (selector: string) => all(selector)[0] ?? null;
  const click = (selector: string) => act(async () => q(selector)!.click());
  // Every bot call this phone sent, on any of its connections.
  const calls = () => opened.flatMap((one) => one.sent).filter((message) => message.type === "bot_thread") as { request_id: string; call: Record<string, unknown> }[];
  /** hided answers the last bot call. */
  const answer = (result: { ok: boolean; value?: unknown; code?: string }, request = calls().at(-1)!.request_id) => serve({ type: "bot_thread_result", request_id: request, ...result });
  const type = (selector: string, text: string) =>
    act(async () => {
      const element = q(selector) as HTMLInputElement | HTMLTextAreaElement;
      const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(prototype, "value")!.set!.call(element, text);
      element.dispatchEvent(new Event("input", { bubbles: true }));
    });
  const submit = (selector: string) => act(async () => (q(selector) as HTMLInputElement).form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  const lose = () => act(async () => {
    socket.readyState = 3;
    socket.onclose?.();
  });
  /** The connection comes back, and hided sends its frames as they are now. */
  const reconnect = async (bots: ServerFrame) => {
    await open();
    await serve(bots);
  };
  return { container, connection, store, serve, q, all, click, calls, answer, type, submit, lose, reconnect, unmount: () => act(async () => {
    root.unmount();
    connection.stop();
  }).then(() => container.remove()) };
}

importPhoneApp();

/** Where a scroller of the page was put, read from the `scrollTop` it was given over content `scrollHeight` 900 px tall: a conversation that opens at its end is put nowhere, since its box counts from there (`EndScroller`). */
function scrollPlaces(): number[] {
  const places: number[] = [];
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(900);
  vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation((value: number) => void places.push(value));
  return places;
}

// The page's address carries the open bot and thread (`followBotAddress`): each test starts on the address it found.
const ADDRESS = location.href;

afterEach(() => {
  history.replaceState(null, "", ADDRESS);
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("stands a bot's question among 내 차례's agent rows by when it asked, as the desktop's 태스크 list does, the group's count unchanged", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    const asking = (pane: string, since: number): PhoneAgent => ({ device_id: "local", pane_id: pane, root_pane_id: pane, group: "needs_you", mark: "turn", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "waiting", demand: "none", emphasized: false, holds_notification: false, request_since_unix_ms: since });
    // The core's order: the newer ask first. The bot asked 30 seconds ago, after the older agent and before the newer one.
    await serve({ type: "agents", groups: [{ group: "needs_you", count: 2, rows: [{ kind: "agent", ...asking("w1:p1", NOW - 10_000) }, { kind: "agent", ...asking("w1:p2", NOW - 3_600_000) }] }], devices: [], interface_language: "en", color_theme: null });
    await serve(BOTS);
    await serve({ ...askedList([ASK]), needs_you: 3 } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    const group = q('[data-phone-group="needs_you"]')!;
    const order = [...group.querySelectorAll<HTMLElement>("[data-phone-row], [data-phone-bot-ask]")].map((row) => row.getAttribute("data-phone-row") ?? row.getAttribute("data-phone-bot-ask"));
    expect(order).toEqual(["local|w1:p1", ASK.id, "local|w1:p2"]);
    expect(group.querySelector("[data-phone-group-count]")!.textContent).toBe("3");
    expect(all("[data-phone-turn-beyond]")).toHaveLength(0);
  } finally {
    await unmount();
  }
});

it("stands a read bot question among 쉬는 중's rows, and folds it with them", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    const resting = (pane: string, at: number): PhoneAgent => ({ device_id: "local", pane_id: pane, root_pane_id: pane, group: "seen", mark: "quiet", wait: null, descendants_working: 0, agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: at, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, turn: { rested_start_unix_ms: at } as PhoneAgent["turn"] });
    const read: PhoneBotAsk = { ...ASK, id: "desk:12:41", since_unix_ms: NOW - 120_000 };
    await serve({ type: "agents", groups: [{ group: "seen", count: 2, rows: [], more: [{ kind: "agent", ...resting("w1:p1", NOW - 60_000) }, { kind: "agent", ...resting("w1:p2", NOW - 600_000) }] }], devices: [], interface_language: "en", color_theme: null });
    await serve({ ...BOTS, asks: [], resting: [read] } as ServerFrame);
    await serve({ type: "notices", items: [notice("bot_thread_read_question", { kind: "bot", device: "local", bot: read.bot, thread: read.thread }, "seen")], omitted: 0, needs_you: 0 });
    await click('[data-phone-tab="agents"]');
    const group = () => q('[data-phone-group="seen"]')!;
    // The group's head counts the question with the two rows.
    expect(group().querySelector("[data-phone-group-count]")!.textContent).toBe("3");
    const order = [...group().querySelectorAll<HTMLElement>("[data-phone-row], [data-phone-bot-ask]")].map((row) => row.getAttribute("data-phone-row") ?? row.getAttribute("data-phone-bot-ask"));
    expect(order).toEqual(["local|w1:p1", read.id, "local|w1:p2"]);
    await click('[data-phone-group="seen"] [data-phone-fold]');
    expect(all('[data-phone-group="seen"] :is([data-phone-row], [data-phone-bot-ask])')).toHaveLength(0);
    expect(group().querySelector("[data-phone-group-count]")!.textContent).toBe("3");
    await click('[data-phone-group="seen"] [data-phone-fold]');
  } finally {
    await unmount();
  }
});

// Operator decision 2026-12-11: a thread at work is one row of 작업 중 on the phone as on the desktop, for itself and the
// sessions it started, which have no row of their own, ahead of the agent rows, its count in the group's, and a tap opens
// the thread; which threads work is the core's notice list's.
it("stands each thread at work as its own row ahead of 작업 중's agent rows, counted there, and opens it", async () => {
  const { q, serve, click, calls, unmount } = await connect();
  try {
    const working: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "w1:p1", place: null, device_label: null, changed_at_unix_ms: NOW - 5_000, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [{ kind: "agent", ...working }] }], devices: [], interface_language: "en", color_theme: null });
    await serve({ ...BOTS, asks: [], rows: [row(12, { state: "working", mark: "waiting", line: null }), row(13, { state: "thinking", mark: "going", last_at_unix_ms: NOW - 1_000, line: null })] } as ServerFrame);
    const at = (thread: number) => notice("bot_thread_working", { kind: "bot", device: "local", bot: "deploy", thread }, "working");
    await serve({ type: "notices", items: [at(12), at(13)], omitted: 0, needs_you: 0 });
    await click('[data-phone-tab="agents"]');
    const group = q('[data-phone-group="working"]')!;
    expect(group.querySelector("[data-phone-group-count]")!.textContent).toBe("3");
    const order = [...group.querySelectorAll<HTMLElement>("[data-phone-row], [data-phone-bot-work]")].map((element) => element.getAttribute("data-phone-row") ?? `#${element.getAttribute("data-phone-bot-work")}`);
    expect(order).toEqual(["#13", "#12", "local|w1:p1"]);
    expect(group.querySelector('[data-phone-bot-work="12"] [data-mark]')!.getAttribute("data-mark")).toBe("waiting");
    expect(group.querySelector('[data-phone-bot-work="12"] [data-phone-bot-read-line]')).toBeNull();
    await click('[data-phone-bot-work="12"] button');
    expect(calls().at(-1)).toMatchObject({ type: "bot_thread", call: { read: { thread: 12 } } });
  } finally {
    await unmount();
  }
});

// mission-147 (operator decision 2026-12-11): a thread that started a mission stands for it, whose sessions have no row of
// their own; its row wears the chip of each mission the core says it stands for, `!` and the warning edge while the mission waits
// on the operator, as a Conductor's row wore it. The chip opens the mission's page; the rest of the row opens the thread.
it("wears the chip of each mission a thread at work stands for, edged while the mission waits on the operator, and the chip opens the mission", async () => {
  const { q, serve, click, calls, store, unmount } = await connect();
  try {
    const asking: PhoneMission = { ...MADE_MISSION, id: "m8", title: "Ship 1.4", decision: "Which?" };
    await serve({ type: "missions", items: [MADE_MISSION, asking], failed: false });
    await serve({ ...BOTS, asks: [], rows: [row(12, { state: "working", mark: "waiting", line: null, missions: ["m8", "m7", "m-gone"] })] } as ServerFrame);
    const at = notice("bot_thread_working", { kind: "bot", device: "local", bot: "deploy", thread: 12 }, "working");
    const called = notice("thread_mission_ask", { kind: "mission", device: "local", id: "m8" }, "needs_you");
    await serve({ type: "notices", items: [at, called], omitted: 0, needs_you: 0 });
    await click('[data-phone-tab="agents"]');
    const chips = [...q('[data-phone-bot-work="12"]')!.querySelectorAll<HTMLElement>("[data-phone-row-mission]")];
    // A mission the phone was not sent draws nothing, as a Conductor row's does not.
    expect(chips.map((chip) => chip.getAttribute("data-phone-row-mission"))).toEqual(["m8", "m7"]);
    expect(chips[0]!.dataset.phoneRowMissionTurn).toBe("true");
    expect(chips[0]!.className).toContain("border-warning");
    expect(chips[1]!.dataset.phoneRowMissionTurn).toBeUndefined();
    expect(chips[1]!.className).not.toContain("border-warning");
    const sent = calls().length;
    await click('[data-phone-row-mission-open="m8"]');
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m8" });
    // The chip's press is its own: the thread is not read for it.
    expect(calls()).toHaveLength(sent);
  } finally {
    await unmount();
  }
});

// mission-147, review round 1 S1 and S4: the thread's 내 차례 line wears the same chips, and when what it asks is its mission's
// Conductor's own prompt the line opens that session, which the computer sends beside its list (`folded`), so the phone answers it.
it("wears the chips on a thread's 내 차례 line and opens the mission's session its line asks for", async () => {
  const { q, serve, click, store, unmount } = await connect();
  try {
    const conductor: PhoneAgent = { device_id: "local", pane_id: "w1:p2", root_pane_id: "w1:p2", group: "seen", mark: "waiting", wait: null, descendants_working: 0, agent_kind: "claude", title: "conductor", place: null, device_label: null, changed_at_unix_ms: NOW - 5_000, line: null, status_code: "idle", demand: "approval", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null, folded: [conductor] } as ServerFrame);
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    const ask: PhoneBotAsk = { ...ASK, ask: { kind: "session", name: "conductor", line: "Allow git push?" }, pane_id: "w1:p2", device_id: "local" };
    await serve({ ...BOTS, asks: [ask], rows: [row(12, { missions: ["m7"] })] } as ServerFrame);
    await serve({ type: "notices", items: [notice("bot_thread_asks", { kind: "bot", device: "local", bot: "deploy", thread: 12 }, "needs_you")], omitted: 0, needs_you: 1 });
    await click('[data-phone-tab="agents"]');
    const line = q(`[data-phone-bot-ask="${ask.id}"]`)!;
    expect([...line.querySelectorAll("[data-phone-row-mission]")].map((chip) => chip.getAttribute("data-phone-row-mission"))).toEqual(["m7"]);
    await click(`[data-phone-bot-ask="${ask.id}"] > button`);
    expect(store.usePhone.getState().detail?.key).toEqual({ device_id: "local", pane_id: "w1:p2" });
  } finally {
    await unmount();
  }
});

// A bounded frame may omit a live mission session. Its core-provided address must survive every open path, and a reply
// must actually leave for that address; an enabled field alone cannot detect a reply routed to the relay host instead.
it.each([
  { device_id: "mac-1", pane_id: "w1:p2" },
  { device_id: "device-b", pane_id: "remote:device-b:pane:w1:p2" },
])("opens and replies to an omitted mission session on $device_id from its line and thread tray", async (key) => {
  const { q, connection, serve, click, type, submit, answer, store, unmount } = await connect();
  try {
    const here = { device_id: "mac-1", label: null, local: true as const, connected: true, needs_you: 0, working: 0 };
    await serve({ type: "agents", groups: [], devices: [here], interface_language: "en", color_theme: null });
    const ask: PhoneBotAsk = { ...ASK, ...key, ask: { kind: "session", name: "conductor", line: "Allow git push?" } };
    await serve({ ...BOTS, asks: [ask], rows: [row(12)] } as ServerFrame);
    await click(`[data-phone-bot-ask="${ask.id}"] > button`);
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "open", ...key });
    await serve({ type: "rows", ...key, state: "ok", text: "Allow git push? (y/n)", lines: 1, more: false });
    await type("[data-phone-reply]", "yes, push");
    await submit("[data-phone-reply]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "input", ...key, text: "yes, push" });
    await serve({ type: "input_result", request_id: String(FakeSocket.instances.at(-1)!.sent.at(-1)!.request_id), ok: true, reason: null });

    // The thread page carries the same address even when no list row ever arrived.
    await act(async () => { connection.closeDetail(); store.openThread("deploy", 12); });
    await answer({ ok: true, value: { ...page(), question: { id: ask.id, since_unix_ms: NOW, ask: ask.ask, ...key } } satisfies PhoneThreadPage });
    await click("[data-tray-unfold]");
    await click("[data-phone-over-box] [data-desk-thread-ask]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "open", ...key });
    await serve({ type: "rows", ...key, state: "ok", text: "Still waiting", lines: 1, more: false });
    await type("[data-phone-reply]", "continue");
    await submit("[data-phone-reply]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "input", ...key, text: "continue" });
    await serve({ type: "rows", ...key, state: "gone" });
    expect((q("[data-phone-reply]") as HTMLInputElement).disabled).toBe(true);
  } finally {
    await unmount();
  }
});

it("keeps a noticed mission session answerable after a later frame omits it, including back and reentry, until rows says gone", async () => {
  const { q, connection, serve, type, submit, store, unmount } = await connect();
  try {
    const key = { device_id: "device-b", pane_id: "remote:device-b:pane:w1:p2" };
    const conductor: PhoneAgent = { ...key, root_pane_id: key.pane_id, group: "seen", mark: "waiting", wait: null, descendants_working: 0, agent_kind: "claude", title: "conductor", place: null, device_label: null, changed_at_unix_ms: NOW, line: null, status_code: "idle", demand: "approval", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null, folded: [conductor] });
    await act(async () => connection.openNoticed(key));
    await serve({ type: "rows", ...key, state: "ok", text: "Allow git push?", lines: 1, more: false });
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
    expect((q("[data-phone-reply]") as HTMLInputElement).disabled).toBe(false);
    await type("[data-phone-reply]", "yes after omission");
    await submit("[data-phone-reply]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "input", ...key, text: "yes after omission" });
    await serve({ type: "input_result", request_id: String(FakeSocket.instances.at(-1)!.sent.at(-1)!.request_id), ok: true, reason: null });
    // Cross-page back records the detail even though the later frame has no row to recover its kind from.
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    await act(async () => { store.openMission("m7"); connection.closeDetail(); });
    await act(async () => connection.goBack());
    await serve({ type: "rows", ...key, state: "ok", text: "Still waiting", lines: 1, more: false });
    expect((q("[data-phone-reply]") as HTMLInputElement).disabled).toBe(false);
    await type("[data-phone-reply]", "yes after back");
    await submit("[data-phone-reply]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "input", ...key, text: "yes after back" });
    await serve({ type: "input_result", request_id: String(FakeSocket.instances.at(-1)!.sent.at(-1)!.request_id), ok: true, reason: null });
    await act(async () => { connection.closeDetail(); connection.openNoticed(key); });
    await serve({ type: "rows", ...key, state: "ok", text: "Still waiting", lines: 1, more: false });
    expect((q("[data-phone-reply]") as HTMLInputElement).disabled).toBe(false);
    await type("[data-phone-reply]", "yes after reentry");
    await submit("[data-phone-reply]");
    expect(FakeSocket.instances.at(-1)!.sent.at(-1)).toMatchObject({ type: "input", ...key, text: "yes after reentry" });
    await serve({ type: "rows", ...key, state: "gone" });
    expect((q("[data-phone-reply]") as HTMLInputElement).disabled).toBe(true);
  } finally {
    await unmount();
  }
});

it("draws three tabs, and the bots as one row of tiles above the 에이전트 tab's list, with no 자동화 line; no section without bots", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    const working: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "Fix the login", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [{ kind: "agent", ...working }] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-section]")).toBeNull();
    await serve(BOTS);
    // The bar's three places, whether or not Hide Bot is on (operator decision 2026-12-07, mission-135).
    expect(all("[data-phone-tab]").map((tab) => tab.getAttribute("data-phone-tab"))).toEqual(["agents", "missions", "prs"]);
    // The question is counted in 내 차례 alone (B40), on 에이전트, the one tab that carries a number.
    expect(q('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBe("1");
    expect(q('[data-phone-tab="missions"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    // The bots are one row of tiles with no head of their own, before the first group of the list (Doop IU3tK-WzHi ③).
    const section = q("[data-phone-bot-section]")!;
    expect(section.getAttribute("data-phone-bot-section")).toBe("3");
    expect(section.querySelector("h2")).toBeNull();
    const rows = q("[data-phone-group]")!;
    expect(section.compareDocumentPosition(rows) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(all("[data-phone-bot]").map((tile) => [tile.getAttribute("data-phone-bot"), tile.getAttribute("data-phone-bot-dot")])).toEqual([["hide", null], ["deploy", "turn"], ["notes", "unread"]]);
    // A reply not read is green, as the desktop's tile (operator 2026-12-04); blue means work in progress.
    expect(document.querySelector('[data-phone-bot="notes"] [data-bot-dot="unread"]')?.className).toContain("bg-success");
    expect(q("[data-phone-bot=hide] [data-bot-face]")!.getAttribute("data-bot-face")).toBe("hide");
    expect(q("[data-phone-bot=deploy] [data-bot-face]")!.getAttribute("data-bot-face")).toBe("fox:teal");
    // One computer's bots carry no computer's letters, and the 자동화 line is gone.
    expect(q("[data-phone-bot-section] [data-phone-computer]")).toBeNull();
    expect(q("[data-phone-automations-line]")).toBeNull();
    // Hide Bot turned off: the section goes, the tabs stay.
    await serve({ type: "bots", bots: [], rows: [] });
    expect(q("[data-phone-bot-section]")).toBeNull();
    expect(all("[data-phone-tab]")).toHaveLength(3);
    expect(q("[data-phone-group]")).not.toBeNull();
  } finally {
    await unmount();
  }
});

// Contract B25: an older computer's bot keeps a list of posts, each the start of one thread. The phone draws each as a message with
// its thread's line under it, so what it listed stands there: every post, its mark, its replies' line, its day, the newest at the foot.
it("draws an older computer's posts as messages, each with its thread's line, opened at the newest", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    await serve({ ...BOTS, rows: [row(11, { text: "Ship the notes", state: "done", mark: "done", at_unix_ms: NOW - 120_000 }), row(12, { files: 2 })] });
    await click('[data-phone-tab="agents"]');
    const placed = scrollPlaces();
    await click('[data-phone-bot="deploy"] button');
    expect([q("[data-end-first] [data-desk-chat]") !== null, placed]).toEqual([true, []]);
    expect(all("[data-desk-user-words]").map((one) => one.textContent)).toEqual(["Ship the notes", "Check the 1.3.1 signing"]);
    expect(all("[data-desk-line]").map((one) => one.getAttribute("data-desk-line"))).toEqual(["11", "12"]);
    expect(all("[data-desk-thread-day]")).toHaveLength(1);
    expect(q("[data-desk-chat]")!.textContent).toContain("2 files");
    const line = () => q('[data-desk-line="12"]')!;
    expect(line().querySelector("[data-desk-line-mark]")?.getAttribute("data-desk-line-mark")).toBe("turn");
    expect(line().querySelector("[data-desk-line-words]")?.textContent).toBe("Make a new signing key?");
    // A post there has no tools, and its thread waiting for a seat no 취소: that computer takes neither from a phone.
    expect(q("[data-desk-message-hold]")).toBeNull();
    await serve({ ...BOTS, rows: [row(12, { state: "waiting", wait: 1, replies: 0, rev: 4 })], asks: [] });
    expect(q("[data-desk-line-action]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("recovers outside sources while reading older rows with no source", async () => {
  const { deskRowOf } = await import("./botDesk");
  expect(deskRowOf(row(1)).source).toBeUndefined();
  expect(deskRowOf(row(2, { outside: "terminal" })).source).toBe("terminal");
});

// PRD bot-thread-analysis B1, B5, B6, B22: the phone names a thread by Hide AI's title in its head, keeps the post's own
// words in the room's list, and says Hide AI's turn line on the reply bar and at the conversation's foot while it works.
it("keeps the post in the room, the AI title in the head, and Hide AI's turn line while the bot answers", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    const working = row(12, { title: "서명 키 점검", text: "Check the 1.3.1 signing and the notarization", state: "thinking", mark: "going", replies: 0, working_line: "서명 키 비교하는 중" });
    await serve({ ...BOTS, rows: [working], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    expect(q("[data-desk-user-words]")?.textContent).toContain("and the notarization");
    // Under the operator's own post the line draws no title (Doop 23 A); the title names the line.
    expect(q('[data-desk-line="12"] [data-desk-line-title]')).toBeNull();
    expect(q('[data-desk-line="12"] [data-desk-line-open]')?.getAttribute("aria-label")).toBe("#12 서명 키 점검");
    expect(q('[data-desk-line="12"] [data-working-line]')?.textContent).toContain("서명 키 비교하는 중");
    await click('[data-desk-line="12"] [data-desk-line-open]');
    await answer({ ok: true, value: { ...page(), row: working, items: [] } satisfies PhoneThreadPage });
    expect(q("[data-phone-thread-title]")?.textContent).toBe("#12 서명 키 점검");
    expect(q('[data-desk-item="working"] [data-working-line]')?.textContent).toBe("서명 키 비교하는 중");
    // A Mac before the post rode the row sends its first line as the title, which the room shows as the post.
    // Back goes to the room it was opened from.
    await click('[data-phone-back="thread"]');
    await serve({ ...BOTS, rows: [row(12, { title: "Check the 1.3.1 signing", rev: 4 })], asks: [] });
    expect(q("[data-desk-user-words]")?.textContent).toContain("Check the 1.3.1 signing");
  } finally {
    await unmount();
  }
});

// Operator report 2026-12-11: a thread's state moves on its row without its revision, so the phone reads no new page; the
// working line at the conversation's foot follows the row the frames carry, as the desktop's follows its live row.
it("says the working line at a thread's foot as its row starts and ends a turn, with no page read again", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    const resting = row(12, { state: "done", mark: "done", rev: 5, line: { kind: "text", text: "Signed." } });
    await serve({ ...BOTS, rows: [resting], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    await click('[data-desk-line="12"] [data-desk-line-open]');
    await answer({ ok: true, value: { ...page(), row: resting, items: [{ kind: "reply", id: 41, agent: "claude", text: "Signed.", at_ms: NOW - 20_000, state: "done", sessions: [], missions: [] }] } satisfies PhoneThreadPage });
    const working = () => q('[data-desk-item="working"] [data-working-line]');
    expect(working()).toBeNull();
    const reads = calls().length;
    await serve({ ...BOTS, rows: [{ ...resting, state: "thinking", mark: "going" }], asks: [] });
    expect(working()?.getAttribute("data-working-line")).toBe("thinking");
    await serve({ ...BOTS, rows: [{ ...resting, state: "thinking", mark: "going", working_line: "Comparing the signing keys" }], asks: [] });
    expect(working()?.textContent).toBe("Comparing the signing keys");
    await serve({ ...BOTS, rows: [resting], asks: [] });
    expect(working()).toBeNull();
    expect(calls()).toHaveLength(reads);
  } finally {
    await unmount();
  }
});

it("draws a thread's question as one line of 내 차례 that opens the thread at its card, and answers it by a choice", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    expect(q("[data-phone-bot-ask]")!.textContent).toContain("Make a new signing key?");
    // Its press says the question too.
    expect(q("[data-phone-bot-ask] button")!.getAttribute("aria-label")).toContain("Make a new signing key?");
    // 내 차례 has a line, so the list is not empty though no agent runs.
    expect(q("[data-phone-empty]")).toBeNull();
    await click("[data-phone-bot-ask] button");
    expect(q("[data-phone-bot-thread]")!.getAttribute("data-phone-bot-thread")).toBe("12");
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
    const placed = scrollPlaces();
    await answer({ ok: true, value: page() });
    // It opens at its newest line, where the waiting card stands, as the desktop's thread does.
    expect([q("[data-end-first] [data-desk-chat]") !== null, placed]).toEqual([true, []]);
    // The desktop's thread at the phone's size: its head names the thread, and the card is the desktop's, headed by the asking bot.
    expect(q("[data-phone-thread-title]")!.textContent).toBe("#12 Check the 1.3.1 signing");
    expect(q("[data-desk-ask-card=waiting]")!.getAttribute("aria-label")).toBe("Bot deploy asks you");
    expect(q('[data-desk-ask-choice="1"]')!.className).toContain("min-h-(--size-touch-target)");
    await click('[data-desk-ask-choice="1"]');
    const sent = calls().at(-1)!;
    expect(sent.call).toEqual({ send: { thread: 12, text: "Keep the old one", ask: 40, way: "choice" } });
    expect(q('[data-desk-ask-choice="0"]')!.hasAttribute("disabled")).toBe(true);
    await answer({ ok: true });
    expect(q("[data-phone-bot-card-refusal]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("shows a question's explanation as the reply's words when there is no closing reply", async () => {
  const { q, all, serve, click, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "", at_ms: NOW, state: "done" as const, sessions: [], missions: [] };
    const items = [
      ...page().items,
      { ...reply, progress: [{ text: "The **signing key** expires tomorrow.", before: 40 }], command_finished: false },
      { ...reply, id: 42, command_finished: true },
    ];
    await answer({ ok: true, value: { ...page(), items } });
    // The desktop's Markdown draws the reply's words on the phone too, once its lazily loaded language has parsed them.
    // With no closing words, its last words are its answer, never folded into its one line (frame dqk_SRhC8M ③).
    const words = () => all("[data-conversation-text]").find((one) => one.textContent?.includes("signing key"));
    await act(() => vi.waitFor(() => expect(words()?.textContent).toBe("The signing key expires tomorrow.")));
    const explanation = words()!;
    const question = q("[data-desk-ask-card=waiting]")!;
    expect(explanation.compareDocumentPosition(question) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(all("[data-desk-reply-command-done]")).toHaveLength(1);
  } finally {
    await unmount();
  }
});

it("ends a stopped reply in the end the computer wrote, with how long it worked, and none on a reply kept before it", async () => {
  const { all, serve, click, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const saved = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "", at_ms: NOW, state: "stopped" as const, sessions: [], missions: [], end: { reason: "interrupted" as const, worked_ms: 25_000 } };
    const stopped = { ...saved, id: 42, progress: [{ text: "Checking the existing key." }], command_finished: false, end: { reason: "exited" as const, worked_ms: 3_000 } };
    const older = { ...saved, id: 43, text: "kept before the end", end: undefined };
    await answer({ ok: true, value: { ...page(), items: [...page().items, saved, stopped, older] } });
    // Each ends in the desktop's turn-end line, with nothing to unfold on the phone (operator 2026-12-06); a process
    // that ended reads as one, and a reply from before the computer wrote the end draws none.
    const ends = all("[data-conversation-turn-end]");
    expect(ends.map((end) => end.textContent)).toEqual(["Interrupted · worked 25s", "Exited · worked 3s"]);
    expect(ends.every((end) => end.querySelector("button") === null)).toBe(true);
    // A stopped reply's last words stand as its words, never folded into its one line (frame dqk_SRhC8M ③).
    const progress = all("[data-conversation-text]").find((one) => one.textContent?.includes("Checking the existing key."))!;
    expect(progress).toBeDefined();
    expect(progress.compareDocumentPosition(ends[1]!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally {
    await unmount();
  }
});

it("draws the thread's context share under its words, named by its amounts, once the computer's page carries one", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  const meter = () => q('[data-phone-bot-box="thread:12"] [data-desk-context]');
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    // An older computer's page, or one whose agent has not reported yet, carries none: nothing is drawn.
    await answer({ ok: true, value: page() });
    expect(meter()).toBeNull();
    // The row moves after the turn and the page read again carries the agent's report.
    await serve({ ...BOTS, rows: [row(12, { rev: 4 })] });
    await answer({ ok: true, value: { ...page(), row: row(12, { rev: 4 }), context: { used: 45_096, size: 1_000_000 } } satisfies PhoneThreadPage });
    expect(meter()!.textContent).toBe("5%");
    expect(meter()!.getAttribute("aria-label")).toBe("Context 45.1K / 1M tokens");
    // It stands under the words, across from the agent's bar (drawing 14-4).
    expect(q('[data-phone-bot-box="thread:12"] [data-phone-bot-send]')!.compareDocumentPosition(meter()!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally {
    await unmount();
  }
});

it("answers a card in the operator's own words, and says why the core refused a card no longer waiting", async () => {
  const { q, serve, click, calls, answer, type, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    // The card has no field of its own: the box under it answers, as it does from `확인할 것`, in the same words.
    expect([q("[data-desk-ask-own]"), q("[data-desk-ask-write]")!.textContent]).toEqual([null, "Answer in my own words"]);
    await click("[data-desk-ask-write]");
    await act(async () => { await new Promise((drawn) => requestAnimationFrame(drawn)); });
    expect(document.activeElement).toBe(q("[data-phone-bot-input]"));
    await type("[data-phone-bot-input]", "Rotate it next week");
    await click("[data-phone-bot-send]");
    expect(calls().at(-1)!.call).toMatchObject({ send: { thread: 12, text: expect.stringMatching(/Rotate it next week$/), ask: 40, way: "direct" } });
    await answer({ ok: false, code: "desk_ask_not_waiting" });
    expect(q("[data-phone-bot-refusal]")!.getAttribute("data-phone-bot-refusal")).toBe("desk_ask_not_waiting");
    // The words stay until the core took them.
    expect((q("[data-phone-bot-input]") as HTMLTextAreaElement).value).toBe("Rotate it next week");
  } finally {
    await unmount();
  }
});

it.each(["bot:notes", "thread:12"])("keeps a new edit even when it spells the sent words again in %s", async (key) => {
  const { q, serve, click, answer, type, unmount } = await connect();
  try {
    await serve(BOTS);
    if (key === "bot:notes") {
      await click('[data-phone-tab="agents"]');
      await click("[data-phone-bot=notes] button");
    } else {
      await click("[data-phone-bot-ask] button");
      await answer({ ok: true, value: page() });
    }
    const input = `[data-phone-bot-input="${key}"]`;
    await type(input, "again");
    await click(`[data-phone-bot-box="${key}"] [data-phone-bot-send]`);
    await type(input, "next");
    await type(input, "again");
    await answer({ ok: true, value: { thread: 12 } });
    expect((q(input) as HTMLTextAreaElement).value).toBe("again");
  } finally {
    await unmount();
  }
});

// The key a post carries (bots node's contract, B52): a resend after a dropped link goes under the same request id and intent,
// so hided answers it with the first answer and the core makes one thread.
it("posts to a bot from its room, keeps the words when the computer is out of reach, and sends them again under the same key", async () => {
  const { q, serve, click, calls, type, lose, reconnect, unmount } = await connect();
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    // The desktop's empty room, with the first tasks that need no project, since a phone's post names none.
    expect(q('[data-desk-empty="start"]')).not.toBeNull();
    expect(q('[data-desk-example="help"]')).not.toBeNull();
    await type('[data-phone-bot-input="bot:notes"]', "Sum up today's PRs");
    await click('[data-phone-bot-box="bot:notes"] [data-phone-bot-send]');
    const first = calls().at(-1)!;
    const sent = first.call as { send: { bot: string; text: string; intent: string } };
    expect([sent.send.bot, sent.send.text]).toEqual(["notes", "Sum up today's PRs"]);
    // Its answer was lost with the connection: the words stay, and the box says it could not send.
    await lose();
    expect((q('[data-phone-bot-input="bot:notes"]') as HTMLTextAreaElement).value).toBe("Sum up today's PRs");
    expect(q('[data-phone-bot-box="bot:notes"] [data-phone-bot-refusal]')!.getAttribute("data-phone-bot-refusal")).toBe("offline");
    await reconnect(BOTS);
    await click('[data-phone-bot-box="bot:notes"] [data-phone-bot-send]');
    const again = calls().at(-1)!;
    expect([again.request_id, again.call]).toEqual([first.request_id, first.call]);
    expect(sent.send.intent).toMatch(/\S/);
  } finally {
    await unmount();
  }
});

// mission-135 phone-files: a bot's box takes files as the session's reply bar does, with the same parts and the same uploads,
// and its post names their stages once every one is in; a computer before it keeps the box without `+`.
it("attaches files in a bot's box with the reply bar's parts and uploads, and posts their stages once every one is in", async () => {
  const { q, all, serve, click, calls, answer, type, unmount } = await connect(false, { attachments: true, sent_files: true });
  try {
    const uploads = await import("./uploads");
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    const box = '[data-phone-bot-box="bot:notes"]';
    expect(q(`${box} [data-phone-attach]`)!.getAttribute("aria-label")).toBe("Attach files");
    // Picked in this box: the reply bar's uploads, its file row on this box alone.
    await act(async () => {
      const log = uploads.reserveFile("bot:notes", "holder.log", "file")!;
      uploads.addFile(log, { name: "holder.log", bytes: new TextEncoder().encode("busy 248 MB"), kind: "file", thumb: null });
    });
    expect(all(`${box} [data-phone-attached]`)).toHaveLength(1);
    const begun = () => (FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "attach_begin") as { stage: string }[]);
    const stage = begun()[0]!.stage;
    await type('[data-phone-bot-input="bot:notes"]', "Why is it busy?");
    expect((q(`${box} [data-phone-bot-send]`) as HTMLButtonElement).disabled, "send waits for the file").toBe(true);
    await serve({ type: "attach_ack", stage, done: true });
    await click(`${box} [data-phone-bot-send]`);
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "notes", text: "Why is it busy?", intent: expect.any(String), stages: [stage] } });
    // The computer lost the file: it goes up again under a new stage, and the box keeps the words and the file.
    await answer({ ok: false, code: "attachment_lost" });
    expect(begun()).toHaveLength(2);
    expect(all(`${box} [data-phone-attached]`)).toHaveLength(1);
    await serve({ type: "attach_ack", stage: begun()[1]!.stage, done: true });
    await click(`${box} [data-phone-bot-send]`);
    expect((calls().at(-1)!.call as { send: { stages: string[] } }).send.stages).toEqual([begun()[1]!.stage]);
    await answer({ ok: true, value: { thread: 49 } });
    expect(all(`${box} [data-phone-attached]`)).toHaveLength(0);
  } finally {
    await unmount();
  }
});

it("keeps a bot box's files with its words while a session's detail opens and closes", async () => {
  const { q, all, serve, click, type, connection, unmount } = await connect(false, { attachments: true, sent_files: true });
  try {
    const uploads = await import("./uploads");
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    await act(async () => {
      const log = uploads.reserveFile("bot:notes", "holder.log", "file")!;
      uploads.addFile(log, { name: "holder.log", bytes: new TextEncoder().encode("busy"), kind: "file", thumb: null });
    });
    await type('[data-phone-bot-input="bot:notes"]', "Why is it busy?");
    await act(async () => connection.openDetail({ device_id: "local", pane_id: "w1:p1" }));
    await act(async () => connection.closeDetail());
    // Back in the room, the box holds the file with the words, so a post sends both.
    expect(all('[data-phone-bot-box="bot:notes"] [data-phone-attached]')).toHaveLength(1);
    expect((q('[data-phone-bot-input="bot:notes"]') as HTMLTextAreaElement).value).toBe("Why is it busy?");
  } finally {
    await unmount();
  }
});

it("keeps a bot's box without + for a computer that takes no bot's files", async () => {
  const { q, serve, click, unmount } = await connect(false, { attachments: true });
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    expect(q('[data-phone-bot-box="bot:notes"] [data-phone-bot-input]')).not.toBeNull();
    expect(q('[data-phone-bot-box="bot:notes"] [data-phone-attach]')).toBeNull();
  } finally {
    await unmount();
  }
});

// mission-135 phone-files: a picture sent with a thread's message is read by the name Hide kept it under, as a mission step's
// kept picture is, and opens large in the desktop's picture view; any other file stays its name, and a computer before it sends
// no such read.
it("reads a thread's sent picture by its stored name and opens it large, and leaves any other file its name", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:picture", revokeObjectURL: () => undefined }));
  const stored = "01234567-0123-4123-8123-0123456789ab-0-shot.png";
  // A computer before stored names (no `sent_files`) sends each file's name alone.
  const withFiles = (sends: boolean): PhoneThreadPage => ({ ...page(), items: [
    { kind: "user", id: 39, text: "See this", at_ms: NOW - 40_000, mentions: [], files: sends ? [{ name: "shot.png", stored }, { name: "notes.md" }] : ["shot.png", "notes.md"] },
    ...page().items,
  ] });
  for (const sends of [false, true]) {
    history.replaceState(null, "", ADDRESS);
    const { q, serve, click, answer, unmount } = await connect(false, sends ? { sent_files: true } : {});
    try {
      await serve(BOTS);
      await click("[data-phone-bot-ask] button");
      await answer({ ok: true, value: withFiles(sends) });
      const opens = () => FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "still_open");
      expect(q('[aria-label="notes.md"]'), "any other file is its name").not.toBeNull();
      if (!sends) {
        expect(opens()).toEqual([]);
        expect(q('[data-desk-attachment-open="shot.png"]')).toBeNull();
        continue;
      }
      expect(opens()).toEqual([{ type: "still_open", request_id: expect.any(String), sent: stored }]);
      const request = (opens()[0] as { request_id: string }).request_id;
      const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2];
      await serve({ type: "look_head", request_id: request, view_id: stored, mode: "image", size: png.length, total: png.length, truncated: false, chunks: 1 });
      await serve({ type: "look_chunk", request_id: request, seq: 0, data: btoa(String.fromCharCode(...png)) });
      await serve({ type: "look_end", request_id: request, view_id: stored });
      await click('[data-desk-attachment-open="shot.png"]');
      expect(document.querySelector<HTMLImageElement>("[data-image-preview] img")!.src).toBe("blob:picture");
    } finally {
      await unmount();
    }
  }
});

it("opens the line a tapped notice rang for: a thread at its card, a mission's page, an automation's page", async () => {
  const { connection, store, serve, q, unmount } = await connect();
  try {
    // Tapped before the bots frame came: it waits for it.
    await act(async () => connection.openNoticed({ device_id: "hide:bot", pane_id: "desk:12:40" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", botNoticed: "desk:12:40" });
    await serve(BOTS);
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", botOpen: "deploy", threadOpen: 12, botNoticed: null });
    expect(q("[data-phone-bot-thread]")!.getAttribute("data-phone-bot-thread")).toBe("12");
    // A question answered since still opens its thread, by the number in its id.
    await serve({ ...BOTS, asks: [] } as ServerFrame);
    await act(async () => connection.openNoticed({ device_id: "hide:bot", pane_id: "desk:12:40" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", botOpen: "deploy", threadOpen: 12 });
    await act(async () => connection.openNoticed({ device_id: "hide:mission", pane_id: "m1" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m1" });
    await act(async () => connection.openNoticed({ device_id: "hide:automation", pane_id: "nightly" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", automationOpen: "nightly" });
  } finally {
    await unmount();
  }
});

// PRD Hide Bot 2 B49: a mission a bot's reply names opens the phone's mission page, while the missions frame holds it.
it("opens the phone's mission page from a mission a reply names", async () => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    const mission: PhoneMission = {
      id: "m7", title: "Ship 1.3.1", device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
      landing_order: [], created_at_unix_ms: NOW - 60_000, started_at_unix_ms: NOW - 60_000, closed_at_unix_ms: null, stale: false,
      conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [],
    };
    await serve({ type: "missions", items: [mission], failed: false });
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "Started @mission(m7 Ship 1.3.1) for the signing.", at_ms: NOW - 10_000, state: "done" as const, sessions: [], missions: [{ id: "m7", title: "Ship 1.3.1" }] };
    await answer({ ok: true, value: { ...page(), items: [...page().items, reply] } });
    // The desktop's mission chip on one line, with the mission's title, read from the phone's missions frame (mission-135).
    expect(q('[data-mission-chip="m7"]')!.textContent).toContain("Ship 1.3.1");
    expect(q('[data-mission-chip="m7"]')!.getAttribute("data-mission-chip-lines")).toBe("1");
    // At the phone's size: no cells (operator 2026-12-07).
    expect(q('[data-mission-chip="m7"] [data-progress-cells]')).toBeNull();
    await click('[data-mission-chip="m7"]');
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m7" });
  } finally {
    await unmount();
  }
});

// mission-149: the operator's answer to a mission stands in the thread's conversation where it was given, drawn with the
// desktop's line at the phone's size: where it is while the mission holds it, and a press opens the mission's page.
it("draws the operator's answer to a mission as the desktop's one line, where it was given, and opens the mission's page", async () => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    const mission: PhoneMission = {
      id: "mission-148", title: "목록 열", device_id: "local", device_label: null, status: "running", decision: "목록 열이 끌 때 어떻게 따라올까요?",
      question: { key: 2, why: null, options: ["실시간으로 따라오게", "놓을 때만"], recommend: 1, node: null, asked_at_unix_ms: NOW - 60_000 },
      answer: { key: 2, text: "실시간으로 따라오게", option: 1, state: "unconfirmed" }, answer_failed: null,
      landing_order: [], created_at_unix_ms: NOW - 60_000, started_at_unix_ms: NOW - 60_000, closed_at_unix_ms: null, stale: false,
      conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [],
    };
    await serve({ type: "missions", items: [mission], failed: false });
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const answered = { kind: "mission_answer" as const, id: 41, mission: "mission-148", question: "목록 열이 끌 때 어떻게 따라올까요?", answer: "실시간으로 따라오게", option: 1, key: 2, at_ms: NOW - 10_000 };
    const reply = { kind: "reply" as const, id: 42, agent: "claude" as const, text: "답을 받았어요", at_ms: NOW, state: "done" as const, sessions: [], missions: [] };
    await answer({ ok: true, value: { ...page(), items: [...page().items, answered, reply] } });
    const line = q("[data-desk-item='mission_answer']")!;
    expect(line.textContent).toContain("M148");
    expect(line.textContent).toContain("실시간으로 따라오게");
    expect(line.getAttribute("data-mission-answer-state")).toBe("unconfirmed");
    expect(line.querySelector("[data-mission-answer-resend]")).not.toBeNull();
    await serve({ type: "missions", items: [{ ...mission, conductor: { ...mission.conductor, thread: { bot: "deploy", thread: 12 } }, answer: { key: 2, text: answered.answer, option: 1 } }], failed: false });
    expect(q("[data-desk-item='mission_answer'] [data-mission-answer-sent]")).toBeNull();
    const text = q("[data-desk-chat]")!.textContent ?? "";
    expect(text.indexOf("실시간으로 따라오게")).toBeLessThan(text.indexOf("답을 받았어요"));
    await click("[data-desk-item='mission_answer'] [data-mission-answer-open]");
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "mission-148" });
    expect(q("[data-phone-answer-sent]")?.textContent?.trim()).toBe(answered.answer);
    expect(q("[data-phone-resend], [data-phone-now]")).toBeNull();
  } finally {
    await unmount();
  }
});

// Review round 1 of mission-149, F2 and F4: a resend pressed on the thread's answer line shows as sending until the core's
// state stands for it, so the line follows the mission again and a second resend goes; `지금 보내기` goes as the banner's `now`.
it("settles a resend pressed on the thread's answer line, takes a second one, and sends 지금 보내기, telling its refusal on the line", async () => {
  const { q, serve, click, answer, lose, unmount } = await connect();
  try {
    const mission = (state: "unconfirmed" | "waiting", hold?: "working"): PhoneMission => ({
      id: "mission-148", title: "목록 열", device_id: "local", device_label: null, status: "running", decision: "목록 열이 끌 때 어떻게 따라올까요?",
      question: { key: 2, why: null, options: ["실시간으로 따라오게", "놓을 때만"], recommend: 1, node: null, asked_at_unix_ms: NOW - 60_000 },
      answer: { key: 2, text: "실시간으로 따라오게", option: 1, state, ...(hold ? { hold } : {}) }, answer_failed: null,
      landing_order: [], created_at_unix_ms: NOW - 60_000, started_at_unix_ms: NOW - 60_000, closed_at_unix_ms: null, stale: false,
      conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [],
    });
    const sentAnswers = () => FakeSocket.instances.flatMap((one) => one.sent).filter((message) => message.type === "answer_mission") as { request_id: string; resend?: boolean; now?: boolean; key: number }[];
    await serve({ type: "missions", items: [mission("unconfirmed")], failed: false });
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const answered = { kind: "mission_answer" as const, id: 41, mission: "mission-148", question: "목록 열이 끌 때 어떻게 따라올까요?", answer: "실시간으로 따라오게", option: 1, key: 2, at_ms: NOW - 10_000 };
    await answer({ ok: true, value: { ...page(), items: [...page().items, answered] } });
    const state = () => q("[data-desk-item='mission_answer']")!.getAttribute("data-mission-answer-state");

    await click("[data-mission-answer-resend]");
    expect(sentAnswers()).toHaveLength(1);
    expect(sentAnswers()[0]).toMatchObject({ mission: "mission-148", key: 2, resend: true });
    expect(state()).toBe("sending");
    await serve({ type: "mission_result", request_id: sentAnswers()[0]!.request_id, mission: "mission-148", ok: true, reason: null });
    // The core took it again, and its delivery was unconfirmed once more: the line follows the mission, and a second resend goes.
    await serve({ type: "missions", items: [mission("waiting")], failed: false });
    expect(state()).toBe("waiting");
    await serve({ type: "missions", items: [mission("unconfirmed")], failed: false });
    expect(state()).toBe("unconfirmed");
    await click("[data-mission-answer-resend]");
    expect(sentAnswers()).toHaveLength(2);
    expect(state()).toBe("sending");
    await serve({ type: "mission_result", request_id: sentAnswers()[1]!.request_id, mission: "mission-148", ok: true, reason: null });

    // Waiting on the Conductor's work: 지금 보내기 stands on the line, as on the desktop, and sends the banner's `now`.
    await serve({ type: "missions", items: [mission("waiting", "working")], failed: false });
    await click("[data-mission-answer-now]");
    expect(sentAnswers().at(-1)).toMatchObject({ mission: "mission-148", key: 2, now: true });
    expect(q("[data-mission-answer-failure]")).toBeNull();
    // Review round 2, F6: hided refused it (a Mac before `now` answers invalid_request): the line says so where it was pressed.
    await serve({ type: "mission_result", request_id: sentAnswers().at(-1)!.request_id, mission: "mission-148", ok: false, reason: "invalid_request" });
    expect(q("[data-mission-answer-failure]")?.textContent).toBeTruthy();
    // Pressed again and accepted: the refusal goes.
    await click("[data-mission-answer-now]");
    expect(q("[data-mission-answer-failure]")).toBeNull();
    await serve({ type: "mission_result", request_id: sentAnswers().at(-1)!.request_id, mission: "mission-148", ok: true, reason: null });
    expect(q("[data-mission-answer-failure]")).toBeNull();
    // Offline, the press cannot go: the line says so at once.
    const before = sentAnswers().length;
    await lose();
    await click("[data-mission-answer-now]");
    expect(sentAnswers()).toHaveLength(before);
    expect(q("[data-mission-answer-failure]")?.textContent).toBeTruthy();
  } finally {
    await unmount();
  }
});

/** A pull request as every PR list draws it (`SessionPull`), as the core sends it on a thread's `made`. */
const madePull = (url: string, number: number, title: string) => ({ url, number, title, state: "pending" as const, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });

/** The mission a thread's sessions lead in the tests below. */
const MADE_MISSION: PhoneMission = {
  id: "m7", title: "Ship 1.3.1", device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
  landing_order: [], created_at_unix_ms: NOW - 60_000, started_at_unix_ms: NOW - 60_000, closed_at_unix_ms: null, stale: false,
  conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [],
};

// child-working-10 (operator 2026-12-10) and contract Q-21: a thread's line carries the PR mark of what its sessions made, as its
// head draws it, those the phone's PR list holds, and a press opens that pull request's page.
it("stands the PR mark of its sessions' pull requests the phone holds on a thread's line, which opens its page", async () => {
  const { q, serve, click, store, unmount } = await connect();
  try {
    await serve({ type: "prs", projects: [project()], items: [pr(3733)], feedback: null });
    const made = { pulls: [madePull(pr(3733).url, 3733, "Fix login"), madePull("https://github.com/o/r/pull/9", 9, "Not listed")] };
    await serve({ ...BOTS, rows: [row(11), row(12, { made })] } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    expect(q('[data-desk-line-pr="11"]')).toBeNull();
    const mark = q('[data-desk-line-pr="12"] [data-agent-pr]')!;
    expect(mark.textContent).toContain("3733");
    expect(mark.textContent).not.toContain("9");
    await click('[data-desk-line-pr="12"] [data-agent-pr]');
    expect(store.usePhone.getState()).toMatchObject({ prOpen: pr(3733).key });
  } finally {
    await unmount();
  }
});

// mission-135: a thread's head draws what its sessions made as the core decided it on its row (`made`): `볼 것 N` opens the
// thread's 볼 것, read and opened by the thread alone, and a mission and a pull request the phone holds, in the desktop's chip
// and PR mark at the phone's size, open their pages; a computer before it sends no `made`, and the head keeps its one line.
it("draws what a thread's sessions made in its head and opens its 볼 것 by the thread", async () => {
  const { q, serve, click, answer, store, unmount, connection } = await connect();
  const sent = () => (FakeSocket.instances.at(-1)!.sent as Record<string, unknown>[]);
  try {
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    await serve({ type: "prs", projects: [project()], items: [pr(3733)], feedback: null });
    const made = {
      outputs: [{ id: "v1", kind: "doc" as const, label: "plan.md", seen: false }, { id: "v2", kind: "page" as const, label: "Preview", seen: true }],
      missions: ["m7", "m-gone"],
      pulls: [madePull(pr(3733).url, 3733, "Fix login"), madePull("https://github.com/o/r/pull/9", 9, "Not listed")],
    };
    await serve({ ...BOTS, rows: [row(12, { made })] } as ServerFrame);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    // The head says the one of its two Views not looked at, and its title opens all of what its sessions made: the Views, the mission and the pull request the phone holds, then the replies; nothing it does not hold.
    expect(q("[data-phone-head-unseen]")!.textContent).toBe("1");
    const head = await openHead(q("[data-phone-bot-thread]")!);
    expect(head.querySelector("[data-phone-thread-views]")!.getAttribute("aria-label")).toBe("To look at, 2, 1 not looked at yet");
    // The core sends Views alone, so 볼 것 holds every one it sent; a pull request is the PR mark's.
    expect([...head.querySelectorAll("[data-phone-head-mission]")].map((one) => one.getAttribute("data-phone-head-mission"))).toEqual(["m7"]);
    expect([...head.querySelectorAll("[data-phone-head-pr]")].map((one) => one.textContent)).toEqual([expect.stringContaining("3733")]);
    expect(head.querySelector("[data-workspace-chip], [data-desk-thread-files]")).toBeNull();
    // The thread's own page reads its 볼 것 by the thread alone, which its replies draw theirs from (mission-177), and `볼 것 1` reads it
    // again and lists what it answers as an agent's 볼 것 lists it.
    const asked = () => sent().filter((message) => message.type === "thread_looks").length;
    expect(sent().filter((message) => message.type === "thread_looks")).toEqual([{ type: "thread_looks", thread: 12 }]);
    await pressHead("[data-phone-thread-views]");
    expect(asked()).toBe(2);
    expect(q("[data-phone-thread-looks]")).not.toBeNull();
    await serve({ type: "looks", thread: 12, views: [{ id: "v1", kind: "doc", name: "plan.md", unseen: true, at: NOW - 5_000 }, { id: "v2", kind: "page", name: "Preview", unseen: false, at: NOW - 9_000 }], omitted: 0 });
    expect(q("[data-phone-looks]")!.getAttribute("data-phone-looks")).toBe("2");
    // The row says a View was looked at: the list is read again; the same row again reads nothing.
    const looked = { ...made, outputs: made.outputs.map((one) => ({ ...one, seen: true })) };
    await serve({ ...BOTS, rows: [row(12, { made: looked })] } as ServerFrame);
    await serve({ ...BOTS, rows: [row(12, { made: looked })] } as ServerFrame);
    expect(asked()).toBe(3);
    // A row opens its View full screen, asked by the thread and the View's id, and back returns to the list, then to the thread.
    await click('[data-phone-look="v1"]');
    const open = sent().filter((message) => message.type === "look_open").at(-1)!;
    expect(open).toMatchObject({ thread: 12, view_id: "v1" });
    expect(open).not.toHaveProperty("pane_id");
    expect(q("[data-phone-viewing]")!.getAttribute("data-phone-viewing")).toBe("plan.md");
    await act(async () => connection.closeLook());
    expect(q("[data-phone-looks]")).not.toBeNull();
    await click('[data-phone-back="thread"]');
    expect(q("[data-phone-thread-looks]")).toBeNull();
    expect(q("[data-phone-bot-thread]")!.getAttribute("data-phone-bot-thread")).toBe("12");
    // The mission and the pull request open their phone pages.
    await pressHead('[data-phone-head-mission="m7"]');
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m7" });
    await act(async () => connection.goBack());
    await pressHead("[data-phone-head-pr]");
    expect(store.usePhone.getState()).toMatchObject({ prOpen: pr(3733).key });
    await act(async () => connection.goBack());
    // A computer that sends no `made` leaves the head nothing of it.
    await serve({ ...BOTS, rows: [row(12)] } as ServerFrame);
    expect([q("[data-phone-head-unseen]"), (await openHead(q("[data-phone-bot-thread]")!)).querySelector("[data-phone-thread-views], [data-phone-head-mission], [data-phone-head-pr]")]).toEqual([null, null]);
  } finally {
    await unmount();
  }
});

// mission-135 tray-phone: the tray over a thread's box is the desktop room's own: the thread's question, read or not, the Views
// its sessions made not looked at yet, and the work its agent runs in the background. A View opens full screen by the thread, a
// question has no ×, since the phone puts none away, and a computer that sends none of them draws no tray.
it("draws the desktop's tray over a thread's box and opens its View full screen by the thread", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  const sent = () => (FakeSocket.instances.at(-1)!.sent as Record<string, unknown>[]);
  try {
    const made = { outputs: [{ id: "v1", kind: "doc" as const, label: "plan.md", seen: false }] };
    const busy = row(12, { made, subagents: 2, subagent_rows: [{ id: "a1", kind: "Explore", task: "Find the signing call", started_unix_ms: NOW - 60_000 }] });
    await serve({ ...BOTS, rows: [busy] });
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), row: busy, question: { id: "desk:12:40", since_unix_ms: NOW - 30_000, ask: { kind: "bot", line: "Make a new signing key?" } } } satisfies PhoneThreadPage });
    const tray = () => q("[data-phone-over-box] [data-desk-thread-asks]");
    expect(tray()!.querySelector("[data-desk-thread-ask-words]")!.textContent).toBe("Make a new signing key?");
    expect(tray()!.querySelector("[data-desk-thread-ask-dismiss]")).toBeNull();
    expect(tray()!.querySelector("[data-tray-views-head]")!.textContent).toContain("plan.md");
    expect(tray()!.querySelector("[data-running-head]")!.getAttribute("data-running-subagents")).toBe("2");
    await click("[data-phone-over-box] [data-tray-views-head]");
    expect(sent().filter((message) => message.type === "look_open").at(-1)).toMatchObject({ thread: 12, view_id: "v1" });
    expect(q("[data-phone-viewing]")!.getAttribute("data-phone-viewing")).toBe("plan.md");
  } finally {
    await unmount();
  }
});

// mission-177: a thread's results stand under the replies whose turns opened them, from the thread's own 볼 것 list, a press opening the
// one viewer whose back is the thread, and a page of the internet outside; one its sessions closed leaves the thread and this phone.
it("stands a thread's results under the reply that opened them, opens each and comes back to the thread, and lets go of a closed one", async () => {
  const { IDBFactory } = await import("fake-indexeddb");
  vi.stubGlobal("indexedDB", new IDBFactory());
  const { q, all, serve, click, answer, unmount } = await connect();
  const { keepLook, listKept } = await import("./keptStore");
  const { pageQr } = await import("./testPage");
  const clicked: string[] = [];
  const sent = () => (FakeSocket.instances.at(-1)!.sent as Record<string, unknown>[]);
  try {
    localStorage.setItem("hide.phone.installed-hint", "seen");
    await serve({ type: "paired", credential: "phone-credential", phone_id: "phone-a", name: "Phone" });
    const made = { outputs: [{ id: "v1", kind: "doc" as const, label: "plan.md", seen: false }, { id: "v2", kind: "page" as const, label: "Guide", seen: false }] };
    await serve({ ...BOTS, rows: [row(12, { made })] } as ServerFrame);
    await click("[data-phone-bot-ask] button");
    const reply = (id: number, at_ms: number) => ({ kind: "reply" as const, id, agent: "claude" as const, text: `reply ${id}`, at_ms, state: "done" as const, sessions: [], missions: [] });
    await answer({ ok: true, value: { ...page(), row: row(12, { made }), items: [reply(50, NOW - 60_000), reply(51, NOW - 20_000)], more: false } satisfies PhoneThreadPage });
    const plan = { id: "v1", kind: "doc" as const, name: "plan.md", unseen: true, at: NOW, opened: NOW - 70_000 };
    await serve({ type: "looks", thread: 12, views: [{ id: "v2", kind: "page", name: "Guide", unseen: true, at: NOW, opened: NOW - 30_000, url: "https://docs.example.com/", public: true }, plan], omitted: 0 });
    // The list has the newest first, and the thread the oldest. Each under its own reply: the first turn's before the second reply's words, the second's after them.
    const order = [...q("[data-desk-chat]")!.querySelectorAll<HTMLElement>("[data-phone-turn-look], [data-desk-thread-line='agent'], [data-conversation-text]")].map((one) => one.dataset.phoneTurnLook ?? one.textContent);
    expect(order.filter((one, at) => order.indexOf(one) === at)).toEqual(["reply 50", "v1", "reply 51", "v2"]);
    await click('[data-phone-turn-look="v1"]');
    expect(sent().filter((message) => message.type === "look_open").at(-1)).toMatchObject({ thread: 12, view_id: "v1" });
    expect(q("[data-phone-look-pager]")!.getAttribute("data-phone-look-pager")).toBe("1/2");
    // Back is the thread it was pressed in, not the list.
    await click('[data-phone-back="thread"]');
    expect(q("[data-phone-thread-looks]")).toBeNull();
    expect(all("[data-phone-turn-look]")).toHaveLength(2);
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) { clicked.push(this.href); });
    await click('[data-phone-turn-look="v2"]');
    expect(clicked).toEqual(["https://docs.example.com/"]);
    expect(sent().at(-1)).toMatchObject({ type: "look_seen", thread: 12, view_id: "v2" });
    expect(q("[data-phone-viewing]")).toBeNull();
    // Its sessions closed them all: the row says so, and the copy this phone kept goes with the rows.
    const by = { room: pageQr().room, credential: "phone-credential" };
    await keepLook(by, { scope: { thread: 12 }, row: plan, content: { state: "text", markdown: false, text: "plan", truncated: false }, at: Date.now() });
    expect(await listKept(by)).toHaveLength(1);
    await serve({ ...BOTS, rows: [row(12)] } as ServerFrame);
    expect(all("[data-phone-turn-look]")).toHaveLength(0);
    await vi.waitFor(async () => expect(await listKept(by)).toEqual([]));
  } finally {
    await unmount();
  }
});

// with-hide/hide issue 3838: whatever the thread asks stands in its tray, the value its dot reads: a session's call, which opens nothing
// on the phone (B40), and a mission's question, which opens its mission page, there being no mission card over the phone's box.
it.each([
  { ask: { kind: "session" as const, name: "outside-files", line: "Choose which account to continue with" }, words: "outside-files · Choose which account to continue with", opens: null },
  { ask: { kind: "mission" as const, mission: "m7", title: "Ship 1.3.1", line: "Merge now?" }, words: "Ship 1.3.1 · Merge now?", opens: "m7" },
])("lists what a thread asks in its tray, its $ask.kind's press opening $opens", async ({ ask, words, opens }) => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), question: { id: "desk:12:9", since_unix_ms: NOW - 30_000, ask } } satisfies PhoneThreadPage });
    await click("[data-tray-unfold]");
    expect(q("[data-phone-over-box] [data-desk-thread-ask-words]")?.textContent).toBe(words);
    await click("[data-phone-over-box] [data-desk-thread-ask]");
    expect(store.usePhone.getState().missionOpen ?? null).toBe(opens);
  } finally {
    await unmount();
  }
});

it("draws no tray over a thread's box for a computer that sends none of its lines", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    expect(q("[data-phone-bot-box]")).not.toBeNull();
    expect(q("[data-desk-thread-asks]")).toBeNull();
  } finally {
    await unmount();
  }
});

// Review round 1 of mission-135, S1: an agent's detail is drawn over a thread whose 볼 것 is up, and owns the 볼 것 on screen, so a
// View pressed there is asked of the agent's pane, not of the thread.
it("opens a View of an agent's detail by its pane while a thread's 볼 것 was up under it", async () => {
  const { click, serve, answer, unmount, connection } = await connect();
  const sent = () => (FakeSocket.instances.at(-1)!.sent as Record<string, unknown>[]);
  try {
    const working: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "look", wait: null, descendants_working: 0, agent_kind: "claude", title: "Fix the login", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [{ kind: "agent", ...working }] }], devices: [], interface_language: "en", color_theme: null });
    await serve({ ...BOTS, rows: [row(12, { made: { outputs: [{ id: "v1", kind: "doc", label: "plan.md", seen: false }] } })] } as ServerFrame);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    await pressHead("[data-phone-thread-views]");
    // A tapped notification opens the agent on its 볼 것, over the thread.
    await act(async () => connection.openNoticed({ device_id: "local", pane_id: "w1:p1" }));
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: [{ id: "a1", kind: "doc", name: "notes.md", unseen: true, at: NOW - 5_000 }], omitted: 0 });
    await click('[data-phone-look="a1"]');
    const open = sent().filter((message) => message.type === "look_open").at(-1)!;
    expect(open).toMatchObject({ device_id: "local", pane_id: "w1:p1", view_id: "a1" });
    expect(open).not.toHaveProperty("thread");
  } finally {
    await unmount();
  }
});

// Verify round 1 of mission-135, S1: a thread opened by its address outside the latest rows is drawn from its page's own row, its
// head's second row included.
it("draws what a thread's sessions made on a thread opened outside the listed rows", async () => {
  const { q, serve, answer, unmount, store } = await connect();
  try {
    await serve({ type: "missions", items: [MADE_MISSION], failed: false });
    await serve(BOTS);
    await act(async () => store.openThread("deploy", 30));
    const made = { outputs: [{ id: "v1", kind: "doc" as const, label: "plan.md", seen: false }], missions: ["m7"] };
    await answer({ ok: true, value: { ...page(), row: row(30, { title: "An older thread", made }) } });
    expect(q("[data-phone-thread-title]")!.textContent).toContain("An older thread");
    const head = await openHead(q("[data-phone-bot-thread]")!);
    expect(head.querySelector("[data-phone-thread-views]")!.getAttribute("data-phone-thread-views")).toBe("1");
    expect(head.querySelector('[data-phone-head-mission="m7"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

// Mission-132 thread-chips: a thread a bot's reply names in its words is the thread's chip, which opens it while the
// phone holds its row; one the phone holds no row of stays its words.
it("opens a thread a reply names from its chip, and keeps one it holds no row of as words", async () => {
  const { q, all, serve, click, answer, store, unmount } = await connect();
  try {
    await serve({ ...BOTS, rows: [row(12), row(25, { bot: "notes", title: "사례집", state: "done", mark: "done" })] });
    await click("[data-phone-bot-ask] button");
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "이어갈 만한 건 @thread(25 사례집) 그리고 @thread(99 옛 스레드)예요.", at_ms: NOW - 10_000, state: "done" as const, sessions: [], missions: [] };
    await answer({ ok: true, value: { ...page(), items: [...page().items, reply] } });
    const chips = all('[data-desk-item="reply"] [data-mention-chip="thread"]');
    expect(q('[data-desk-item="reply"]')!.textContent).not.toContain("@thread(");
    expect(chips.map((chip) => [chip.tagName, chip.textContent])).toEqual([["BUTTON", "#25 사례집"], ["SPAN", "#99 옛 스레드"]]);
    await act(async () => chips[0]!.click());
    expect(store.usePhone.getState()).toMatchObject({ botOpen: "notes", threadOpen: 25 });
  } finally {
    await unmount();
  }
});

// mission-184 H4: `+` stands on every list, and what it started lands on the agents' list, where its row comes in; a refused start stays.
it.each(["agents", "missions", "prs"])("starts an agent from the %s list and lands on the agents' list", async (tab) => {
  const { q, serve, click, store, unmount } = await connect();
  try {
    await click(`[data-phone-tab="${tab}"]`);
    await click("[data-phone-start]");
    expect(document.querySelector("[data-phone-start-sheet]")).not.toBeNull();
    const pending = () => act(async () => store.patch({ startSheet: { ...store.usePhone.getState().startSheet, text: "정리해 줘", pending: "r1" } }));
    await pending();
    await serve({ type: "start_result", request_id: "r1", ok: false, reason: "device_unreachable" });
    expect(store.usePhone.getState()).toMatchObject({ tab, startSheet: { open: true, text: "정리해 줘", error: { key: expect.any(String) } } });
    await pending();
    await serve({ type: "start_result", request_id: "r1", ok: true, reason: null, device_id: "local", pane_id: "new" });
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", detail: null, startSheet: { open: false, text: "" } });
    const row = { kind: "agent" as const, device_id: "local", pane_id: "new", root_pane_id: "new", group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude" as const, title: "정리해 줘", place: "shop", device_label: null, changed_at_unix_ms: 1, line: null, status_code: "working" as const, demand: "none" as const, emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [row] }], devices: [], interface_language: "en", color_theme: null });
    expect(q('[data-phone-group="working"] [data-phone-agent="local|new"]')).not.toBeNull();
    expect(store.usePhone.getState()).toMatchObject({ detail: null, startedAgent: null });
    // One whose row had not come when the person went elsewhere brings them back to nothing.
    await act(async () => store.patch({ startedAgent: { device_id: "local", pane_id: "late" } }));
    await click('[data-phone-tab="missions"]');
    expect(store.usePhone.getState().startedAgent).toBeNull();
  } finally {
    await unmount();
  }
});

// mission-184 H3: Settings opens from the foot of the device sheet, and its back arrow returns to the list it was opened over.
it("opens Settings from the device sheet and goes back to the list", async () => {
  const { q, serve, click, store, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-host-picker]");
    await act(async () => document.querySelector<HTMLElement>("[data-phone-settings-open]")!.click());
    expect(q('[data-phone-back="settings"]')).not.toBeNull();
    expect(q("[data-phone-tab]")).toBeNull();
    await click('[data-phone-back="settings"]');
    expect(store.usePhone.getState().tab).toBe("agents");
    expect(q('[data-phone-tab="agents"]')!.getAttribute("aria-current")).toBe("page");
  } finally {
    await unmount();
  }
});

// The frame carries a bot's newest threads within its budget, and the live ones older than them: a room reads the rest by
// `list` from the bot's newest, each next page below the oldest the last answer carried, never below a row the frame kept.
it("reads a room's threads from the bot's newest when the frame carries none of them, or only an old live one", async () => {
  const { q, all, serve, click, calls, answer, unmount } = await connect();
  try {
    const NEWEST = Number.MAX_SAFE_INTEGER;
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy", { more: true }), bot("notes", { more: true })], rows: [row(1, { bot: "notes", state: "working", mark: "going" })], asks: [] });
    await click('[data-phone-tab="agents"]');
    // None of its rows in the frame: it reads its newest at once, and says it reads.
    await click("[data-phone-bot=deploy] button");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: NEWEST } });
    expect(q("[data-phone-bot-room-reading]")).not.toBeNull();
    expect(q("[data-desk-empty]")).toBeNull();
    await answer({ ok: true, value: { rows: [row(20), row(21)], more: true } });
    expect(all("[data-desk-line]").map((one) => one.getAttribute("data-desk-line"))).toEqual(["20", "21"]);
    await click("[data-phone-bot-more]");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: 20 } });
    await answer({ ok: false, code: "unavailable" });
    expect(q("[data-phone-bot-more-failed]")).not.toBeNull();
    expect(q("[data-phone-bot-more]")!.hasAttribute("disabled")).toBe(false);
    await click('[data-phone-back="bots"]');
    // Only an old live thread in the frame: the next page starts from the bot's newest, not below it.
    await click("[data-phone-bot=notes] button");
    expect(all("[data-desk-line]").map((one) => one.getAttribute("data-desk-line"))).toEqual(["1"]);
    await click("[data-phone-bot-more]");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "notes", before: NEWEST } });
    await answer({ ok: true, value: { rows: [2, 3, 4].map((number) => row(number, { bot: "notes", state: "done" })), more: false } });
    expect(all("[data-desk-line]").map((one) => one.getAttribute("data-desk-line"))).toEqual(["1", "2", "3", "4"]);
    expect(q("[data-phone-bot-more]")).toBeNull();
  } finally {
    await unmount();
  }
});

// Retries of one send converge (bots node's contract, B52): a box keeps its unanswered send's key whatever other boxes sent
// meanwhile, none is forgotten while unanswered, and at the cap a new send is refused rather than an old key dropped.
it("keeps each box's unanswered send under its own key, and refuses a new send once sixteen wait for an answer", async () => {
  const { serve, calls, answer, lose, reconnect, store, unmount } = await connect();
  try {
    await serve(BOTS);
    const threads = await import("./botThreads");
    const post = (bot: string) => ({ kind: "post" as const, bot });
    await act(async () => void threads.sendBot(post("notes"), "Sum up today's PRs"));
    const first = calls().at(-1)!;
    await lose();
    await reconnect(BOTS);
    // Another box sends and is answered in between.
    await act(async () => void threads.sendBot({ kind: "reply", thread: 12 }, "Go ahead"));
    await answer({ ok: true, value: { thread: 12 } });
    await act(async () => void threads.sendBot(post("notes"), "Sum up today's PRs"));
    const again = calls().at(-1)!;
    expect([again.request_id, again.call]).toEqual([first.request_id, first.call]);
    await answer({ ok: false, code: "uncertain" });
    // Fifteen more boxes whose answer did not settle: sixteen wait.
    for (let at = 0; at < threads.UNANSWERED_MAX - 1; at += 1) {
      await act(async () => void threads.sendBot(post(`b${at}`), "words"));
      await answer({ ok: false, code: "uncertain" });
    }
    const sent = calls().length;
    await act(async () => void threads.sendBot(post("one-more"), "words"));
    expect(calls()).toHaveLength(sent);
    expect(store.usePhone.getState().botRefusal).toEqual({ box: "bot:one-more", code: "unanswered_full" });
    // The first box's press again still goes, under its own key.
    await act(async () => void threads.sendBot(post("notes"), "Sum up today's PRs"));
    expect([calls().at(-1)!.request_id, calls().at(-1)!.call]).toEqual([first.request_id, first.call]);
    // Answered, it frees a place for the new one.
    await answer({ ok: true, value: { thread: 30 } });
    await act(async () => void threads.sendBot(post("one-more"), "words"));
    expect(calls()).toHaveLength(sent + 2);
  } finally {
    await unmount();
  }
});

it("pages past the phone items it keeps, shows a history gap and returns from the last visible id", async () => {
  const { q, serve, click, calls, answer, store, unmount } = await connect();
  try {
    const threads = await import("./botThreads");
    // The phone keeps 200 items (`keepThreadWindow`): two pages of 100 fill it, and one more item read past either edge
    // drops the other edge's last, which proves the window without drawing a third page of messages.
    const batch = (first: number, length = 100) => Array.from({ length }, (_, index) => ({
      kind: "user" as const, id: first + index, text: `post ${first + index}`, at_ms: NOW, mentions: [], files: [],
    }));
    const ids = (first: number) => Array.from({ length: 200 }, (_, index) => index + first);
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), items: batch(201), more: true } });
    await act(async () => { threads.readThread(12, 201); });
    await answer({ ok: true, value: { ...page(), items: batch(101), more: true } });
    const held = () => threads.pageItems(store.usePhone.getState().botPage!);
    expect(held().map((item) => item.id)).toEqual(ids(101));
    await act(async () => { threads.readThread(12, 101); });
    await answer({ ok: true, value: { ...page(), items: batch(100, 1), more: true } });
    expect(held().map((item) => item.id)).toEqual(ids(100));
    await act(async () => { threads.readLater(12, 299); });
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12, after: 299 } });
    await answer({ ok: true, value: { ...page(), items: batch(300, 1), newer: false } });
    expect(held().map((item) => item.id)).toEqual(ids(101));
    await act(async () => { threads.readThread(12); });
    await answer({ ok: true, value: { ...page(), items: batch(202), more: true } });
    expect(held().map((item) => item.id)).toEqual(ids(102));
    await click("[data-phone-bot-earlier]");
    await answer({ ok: true, value: { ...page(), items: [{ kind: "notice", id: 800, notice: "history_gap", agent: null }], more: true } });
    expect(q('[data-desk-notice="history_gap"]')?.textContent).toContain("conversation");
  } finally {
    await unmount();
  }
});

// The pages held end before the thread does once its newest gave way to older ones: a refresh keeps them, the way back does not.
it("reads the newest page in place of the held ones from the way back to the end", async () => {
  const { q, serve, click, calls, answer, store, unmount } = await connect();
  try {
    const threads = await import("./botThreads");
    const said = (id: number) => ({ kind: "user" as const, id, text: `post ${id}`, at_ms: NOW, mentions: [], files: [] });
    const held = () => threads.pageItems(store.usePhone.getState().botPage!).map((item) => item.id);
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), items: [said(10), said(11)], newer: true } });
    await act(async () => { threads.readThread(12); });
    await answer({ ok: true, value: { ...page(), items: [said(90), said(91)], more: true } });
    expect(held()).toEqual([10, 11]);
    await click("[data-thread-latest]");
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
    await answer({ ok: true, value: { ...page(), items: [said(90), said(91)], more: true } });
    expect([held(), q("[data-thread-latest]")]).toEqual([[90, 91], null]);
  } finally {
    await unmount();
  }
});

// with-hide/hide issue 4185: the desktop's own `지금 전달`, a finger's height tall, where the computer says the running turn takes it.
it("gives a waiting message to the running turn from its button, where the page offers it", async () => {
  const { q, all, serve, click, calls, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), queued: [{ id: 50, text: "폰만 돌려", deliverable: true }, { id: 51, text: "그다음" }] } });
    expect(all("[data-desk-thread-queued-deliver]")).toHaveLength(1);
    expect(q("[data-desk-thread-queued-deliver]")!.className).toContain("min-h-(--size-touch-target)");
    await click("[data-desk-thread-queued-deliver]");
    expect(calls().at(-1)!.call).toEqual({ deliver: { thread: 12, id: 50 } });
  } finally {
    await unmount();
  }
});

it("says when a thread could not be read, keeps a page already shown, and reads it again on a press", async () => {
  const { q, all, serve, click, calls, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: false, code: "unavailable" });
    expect(q('[data-phone-bot-page-failed="failed"]')).not.toBeNull();
    await click("[data-phone-bot-read-again]");
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
    const older = { kind: "user" as const, id: 39, text: "Before that", at_ms: NOW - 40_000, mentions: [], files: [] };
    const cut = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "A very long report", truncated: true, at_ms: NOW - 20_000, state: "done" as const, sessions: [], missions: [] };
    await answer({ ok: true, value: { ...page(), items: [older, ...page().items, cut], more: true, queued: [{ id: 50, text: "Then tag it…" }], queued_cut: 1 } });
    expect(q("[data-phone-bot-page-failed]")).toBeNull();
    // A reply cut on the computer says so, as the agent conversation does.
    expect(all('[data-desk-item="reply"]').at(-1)!.textContent).toContain("A very long report…");
    expect(q("[data-phone-bot-queued-cut]")!.getAttribute("data-phone-bot-queued-cut")).toBe("1");
    // The scroller pads nothing (option B): every line under it keeps the messages' own inset, so none touches the screen's edge.
    const scroller = q("[data-phone-bot-page]")!.parentElement!;
    expect(scroller.className).not.toMatch(/\bpx-/);
    expect(q("[data-phone-bot-queued-cut]")!.className).toContain("px-lg");
    // Its row moved; the read fails: the page stays, said to be old, and can be read again.
    await serve({ ...BOTS, rows: [row(12, { rev: 4 })] } as ServerFrame);
    await answer({ ok: false, code: "too_large" });
    expect(q('[data-phone-bot-page-failed="stale"]')).not.toBeNull();
    expect(q("[data-desk-ask-card=waiting]")).not.toBeNull();
    // Earlier items that could not be read say so under their button, which stays pressable.
    await click("[data-phone-bot-earlier]");
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12, before: 39 } });
    await answer({ ok: false, code: "unavailable" });
    expect(q("[data-phone-bot-earlier-failed]")).not.toBeNull();
    expect(q("[data-phone-bot-earlier]")!.hasAttribute("disabled")).toBe(false);
    await click("[data-phone-bot-read-again]");
    await answer({ ok: true, value: page() });
    expect(q("[data-phone-bot-page-failed]")).toBeNull();
  } finally {
    await unmount();
  }
});

// PRD bot-automation B7, B9, B20: an automation's post is the automation's in the room and over the thread's first post, and
// an automation a reply names is its chip, which opens the automation's page.
it("names an automation's post by the automation in the room and the thread, and opens an automation a reply names", async () => {
  const { q, all, serve, click, answer, store, unmount } = await connect();
  try {
    await serve({ type: "automations", items: [{ id: "a1", name: "Morning triage", schedule: { kind: "weekdays", time: "09:00" }, next_run_at_unix_ms: NOW + 3_600_000, running: false, unseen: 0, records: [], bot: "deploy" }], zone: "UTC" });
    const posted = row(12, { automation: "Morning triage", unread: false, state: "done", mark: "done" });
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy")], rows: [posted, row(13, { unread: false, state: "done", mark: "done" })], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    // The post is the automation's, under the bot's face with the repeat mark (contract B16; PRD external-connections D-34).
    expect(all('[data-post-author="automation"]').map((one) => one.textContent)).toEqual(["Morning triageAutomation"]);
    expect(q('[data-automation-face="bot"]')).not.toBeNull();
    // A reply's line reads an automation it names by its name.
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy")], rows: [posted, row(13, { unread: false, state: "done", mark: "done", line: { kind: "text", text: "Made @automation(a1 Morning triage)" } })], asks: [] });
    expect(q('[data-desk-line="13"] [data-desk-line-words]')!.textContent).toContain("Made Morning triage");
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "Made @automation(a1 Morning triage) for you.", at_ms: NOW - 10_000, state: "done" as const, sessions: [], missions: [], automations: [{ id: "a1", name: "Morning triage" }] };
    await answer({ ok: true, value: { ...page(), row: posted, items: [reply] } });
    expect(q('[data-desk-thread-first] [data-post-author="automation"]')!.textContent).toBe("Morning triageAutomation");
    expect(q("[data-phone-bot-thread]")!.textContent).not.toContain("@automation(");
    // The desktop's automation chip, its schedule read from the phone's automations frame in the computer's zone (mission-135).
    // At the phone's size, its name alone: the schedule and the next time stay in its label (operator 2026-12-07).
    expect(q('[data-desk-automation-chip="a1"]')!.textContent).toBe("Morning triage");
    expect(q('[data-desk-automation-chip="a1"]')!.getAttribute("aria-label")).toContain("09:00");
    await click('[data-desk-automation-chip="a1"]');
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", automationOpen: "a1" });
  } finally {
    await unmount();
  }
});

// PRD external-connections B11, B38: an outside connection's post is the connection's on the phone too, by the name the
// Mac sends on the row and on each post, with `외부 연결` and its letter face, never the operator's.
it("distinguishes a connected program, the operator and a local program in a phone thread", async () => {
  const { q, all, serve, click, answer, unmount } = await connect();
  try {
    const posted = row(12, { connection: "Hermes", unread: false, state: "done", mark: "done" });
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy")], rows: [posted, row(13, { unread: false, state: "done", mark: "done" })], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    expect(all('[data-post-author="connection"]').map((one) => one.textContent)).toEqual([expect.stringContaining("Hermes")]);
    expect(q("[data-desk-chat] [data-connection-face]")).not.toBeNull();
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const reply = { kind: "user" as const, id: 41, text: "응 보내줘", at_ms: NOW - 10_000, mentions: [], files: [], connection: "Hermes" };
    const mine = { kind: "user" as const, id: 42, text: "일정도 정리해 줘", at_ms: NOW - 9_000, mentions: [], files: [] };
    const local = { ...mine, id: 43, text: "자료도 모아 줘", at_ms: NOW - 8_000, from: "Muse" };
    await answer({ ok: true, value: { ...page(), row: posted, items: [reply, mine, local] } });
    expect(all('[data-desk-chat] [data-post-author="connection"]').map((one) => one.firstElementChild?.textContent)).toEqual(["Hermes", "Hermes"]);
    expect(q('[data-desk-chat] [data-post-author="operator"]')?.textContent).toBe("Me · via Muse");
    // Mine stand at the right as bubbles, as on the desktop (Doop 16): the one from a program under its caption alone, the connection's at the left.
    expect(all("[data-desk-chat] [data-desk-message-mine]").map((one) => [one.querySelector("[data-desk-message-head]")?.textContent ?? null, one.querySelector("[data-desk-user-words]")?.textContent])).toEqual([[null, "일정도 정리해 줘"], ["Me · via Muse", "자료도 모아 줘"]]);
  } finally {
    await unmount();
  }
});

// Operator 2026-12-07 (mission-135): a bot's box carries the desktop's agent bar at the phone's size, a pick goes to the
// computer as the desktop's select, a thread keeps its agent, and a bot with no agent asks for one before a send, the
// same judgment and words as the desktop's box. A computer that takes no pick shows the names alone. Operator 2026-12-25:
// at the phone's size the bar is one chip, the start sheet's, whose sheet picks the agent, the model and the effort.
const DESK_AGENTS: DeskAgent[] = [
  { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [{ id: "opus", label: "Opus 5.5", runs: "claude-opus-5-5" }, { id: "sonnet", label: "Sonnet 5.5" }], efforts: [{ id: "high", label: "High" }], profiles: [] },
  { id: "codex", label: "Codex", state: "ready", detail: null, signed_in: true, login_command: "codex login", models: [], efforts: [] },
];
const PICKED = { agent: "claude" as const, model: "opus", effort: "high" };
const PICKING: ServerFrame = { ...BOTS, agents: DESK_AGENTS, bots: [bot("hide", { selection: PICKED }), bot("deploy", { selection: PICKED }), bot("notes", { agent: null, model: null, effort: null, selection: { agent: null, model: null, effort: null } })] } as ServerFrame;

const press = (element: HTMLElement) => act(async () => { element.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })); });
/** Presses a box's chip and gives back the sheet it opens, and what the sheet lists. */
async function openAgentSheet(chip: HTMLElement) {
  await act(async () => chip.click());
  const sheet = document.body.querySelector<HTMLElement>("[data-desk-agent-sheet]")!;
  return { sheet, parts: [...sheet.querySelectorAll<HTMLElement>("[data-desk-agent-sheet-part]")].map((part) => part.dataset.deskAgentSheetPart) };
}
const selects = () => FakeSocket.instances.flatMap((one) => one.sent).filter((message) => message.type === "bot_select").map((message) => message.select);

it("draws a room's agent, model and effort as one chip whose sheet picks them, a pick sent as the desktop's select for that bot", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    await serve(PICKING);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    const chip = q('[data-phone-bot-box="bot:deploy"] [data-desk-agent-bar="true"] [data-desk-bar="agent"]')!;
    expect([chip.textContent, chip.getAttribute("aria-label")]).toEqual(["Opus 5.5· High", "Claude Code, Model: Opus 5.5, Effort: High"]);
    expect(q("[data-phone-bot-pick]")).toBeNull();
    const { sheet, parts } = await openAgentSheet(chip);
    expect(parts).toEqual(["agent", "model", "effort"]);
    await act(async () => sheet.querySelector<HTMLElement>("[data-desk-agent-line='codex/default']")!.click());
    expect(selects()).toEqual([{ bot: "deploy", agent: "codex", profile: "default" }]);
  } finally {
    await unmount();
  }
});

// With an agent on, the core shows a bot with no pick on the first one (`desk_box_selection`); with none on, hided sends the
// agents list empty, which a Mac before mission-135 never does, so the box asks for one rather than naming nothing.
it("asks a bot with no agent for one under its box before a send, and says the core's no_agent refusal in the desktop's words", async () => {
  const { q, serve, click, type, store, unmount } = await connect();
  try {
    await serve({ ...PICKING, agents: [] } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    expect(q("[data-phone-bot-pick]")?.textContent).toBe("Pick an agent first");
    expect(q("[data-phone-bot-pick]")?.className).toContain("text-muted-foreground");
    expect(q('[data-phone-bot-box="bot:notes"] [data-desk-bar="agent"]')?.getAttribute("data-desk-bar-pick")).toBe("true");
    await type('[data-phone-bot-input="bot:notes"]', "Summarize the week");
    expect(q('[data-phone-bot-box="bot:notes"] [data-phone-bot-send]')?.hasAttribute("disabled")).toBe(true);
    // A pick made on the desktop meanwhile is refused by the core all the same: the box says why, never nothing.
    await act(async () => store.patch({ botRefusal: { box: "bot:notes", code: "no_agent" } }));
    expect(q('[data-phone-bot-refusal="no_agent"]')?.textContent).toBe("Pick an agent first");
  } finally {
    await unmount();
  }
});

// The desktop's box holds send while its agent takes no message (`deskBoxSends`); the phone's reads the same judgment, so a
// pick whose agent was switched off since waits with the bar saying why, never a post the core refuses.
it("holds a room's send while its chosen agent is switched off, the bar saying so", async () => {
  const { q, serve, click, type, unmount } = await connect();
  try {
    await serve({ ...PICKING, agents: DESK_AGENTS.map((one) => (one.id === "claude" ? { ...one, state: "off" as const } : one)) } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=hide] button");
    await type('[data-phone-bot-input="bot:hide"]', "Sum up today's PRs");
    expect(q('[data-phone-bot-box="bot:hide"] [data-phone-bot-send]')?.hasAttribute("disabled")).toBe(true);
    expect(q('[data-phone-bot-box="bot:hide"] [data-desk-agent-bar-state="off"]')).not.toBeNull();
    expect(q("[data-phone-bot-pick]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("keeps a thread's agent in its box's bar and sends a model pick for that thread", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    await serve(PICKING);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: { ...page(), selection: { agent: "claude", model: "opus", effort: null, profile: null } } satisfies PhoneThreadPage });
    const bar = '[data-phone-bot-box="thread:12"] [data-desk-agent-bar="true"]';
    // Claude Code has no profile on this computer: the thread's agent is fixed, and its sheet lists no agents but says why.
    const { sheet, parts } = await openAgentSheet(q(`${bar} [data-desk-bar='agent']`)!);
    expect([parts, sheet.querySelector("[data-slot=sheet-description]")?.textContent]).toEqual([["model", "effort"], "A thread keeps the agent it started with"]);
    await act(async () => sheet.querySelector<HTMLElement>("[data-bar-choice='sonnet']")!.click());
    expect(selects()).toEqual([{ thread: 12, model: "sonnet" }]);
    // This computer keeps no conversation: it takes no other agent for a blocked thread, so none is offered (contract B25).
    await answer({ ok: true, value: page() });
    await serve({ ...PICKING, rows: [row(12, { blocked: "signed_out" })] } as ServerFrame);
    expect(q("[data-desk-talk-continue]")).toBeNull();
    expect(q(bar)).not.toBeNull();
  } finally {
    await unmount();
  }
});

// The phone's thread bar is the desktop's, so it shows what the thread's session ran with by the
// same rule: the computer's page says where each value came from, and a model its records name reads as the entry that
// runs as it, its row marked as the default.
it("shows the model a thread's session ran with and marks it as the default, as the desktop's bar does", async () => {
  const { q, serve, click, answer, unmount } = await connect();
  try {
    await serve(PICKING);
    await click("[data-phone-bot-ask] button");
    const selection = { agent: "claude" as const, model: null, effort: null, profile: null };
    await answer({ ok: true, value: { ...page(), selection, choice: { model: { value: "claude-opus-5-5", from: "replied" }, effort: { value: "high", from: "recorded" } } } satisfies PhoneThreadPage });
    const chip = q('[data-phone-bot-box="thread:12"] [data-desk-agent-bar="true"] [data-desk-bar="agent"]')!;
    expect(chip.textContent).toBe("Opus 5.5");
    const { sheet } = await openAgentSheet(chip);
    expect([...sheet.querySelectorAll<HTMLElement>("[data-bar-choice]")].map((row) => [row.dataset.barChoice, row.querySelector("[data-default-mark]")?.getAttribute("aria-label") ?? null])).toEqual([["opus", "Default"], ["sonnet", null], ["high", null]]);
  } finally {
    await unmount();
  }
});

it("shows a computer that takes no pick the names alone, each saying it changes on the desktop", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    const bar = q('[data-phone-bot-box="bot:deploy"] [data-desk-agent-bar="still"]')!;
    expect([...bar.querySelectorAll("[data-desk-bar]")].map((slot) => [slot.getAttribute("data-desk-bar"), slot.textContent, slot.getAttribute("aria-label")])).toEqual([
      ["agent", "Opus 5.5· High", "Claude Code, Model: Opus 5.5, Effort: High, Change the model on the desktop"],
    ]);
    expect(q("[data-desk-agent-bar] button")).toBeNull();
  } finally {
    await unmount();
  }
});

it("keeps the open bot and thread in the address for a reload, and opens them again on the 에이전트 tab after another tab", async () => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    await serve(PICKING);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    await click('[data-desk-line="12"] [data-desk-line-open]');
    await answer({ ok: true, value: page() });
    expect(new URLSearchParams(location.search).get("bot")).toBe("deploy");
    expect(new URLSearchParams(location.search).get("thread")).toBe("12");
    // Another tab's page opens over it (a mission a reply names, a tapped notice), then its tab bar's 에이전트 opens the thread again.
    await act(async () => store.setTab("missions"));
    expect(q("[data-phone-bot-thread]")).toBeNull();
    expect(new URLSearchParams(location.search).has("bot")).toBe(false);
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-thread]")?.getAttribute("data-phone-bot-thread")).toBe("12");
    // Back closes it: the 에이전트 tab keeps nothing, and the address lets the room go.
    await click('[data-phone-back="thread"]');
    await click("[data-phone-back='bots']");
    expect(new URLSearchParams(location.search).has("bot")).toBe(false);
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-thread]")).toBeNull();
    expect(q("[data-phone-bot-room]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("opens the thread an address names on a reload, and the room for an address with no thread", async () => {
  history.replaceState(null, "", `${location.pathname}?bot=deploy&thread=12`);
  const first = await connect();
  try {
    await first.serve(PICKING);
    expect(first.q("[data-phone-bot-thread]")?.getAttribute("data-phone-bot-thread")).toBe("12");
  } finally {
    await first.unmount();
  }
  history.replaceState(null, "", `${location.pathname}?bot=deploy`);
  const second = await connect();
  try {
    await second.serve(PICKING);
    expect(second.q("[data-phone-bot-room]")?.getAttribute("data-phone-bot-room")).toBe("deploy");
    expect(second.q("[data-phone-bot-thread]")).toBeNull();
  } finally {
    await second.unmount();
  }
});

it("shows No Conductor without a link even if the computer still names the deleted thread", async () => {
  const { q, serve, store, unmount } = await connect();
  try {
    const conductor = { ...MADE_MISSION.conductor, present: false, thread: { bot: "deploy", thread: 12 } };
    await serve({ ...BOTS, rows: [], asks: [] });
    await serve({ type: "missions", items: [{ ...MADE_MISSION, conductor }], failed: false });
    await act(async () => store.openMission("m7"));
    expect(q("[data-phone-mission-state]")?.textContent).toBe("No Conductor");
    expect(q("[data-phone-mission-chat]")).toBeNull();
  } finally { await unmount(); }
});

it("shows only the missing thread message when a thread address no longer resolves", async () => {
  const { q, serve, store, answer, click, unmount } = await connect();
  try {
    await serve({ ...BOTS, rows: [], asks: [] });
    await act(async () => store.openThread("deploy", 12));
    await answer({ ok: false, code: "thread_not_found" });
    expect(q("[data-phone-bot-thread]")?.textContent).toBe("This thread is no longer kept");
    expect(q("[data-phone-bot-box]")).toBeNull();
    await click('[data-phone-back="thread"]');
    expect(q("[data-phone-bot-thread]")).toBeNull();
  } finally { await unmount(); }
});

it.each(["thread", "opens", "bot_conductor"] as const)("opens the mission from My turn, then its conducting thread via %s", async (field) => {
  const { q, serve, click, store, unmount } = await connect();
  try {
    const to = { bot: "deploy", thread: 12 };
    const agent = { device_id: "local", pane_id: "w1:p2" };
    if (field !== "thread") {
      const row: PhoneAgent = { ...agent, root_pane_id: agent.pane_id, group: "seen", mark: "waiting", wait: null, descendants_working: 0, agent_kind: "claude", title: "conductor", place: null, device_label: null, changed_at_unix_ms: NOW, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, [field]: to };
      await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null, folded: [row] });
    }
    const conductor = { ...MADE_MISSION.conductor, ...(field === "thread" ? { thread: to } : { agent }) };
    await serve({ type: "missions", items: [{ ...MADE_MISSION, conductor }], failed: false });
    const ask: PhoneBotAsk = { ...ASK, ask: { kind: "mission", mission: "m7", title: "Ship 1.3.1", line: "Merge now?" } };
    await serve({ ...BOTS, asks: [ask] } as ServerFrame);
    await click("[data-phone-bot-ask] button");
    expect(q('[data-phone-mission-page="m7"]')).not.toBeNull();
    expect(q("[data-phone-mission-chat]")?.getAttribute("aria-label")).toContain("#12");
    await click("[data-phone-mission-chat]");
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", botOpen: "deploy", threadOpen: 12 });
  } finally { await unmount(); }
});

it.each(["#", "!"])("shows the thread's remaining %s requests in host notation and opens the mission from the end card", async (prefix) => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    const pr_reference = prefix === "!" ? {
      repository: { host: "gitlab", authority: "gitlab.com", path: "acme/app" },
      number: 42, key: "gitlab.com/acme/app#42", label: "!42", url: "https://gitlab.com/acme/app/-/merge_requests/42", checks_url: "", files_url: "",
    } : null;
    const mission: PhoneMission = {
      ...MADE_MISSION, status: "merge_wait", landing_order: ["screen"],
      conductor: { ...MADE_MISSION.conductor, thread: { bot: "deploy", thread: 12 } },
      nodes: [{ key: "screen", title: "Layout", kind: "change", status: "done", depends_on: [], blocked: null, delivery: "pr", base_pr: null, stage: null, worker_agent: null, agent: null, escalation: null, attention: null, pr: 42, pr_reference, pr_state: "mergeable", landing: { state: "left", action: "merge" }, merge: { by: "operator", state: "due", prs: [41, 42] } }],
    };
    await serve({ type: "missions", items: [mission], failed: false });
    await serve({ ...BOTS, rows: [row(12, { made: { missions: [mission.id] } })] } as ServerFrame);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    const end = q('[data-thread-mission-end="merge_wait"]');
    expect(end?.textContent).toContain(`${prefix}41`);
    expect(end?.textContent).toContain(`${prefix}42`);
    await click("[data-thread-mission-end] button");
    expect(store.usePhone.getState().missionOpen).toBe(mission.id);
  } finally { await unmount(); }
});

// Mission-160 (contract B1, B5, B6, B21, B25; drawing 14): a computer whose bots have one lasting conversation sends its number and
// its row with the bot (`conversation`); the phone goes on with that conversation, one page at a time.
const TALK = 90;
const talkRow = (over: Partial<PhoneThreadRow> = {}) => row(TALK, { title: "Bot deploy", source: "conversation", state: "done", mark: "quiet", line: null, rev: 1, ...over });
const started = (number: number, item: number, over: Partial<PhoneThreadRow> = {}) => row(number, { origin: { conversation: TALK, item, opened_by: "bot", asked_in: "conversation" }, ...over });
const said = (id: number, text: string): PhoneThreadPage["items"][number] => ({ kind: "user", id, text, at_ms: NOW - 60_000 + id, mentions: [], files: [] });
const replied = (id: number, text: string): PhoneThreadPage["items"][number] => ({ kind: "reply", id, agent: "claude", text, at_ms: NOW - 60_000 + id, state: "done", sessions: [], missions: [] });
const TALK_ITEMS = [said(2, "Look at the signing"), replied(3, "I will check it."), replied(5, "Anything else?")];
const talkPage = (over: Partial<PhoneThreadPage> = {}): PhoneThreadPage => ({ row: talkRow(), head: { item: 1, text: "", mentions: [], files: [], at_unix_ms: NOW - 60_000, is_start: true }, items: TALK_ITEMS, more: false, queued: [], selection: PICKED, ...over });
const talking = (over: { talk?: Partial<PhoneThreadRow>; rows?: PhoneThreadRow[]; asks?: PhoneBotAsk[]; agents?: DeskAgent[]; bot?: Partial<PhoneBot> } = {}): ServerFrame =>
  ({ type: "bots", agents: over.agents ?? DESK_AGENTS, bots: [bot("deploy", { selection: PICKED, rows_rev: 1, conversation: { number: TALK, rev: 1, row: talkRow(over.talk) }, ...over.bot })], rows: over.rows ?? [started(12, 3)], asks: over.asks ?? [] }) as ServerFrame;

/** Opens the bot's room on `frame` and answers its conversation's page. */
async function openTalk(phone: Awaited<ReturnType<typeof connect>>, frame: ServerFrame = talking(), read: PhoneThreadPage = talkPage()) {
  await phone.serve(frame);
  await phone.click('[data-phone-tab="agents"]');
  await phone.click("[data-phone-bot=deploy] button");
  await phone.answer({ ok: true, value: read });
}

// Operator report 2026-12-22: a bot's green dot always has its line. The room's conversation comes with its bot, not among the rows.
it("lists the room's unread answer in 읽을 것 beside its bot's dot, opens the room, and leaves it out of the bot's threads", async () => {
  const phone = await connect();
  const { q, all, serve, click, unmount } = phone;
  try {
    await serve(talking({ talk: { unread: true, mark: "done", line: { kind: "text", text: "The signing is fine." } }, bot: { unread: true } }));
    await serve({ type: "notices", items: [notice("bot_thread_unread_reply", { kind: "bot", device: "local", bot: "deploy", thread: TALK }, "done")], omitted: 0, needs_you: 0 });
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot=deploy]")?.dataset.phoneBotDot).toBe("unread");
    const line = q(`[data-phone-group="done"] [data-phone-bot-read="${TALK}"]`);
    expect([line?.textContent?.includes("Bot deploy"), line?.textContent?.includes("#"), line?.querySelector("[data-phone-bot-read-line]")?.textContent]).toEqual([true, false, "The signing is fine."]);
    await click(`[data-phone-bot-read="${TALK}"] button`);
    expect(q("[data-phone-bot-room]")?.dataset.phoneBotRoom).toBe("deploy");
    await click("[data-desk-head-now]");
    expect(all("[data-phone-bot-item]").map((item) => item.dataset.phoneBotItem)).toEqual(["12"]);
  } finally { await unmount(); }
});

/** A finger put down on message `item`, held and lifted, as a phone's browser reports it. */
const hold = (q: (selector: string) => HTMLElement | null, item: number) => act(async () => {
  for (const type of ["pointerdown", "contextmenu", "touchend"]) q(`[data-desk-message-hold="${item}"]`)!.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
});
const pick = (action: string) => act(async () => document.body.querySelector<HTMLElement>(`[data-phone-message-action="${action}"]`)!.click());

// The desktop's `@` group on the phone (operator 2026-12-21): three bots, the one called last first, and the rest behind one press.
it("lists the three bots called last for an @ and opens the rest from the list's title", async () => {
  const phone = await connect();
  const { q, click, type, store, unmount } = phone;
  const picks = () => [...document.body.querySelectorAll<HTMLElement>("[data-phone-bot-pick]")].map((one) => one.dataset.phoneBotPick);
  try {
    const frame = talking({ rows: [started(12, 3, { lead: "four", participants: [{ bot: "four", role: "lead", state: "done" }] })] });
    await openTalk(phone, { ...frame, bots: [...(frame as { bots: PhoneBot[] }).bots, ...["one", "two", "three", "four"].map((id) => bot(id))] } as ServerFrame);
    await act(async () => store.patch({ botTalks: true }));
    await type('[data-phone-bot-input="bot:deploy"]', "@");
    expect(picks()).toEqual(["four", "one", "two"]);
    expect(q("[data-phone-bot-picks-more]")?.textContent).toBe("Show all 4");
    await click("[data-phone-bot-picks-more]");
    expect(picks()).toEqual(["four", "one", "two", "three"]);
    await click("[data-phone-bot-picks-more]");
    expect(picks()).toHaveLength(3);

    // Who takes the message stands under the box before it goes, as on the desktop (mission-194, M7).
    const takes = () => q("[data-phone-bot-takes]")?.textContent ?? null;
    const dimmed = () => [...document.body.querySelectorAll<HTMLButtonElement>("[data-phone-bot-pick]:disabled")].length;
    expect(takes()).toBeNull();
    await click('[data-phone-bot-pick="four"]');
    expect(takes()).toBe("Bot four takes it");
    await type('[data-phone-bot-input="bot:deploy"]', "@Bot four @");
    expect(dimmed(), "a computer that takes one in a room").toBe(2);
    await act(async () => store.patch({ threadBots: 5 }));
    expect(dimmed()).toBe(0);
    await click('[data-phone-bot-pick="one"]');
    expect(takes()).toMatch(/takes it and shares it out to both$/);
  } finally {
    await unmount();
  }
});

// A bot called with `@` answers in the room on the phone as on the desktop; a computer from before sends neither `in_room`
// nor the answer, and its thread stands under my message as it did.
it("draws a called bot's answer in the room with its thread's line under it, and goes on with that bot in the thread", async () => {
  const phone = await connect(false, { thread_look: true });
  const { q, serve, store, unmount } = phone;
  const led = (over: Partial<PhoneThreadRow> = {}) => started(12, 2, { lead: "four", participants: [{ bot: "four", role: "lead", state: "done" }], origin: { conversation: TALK, item: 2, opened_by: "operator", asked_in: "conversation" }, state: "done", mark: "quiet", text: "@Bot four Look at the signing", ...over });
  const withBots = (frame: ServerFrame) => ({ ...frame, bots: [...(frame as { bots: PhoneBot[] }).bots, bot("four")] }) as ServerFrame;
  const answer = { ...replied(6, "The signing is fine."), bot: "four", automation_threads: [12] } as PhoneThreadPage["items"][number];
  try {
    await openTalk(phone, withBots(talking({ rows: [led()] })), talkPage({ items: [said(2, "@Bot four Look at the signing")] }));
    expect(q('[data-desk-message-mine] [data-desk-line="12"]'), "a computer from before").not.toBeNull();

    await serve(withBots(talking({ rows: [led({ rev: 4, state: "thinking", mark: "going", working_line: "Reading the keys", in_room: {} })] })));
    expect(q('[data-desk-called="12"] [data-desk-called-says]')?.textContent).toBe("Reading the keys");
    expect(q("[data-desk-message-mine] [data-desk-line]")).toBeNull();

    await serve(withBots(talking({ talk: { rev: 2 }, rows: [led({ rev: 5, in_room: { answers: [{ item: 6, reply: 40 }], current: true } })] })));
    await act(async () => store.patch({ botTalk: { ...store.usePhone.getState().botTalk!, page: talkPage({ items: [said(2, "@Bot four Look at the signing"), replied(3, "I will check it."), answer] }) } }));
    expect(q("[data-desk-called]")).toBeNull();
    const held = q('[data-desk-message-hold="6"]')!;
    expect(held.textContent).toContain("Bot four");
    expect(held.querySelector("[data-desk-called-ask]")?.textContent).toBe("Me · Look at the signing");
    expect(held.querySelector('[data-desk-line="12"]')).not.toBeNull();
    expect(q("[data-desk-result-head]")).toBeNull();

    await hold(q, 6);
    await pick("quote");
    expect(store.usePhone.getState().threadOpen).toBe(12);
    expect(store.usePhone.getState().botDrafts["thread:12"]?.quote).toMatchObject({ item: 40, who: "Bot four" });
  } finally {
    await unmount();
  }
});

it("goes on with the bot's one conversation, each thread a line under the message it started from", async () => {
  const phone = await connect(false, { thread_look: true });
  const { q, serve, click, calls, type, answer, unmount } = phone;
  try {
    await openTalk(phone, talking({ rows: [started(12, 3), row(13)] }));
    expect(calls().at(-1)!.call).toEqual({ read: { thread: TALK } });
    expect(FakeSocket.instances.at(-1)!.sent).toContainEqual({ type: "bot_viewing", thread: TALK });
    // Thread 12 stands under the reply it started from; one that started from no message here stands under none.
    expect(q('[data-desk-message-hold="3"] [data-desk-line="12"]')).not.toBeNull();
    expect(q('[data-desk-line="13"]')).toBeNull();
    await type('[data-phone-bot-input="bot:deploy"]', "And the notes?");
    await click('[data-phone-bot-box="bot:deploy"] [data-phone-bot-send]');
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "deploy", source: "conversation", text: "And the notes?", intent: expect.any(String) } });
    await answer({ ok: true, value: { thread: TALK } });
    expect((q('[data-phone-bot-input="bot:deploy"]') as HTMLTextAreaElement).value).toBe("");
    // Its state moves on its row, with no page read: the working line stands, and goes.
    const reads = calls().length;
    await serve(talking({ talk: { state: "thinking", mark: "going", working_line: "Reading the notes" } }));
    expect(q('[data-desk-item="working"] [data-working-line]')?.textContent).toContain("Reading the notes");
    await serve(talking());
    expect(q('[data-desk-item="working"]')).toBeNull();
    expect(calls()).toHaveLength(reads);
    // A frame with no room for the row says nothing of the state, so the page is read instead of standing on an old one.
    await serve(talking({ bot: { conversation: { number: TALK, rev: 1 } } }));
    expect(calls().slice(reads).map((one) => one.call)).toEqual([{ read: { thread: TALK } }]);
  } finally {
    await unmount();
  }
});

// Issue 3697: the step the desktop's working line says, from the computer's `bot_turns`, on every line a working thread has.
it("says what a working bot does now under its message, in its threads and at its conversation's foot, and falls back to thinking on a computer that sends no turns", async () => {
  const phone = await connect();
  const { q, serve, click, unmount } = phone;
  const line = () => q('[data-desk-line="12"] [data-working-line]')?.textContent;
  const foot = () => q('[data-desk-item="working"] [data-working-line]');
  try {
    const working = { state: "thinking", mark: "going" } as const;
    await openTalk(phone, talking({ talk: working, rows: [started(12, 3, working)] }));
    expect([line(), foot()?.textContent]).toEqual(["Thinking", "Thinking"]);
    await serve({ type: "bot_turns", threads: { 12: { step: "other", since_unix_ms: NOW }, [TALK]: { step: null, writing: true, since_unix_ms: NOW } } });
    expect([line(), foot()?.dataset.workingLine]).toEqual(["Running a command", "answering"]);
    await click("[data-desk-head-now]");
    expect(q('[data-phone-bot-item="12"] [data-working-line]')?.textContent).toBe("Running a command");
    await serve({ type: "bot_turns", threads: {} });
    expect(q('[data-phone-bot-item="12"] [data-working-line]')?.textContent).toBe("Thinking");
  } finally {
    await unmount();
  }
});

// The desktop's find over a bot's conversation (`session_thread_find` with `bot`), whose hits a phone steps through itself.
it("finds words in a bot's whole conversation, lights the hit shown, and reads back to one the page does not hold", async () => {
  const phone = await connect(false, { find: true });
  const { q, all, click, calls, type, answer, unmount } = phone;
  const count = () => q("[data-phone-find-count]")?.textContent ?? null;
  const lit = () => all("[data-desk-found]").map((row) => row.querySelector("[data-desk-message-hold]")?.getAttribute("data-desk-message-hold"));
  const search = async (words: string) => {
    await type("[data-phone-find-term]", words);
    await act(async () => q("[data-phone-find]")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
  };
  try {
    await openTalk(phone, talking(), talkPage({ more: true }));
    await pressHead("[data-phone-find-open]");
    await search("  ");
    const before = calls().length;
    await search("check");
    expect(calls().at(-1)!.call).toEqual({ find: { thread: TALK, term: "check" } });
    expect(count()).toBe("Searching…");
    await answer({ ok: true, value: { hits: [3, -2], truncated: true } });
    expect([count(), lit()]).toEqual(["1/2+", ["3"]]);
    await click('[data-phone-find-step="older"]');
    // The older hit is further back than the page: the page before it is read, and the hit lit once it came.
    expect(calls().slice(before + 1).map((one) => one.call)).toEqual([{ read: { thread: TALK, before: 2 } }]);
    await answer({ ok: true, value: talkPage({ items: [said(-2, "check this first")] }) });
    expect([count(), lit()]).toEqual(["2/2+", ["-2"]]);
    await click('[data-phone-find-step="older"]');
    expect([count(), lit()]).toEqual(["1/2+", ["3"]]);
    await click("[data-phone-find-close]");
    expect([q("[data-phone-find]"), lit()]).toEqual([null, []]);
  } finally {
    await unmount();
  }
});

it("starts a thread from a held message, whose draft stays under it as a dashed line", async () => {
  const phone = await connect();
  const { q, click, type, unmount } = phone;
  try {
    await openTalk(phone);
    await hold(q, 5);
    expect([...document.body.querySelectorAll("[data-phone-message-action]")].map((one) => one.textContent)).toEqual(["Reply", "Copy post", "Open a thread here"]);
    expect(q('[data-desk-message-hold="5"]')!.hasAttribute("data-desk-message-raised")).toBe(true);
    await pick("start");
    expect(q("[data-desk-origin-words]")?.textContent).toBe("Anything else?");
    expect(q('[data-desk-origin-opened="new"]')).not.toBeNull();
    // Left empty it leaves no trace.
    await click('[data-phone-back="start"]');
    expect(q("[data-desk-line-draft]")).toBeNull();
    await hold(q, 5);
    await pick("start");
    await type(`[data-phone-bot-input="start:${TALK}:5"]`, "Draft the notes");
    await click('[data-phone-back="start"]');
    expect(q('[data-desk-message-hold="5"] [data-desk-line-draft="5"]')?.textContent).toContain("Draft the notes");
    // The conversation's own words stay apart.
    expect((q('[data-phone-bot-input="bot:deploy"]') as HTMLTextAreaElement).value).toBe("");
  } finally {
    await unmount();
  }
});

it("turns a new thread's page into the thread's once it is sent", async () => {
  const phone = await connect();
  const { q, click, calls, answer, store, unmount } = phone;
  try {
    await openTalk(phone);
    await act(async () => { store.setBotDraft(`start:${TALK}:5`, { text: "Draft the notes" }); });
    await click('[data-desk-line-draft="5"] [data-desk-line-open]');
    await click("[data-phone-bot-send]");
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "deploy", start: { conversation: TALK, item: 5 }, text: "Draft the notes", intent: expect.any(String) } });
    await answer({ ok: true, value: { thread: 14 } });
    expect(q("[data-phone-bot-thread]")?.getAttribute("data-phone-bot-thread")).toBe("14");
    await click('[data-phone-back="thread"]');
    expect(q("[data-phone-bot-room]")).not.toBeNull();
    expect(q("[data-desk-line-draft]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("opens a thread over the conversation with the message it started from, and goes back to that message", async () => {
  const phone = await connect();
  const { q, click, calls, type, answer, store, unmount } = phone;
  try {
    await openTalk(phone);
    await click('[data-desk-line="12"] [data-desk-line-open]');
    const start = { item: 3, text: "I will check it.", mentions: [], files: [], at_unix_ms: NOW - 60_000, author: { kind: "bot" as const, id: "deploy", name: "Bot deploy" }, agent: "claude" as const };
    const told = { item: 1, text: "Check the signing key", mentions: [], files: [], at_unix_ms: NOW - 50_000, author: { kind: "bot" as const, id: "deploy", name: "Bot deploy" } };
    await answer({ ok: true, value: { ...page(), row: started(12, 3), head: told, start, items: [replied(2, "The key expires tomorrow."), ...page().items] } satisfies PhoneThreadPage });
    expect(q("[data-desk-origin-words]")?.textContent).toBe("I will check it.");
    expect(q('[data-desk-origin-opened="bot"]')).not.toBeNull();
    // What the bot told it is its folded line, never a message of the operator's.
    expect(q("[data-desk-opening-words]")).not.toBeNull();
    expect(q("[data-desk-thread-first]")).toBeNull();
    // A message quoted goes ahead of the reply's words, in the shape the desktop sends and reads.
    await hold(q, 2);
    // Threads go one level deep, so a thread's message opens none.
    expect(document.body.querySelector('[data-phone-message-action="start"]')).toBeNull();
    await pick("quote");
    await type('[data-phone-bot-input="thread:12"]', "Yes");
    await click('[data-phone-bot-box="thread:12"] [data-phone-bot-send]');
    expect((calls().at(-1)!.call as { send: { thread: number; text: string } }).send.text).toMatch(/^> \[Bot deploy · [^\]]+\]\(#item-2\)\n> The key expires tomorrow\.\n\nYes$/);
    await answer({ ok: true, value: { thread: 12 } });
    expect(q("[data-desk-quote-band]")).toBeNull();
    const reads = calls().length;
    await click('[data-desk-thread-start="show"]');
    // The conversation stands as it was held, at that message, with no read; back leaves the bot, never the thread again.
    expect(q("[data-phone-bot-room]")).not.toBeNull();
    expect(q("[data-desk-quoted]")?.querySelector('[data-desk-message-hold="3"]')).not.toBeNull();
    expect(calls()).toHaveLength(reads);
    await click('[data-phone-back="bots"]');
    expect(store.usePhone.getState()).toMatchObject({ botOpen: null, threadOpen: null });
  } finally {
    await unmount();
  }
});

it("lists the bot's threads from the pill: now, where outside talk came from, then by day, and finds one", async () => {
  const phone = await connect();
  const { q, all, serve, click, calls, type, answer, unmount } = phone;
  try {
    const at = (hours: number) => ({ last_at_unix_ms: NOW - hours * 3_600_000, last_reply_at_unix_ms: NOW - hours * 3_600_000, state: "done" as const, mark: "quiet" as const });
    const rows = [
      row(5, { title: "Old notes", text: "Find the old notes", ...at(50) }), row(6, { title: "Yesterday's check", ...at(24) }),
      row(7, { title: "Calendar", source: "hotkey", ...at(4) }), row(8, { title: "Views this week", outside: "connection", connection: "Hermes", ...at(2) }), row(9, { title: "Next date", outside: "connection", connection: "Hermes", ...at(3) }),
      started(12, 3), started(13, 3, { title: "Read the comments", state: "thinking", mark: "going", moved_at_unix_ms: NOW - 180_000 }),
    ];
    await openTalk(phone, talking({ rows, asks: [ASK], bot: { counts: { asking: 1, reads: 0, active: 1 }, more: true } }));
    const place = (thread: number) => ({ kind: "bot" as const, device: "local", bot: "deploy", thread });
    await serve({ type: "notices", items: [notice("bot_thread_asks", place(12), "needs_you"), notice("bot_thread_working", place(13), "working")], omitted: 0, needs_you: 1 });
    expect(q("[data-desk-head-now]")?.getAttribute("data-desk-head-now")).toBe("needs_you:1 working:1");
    await click("[data-desk-head-now]");
    const groups = () => all("[data-phone-bot-group]").map((group) => [group.dataset.phoneBotGroup, [...group.querySelectorAll<HTMLElement>("[data-phone-bot-item], [data-phone-bot-place]")].map((item) => item.dataset.phoneBotItem ?? item.dataset.phoneBotPlace)]);
    expect(groups()).toEqual([["needs_you", ["12"]], ["working", ["13"]], ["outside", ["hotkey", "name:Hermes"]], ["day", ["6"]], ["day", ["5"]]]);
    expect(all("[data-desk-thread-row-number]").map((item) => item.textContent)).toEqual(["#12", "#13", "#6", "#5"]);
    expect(all("[data-desk-thread-row-end]").map((item) => item.textContent).slice(0, 3)).toEqual(["Just now", "3m", "Yesterday"]);
    // A place with several talks opens them in place.
    await click('[data-phone-bot-place="name:Hermes"] button');
    expect([...q('[data-phone-bot-place="name:Hermes"]')!.querySelectorAll<HTMLElement>("[data-phone-bot-item]")].map((item) => item.dataset.phoneBotItem)).toEqual(["8", "9"]);
    // A search reads back through the older threads while it stands.
    await type("[data-phone-bot-search]", "old notes");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: Number.MAX_SAFE_INTEGER } });
    await answer({ ok: true, value: { rows: [row(2, { title: "First one", text: "The old notes again", ...at(90) })], more: false } });
    expect(all("[data-phone-bot-found] [data-phone-bot-item]").map((item) => item.dataset.phoneBotItem)).toEqual(["5", "2"]);
    await type("[data-phone-bot-search]", "#6");
    expect(all("[data-phone-bot-found] [data-phone-bot-item]").map((item) => item.dataset.phoneBotItem)).toEqual(["6"]);
    await click('[data-phone-bot-item="6"] button');
    expect(q("[data-phone-bot-thread]")?.getAttribute("data-phone-bot-thread")).toBe("6");
    await click('[data-phone-back="thread"]');
    expect(q("[data-phone-bot-threads]")).not.toBeNull();
  } finally {
    await unmount();
  }
});

// Contract B17 and B20 on a computer that takes `threads`: the past by when each thread moved, outside talk as the computer counts it,
// and a search of every word written, whose hit opens the thread at its message. The list comes back as it was left.
it("finds a thread by any words exchanged in it on a computer that looks for them, and comes back to the search", async () => {
  const phone = await connect();
  const { q, all, serve, click, calls, type, answer, lose, reconnect, unmount } = phone;
  try {
    const at = (hours: number) => ({ last_at_unix_ms: NOW - hours * 3_600_000, last_reply_at_unix_ms: NOW - hours * 3_600_000, state: "done" as const, mark: "quiet" as const });
    const program = (number: number, hours: number) => row(number, { outside: "program", from: "Hermes", ...at(hours) });
    const frame = (rev: number) => talking({ rows: [row(5, at(1)), program(6, 2)], bot: { rows_rev: rev, more: true, sources: [70], listed: 3, outside: [{ place: "program", name: "Hermes", threads: 2, last_at_unix_ms: NOW }] } });
    await openTalk(phone, frame(1));
    await click("[data-desk-head-now]");
    const [own, outside] = calls().slice(-2);
    expect([own!.call, outside!.call]).toEqual([false, true].map((outside) => ({ threads: { bot: "deploy", outside, find: "", from: null } })));
    await answer({ ok: true, value: { rows: [program(6, 2), program(4, 30)], hits: [], next: null, rev: 1, unreadable: [] } }, outside!.request_id);
    await answer({ ok: true, value: { rows: [row(5, at(1)), row(3, at(2000))], hits: [], next: null, rev: 1, unreadable: [] } }, own!.request_id);
    const items = (within: string) => all(`${within} [data-phone-bot-item]`).map((item) => item.dataset.phoneBotItem);
    expect(items('[data-phone-bot-group="day"]')).toEqual(["5", "3"]);
    await click('[data-phone-bot-place="name:Hermes"] button');
    expect(items('[data-phone-bot-place="name:Hermes"]')).toEqual(["6", "4"]);
    // The hotkey's conversation, whose row did not fit the frame, opens by its number.
    await click('[data-phone-bot-place="hotkey"] button');
    expect(phone.store.usePhone.getState().threadOpen).toBe(70);
    await click('[data-phone-back="thread"]');

    await type("[data-phone-bot-search]", "harvest moon");
    await act(async () => { await new Promise((done) => setTimeout(done, 250)); });
    const [finds, findsOutside] = calls().slice(-2);
    expect(finds!.call).toEqual({ threads: { bot: "deploy", outside: false, find: "harvest moon", from: null } });
    await answer({ ok: true, value: { rows: [row(3, at(2000))], hits: [{ thread: 3, item: 9, text: "the harvest moon rises" }], next: null, rev: 1, unreadable: [3] } }, finds!.request_id);
    await answer({ ok: true, value: { rows: [], hits: [], next: null, rev: 1, unreadable: [] } }, findsOutside!.request_id);
    expect(items("[data-phone-bot-found]")).toEqual(["3"]);
    expect(q('[data-phone-bot-item="3"]')!.textContent).toContain("the harvest moon rises");
    expect(q("[data-phone-bot-unreadable]")?.getAttribute("data-phone-bot-unreadable")).toBe("1");
    await click('[data-phone-bot-item="3"] button');
    expect(phone.store.usePhone.getState()).toMatchObject({ threadOpen: 3, talkSeek: { thread: 3, item: 9 } });
    const asked = calls().length;
    await click('[data-phone-back="thread"]');
    expect((q("[data-phone-bot-search]") as HTMLInputElement).value).toBe("harvest moon");
    expect(items("[data-phone-bot-found]")).toEqual(["3"]);
    expect(calls()).toHaveLength(asked);
    // A thread that changed is looked through by itself; a connection that came back has every list read from its top.
    await serve(frame(2));
    expect(calls().at(-1)!.call).toEqual({ threads: { bot: "deploy", outside: true, find: "harvest moon", from: null, since: 1 } });
    await lose();
    await reconnect(frame(2));
    expect(calls().slice(-2).map((one) => one.call)).toEqual([false, true].map((outside) => ({ threads: { bot: "deploy", outside, find: "harvest moon", from: null } })));
    const [again, other] = calls().slice(-2);
    await answer({ ok: true, value: { rows: [row(3, at(2000))], hits: [{ thread: 3, item: 9, text: "the harvest moon rises" }], next: null, rev: 2, unreadable: [] } }, again!.request_id);
    await answer({ ok: true, value: { rows: [], hits: [], next: null, rev: 2, unreadable: [] } }, other!.request_id);
    expect(items("[data-phone-bot-found]")).toEqual(["3"]);
    expect(q("[data-phone-bot-unreadable]")).toBeNull();
  } finally {
    await unmount();
  }
});

// Contract Q-5: a blocked box is never a dead end. The phone opens no terminal, so a sign-in is done on the computer; the words wait
// there, or go on with another agent.
it("sends a blocked conversation's words to wait, and goes on with another agent under one key", async () => {
  const phone = await connect();
  const { q, serve, click, calls, type, answer, unmount } = phone;
  try {
    const frame = talking({ talk: { blocked: "signed_out" }, agents: DESK_AGENTS.map((one) => (one.id === "claude" ? { ...one, signed_in: false } : one)) });
    await openTalk(phone, frame);
    expect(q('[data-phone-bot-blocked="signed_out"]')?.textContent).toContain("sign in on the computer");
    await type('[data-phone-bot-input="bot:deploy"]', "Ship it");
    await click('[data-phone-bot-box="bot:deploy"] [data-phone-bot-send]');
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "deploy", source: "conversation", text: "Ship it", intent: expect.any(String) } });
    await answer({ ok: true, value: { thread: TALK } });
    const choose = async () => {
      await press(q("[data-desk-talk-continue]")!);
      const offered = [...document.body.querySelectorAll<HTMLElement>("[data-desk-talk-continue-with]")];
      expect(offered.map((one) => one.dataset.deskTalkContinueWith)).toEqual(["codex"]);
      await act(async () => offered[0]!.click());
    };
    // With nothing to send, the next message goes with the pick, and the box says so.
    const before = calls().length;
    await choose();
    expect(calls()).toHaveLength(before);
    expect(q('[data-phone-bot-next="codex"]')).not.toBeNull();
    await type('[data-phone-bot-input="bot:deploy"]', "Now the notes");
    await click('[data-phone-bot-box="bot:deploy"] [data-phone-bot-send]');
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "deploy", source: "conversation", text: "Now the notes", intent: expect.any(String), continue_with: "codex" } });
    await answer({ ok: true, value: { thread: TALK } });
    // The line where that agent went on.
    await serve(talking({ bot: { conversation: { number: TALK, rev: 2, row: talkRow({ rev: 2 }) } } }));
    await answer({ ok: true, value: talkPage({ items: [...TALK_ITEMS, { kind: "switched", id: 6, agent: "codex" }] }) });
    expect(q('[data-desk-agent-from="codex"]')?.textContent).toBe("From here, Codex");
    expect(q("[data-phone-bot-blocked]")).toBeNull();
  } finally {
    await unmount();
  }
});

// A question asked in the conversation itself has no thread of its own to open (contract Q-1).
it("opens the conversation for a question or a notice that names it", async () => {
  const { store, serve, connection, unmount } = await connect();
  try {
    await act(async () => connection.openNoticed({ device_id: "hide:bot", pane_id: `desk:${TALK}:5` }));
    await serve(talking({ asks: [{ ...ASK, id: `desk:${TALK}:5`, thread: TALK }] }));
    expect(store.usePhone.getState()).toMatchObject({ botOpen: "deploy", threadOpen: null });
  } finally {
    await unmount();
  }
});

/**
 * The phone app's own recognizer (docs/ui-behavior/voice-input.md, On the phone), put in place as `followAppSpeech` puts
 * `HideSpeech`: the test speaks through it word by word, and reads what the page asked of it.
 */
async function ownVoice(starts: { onDevice: boolean } | { refuse: string } = { onDevice: true }) {
  const { installOwnVoice } = await import("../voice/onDevice");
  const asked: string[] = [];
  let emit: (event: import("../voice/onDevice").RecognizerEvent) => void = () => undefined;
  let last = "";
  let current = "";
  const uninstall = installOwnVoice({
    system: "ios",
    both: async () => true,
    start: async (session, _language, talk) => {
      asked.push(talk ? "start talk" : "start");
      current = session;
      if ("refuse" in starts) throw Object.assign(new Error(starts.refuse), { code: starts.refuse });
      return starts;
    },
    stop: async () => (asked.push("stop"), last),
    cancel: async () => void asked.push("cancel"),
    listen: (callback) => {
      emit = callback;
      return () => undefined;
    },
  }, () => "en-US");
  return {
    asked,
    heard: (text: string) => act(async () => emit({ kind: "heard", session: current, text })),
    finalWords: (text: string) => void (last = text),
    uninstall,
  };
}

it("dictates in a bot's box with the phone's own recognizer: word by word, the last word open, ✓ fills the box and sends nothing", async () => {
  const { q, serve, click, calls, type, unmount } = await connect();
  const voice = await ownVoice();
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    const box = '[data-phone-bot-box="bot:notes"]';
    // 🎤 after the field, and talk mode in send's place while the box holds nothing to send.
    expect(q(`${box} [data-voice-button]`)).not.toBeNull();
    expect(q(`${box} [data-talk-button]`)).not.toBeNull();
    expect(q(`${box} [data-phone-bot-send]`)).toBeNull();
    await click(`${box} [data-voice-button]`);
    expect(voice.asked).toEqual(["start"]);
    expect(q(`${box} [data-phone-voice-box="listening"]`)).not.toBeNull();
    await voice.heard("Sum up today's");
    expect(q(`${box} [data-voice-words]`)!.textContent).toBe("Sum up today's");
    expect(q(`${box} [data-voice-tentative]`)!.textContent).toBe("today's");
    voice.finalWords("Sum up today's PRs");
    await click(`${box} [data-voice-stop]`);
    expect(voice.asked).toEqual(["start", "stop"]);
    expect((q('[data-phone-bot-input="bot:notes"]') as HTMLTextAreaElement).value).toBe("Sum up today's PRs");
    // Sending stays the person's: nothing went, and send is back in its place.
    expect(calls()).toEqual([]);
    expect(q(`${box} [data-phone-bot-send]`)).not.toBeNull();
    expect(q(`${box} [data-talk-button]`)).toBeNull();
    await type('[data-phone-bot-input="bot:notes"]', "Sum up today's PRs, please");
    await click(`${box} [data-voice-button]`);
    voice.finalWords("and the issues");
    await click(`${box} [data-voice-stop]`);
    expect((q('[data-phone-bot-input="bot:notes"]') as HTMLTextAreaElement).value).toBe("Sum up today's PRs, please and the issues");
  } finally {
    voice.uninstall();
    await unmount();
  }
});

// Operator, 2026-12-20: talk mode hidden until its speed is good enough; the phone's box keeps 🎤 and send, no talk.
it("shows no talk button in a bot's box while talk mode is hidden, send standing in its place", async () => {
  talkOffer.on = false;
  const { q, serve, click, unmount } = await connect();
  const voice = await ownVoice();
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    const box = '[data-phone-bot-box="bot:notes"]';
    expect(q(`${box} [data-voice-button]`)).not.toBeNull();
    expect(q(`${box} [data-talk-button]`)).toBeNull();
    expect(q(`${box} [data-phone-bot-send]`)).not.toBeNull();
  } finally {
    talkOffer.on = true;
    voice.uninstall();
    await unmount();
  }
});

it("says under a bot's box where to allow the microphone the phone refused", async () => {
  const { q, serve, click, unmount } = await connect();
  const voice = await ownVoice({ refuse: "microphone_denied" });
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    await click('[data-phone-bot-box="bot:notes"] [data-voice-button]');
    const line = q('[data-phone-bot-box="bot:notes"] [data-phone-voice-line]')!;
    expect(line.getAttribute("data-phone-voice-line")).toBe("mic_denied");
    expect(line.textContent).toBe("The microphone is off for Hide. Turn it on in Settings › Hide.");
  } finally {
    voice.uninstall();
    await unmount();
  }
});

it.each([true, false])("talks in a bot's room on a sheet, sending each turn at the pause, marked spoken to a computer that keeps it (%s)", async (keeps) => {
  const { q, serve, click, calls, answer, unmount } = await connect(true, { spoken: keeps });
  const voice = await ownVoice();
  const sheet = () => document.querySelector<HTMLElement>("[data-talk-sheet]");
  try {
    await serve(BOTS);
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=notes] button");
    await click('[data-phone-bot-box="bot:notes"] [data-talk-button]');
    expect(voice.asked).toEqual(["start talk"]);
    expect(sheet()!.getAttribute("data-talk-sheet")).toBe("listening");
    expect(sheet()!.textContent).toContain("Closing the app or locking the screen ends the talk");
    await voice.heard("How many PRs wait for review");
    voice.finalWords("How many PRs wait for review");
    await act(async () => vi.advanceTimersByTimeAsync(1200));
    const sent = calls().at(-1)!.call as { send: { bot: string; text: string; spoken?: boolean } };
    expect([sent.send.bot, sent.send.text]).toEqual(["notes", "How many PRs wait for review"]);
    expect(sent.send.spoken).toBe(keeps ? true : undefined);
    await answer({ ok: true, value: { thread: 12 } });
    // The next turn listens; the box kept nothing of the spoken turn.
    expect(voice.asked).toEqual(["start talk", "stop", "start talk"]);
    expect((q('[data-phone-bot-input="bot:notes"]') as HTMLTextAreaElement).value).toBe("");
    await act(async () => sheet()!.querySelector<HTMLElement>("[data-talk-end]")!.click());
    expect(sheet()).toBeNull();
    expect(voice.asked.at(-1)).toBe("cancel");
  } finally {
    voice.uninstall();
    await unmount();
  }
});

// A bot of another computer on the phone (PRD bot-other-device 3, 5; Doop page `다른 기기 봇과 대화 (12-21)`): the desktop's words and rules over
// what the phone is sent of it.
const BUILD = { id: "core:mini:bot:b2", device_id: "mini", device: "Mac mini", name: "Build", look: { animal: "penguin" as const, color: "teal" as const }, role: "Builds every night" };
const buildLed = (over: Partial<PhoneThreadRow> = {}) => started(12, 3, { lead: BUILD.id, participants: [{ bot: BUILD.id, role: "lead", state: "done" }], device_bots: [BUILD], ...over });
const withDevice = (frame: ServerFrame, build: Partial<typeof BUILD> & { unreachable?: "not_connected" } = {}) => ({ ...frame, device_bots: [{ ...BUILD, ...build }] }) as ServerFrame;
/** Opens thread 12, which Build leads, on `row`, with the page's items `items`. */
async function openBuild(phone: Awaited<ReturnType<typeof connect>>, row: PhoneThreadRow, items: PhoneThreadPage["items"], over: Partial<PhoneThreadPage> = {}) {
  await openTalk(phone, withDevice(talking({ rows: [row] })));
  await phone.click('[data-desk-line="12"] [data-desk-line-open]');
  await phone.answer({ ok: true, value: talkPage({ row, items, selection: { agent: "claude", model: "Sonnet 5.5", effort: "medium" }, ...over }) });
}

it("calls another computer's bot from the box's @ by its id, and offers one that is away dimmed with why", async () => {
  const phone = await connect();
  const { click, type, calls, serve, store, unmount } = phone;
  const picked = () => document.body.querySelector<HTMLButtonElement>(`[data-phone-bot-pick="${BUILD.id}"]`)!;
  try {
    await openTalk(phone, withDevice(talking()));
    await act(async () => store.patch({ botTalks: true }));
    await type('[data-phone-bot-input="bot:deploy"]', "@bui");
    expect(picked().textContent).toBe("BuildMac mini · Builds every night");
    await act(async () => picked().click());
    await type('[data-phone-bot-input="bot:deploy"]', "@Build why did it fail?");
    await click('[data-phone-bot-box="bot:deploy"] [data-phone-bot-send]');
    expect(calls().at(-1)!.call).toEqual({ send: { bot: "deploy", start: "new", text: "@Build why did it fail?", to: [BUILD.id], intent: expect.any(String) } });
    await phone.answer({ ok: true, value: { thread: 14 } });
    await serve(withDevice(talking(), { unreachable: "not_connected" }));
    await type('[data-phone-bot-input="bot:deploy"]', "@");
    expect(picked().disabled).toBe(true);
    expect(picked().textContent).toBe("BuildYou can call it once Mac mini is connected");
  } finally {
    await unmount();
  }
});

it("names the computer beside its bot's name and sends to it while that computer is away, keeping the words of a message past what waits", async () => {
  const phone = await connect();
  const { q, serve, type, click, calls, answer, unmount } = phone;
  try {
    await openBuild(phone, buildLed(), [{ ...replied(4, "The disk is full."), bot: BUILD.id } as PhoneThreadPage["items"][number]]);
    expect((await openHead(q("[data-phone-bot-thread]")!)).querySelector("[data-desk-thread-with]")!.textContent).toBe("Build on Mac mini");
    expect(q("[data-desk-message-device]")!.textContent).toBe("Mac mini");
    // Its agent is set on its own computer: the bar shows it and opens nothing.
    expect(q('[data-phone-bot-box="thread:12"] [data-desk-agent-bar]')!.dataset.deskAgentBar).toBe("still");
    await type('[data-phone-bot-input="thread:12"]', "Clear it");
    const send = () => q('[data-phone-bot-box="thread:12"] [data-phone-bot-send]') as HTMLButtonElement;
    expect(send().disabled).toBe(false);
    const away = buildLed({ state: "working", device_bots: [{ ...BUILD, unreachable: "not_connected" }], reconnecting: { device_id: "mini", device: "Mac mini" } });
    await serve(withDevice(talking({ rows: [away] }), { unreachable: "not_connected" }));
    expect(q("[data-desk-drop]")!.textContent).toBe("Lost the connection to Mac mini. Its answers come over once it is back.");
    expect((q('[data-phone-bot-input="thread:12"]') as HTMLTextAreaElement).placeholder).toBe("Goes to Mac mini once it is connected");
    await click('[data-phone-bot-box="thread:12"] [data-phone-bot-send]');
    expect(calls().at(-1)!.call).toEqual({ send: { thread: 12, text: "Clear it", intent: expect.any(String) } });
    await answer({ ok: false, code: "desk_queued_full" });
    expect((q('[data-phone-bot-input="thread:12"]') as HTMLTextAreaElement).value).toBe("Clear it");
    expect(q("[data-phone-bot-refusal]")!.textContent).toBe("The waiting line is full");
    await serve(withDevice(talking({ rows: [buildLed()] })));
    expect(q("[data-desk-drop]")).toBeNull();
    expect(send().disabled).toBe(false);
  } finally {
    await unmount();
  }
});

it("asks about the work that went with a computer and sends the answer as any question's", async () => {
  const phone = await connect();
  const { q, click, calls, unmount } = phone;
  try {
    await openBuild(phone, buildLed({ state: "asking", mark: "turn" }), [{ kind: "ask", id: 9, question: "core words", choices: ["Go on", "Stop"], session: null, at_ms: NOW, answer: null, replaced: false, bot: BUILD.id, lost: { at_unix_ms: NOW } }]);
    expect(q("[data-desk-ask-question]")!.textContent).toBe("What Build was doing stopped partway. Should it see how far it got and go on?");
    expect([...document.body.querySelectorAll("[data-desk-ask-choice]")].map((one) => one.textContent)).toEqual(["Have it go on", "Stop here"]);
    await click('[data-desk-ask-choice="0"]');
    expect(calls().at(-1)!.call).toEqual({ send: { thread: 12, ask: 9, way: "choice", text: "Go on" } });
  } finally {
    await unmount();
  }
});

const CARD = { kind: "approval" as const, id: 9, card: "command" as const, command: "rm -rf ~/nightly/build-12-10", folder: "~/nightly", state: "waiting" as const, options: [{ id: "yes", kind: "allow_once" as const, name: "Yes" }, { id: "always", kind: "allow_always" as const, name: "Yes, always" }, { id: "no", kind: "reject_once" as const, name: "No" }] };
const cardButtons = () => [...document.body.querySelectorAll<HTMLButtonElement>("[data-desk-approval-kind]")];

it.each([
  ["this computer's", () => started(12, 3), {}, "The bot wants to do this"],
  ["another computer's", () => buildLed({ state: "asking", mark: "turn" }), { bot: BUILD.id }, "Build wants to do this on Mac mini"],
] as const)("answers %s bot's approval card with the agent's own option, once however often it is pressed", async (_, row, by, title) => {
  const phone = await connect(false, { bot_approval: true });
  const { q, click, calls, answer, unmount } = phone;
  try {
    await openBuild(phone, row(), [{ ...CARD, ...by }]);
    expect(q('[data-desk-approval="waiting"]')!.textContent).toContain(title);
    expect(cardButtons().map((one) => one.textContent)).toEqual(["Reject…", "Always allow", "Allow once"]);
    await click('[data-desk-approval-option="yes"]');
    await click('[data-desk-approval-option="yes"]');
    expect(calls().filter((one) => "approval" in one.call).map((one) => one.call)).toEqual([{ approval: { thread: 12, id: 9, option: "yes" } }]);
    // Taken: the page is read again, and the card folds to how it was answered.
    await answer({ ok: true, value: {} });
    await answer({ ok: true, value: talkPage({ row: row(), items: [{ ...CARD, ...by, options: undefined, state: "allowed", chosen: "allow_once" }] }) });
    expect(q('[data-desk-approval-answered="allowed"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

// The phone's ■ on a bot (operator, 2026-12-22) stands when the desktop's does: while the turn runs, a card it waits on included, for a
// bot of another device at work there, and not for a question asked at a turn's end; a computer before it is never asked.
it.each([
  ["its turn runs", () => started(12, 3, { state: "thinking", answering: true }), [], true, true],
  ["its turn waits on a card", () => started(12, 3, { state: "asking", answering: true }), [CARD], true, true],
  ["another device's bot works", () => buildLed({ state: "thinking", participants: [{ bot: BUILD.id, role: "lead", state: "thinking" }] }), [], true, true],
  ["another device's bot works there while that device is away", () => buildLed({ state: "waiting", participants: [{ bot: BUILD.id, role: "lead", state: "thinking" }], reconnecting: { device_id: BUILD.device_id, device: BUILD.device } }), [], true, false],
  ["it asked and rests", () => started(12, 3, { state: "asking" }), [], true, false],
  ["the computer takes no stop", () => started(12, 3, { state: "thinking", answering: true }), [], undefined, false],
] as const)("shows ■ beside send as the desktop does while %s", async (_, row, items, bot_stop, stands) => {
  const phone = await connect(false, { bot_stop });
  const { q, click, calls, answer, unmount } = phone;
  const stop = () => q("[data-phone-bot-box] [data-phone-stop]");
  try {
    await openBuild(phone, row(), [...items]);
    expect(stop() !== null).toBe(stands);
    if (!stands) return;
    expect(q("[data-phone-bot-box] [data-phone-bot-send]"), "words still go to the waiting line").not.toBeNull();
    await click("[data-phone-bot-box] [data-phone-stop]");
    expect(calls().at(-1)!.call).toEqual({ stop: { thread: 12 } });
    expect(stop()!.getAttribute("aria-pressed")).toBe("true");
    await answer({ ok: false, code: "busy" });
    expect(stop()!.getAttribute("aria-pressed")).toBeNull();
    expect(q("[data-phone-bot-refusal]")!.dataset.phoneBotRefusal).toBe("busy");
  } finally {
    await unmount();
  }
});

it("sends a refusal with its line, says why one was not taken and reads a card another screen answered first again", async () => {
  const phone = await connect(false, { bot_approval: true });
  const { q, click, type, calls, answer, unmount } = phone;
  try {
    await openBuild(phone, started(12, 3), [CARD]);
    await click('[data-desk-approval-kind="reject_once"]');
    await type("[data-desk-approval-refusal]", "Keep that folder");
    await click('[data-desk-approval-answer="reject_send"]');
    expect(calls().at(-1)!.call).toEqual({ approval: { thread: 12, id: 9, option: "no", text: "Keep that folder" } });
    await answer({ ok: false, code: "busy" });
    expect(q("[data-phone-bot-card-refusal]")!.dataset.phoneBotCardRefusal).toBe("busy");
    await click('[data-desk-approval-answer="reject_send"]');
    await answer({ ok: false, code: "approval_unknown" });
    expect(q("[data-phone-bot-card-refusal]"), "the card says how it was answered").toBeNull();
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
  } finally {
    await unmount();
  }
});

it.each([
  ["an approval", { ask: { kind: "approval" as const, card: "command" as const } }, { ...CARD, bot: BUILD.id }, "Allow the work on Mac mini"],
  ["a question about lost work", { ask: { kind: "bot" as const, line: "core words" } }, { kind: "ask" as const, id: 9, question: "core words", choices: ["Go on", "Stop"], session: null, at_ms: NOW, answer: null, replaced: false, bot: BUILD.id, lost: { at_unix_ms: NOW } }, "Its work stopped · have it go on?"],
] as const)("says %s of another computer's bot over the box as the desktop does, from a page that names neither", async (_, asked, card, words) => {
  const phone = await connect(false, { bot_approval: true });
  try {
    await openBuild(phone, buildLed({ state: "asking", mark: "turn" }), [card as PhoneThreadPage["items"][number]], { question: { id: "desk:12:9", since_unix_ms: NOW, ...asked } });
    expect(phone.q("[data-desk-thread-ask-words]")!.textContent).toBe(words);
  } finally {
    await phone.unmount();
  }
});

it.each([
  ["to a computer that takes no answer to it", {}, { options: undefined }, "Answer it on the desktop"],
  ["whose words were cut on the way", { bot_approval: true }, { truncated: true as const }, "Too long to show whole here · read and answer it on the desktop"],
] as const)("only shows a card %s", async (_, hello, over, says) => {
  const phone = await connect(false, hello);
  try {
    await openBuild(phone, started(12, 3), [{ ...CARD, ...over }]);
    expect(phone.q('[data-desk-approval="waiting"]')!.textContent).toContain(says);
    expect(cardButtons()).toHaveLength(0);
  } finally {
    await phone.unmount();
  }
});

// Decisions 6, 18, 20 and 21 (mission-181): what waits on the operator stands over a bot's main box on the phone as on the
// desktop, from the computer's own list, each answer going to the thread that asked with the card it answers.
const CHECKS: NonNullable<PhoneBot["checks"]> = [
  { id: "desk:12:40", thread: 12, title: "Check the 1.3.1 signing", since_unix_ms: NOW - 30_000, folds: true, what: { kind: "question", question: "Make a new signing key?", choices: ["Yes, a new one", "Keep the old one"], item: 40, writes: true } },
  { id: "desk:14:9", thread: 14, title: "Nightly run", since_unix_ms: NOW - 20_000, folds: true, what: { kind: "stopped" } },
];

it("offers another agent for a thread its agent's limit stopped, and draws the limit in the thread", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    const limit = { agent: "claude" as const, rolling_hours: 24 };
    const checks: typeof CHECKS = [{ id: "desk:12:9", thread: 12, title: "Nightly run", since_unix_ms: 9, folds: true, what: { kind: "stopped", limit } }];
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks })], asks: [], agents: DESK_AGENTS } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    await click("[data-tray-unfold]");
    expect(q("[data-desk-check-question]")?.textContent).toBe("Claude Code has no usage left · it comes back bit by bit over 24 hours");
    const trigger = q("[data-desk-check] [data-desk-talk-continue]")!;
    await act(async () => { trigger.focus(); trigger.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
    // The menu stands outside the page's own container.
    await act(async () => document.body.querySelector<HTMLElement>("[data-desk-talk-continue-with='codex']")!.click());
    const calls = FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_thread").map((message) => message.call);
    expect(calls.at(-1)).toEqual({ send: { thread: 12, text: "", intent: "limit:9:codex", continue_with: "codex" } });
  } finally {
    await unmount();
  }
});

// with-hide/hide issue 4571: a check's name opened its thread where it was last read, the question out of sight.
it("opens a thread at the question whose name was pressed, pages back, each time, and one that stopped where it was read", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks: CHECKS })], asks: [] } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    await click("[data-tray-unfold]");
    const page = (thread: number, items: PhoneThreadPage["items"], more: boolean) => answer({ ok: true, value: talkPage({ row: row(thread), items, more }) });
    const card: PhoneThreadPage["items"][number] = { kind: "ask", id: 40, question: "Make a new signing key?", choices: ["Yes, a new one", "Keep the old one"], session: null, at_ms: NOW, answer: null, replaced: false };
    const lit = () => q("[data-desk-quoted]")?.dataset.scrollAnchor;
    for (const press of ["first", "again"]) {
      await click('[data-desk-check-open="12"]');
      expect(calls().at(-1)!.call, press).toEqual({ read: { thread: 12 } });
      await page(12, [said(60, "And the notes?"), replied(61, "Done.")], true);
      expect(calls().at(-1)!.call, "the question is on the page before").toEqual({ read: { thread: 12, before: 60 } });
      await page(12, [said(39, "Look at the signing"), card], true);
      expect(lit(), press).toBe("40");
      await click('[data-phone-back="thread"]');
      expect(q("[data-phone-bot-room]"), press).not.toBeNull();
    }

    await click("[data-desk-check-row='desk:14:9']");
    await click('[data-desk-check-open="14"]');
    await page(14, [said(60, "Run it"), replied(61, "Running.")], true);
    expect(calls().at(-1)!.call, "a stop is no message to read back to").toEqual({ read: { thread: 14 } });
  } finally {
    await unmount();
  }
});

it("stands what waits folded to its first question and `답하기`, with the keyboard or without, and opens it at a press that keeps the keyboard", async () => {
  const { q, serve, click, unmount } = await connect();
  const stop = await phoneScreen();
  try {
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks: CHECKS })], asks: [] } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    const says = () => readable(q("[data-phone-over-box]")!);
    const folded = "Make a new signing key?+1 moreReply";
    expect(says()).toBe(folded);
    const field = q("[data-phone-bot-input]")!;
    await act(async () => field.focus());
    expect(says()).toBe(folded);
    await click("[data-tray-unfold]");
    expect([says().includes("Keep the old one"), document.activeElement === field]).toEqual([true, true]);
    // Going back to the words folds it again, and `답하기` puts the question over them.
    await act(async () => { field.dispatchEvent(new Event("pointerdown", { bubbles: true })); });
    expect(says()).toBe(folded);
    await click('[data-desk-check-act="write"]');
    expect([q("footer")!.textContent, says()]).toEqual([expect.stringContaining("Make a new signing key?"), expect.not.stringContaining("signing key")]);
    await act(async () => field.blur());
    // Left, the box is not given the keyboard again on the next frame.
    await act(async () => { await new Promise((next) => requestAnimationFrame(next)); });
    expect(document.activeElement).not.toBe(field);
  } finally {
    stop();
    await unmount();
  }
});

it("opens a bot's find and `새 주제로 시작` from its name, and says where its conversation stands", async () => {
  const phone = await connect(false, { find: true, switch: true });
  try {
    await openTalk(phone, talking());
    const room = phone.q("[data-phone-bot-room]")!;
    expect(room.querySelector("[data-phone-status]")!.textContent).toMatch(/^Resting·/);
    const sheet = await openHead(room);
    expect([...sheet.querySelectorAll("[data-slot=row-button]")].map((row) => row.textContent)).toEqual(["Find in conversation", "Start a new topic"]);
    await act(async () => sheet.querySelector<HTMLElement>("[data-phone-head-topic]")!.click());
    expect(phone.calls().at(-1)).toMatchObject({ call: { topic: { bot: "deploy" } } });
  } finally {
    await phone.unmount();
  }
});

it("stands what waits over a bot's main box, one line until it is pressed and there while it is answered, and answers its thread by the card", async () => {
  const { q, serve, click, type, unmount } = await connect();
  try {
    const frame = (checks: typeof CHECKS): ServerFrame => ({ ...BOTS, bots: [bot("deploy", { conversation: null, checks })], asks: [] }) as ServerFrame;
    await serve(frame(CHECKS));
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    expect(q("[data-desk-checks]")?.dataset.deskChecks).toBe("2");
    expect([q("[data-desk-checks-list]"), readable(q("[data-phone-over-box]")!)]).toEqual([null, "Make a new signing key?+1 moreReply"]);
    await click("[data-tray-unfold]");
    expect(q("[data-desk-check-question]")?.textContent).toBe("Make a new signing key?");
    expect(q("[data-desk-check-words].line-clamp-2"), "a folded one takes two lines").not.toBeNull();

    const calls = () => FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_thread").map((message) => message.call);
    await click("[data-desk-check-row='desk:14:9']");
    await click("[data-desk-check-act='retry']");
    expect(calls().at(-1)).toEqual({ retry: { thread: 14, since: NOW - 20_000 } });
    await click("[data-desk-check-row='desk:12:40']");
    await click("[data-desk-check-act='write']");
    // The field takes the keyboard on the next frame, the question over its words, and what waits is one line again.
    await act(async () => { await new Promise((drawn) => requestAnimationFrame(drawn)); });
    expect(document.activeElement).toBe(q("[data-phone-bot-input]"));
    expect([q("[data-desk-checks-list]"), q("footer")!.textContent]).toEqual([null, expect.stringContaining("Make a new signing key?")]);
    await type("[data-phone-bot-input]", "Keep it, for now");
    await click("[data-phone-bot-send]");
    expect(calls().at(-1)).toMatchObject({ send: { thread: 12, ask: 40, way: "direct" } });

    await serve(frame([]));
    expect(q("[data-desk-checks]")).toBeNull();
    // What waits next is one line again.
    await serve(frame(CHECKS));
    expect([q("[data-desk-checks]")?.dataset.deskChecks, q("[data-desk-checks-list]")]).toEqual(["2", null]);
  } finally {
    await unmount();
  }
});

// Operator, 2026-12-24: one press puts several away. A computer that takes several in one message gets one, one before it a
// message for each, and one that keeps no fold shows no way to put any away.
it.each([
  ["takes several in one message", { ask_fold: true, ask_fold_many: true }, [{ ids: ["desk:12:40", "desk:14:9"] }]],
  ["takes one at a time", { ask_fold: true }, [{ id: "desk:12:40" }, { id: "desk:14:9" }]],
  ["keeps no fold", {}, null],
] as const)("puts all that waits over a bot's main box away on a computer that %s", async (_, hello, sent) => {
  const { q, serve, click, unmount } = await connect(false, hello);
  try {
    const waits = (checks: typeof CHECKS) => serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks })], asks: [] } as ServerFrame);
    await waits(CHECKS);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    expect(q("[data-desk-checks]")?.dataset.deskChecks).toBe("2");
    await click("[data-tray-unfold]");
    if (sent === null) {
      expect([q("[data-desk-checks-dismiss-all]"), q("[data-desk-check-dismiss]")]).toEqual([null, null]);
      return;
    }
    const folds = () => FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_ask_fold");
    await click("[data-desk-checks-dismiss-all]");
    expect(folds()).toEqual(sent.map((one) => ({ type: "bot_ask_fold", ...one, status: "dismissed" })));
    await waits([]);
    await click("[data-desk-check-undo]");
    expect(folds().slice(sent.length)).toEqual(sent.map((one) => ({ type: "bot_ask_fold", ...one, status: "open" })));
    await waits(CHECKS);
    expect(q("[data-desk-checks-list]")?.children, "back as the open list they were put away from").toHaveLength(2);
  } finally {
    await unmount();
  }
});

// Review round 1: what the frame had no room for is said, so a cut question is never answered as if it were whole.
it("says when a question came cut and how many more wait on the computer", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    const cut = { ...CHECKS[0]!, what: { kind: "question" as const, question: "Make a new signing key?", item: 40, writes: false, cut: true } };
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks: [cut], checks_more: 3 })], asks: [] } as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    await click("[data-tray-unfold]");
    expect(q("[data-desk-checks-head]")?.textContent).toContain("To check 4");
    expect(q("[data-desk-check]")?.textContent).toContain("Too long to come here whole");
    expect(q("[data-desk-check-act='write']"), "it is answered where it can be read").toBeNull();
    expect(q("[data-desk-check-act='thread']")).not.toBeNull();
    expect(q("[data-desk-checks-more]")?.textContent).toBe("3 more wait. See them on the computer.");
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null, checks: [], checks_more: 2 })], asks: [] } as ServerFrame);
    expect(q("[data-desk-checks-head]")?.textContent, "none of a bot's fit, and it still says they wait").toContain("To check 2");
    expect(q("[data-desk-checks-more]")?.textContent).toBe("2 more wait. See them on the computer.");
  } finally {
    await unmount();
  }
});

// Review round 1, O6: a computer before `checks` still has its bot's own question over the main box, as it did.
it("keeps the bot's own question over the main box of a computer that sends no list", async () => {
  const phone = await connect();
  try {
    const question = { id: `desk:${TALK}:7`, since_unix_ms: NOW, ask: { kind: "bot" as const, line: "Tuesday or Friday?" } };
    await openTalk(phone, talking(), talkPage({ question }));
    expect(phone.q("[data-desk-thread-ask-words]")?.textContent).toBe("Tuesday or Friday?");
    await phone.serve(talking({ bot: { checks: [] } }));
    expect(phone.q("[data-desk-thread-ask-words]"), "one that sends the list says it there alone").toBeNull();
  } finally {
    await phone.unmount();
  }
});

it("makes the list of its automations' questions for a computer that sends none", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    await serve({ ...BOTS, bots: [bot("deploy", { conversation: null })], asks: [] });
    const thread = { number: 21, bot: "deploy", state: "asking", ask: { id: "desk:21:4", item: 4, question: "File it as an issue?", choices: ["File it"], at_ms: NOW } };
    await serve({ type: "automations", zone: "UTC", items: [{ id: "a", name: "Issue watch", bot: "deploy", schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: null, running: false, records: [], thread }] } as unknown as ServerFrame);
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    await click("[data-tray-unfold]");
    expect(q("[data-desk-check]")?.dataset.deskCheck).toBe("desk:21:4");
    await click("[data-desk-check-act='choice-0']");
    const calls = FakeSocket.instances.at(-1)!.sent.filter((message) => message.type === "bot_thread").map((message) => message.call);
    expect(calls.at(-1)).toMatchObject({ send: { thread: 21, ask: 4, way: "choice", text: "File it" } });
  } finally {
    await unmount();
  }
});

// Mission-186: words said to a bot stand in its conversation from the press until the page shows them, as an agent's do.
const mineOf = (all: (selector: string) => HTMLElement[]) => all('[data-desk-item="user"]').map((one) => [one.querySelector("[data-desk-user-words]")?.textContent, one.querySelector<HTMLElement>("[data-sending]")?.dataset.sending ?? null, one.hasAttribute("data-desk-thread-queued")]);

it("draws a message to a bot with its ring at the press, in its waiting line while the bot answers, and the page takes its place", async () => {
  const phone = await connect();
  const { all, q, type, submit, serve, answer, unmount } = phone;
  try {
    await openTalk(phone);
    await type("[data-phone-bot-input]", "Look at the signing");
    await submit("[data-phone-bot-input]");
    expect((q("[data-phone-bot-input]") as HTMLTextAreaElement).value).toBe("");
    expect(mineOf(all)).toEqual([["Look at the signing", null, false], ["Look at the signing", "true", false]]);
    // Written while the first is on its way: the bot will be answering that one, so it waits.
    await type("[data-phone-bot-input]", "And tag it");
    await submit("[data-phone-bot-input]");
    expect(mineOf(all).slice(1)).toEqual([["Look at the signing", "true", false], ["And tag it", "true", true]]);
    await answer({ ok: true, value: { thread: TALK } });
    await answer({ ok: true, value: { thread: TALK } });
    expect(mineOf(all).slice(1)).toEqual([["Look at the signing", "false", false], ["And tag it", "false", true]]);
    await serve(talking({ talk: { rev: 2, state: "thinking" }, bot: { conversation: { number: TALK, rev: 2, row: talkRow({ rev: 2, state: "thinking" }) } } }));
    await answer({ ok: true, value: talkPage({ row: talkRow({ rev: 2, state: "thinking" }), items: [...TALK_ITEMS, said(6, "Look at the signing")], queued: [{ id: 7, text: "And tag it" }] }) });
    expect(mineOf(all).slice(1)).toEqual([["Look at the signing", null, false], ["And tag it", null, true]]);
  } finally { await unmount(); }
});

it("draws the first words said to a bot where its first tasks stood, and brings them back where it did not take them", async () => {
  const phone = await connect();
  const { all, q, click, type, submit, serve, answer, unmount } = phone;
  try {
    await serve(talking({ bot: { conversation: null }, rows: [] }));
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    expect(q("[data-desk-empty]")).not.toBeNull();
    await type("[data-phone-bot-input]", "Hello");
    await submit("[data-phone-bot-input]");
    expect([q("[data-desk-empty]"), mineOf(all)]).toEqual([null, [["Hello", "true", false]]]);
    await answer({ ok: false, code: "busy" });
    expect([q("[data-desk-empty]") !== null, mineOf(all), (q("[data-phone-bot-input]") as HTMLTextAreaElement).value]).toEqual([true, [], "Hello"]);
    expect(q("[data-phone-bot-refusal]")?.dataset.phoneBotRefusal).toBe("busy");
    // Taken this time: the conversation they begin is there and still read, and they stay at its top, where they stood.
    await submit("[data-phone-bot-input]");
    await serve(talking({ rows: [] }));
    expect([mineOf(all), q("[data-phone-bot-said]")?.dataset.phoneBotSaid]).toEqual([[["Hello", "true", false]], "top"]);
  } finally { await unmount(); }
});

it("loads a phone bot's list on demand only on a supporting computer", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    const agents = [{ ...DESK_AGENTS[0]!, models: [], efforts: [] }];
    const frame = (model_list?: DeskAgent["model_list"]) => ({ ...PICKING, agents: [{ ...agents[0], model_list }] }) as ServerFrame;
    const requests = () => FakeSocket.instances.flatMap((socket) => socket.sent).filter((message) => message.type === "bot_models");
    await serve(frame());
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    const { sheet } = await openAgentSheet(q('[data-phone-bot-box="bot:deploy"] [data-desk-bar="agent"]')!);
    const load = () => sheet.querySelector<HTMLElement>("[data-desk-model-list] button");
    expect(load()).toBeNull();
    await serve(frame("idle"));
    expect(requests()).toEqual([]);
    await act(async () => load()!.click());
    expect(requests()).toEqual([{ type: "bot_models", models: { bot: "deploy", agent: "claude", profile: null } }]);
    expect(selects()).toEqual([]);
    await serve(frame("loading"));
    expect(load()).toBeNull();
    expect(sheet.querySelector("[data-session-bar-list=loading]")).not.toBeNull();
    await serve(frame("failed"));
    expect(load()).not.toBeNull();
    await serve(PICKING);
    expect(load()).toBeNull();
    expect(sheet.querySelector("[data-bar-choice=opus]")).not.toBeNull();
  } finally {
    await unmount();
  }
});
