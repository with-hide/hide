import { describe, expect, it } from "vitest";
import { ASK_CONTEXT_BYTES, type AskBundle, type AskPicked } from "../hostAsk";
import { safeName } from "../attachments";
import { ASK_CONTINUE_MS, askCall, askKey, bundleFiles, hotkeyActivity, lastExchangeStart, pressTalk, talkAbout, talkFrom, targetWords } from "./ask";
import type { DeskItem, DeskThreadAsk, DeskThreadRow } from "../snapshot";

// Mission-156, E1 and E2 (the brief's decisions): ⌘Enter on macOS and Ctrl+Enter elsewhere opens Hide, Esc closes, the
// chip says `<app> · 창` or `<app> · 고른 영역`, and one send carries the words, the picture as its file and the
// bundle's lines as what the agent alone reads.

const key = (over: Partial<{ key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; isComposing: boolean }>) => ({ key: "Enter", metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, isComposing: false, keyCode: 13, ...over });

const bundle: AskBundle = {
  v: 2,
  kind: "region",
  unit: "point",
  capturedAt: 0, readAt: 0,
  app: { name: "Slack", pid: 1 },
  window: { id: "w1", title: "#general", bounds: [0, 0, 800, 600], frame: "visible", url: null },
  focus: null,
  pieces: [
    { role: "text", text: "배포 몇 시?", depth: 0, bounds: null, visible: true },
    { role: "group", text: " ", depth: 0, bounds: null, visible: true },
  ],
  elements: [],
  region: { screen: [0, 0, 10, 10], window: [0, 0, 10, 10] },
  image: { mime: "image/jpeg", data: btoa("jpeg"), width: 10, height: 10, area: [0, 0, 10, 10], scale: 1, source: "window", takenAt: 0, complete: true },
  completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "captured" },
};
const update = (over: Partial<AskPicked>): AskPicked => ({ session: "s1", pick: 1, icon: null, preview: null, maxHeight: 640, tail: null, height: null, picking: true, folded: false, state: "ready", target: { kind: "region", app: "Slack", title: "#general" }, bundle, failure: null, ...over });
const t = ((words: string, values?: Record<string, unknown>) => (values ? `${words}:${JSON.stringify(values)}` : words)) as never;

describe("askKey", () => {
  it("starts a new conversation with ⌘N on macOS and Ctrl+N on Windows and Linux", () => {
    expect(askKey(key({ key: "n", metaKey: true }), "darwin")).toBe("new");
    expect(askKey(key({ key: "n", ctrlKey: true }), "darwin")).toBeNull();
    expect(askKey(key({ key: "n", ctrlKey: true }), "win32")).toBe("new");
    expect(askKey(key({ key: "n", metaKey: true, shiftKey: true }), "darwin")).toBeNull();
  });

  it("opens Hide with ⌘Enter on macOS and Ctrl+Enter on Windows and Linux, never the other modifier", () => {
    expect(askKey(key({ metaKey: true }), "darwin")).toBe("open");
    expect(askKey(key({ ctrlKey: true }), "darwin")).toBeNull();
    for (const platform of ["win32", "linux"]) {
      expect(askKey(key({ ctrlKey: true }), platform)).toBe("open");
      expect(askKey(key({ metaKey: true }), platform)).toBeNull();
    }
  });

  it("leaves plain Enter and Shift+Enter to the box, hides on Esc, and keeps an input method's keys", () => {
    expect(askKey(key({}), "darwin")).toBeNull();
    expect(askKey(key({ shiftKey: true, metaKey: true }), "darwin")).toBeNull();
    expect(askKey(key({ key: "Escape" }), "linux")).toBe("close");
    expect(askKey(key({ key: "Escape", isComposing: true }), "darwin")).toBeNull();
    expect(askKey(key({ metaKey: true, isComposing: true }), "darwin")).toBeNull();
  });
});

describe("targetWords", () => {
  it("names a window or a picked area by its app, then what was read or why nothing was", () => {
    expect(targetWords(update({ state: "reading", bundle: null, target: { kind: "window", app: "Slack", title: "" } }), t)).toEqual({ name: 'ask.target.window:{"app":"Slack"}', detail: "ask.target.reading" });
    expect(targetWords(update({}), t)).toEqual({ name: 'ask.target.region:{"app":"Slack"}', detail: 'ask.target.read:{"count":1}' });
    // Windows names a process with its `.exe`, which the chip leaves out.
    expect(targetWords(update({ state: "reading", bundle: null, target: { kind: "window", app: "Aside.exe", title: "" } }), t).name).toBe('ask.target.window:{"app":"Aside"}');
    expect(targetWords(update({ state: "failed", bundle: null, failure: "permission" }), t)).toMatchObject({ detail: "ask.target.failed", reason: "ask.target.permission", next: "settings" });
    expect(targetWords(update({ state: "failed", bundle: null, failure: "read" }), t)).toMatchObject({ detail: "ask.target.failed", reason: "ask.target.noText", next: "drag" });
    expect(targetWords(update({ bundle: { ...bundle, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.pictureOnly");
    expect(targetWords(update({ bundle: { ...bundle, image: null, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.failed");
  });

});

describe("one send", () => {
  it("keeps the picture as the message's file, under a name no path or prompt misreads", () => {
    const [file] = bundleFiles(bundle, 'Slack · "a/b"');
    expect(file!.name).toBe("Slack · a b.jpg");
    expect(new TextDecoder().decode(file!.bytes)).toBe("jpeg");
    expect(bundleFiles({ ...bundle, image: null }, "x")).toEqual([]);
  });

  // Review S2: an element's chip name (app, role, a 30-character Korean name) made a 113-byte file name, and the daemon
  // refuses past 96 bytes, so the question was not sent.
  it("cuts a long chip name whole characters at a time to the daemon's 96 bytes, extension included", () => {
    const [file] = bundleFiles(bundle, `Slack · 버튼 · ${"가".repeat(30)}`);
    const bytes = new TextEncoder().encode(file!.name).length;
    expect(bytes).toBeLessThanOrEqual(96);
    expect(bytes).toBeGreaterThan(90);
    expect(file!.name).toMatch(/^Slack · 버튼 · 가+\.jpg$/);
    expect(safeName(file!.name)).toBe(file!.name);
  });

  it("goes to the bot's hotkey conversation with the bundle's lines for its agent, and opens Hide only when asked", () => {
    const call = askCall({ bot: "hide", text: "이거 뭐야?", bundle, stages: ["r-0"], intent: "k", open: false });
    expect(call.send).toMatchObject({ bot: "hide", text: "이거 뭐야?", source: "hotkey", stages: ["r-0"], intent: "k" });
    // A typed message carries no talk mark; talk mode's turn does (docs/ui-behavior/voice-input.md, Talk mode).
    expect(call.send.spoken).toBeUndefined();
    expect(askCall({ bot: "hide", text: "말로", bundle, stages: [], intent: "k2", open: false, spoken: true }).send.spoken).toBe(true);
    expect(call.send.context).toContain('"배포 몇 시?"');
    // What earlier tries in that app taught goes last, after what was on the screen; with none nothing is said.
    const known = ["What is known about this app:", '- an earlier agent noted: "the + button opens a box"'];
    const taught = askCall({ bot: "hide", text: "", bundle: { ...bundle, known }, stages: [], intent: "k", open: false }).send.context!;
    expect(taught).toBe(`${call.send.context}\n\n${known.join("\n")}`);
    // It goes whole where the window's own text leaves it room, and not at all where the core would refuse the question for it.
    const context = (text: string, notes?: string[]) => askCall({ bot: "hide", text: "", bundle: { ...bundle, pieces: [{ ...bundle.pieces[0]!, text }], ...(notes ? { known: notes } : {}) }, stages: [], intent: "k", open: false }).send.context!;
    const size = (text: string) => new TextEncoder().encode(text).length;
    const filled = (room: number) => "x".repeat(ASK_CONTEXT_BYTES - size(context("a")) + 1 - room);
    const notes = ["첫 줄", "둘째 줄"];
    const needs = size(`\n\n${notes.join("\n")}`);
    expect(size(context(filled(needs), notes))).toBe(ASK_CONTEXT_BYTES);
    expect(context(filled(needs - 1), notes)).toBe(context(filled(needs - 1)));
    // The window it was asked over goes with it, the default for `hide app` in that conversation.
    expect(call.send.picked).toEqual({ app: bundle.app.name, pid: bundle.app.pid, window_id: bundle.window.id, title: bundle.window.title });
    expect(call.send).not.toHaveProperty("open");
    const bare = askCall({ bot: "hide", thread: 4, text: "이어서", bundle: null, stages: [], intent: "k2", open: true });
    expect(bare.send).toEqual({ bot: "hide", thread: 4, text: "이어서", mentions: [], source: "hotkey", intent: "k2", open: true });
    // With no conversation it asks for a new one, which its message makes.
    expect(call.send).toMatchObject({ new_conversation: true });
    expect(call.send).not.toHaveProperty("thread");
  });
});

describe("the conversation a press opens", () => {
  const now = 10 * ASK_CONTINUE_MS;
  it("continues the conversation that moved last within 30 minutes, else starts a new one with that one to go back to", () => {
    expect(pressTalk([], now)).toEqual({ thread: null, previous: null });
    const rows = [{ number: 3, last_at_unix_ms: now - ASK_CONTINUE_MS - 1 }, { number: 5, last_at_unix_ms: now - ASK_CONTINUE_MS + 1 }];
    expect(pressTalk(rows, now)).toEqual({ thread: 5, previous: null });
    expect(pressTalk([rows[0]!], now)).toEqual({ thread: null, previous: { thread: 3, just: false } });
  });

  it("names what a conversation was about by its first picture", () => {
    expect(talkAbout({ attachments: [{ name: "Mail · 고른 영역.jpg", bytes: 1, path: "p" }] })).toBe("Mail · 고른 영역");
    expect(talkAbout({ attachments: [] })).toBeNull();
    // Only the picture's own extension goes: a name with a dot of its own keeps it (review m2).
    expect(talkAbout({ attachments: [{ name: "Safari · v1.2.jpg", bytes: 1, path: "p" }] })).toBe("Safari · v1.2");
  });
});

it("tells the host the hotkey conversation works while a turn runs or waits for a seat, asks with its own card alone, and holds an unread answer", () => {
  const row = (state: DeskThreadRow["state"], blocked: DeskThreadRow["blocked"] = null, unread = false) => ({ number: 4, state, blocked, unread });
  const ask = (id: string, thread: number, kind: "approval" | "bot" | "question" | "session", since: number) =>
    ({ id, thread, since_unix_ms: since, ask: kind === "approval" ? { kind, card: "command" } : kind === "session" ? { kind, name: "s", pane_id: "p", line: "" } : { kind, line: "" } }) as DeskThreadAsk;
  expect(hotkeyActivity(null, true, [])).toEqual({ working: false, asking: null, unread: false });
  expect(hotkeyActivity(row("done"), true, [])).toEqual({ working: true, asking: null, unread: false });
  // A finished answer the operator has not read yet is the core's read axis, as the room's rows say it.
  expect(hotkeyActivity(row("done", null, true), false, [])).toEqual({ working: false, asking: null, unread: true });
  expect(["thinking", "working", "waiting"].map((state) => hotkeyActivity(row(state as DeskThreadRow["state"]), false, []).working)).toEqual([true, true, true]);
  // A seat line no agent can take now is no work going on, nor a finished or stopped turn.
  expect([hotkeyActivity(row("waiting", "signed_out"), false, []), hotkeyActivity(row("done"), false, []), hotkeyActivity(row("stopped"), false, [])].map((one) => one.working)).toEqual([false, false, false]);
  const asks = [ask("desk:4:7", 4, "approval", 1), ask("desk:4:9", 4, "bot", 2), ask("desk:4:11", 4, "question", 3), ask("desk:4:12", 4, "session", 4), ask("desk:5:1", 5, "bot", 5)];
  expect(hotkeyActivity(row("asking"), false, asks).asking).toBe("desk:4:9");
  expect(hotkeyActivity(row("asking"), false, asks.slice(2)).asking).toBeNull();
});

it("starts the talk drawn in the window at the line saying the conversation moved to another agent from that message", () => {
  const user = (id: number) => ({ kind: "user", id, text: "q", at_ms: id, mentions: [] }) as DeskItem;
  const moved = { kind: "profile", id: 9, name: null, agent: "codex" } as DeskItem;
  const profileOnly = { kind: "profile", id: 3, name: "work" } as DeskItem;
  expect(talkFrom([user(1), moved, user(5)], null, 5)!.items.map((item) => item.id)).toEqual([9, 5]);
  expect(talkFrom([user(1), profileOnly, user(5)], null, 5)!.items.map((item) => item.id)).toEqual([5]);
});

it("starts the small window's talk at the question the last answer came to", () => {
  const said = (kind: "user" | "reply", id: number) => ({ kind, id }) as DeskItem;
  // The question before the last answer, past a card the answer asked with.
  expect(lastExchangeStart([said("user", 2), said("reply", 3), said("user", 4), { kind: "ask", id: 6 } as DeskItem, said("reply", 5)], 1)).toBe(4);
  // The thread's first message, which the page holds as its head.
  expect(lastExchangeStart([said("reply", 3)], 1)).toBe(1);
  // No answer yet: the newest question, else the head.
  expect(lastExchangeStart([said("user", 7)], 1)).toBe(7);
  expect(lastExchangeStart([], 1)).toBe(1);
  // A called bot's answer, a copy of its thread's, is no answer to the newest question.
  const called = { kind: "reply", id: 8, bot: "mk", automation_threads: [3] } as unknown as DeskItem;
  expect(lastExchangeStart([said("user", 2), said("reply", 3), said("user", 4), called], 1)).toBe(2);
});
