import { describe, expect, it } from "vitest";
import { ASK_CONTEXT_BYTES, type AskBundle, type AskPicked } from "../hostAsk";
import { safeName } from "../attachments";
import { askCall, askKey, bundleFiles, hotkeyActivity, talkFrom, targetWords } from "./ask";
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
const update = (over: Partial<AskPicked>): AskPicked => ({ session: "s1", pick: 1, icon: null, preview: null, maxHeight: 640, picking: true, folded: false, state: "ready", target: { kind: "region", app: "Slack", title: "#general" }, bundle, failure: null, ...over });
const t = ((words: string, values?: Record<string, unknown>) => (values ? `${words}:${JSON.stringify(values)}` : words)) as never;

describe("askKey", () => {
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
    // The element pointed at left the window's list before it was picked: the chip asks to pick again.
    expect(targetWords(update({ state: "failed", bundle: null, failure: "gone" }), t).detail).toBe("ask.target.gone");
    expect(targetWords(update({ state: "failed", bundle: null, failure: "read" }), t)).toMatchObject({ detail: "ask.target.failed", reason: "ask.target.noText", next: "drag" });
    expect(targetWords(update({ bundle: { ...bundle, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.pictureOnly");
    expect(targetWords(update({ bundle: { ...bundle, image: null, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.failed");
  });

  it("names a picked element by its role and short name or role alone, with a quoted text snippet", () => {
    const pickedBundle: AskBundle = {
      ...bundle,
      kind: "element",
      region: undefined,
      picked: {
        ref: "@s1:e4",
        role: "button",
        name: "보내기",
        text: "보내기",
        bounds: { screen: [120, 220, 60, 28], window: [20, 120, 60, 28] },
        fullyVisible: true,
      },
    };
    const named = targetWords(
      update({
        target: { kind: "element", app: "Slack", title: "#general", element: { role: "button", name: "보내기", snippet: "보내기" } },
        bundle: pickedBundle,
      }),
      t,
    );
    expect(named).toEqual({
      name: 'ask.target.element:{"app":"Slack","element":"ask.target.elementNamed:{\\"role\\":\\"ask.role.button\\",\\"name\\":\\"보내기\\"}"}',
      detail: 'ask.target.elementQuote:{"text":"보내기"}',
    });

    const paragraph = targetWords(
      update({
        target: { kind: "element", app: "Aside", title: "Docs", element: { role: "paragraph", name: "", snippet: "다음 주 화요일 7시에 저녁 어때요?" } },
        bundle: { ...pickedBundle, picked: { ...pickedBundle.picked!, role: "paragraph", name: "", text: "다음 주 화요일 7시에 저녁 어때요?" } },
      }),
      t,
    );
    expect(paragraph).toEqual({
      name: 'ask.target.element:{"app":"Aside","element":"ask.role.paragraph"}',
      detail: 'ask.target.elementQuote:{"text":"다음 주 화요일 7시에 저녁 어때요?"}',
    });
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
    const bare = askCall({ bot: "hide", text: "이어서", bundle: null, stages: [], intent: "k2", open: true });
    expect(bare.send).toEqual({ bot: "hide", text: "이어서", mentions: [], source: "hotkey", intent: "k2", open: true });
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
