// @vitest-environment jsdom
// The phone's bots (PRD Hide Bot 2 B35-B37, B40, B46; mission-131; docs/ui-behavior/phone-app.md, The phone app): four tabs, the
// 에이전트 tab's bot section above its agent rows and none against a Hide that sends no bots, the tiles with their dots, a
// thread's question as one line of 내 차례 that
// opens the thread at its card, a card answered by a choice or in the operator's own words, a box that keeps its words when
// the computer is out of reach, and a tapped notice that opens the line it rang for.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { importAppFirst } from "./appImport";
import type { PhoneAgent, PhoneBot, PhoneBotAsk, PhoneMission, PhoneThreadPage, PhoneThreadRow, ServerFrame } from "./protocol";
import { openPairing, pairingPage } from "./pairingPage";

/** What the page scrolled into sight, which jsdom does not do itself. */
const scrolled = vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  const seen: Element[] = [];
  Element.prototype.scrollIntoView = function (this: Element) {
    seen.push(this);
  };
  return seen;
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
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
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
    items: asks.map((ask) => ({ kind: "bot_thread_asks", place: { kind: "bot", device: "local", bot: ask.bot, thread: ask.thread }, group: "needs_you", alerts: { dot: true, count: true, push: true } })),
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
    expect(q("[data-phone-bot-thread] [data-mark=turn]")?.hasAttribute("data-mark-read")).toBe(false);

    const read = row(12, { unread: false, mark_read: !native, rev: 4 });
    await serve({ ...BOTS, rows: [read], asks: native ? [ask] : [] });
    expect(q("[data-phone-bot-thread] [data-mark=turn]")?.hasAttribute("data-mark-read")).toBe(!native);
    // Back goes where the thread was opened from, the 알림 list (mission-131).
    await click('[data-phone-back="bot"]');
    expect(q('[data-phone-tab="attention"]')!.getAttribute("aria-current")).toBe("page");
    expect(q("[data-phone-bot-ask]") !== null).toBe(native);
    expect(q('[data-phone-tab="attention"]')!.getAttribute("data-phone-tab-count")).toBe(native ? "1" : null);
    // The bot's room shows the thread in the same read state.
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] [data-slot="row-overlay-button"]');
    expect(q('[data-phone-thread-row="12"] [data-phone-thread-state]')?.hasAttribute("data-mark-read")).toBe(!native);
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
    await click('[data-phone-back="bot"]');
    expect(told().at(-1)).toEqual({ type: "bot_viewing", thread: null });
    expect(told()).toHaveLength(2);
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
    await click('[data-phone-thread-row="12"] button');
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
    expect(q("[data-phone-bot-thread] [data-mark=turn]")?.hasAttribute("data-mark-read")).toBe(true);
    await click('[data-phone-back="bot"]');
    expect(q('[data-phone-thread-row="12"] [data-phone-thread-state]')?.hasAttribute("data-mark-read")).toBe(false);
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: 13, since: 3 } });
    await answer({ ok: true, value: { rows: [read], more: false } });
    expect(q('[data-phone-thread-row="12"] [data-phone-thread-state]')?.hasAttribute("data-mark-read")).toBe(true);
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
    await click('[data-phone-thread-row="12"] button');
    await answer({ ok: true, value: { ...page(), row: unread, items: [
      { kind: "reply", id: 40, agent: "claude", text: "Which key should Signing use?", at_ms: NOW, state: "done", sessions: [], missions: [] },
    ] } satisfies PhoneThreadPage });
    expect(FakeSocket.instances.at(-1)!.sent).toContainEqual({ type: "bot_seen", thread: 12, through: 40 });
    await click('[data-phone-back="bot"]');
    expect(q('[data-phone-thread-row="12"] [data-phone-thread-state]')?.hasAttribute("data-mark-read")).toBe(false);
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
    expect(q('[data-phone-thread-row="12"] [data-phone-thread-state]')?.hasAttribute("data-mark-read")).toBe(true);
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
    const mark = () => q('[data-phone-thread-row="12"] [data-phone-thread-state]');
    await serve(olderRoomFrame(3, [ASK]));
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    await click("[data-phone-bot-more]");
    await answer({ ok: true, value: { rows: [unread], more: false } });
    await click('[data-phone-thread-row="12"] button');
    const detail = calls().at(-1)!;
    expect(detail.call).toEqual({ read: { thread: 12 } });

    // The detail is still in flight when the thread is read on the computer.
    await click('[data-phone-back="bot"]');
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

async function connect(fakeTimers = false, hello: { thread_look?: boolean } = {}) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.useFakeTimers({ toFake: fakeTimers ? ["Date", "setTimeout", "clearTimeout"] : ["Date"], now: NOW });
  FakeSocket.instances = [];
  pairingPage();
  vi.resetModules();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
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
  const q = (selector: string) => container.querySelector<HTMLElement>(selector);
  const all = (selector: string) => [...container.querySelectorAll<HTMLElement>(selector)];
  const click = (selector: string) => act(async () => q(selector)!.click());
  // Every bot call this phone sent, on any of its connections.
  const calls = () => opened.flatMap((one) => one.sent).filter((message) => message.type === "bot_thread") as { request_id: string; call: Record<string, unknown> }[];
  /** hided answers the last bot call. */
  const answer = (result: { ok: boolean; value?: unknown; code?: string }) => serve({ type: "bot_thread_result", request_id: calls().at(-1)!.request_id, ...result });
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

importAppFirst(FakeSocket);

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("draws four tabs, and the bots as the 에이전트 tab's first section above its agent rows, with no 자동화 line; no section without bots", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    const working: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "Fix the login", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [{ kind: "agent", ...working }] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="agents"]');
    expect(q("[data-phone-bot-section]")).toBeNull();
    await serve(BOTS);
    // The bar's four places, whether or not Hide Bot is on (mission-131, operator decision 2026-12-06).
    expect(all("[data-phone-tab]").map((tab) => tab.getAttribute("data-phone-tab"))).toEqual(["attention", "agents", "missions", "prs"]);
    // The question is counted in 내 차례 alone (B40), on 알림.
    expect(q('[data-phone-tab="attention"]')!.getAttribute("data-phone-tab-count")).toBe("1");
    expect(q('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    // The section heads the list as the list's own sections read, `봇 N`, and stands before the first group of agent rows.
    const section = q("[data-phone-bot-section]")!;
    expect(section.querySelector("h2")!.textContent).toBe("Bots3");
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
    expect(all("[data-phone-tab]")).toHaveLength(4);
    expect(q("[data-phone-group]")).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("draws one dot for a thread, the core's mark leading its reply line, with an unread title bold (operator 2026-12-06)", async () => {
  const { q, serve, click, unmount } = await connect();
  try {
    await serve({ ...BOTS, rows: [row(12, { unread: true })] });
    await click('[data-phone-tab="agents"]');
    await click('[data-phone-bot="deploy"] button');
    const thread = () => q('[data-phone-thread-row="12"]')!;
    const left = () => thread().querySelector(":scope > [data-bot-dot]");
    const title = () => thread().querySelector("p");
    const face = () => thread().querySelector('[data-bot-face-with-dot="reply"]')!;
    // The thread's mark leads the reply line as it leads a sidebar row, then the face, then its replies (operator 2026-12-05).
    const status = () => thread().querySelector("[data-phone-thread-line] > [data-phone-thread-state]");
    // No dot at the row's left edge says what the line's mark says.
    expect(left()).toBeNull();
    expect(title()?.className).toContain("font-semibold");
    expect(face().querySelector("[data-bot-face]")).not.toBeNull();
    expect(face().querySelector('[data-bot-reply-agent="claude"] [data-agent-mark="claude"]')).not.toBeNull();
    expect(face().querySelector("[data-bot-dot]")).toBeNull();
    expect(status()?.getAttribute("data-mark")).toBe("turn");
    expect(status()?.previousElementSibling).toBeNull();
    expect(status()?.nextElementSibling).toBe(face());
    const replies = thread().querySelector('[data-phone-thread-replies="1"]');
    expect(replies?.textContent).toBe("1 reply");
    const clock = thread().querySelector("[data-phone-thread-line] time");
    expect(clock?.getAttribute("datetime")).toBe(new Date(NOW - 30_000).toISOString());
    expect(clock?.parentElement?.nextElementSibling?.textContent).toBe("Make a new signing key?");
    expect(clock?.className).not.toContain("font-mono");

    await serve(BOTS);
    expect(title()?.className).not.toContain("font-semibold");
    expect(status()?.getAttribute("data-mark")).toBe("turn");

    // A finished reply not read is the core's green mark on that line, as a session's finished turn.
    await serve({ ...BOTS, rows: [row(12, { state: "done", mark: "done", unread: true, rev: 3 })] });
    expect(left()).toBeNull();
    expect(status()?.getAttribute("data-mark")).toBe("done");

    await serve({ ...BOTS, rows: [row(12, { state: "thinking", mark: "going", replies: 2, last_at_unix_ms: NOW, rev: 4 })] });
    const duringFollowup = thread().querySelector("[data-phone-thread-line] time");
    expect(duringFollowup?.getAttribute("datetime")).toBe(new Date(NOW - 30_000).toISOString());
    expect(duringFollowup?.parentElement?.nextElementSibling?.textContent).toBe("Make a new signing key?");

    await serve({ ...BOTS, rows: [row(12, { last_reply_at_unix_ms: undefined, rev: 5 })] });
    expect(thread().querySelector("[data-phone-thread-line] time")).toBeNull();
    expect(thread().querySelector("[data-phone-thread-line]")?.textContent).toContain("Make a new signing key?");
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
    await answer({ ok: true, value: page() });
    expect(q("[data-phone-bot-card=waiting]")!.getAttribute("data-phone-bot-card-id")).toBe("40");
    // Headed with the asking bot's name, as the desktop's card is.
    expect(q("[data-phone-bot-card-title]")!.textContent).toBe("Bot deploy asks you");
    expect(q("[data-phone-bot-card=waiting]")!.getAttribute("aria-label")).toBe("Bot deploy asks you");
    expect(scrolled.at(-1)).toBe(q("[data-phone-bot-card=waiting]"));
    await click('[data-phone-bot-choice="1"]');
    await click("[data-phone-bot-answer]");
    const sent = calls().at(-1)!;
    expect(sent.call).toEqual({ send: { thread: 12, text: "Keep the old one", ask: 40, way: "choice" } });
    expect(q("[data-phone-bot-answer]")!.getAttribute("data-phone-bot-answer")).toBe("sending");
    await answer({ ok: true });
    expect(q("[data-phone-bot-answer]")!.getAttribute("data-phone-bot-answer")).toBe("true");
  } finally {
    await unmount();
  }
});

it("shows a question's explanation on the rail even when there is no closing reply", async () => {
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
    const explanation = q("[data-phone-bot-progress] [data-rail-progress]")!;
    const question = q("[data-phone-bot-card=waiting]")!;
    expect(explanation.textContent).toContain("The signing key expires tomorrow.");
    expect(explanation.querySelector("strong")?.textContent).toBe("signing key");
    expect(explanation.compareDocumentPosition(question) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const replies = all('[data-phone-bot-item="reply"]');
    expect(replies).toHaveLength(1);
    expect(replies[0]!.textContent).toContain("Command finished");
  } finally {
    await unmount();
  }
});

it("ends a stopped reply in the end the computer wrote, with how long it worked, and none on a reply kept before it", async () => {
  const { all, q, serve, click, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    const saved = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "", at_ms: NOW, state: "stopped" as const, sessions: [], missions: [], end: { reason: "interrupted" as const, worked_ms: 25_000 } };
    const stopped = { ...saved, id: 42, progress: [{ text: "Checking the existing key." }], command_finished: false, end: { reason: "exited" as const, worked_ms: 3_000 } };
    const older = { ...saved, id: 43, text: "kept before the end", end: undefined };
    await answer({ ok: true, value: { ...page(), items: [...page().items, saved, stopped, older] } });
    const replies = all('[data-phone-bot-reply="stopped"]');
    // Each ends in the desktop's turn-end line, with nothing to unfold on the phone (operator 2026-12-06); a process
    // that ended reads as one, and a reply from before the computer wrote the end draws none.
    expect(replies.map((reply) => reply.querySelector("[data-conversation-turn-end]")?.textContent ?? null)).toEqual(["Interrupted · worked 25s", "Exited · worked 3s", null]);
    expect(replies.every((reply) => reply.querySelector("[data-conversation-turn-end] button") === null)).toBe(true);
    const progress = q('[data-phone-bot-progress="42"]')!;
    expect(progress.textContent).toContain("Checking the existing key.");
    expect(progress.compareDocumentPosition(replies[1]!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally {
    await unmount();
  }
});

it("draws the thread's context share before send, named by its amounts, once the computer's page carries one", async () => {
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
    expect(meter()!.compareDocumentPosition(q('[data-phone-bot-box="thread:12"] [data-phone-bot-send]')!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  } finally {
    await unmount();
  }
});

it("answers a card in the operator's own words, and says why the core refused a card no longer waiting", async () => {
  const { q, serve, click, calls, answer, type, submit, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    await click("[data-phone-bot-own-open]");
    // The press is gone; its field has the focus.
    expect(document.activeElement).toBe(q("[data-phone-bot-own]"));
    await type("[data-phone-bot-own]", "Rotate it next week");
    await submit("[data-phone-bot-own]");
    expect(calls().at(-1)!.call).toEqual({ send: { thread: 12, text: "Rotate it next week", ask: 40, way: "direct" } });
    await answer({ ok: false, code: "desk_ask_not_waiting" });
    expect(q("[data-phone-bot-card-refusal]")!.getAttribute("data-phone-bot-card-refusal")).toBe("desk_ask_not_waiting");
    // The words stay until the core took them.
    expect((q("[data-phone-bot-own]") as HTMLInputElement).value).toBe("Rotate it next week");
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
    expect(q("[data-phone-bot-room-empty]")).not.toBeNull();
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
    // The phone's mission chip, with the mission's title.
    expect(q("[data-phone-bot-mission=m7] [data-mission-turn], [data-phone-bot-mission=m7]")!.textContent).toContain("Ship 1.3.1");
    await click("[data-phone-bot-mission=m7]");
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m7" });
  } finally {
    await unmount();
  }
});

// Mission-132 thread-chips: a thread a bot's reply names in its words is the thread's chip, which opens it while the
// phone holds its row; one the phone holds no row of stays its words.
it("opens a thread a reply names from its chip, and keeps one it holds no row of as words", async () => {
  const { q, serve, click, answer, store, unmount } = await connect();
  try {
    await serve({ ...BOTS, rows: [row(12), row(25, { bot: "notes", title: "사례집", state: "done", mark: "done" })] });
    await click("[data-phone-bot-ask] button");
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "이어갈 만한 건 @thread(25 사례집) 그리고 @thread(99 옛 스레드)예요.", at_ms: NOW - 10_000, state: "done" as const, sessions: [], missions: [] };
    await answer({ ok: true, value: { ...page(), items: [...page().items, reply] } });
    expect(q("[data-phone-bot-item=reply]")!.textContent).not.toContain("@thread(");
    expect(q("button[data-phone-bot-thread='25']")!.textContent).toBe("#25 사례집");
    expect(q("[data-phone-bot-thread='99']")!.tagName).toBe("SPAN");
    expect(q("[data-phone-bot-thread='99']")!.textContent).toBe("#99 옛 스레드");
    await click("button[data-phone-bot-thread='25']");
    expect(store.usePhone.getState()).toMatchObject({ botOpen: "notes", threadOpen: 25 });
  } finally {
    await unmount();
  }
});

// PRD Hide Bot 2 B35: Settings opens from the button at the top of every list, and its back arrow returns to that list.
it("opens Settings from the top of every list and goes back to that list", async () => {
  const { q, all, serve, click, store, unmount } = await connect();
  try {
    await serve(BOTS);
    await serve({ type: "missions", items: [], failed: false });
    const tabs = all("[data-phone-tab]").map((tab) => tab.getAttribute("data-phone-tab")!);
    expect(tabs).toEqual(["attention", "agents", "missions", "prs"]);
    for (const tab of tabs) {
      await click(`[data-phone-tab="${tab}"]`);
      await click("[data-phone-settings-open]");
      expect(q('[data-phone-back="settings"]'), tab).not.toBeNull();
      expect(q("[data-phone-tab]"), tab).toBeNull();
      await click('[data-phone-back="settings"]');
      expect(store.usePhone.getState().tab).toBe(tab);
      expect(q(`[data-phone-tab="${tab}"]`)!.getAttribute("aria-current")).toBe("page");
    }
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
    expect(q("[data-phone-bot-room-empty]")).toBeNull();
    await answer({ ok: true, value: { rows: [row(20), row(21)], more: true } });
    expect(all("[data-phone-thread-row]").map((one) => one.getAttribute("data-phone-thread-row"))).toEqual(["20", "21"]);
    await click("[data-phone-bot-more]");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "deploy", before: 20 } });
    await answer({ ok: false, code: "unavailable" });
    expect(q("[data-phone-bot-more-failed]")).not.toBeNull();
    expect(q("[data-phone-bot-more]")!.hasAttribute("disabled")).toBe(false);
    await click('[data-phone-back="bots"]');
    // Only an old live thread in the frame: the next page starts from the bot's newest, not below it.
    await click("[data-phone-bot=notes] button");
    expect(all("[data-phone-thread-row]").map((one) => one.getAttribute("data-phone-thread-row"))).toEqual(["1"]);
    await click("[data-phone-bot-more]");
    expect(calls().at(-1)!.call).toEqual({ list: { bot: "notes", before: NEWEST } });
    await answer({ ok: true, value: { rows: [2, 3, 4].map((number) => row(number, { bot: "notes", state: "done" })), more: false } });
    expect(all("[data-phone-thread-row]").map((one) => one.getAttribute("data-phone-thread-row"))).toEqual(["1", "2", "3", "4"]);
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

it("says when a thread could not be read, keeps a page already shown, and reads it again on a press", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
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
    expect(q("[data-phone-bot-reply] [data-phone-bot-truncated]")).not.toBeNull();
    expect(q("[data-phone-bot-queued-cut]")!.getAttribute("data-phone-bot-queued-cut")).toBe("1");
    // Its row moved; the read fails: the page stays, said to be old, and can be read again.
    await serve({ ...BOTS, rows: [row(12, { rev: 4 })] } as ServerFrame);
    await answer({ ok: false, code: "too_large" });
    expect(q('[data-phone-bot-page-failed="stale"]')).not.toBeNull();
    expect(q("[data-phone-bot-card=waiting]")).not.toBeNull();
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
    // The row names the automation with its chip, as the desktop's row does (PRD external-connections D-34).
    expect(all("[data-phone-thread-automation]").map((one) => one.textContent)).toEqual(["Morning triageAutomation"]);
    // A reply's line reads an automation it names by its name.
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy")], rows: [posted, row(13, { unread: false, state: "done", mark: "done", line: { kind: "text", text: "Made @automation(a1 Morning triage)" } })], asks: [] });
    expect(q('[data-phone-thread-row="13"] [data-phone-thread-line]')!.textContent).toContain("Made Morning triage");
    await click('[data-phone-thread-row="12"] [data-slot="row-overlay-button"]');
    const reply = { kind: "reply" as const, id: 41, agent: "claude" as const, text: "Made @automation(a1 Morning triage) for you.", at_ms: NOW - 10_000, state: "done" as const, sessions: [], missions: [], automations: [{ id: "a1", name: "Morning triage" }] };
    await answer({ ok: true, value: { ...page(), row: posted, items: [reply] } });
    expect(q("[data-phone-bot-automation-post]")!.textContent).toBe("Morning triageAutomation");
    expect(q("[data-phone-bot-thread]")!.textContent).not.toContain("@automation(");
    await click("[data-phone-bot-automation=a1]");
    expect(store.usePhone.getState()).toMatchObject({ tab: "agents", automationOpen: "a1" });
  } finally {
    await unmount();
  }
});

// PRD external-connections B11, B38: an outside connection's post is the connection's on the phone too, by the name the
// Mac sends on the row and on each post, with `외부 연결` and its letter face, never the operator's.
it("names an outside connection's post by the connection in the room and in the thread", async () => {
  const { q, all, serve, click, answer, unmount } = await connect();
  try {
    const posted = row(12, { connection: "Hermes", unread: false, state: "done", mark: "done" });
    await serve({ type: "bots", bots: [bot("hide"), bot("deploy")], rows: [posted, row(13, { unread: false, state: "done", mark: "done" })], asks: [] });
    await click('[data-phone-tab="agents"]');
    await click("[data-phone-bot=deploy] button");
    expect(all('[data-phone-thread-author="connection"]').map((one) => one.textContent)).toEqual([expect.stringContaining("Hermes")]);
    expect(q('[data-phone-thread-row="12"] [data-connection-face]')).not.toBeNull();
    await click('[data-phone-thread-row="12"] [data-slot="row-overlay-button"]');
    const reply = { kind: "user" as const, id: 41, text: "응 보내줘", at_ms: NOW - 10_000, mentions: [], files: [], connection: "Hermes" };
    await answer({ ok: true, value: { ...page(), row: posted, items: [reply] } });
    expect(all("[data-phone-bot-connection-post]").map((one) => one.getAttribute("data-phone-bot-connection-post"))).toEqual(["Hermes", "Hermes"]);
  } finally {
    await unmount();
  }
});
