// @vitest-environment jsdom
// The phone's bot tab (PRD Hide Bot 2 B35-B37, B40, B46; docs/ui-behavior/phone-app.md, The phone app): no tab against a
// Hide that sends no bots, the tiles with their dots and no count or `+`, a thread's question as one line of 내 차례 that
// opens the thread at its card, a card answered by a choice or in the operator's own words, a box that keeps its words when
// the computer is out of reach, and a tapped notice that opens the line it rang for.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { importAppFirst } from "./appImport";
import type { PhoneBot, PhoneBotAsk, PhoneMission, PhoneThreadPage, PhoneThreadRow, ServerFrame } from "./protocol";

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
  return { number, bot: "deploy", at_unix_ms: NOW - 60_000, last_at_unix_ms: NOW - 30_000, agent: "claude", title: "Check the 1.3.1 signing", files: 0, replies: 1, sessions: 0, state: "asking", wait: null, unread: false, mark: "turn", mark_read: false, blocked: null, rev: 3, line: { kind: "text", text: "Make a new signing key?" }, ...over };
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

async function connect() {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  FakeSocket.instances = [];
  vi.resetModules();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  store.patch({ screen: "pair", pair: { v: 1, endpoint: "https://mac.example.ts.net", code: "code" } });
  // The sockets this test's app opened, each read by its own handle.
  const opened: FakeSocket[] = [];
  let socket!: FakeSocket;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  const open = async () => {
    const before = FakeSocket.instances.length;
    await act(async () => connection.pairNow());
    socket = FakeSocket.instances[before]!;
    opened.push(socket);
    await act(async () => socket.onopen?.());
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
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

it("shows no bot tab against a Hide that sends no bots, and once it does the tiles with their dots and no count or +", async () => {
  const { q, all, serve, click, unmount } = await connect();
  try {
    expect(q('[data-phone-tab="bots"]')).toBeNull();
    await serve(BOTS);
    expect(all("[data-phone-tab]").map((tab) => tab.getAttribute("data-phone-tab"))).toEqual(["agents", "missions", "bots", "prs"]);
    // The question is counted in 내 차례 alone (B40).
    expect(q('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBe("1");
    expect(q('[data-phone-tab="bots"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    await click('[data-phone-tab="bots"]');
    expect(all("[data-phone-bot]").map((tile) => [tile.getAttribute("data-phone-bot"), tile.getAttribute("data-phone-bot-dot")])).toEqual([["hide", null], ["deploy", "turn"], ["notes", "unread"]]);
    expect(q("[data-phone-bot=hide] [data-phone-bot-face]")!.getAttribute("data-phone-bot-face")).toBe("hide");
    expect(q("[data-phone-bot=deploy] [data-phone-bot-face]")!.getAttribute("data-phone-bot-face")).toBe("fox:teal");
    expect(q("[data-phone-start]")).toBeNull();
    expect(q("[data-phone-settings-open]")).not.toBeNull();
    // Hide Bot turned off: the tab goes, and the phone is back on its agents.
    await serve({ type: "bots", bots: [], rows: [] });
    expect(q('[data-phone-tab="bots"]')).toBeNull();
    expect(q("[data-phone-bots]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("draws a thread's question as one line of 내 차례 that opens the thread at its card, and answers it by a choice", async () => {
  const { q, serve, click, calls, answer, unmount } = await connect();
  try {
    await serve(BOTS);
    expect(q("[data-phone-bot-ask]")!.textContent).toContain("Make a new signing key?");
    // 내 차례 has a line, so the list is not empty though no agent runs.
    expect(q("[data-phone-empty]")).toBeNull();
    await click("[data-phone-bot-ask] button");
    expect(q("[data-phone-bot-thread]")!.getAttribute("data-phone-bot-thread")).toBe("12");
    expect(calls().at(-1)!.call).toEqual({ read: { thread: 12 } });
    await answer({ ok: true, value: page() });
    expect(q("[data-phone-bot-card=waiting]")!.getAttribute("data-phone-bot-card-id")).toBe("40");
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

it("answers a card in the operator's own words, and says why the core refused a card no longer waiting", async () => {
  const { q, serve, click, calls, answer, type, submit, unmount } = await connect();
  try {
    await serve(BOTS);
    await click("[data-phone-bot-ask] button");
    await answer({ ok: true, value: page() });
    await click("[data-phone-bot-own-open]");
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
    await click('[data-phone-tab="bots"]');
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
    expect(store.usePhone.getState()).toMatchObject({ tab: "bots", botNoticed: "desk:12:40" });
    await serve(BOTS);
    expect(store.usePhone.getState()).toMatchObject({ tab: "bots", botOpen: "deploy", threadOpen: 12, botNoticed: null });
    expect(q("[data-phone-bot-thread]")!.getAttribute("data-phone-bot-thread")).toBe("12");
    // A question answered since still opens its thread, by the number in its id.
    await serve({ ...BOTS, asks: [] } as ServerFrame);
    await act(async () => connection.openNoticed({ device_id: "hide:bot", pane_id: "desk:12:40" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "bots", botOpen: "deploy", threadOpen: 12 });
    await act(async () => connection.openNoticed({ device_id: "hide:mission", pane_id: "m1" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m1" });
    await act(async () => connection.openNoticed({ device_id: "hide:automation", pane_id: "nightly" }));
    expect(store.usePhone.getState()).toMatchObject({ tab: "automations", automationOpen: "nightly" });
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
    expect(q("[data-phone-bot-mission=m7]")!.textContent).toBe("Ship 1.3.1");
    await click("[data-phone-bot-mission=m7]");
    expect(store.usePhone.getState()).toMatchObject({ tab: "missions", missionOpen: "m7" });
  } finally {
    await unmount();
  }
});
