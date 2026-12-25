// @vitest-environment jsdom
// The phone's 볼 것 (docs/UI_BEHAVIOR.md, The phone app): the tab and its count, the list, a View opened by its id alone, its
// content put back from chunks, the states that are not content, and the reply that names what is on screen.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "fake-indexeddb/auto";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { LookRow, PhoneAgent, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, openHead, openOverBox, pageRoot, pairOn } from "./testPage";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

importPhoneApp();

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

const AGENT: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "needs_you", mark: "look", wait: null, descendants_working: 0, agent_kind: "claude", title: "리뷰 반영", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: true, holds_notification: false };

const ROWS: LookRow[] = [
  { id: "v1", kind: "doc", name: "NOTES.md", unseen: true, at: Date.now() - 60_000 },
  { id: "v2", kind: "changes", name: "경로 구분자 수정", unseen: true, at: Date.now() - 120_000 },
  { id: "v3", kind: "image", name: "chart.png", unseen: false, at: Date.now() - 3_600_000 },
  { id: "v4", kind: "page", name: "랜딩 미리보기", unseen: false, at: Date.now() - 30_000, url: "http://localhost:5173/" },
];

/** A phone connected to a fake hided, with one agent whose row shows the 볼 것 mark, its detail opened from that row, and its Views listed. */
async function openLooks(rows: LookRow[] = ROWS) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  const root = pageRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
  await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...AGENT }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: rows, omitted: 0 });
  const last = (type: string) => socket.sent.filter((message) => message.type === type).at(-1)!;
  const press = (selector: string) => act(async () => container.querySelector<HTMLElement>(selector)!.click());
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    });
  return { container, socket, serve, last, press, unmount };
}

const base64 = (text: string) => Buffer.from(text).toString("base64");

afterEach(() => {
  vi.unstubAllGlobals();
});

it("opens on 볼 것 from the `look` row, counts what is not seen, and splits the list into not seen and seen", async () => {
  const { container, serve, socket, unmount } = await openLooks();
  try {
    expect(socket.sent.find((message) => message.type === "open")).toMatchObject({ type: "open", device_id: "local", pane_id: "w1:p1" });
    expect(container.querySelector("[data-phone-looks]")).not.toBeNull();
    // The head says how many are not looked at yet, with the mark, and its title opens how many there are.
    const unseen = ROWS.filter((row) => row.unseen).length;
    expect(unseen).toBeLessThan(ROWS.length);
    const says = () => container.querySelector("[data-phone-head-unseen]")?.textContent ?? null;
    expect([says(), container.querySelector("[data-phone-head-press]")!.getAttribute("aria-label")]).toEqual([String(unseen), expect.stringContaining(`${unseen} not looked at yet`)]);
    const row = (await openHead(container)).querySelector('[data-phone-view="looks"]')!;
    expect(row.getAttribute("aria-label")).toBe(`To look at, ${ROWS.length}, ${unseen} not looked at yet`);
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: ROWS.map((row) => ({ ...row, unseen: false })), omitted: 0 });
    expect([says(), row.getAttribute("aria-label")]).toEqual([null, `To look at, ${ROWS.length}`]);
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: ROWS, omitted: 0 });
    expect([...container.querySelectorAll("[data-phone-look-group]")].map((group) => group.getAttribute("data-phone-look-group"))).toEqual(["unseen", "seen"]);
    expect(container.querySelector('[data-phone-look="v1"]')!.getAttribute("data-phone-look-unseen")).toBe("true");
    expect(container.querySelector('[data-phone-look="v3"]')!.getAttribute("data-phone-look-unseen")).toBe("false");
    // The tab that hided reads is not asked for: 볼 것 is the phone's own choice.
    expect(socket.sent.some((message) => message.type === "view")).toBe(false);
  } finally {
    await unmount();
  }
});

it("has no 볼 것 tab for an agent with no open Views, and shows the conversation instead", async () => {
  const { container, serve, unmount } = await openLooks([]);
  try {
    const row = (await openHead(container)).querySelector('[data-phone-view="looks"]');
    expect(row).toBeNull();
    expect(container.querySelector("[data-phone-looks]")).toBeNull();
    // A View opened later brings its row, and the list it is on does not move.
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: ROWS, omitted: 0 });
    expect(document.querySelector('[data-phone-head-sheet] [data-phone-view="looks"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("asks for a View by its id alone, draws a Markdown document from its chunks, confirms each, and says it was seen once", async () => {
  const { container, serve, last, socket, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    const open = last("look_open");
    // D-16: the request names the agent and the View's id, never a path.
    expect(Object.keys(open).sort()).toEqual(["device_id", "pane_id", "request_id", "type", "view_id"]);
    expect(open.view_id).toBe("v1");
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();

    const text = "# 설치하기\n\n본문이에요.";
    const request_id = open.request_id as string;
    await serve({ type: "look_head", request_id, view_id: "v1", mode: "markdown", size: Buffer.byteLength(text), total: Buffer.byteLength(text), truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: base64(text) });
    expect(last("look_ack")).toEqual({ type: "look_ack", request_id, seq: 0 });
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);
    await serve({ type: "look_end", request_id, view_id: "v1" });

    const body = container.querySelector('[data-phone-look-state="markdown"]')!;
    expect(body.textContent).toContain("설치하기");
    expect(body.textContent).toContain("본문이에요.");
    expect(socket.sent.filter((message) => message.type === "look_seen")).toEqual([{ type: "look_seen", device_id: "local", pane_id: "w1:p1", view_id: "v1" }]);
    // The View's name, then what it is, and where it stands among the agent's Views (mission-177).
    const head = container.querySelector("[data-phone-viewing]")!;
    expect(head.querySelector("h1")!.textContent).toBe("NOTES.md");
    expect(head.querySelector("[data-phone-head-line]")!.textContent).toBe("Document");
    expect(head.querySelector("[data-phone-look-pager]")!.getAttribute("data-phone-look-pager")).toBe("1/4");

    // A reply sent while looking carries the name of what is on screen in front (B30), and the quick keys are not offered. The
    // field says only what it is about, which no long name cuts (Doop 12), and a computer whose hello has no attachments offers no +.
    expect(container.querySelector("[data-phone-key]")).toBeNull();
    const field = container.querySelector<HTMLInputElement>("[data-phone-reply]")!;
    expect(field.placeholder).toBe("Reply about this file");
    expect(container.querySelector("[data-phone-attach]")).toBeNull();
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "표를 고쳐 줘");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    // The page is not attached to a document here, so a click on Send does not submit its form by itself.
    await act(async () => field.form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    expect(last("input")).toMatchObject({ type: "input", text: "[NOTES.md] 표를 고쳐 줘" });
  } finally {
    await unmount();
  }
});

it("drops the frames of a read the phone gave up, and a chunk out of order fails the read", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    const stale = last("look_open").request_id as string;
    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v3"]');
    const current = last("look_open").request_id as string;
    expect(current).not.toBe(stale);

    // A head of the abandoned read does not start an assembly for the new one.
    await serve({ type: "look_head", request_id: stale, view_id: "v1", mode: "text", size: 3, total: 3, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: stale, seq: 0, data: base64("abc") });
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();

    await serve({ type: "look_head", request_id: current, view_id: "v3", mode: "image", size: 400000, total: 400000, truncated: false, chunks: 5 });
    await serve({ type: "look_chunk", request_id: current, seq: 1, data: base64("x") });
    expect(container.querySelector('[data-phone-look-state="failed"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("lists the changed files of a computer that sends no lines with their counts alone, and says when nothing changed", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v2"]');
    const request_id = last("look_open").request_id as string;
    await serve({
      type: "look_changes",
      request_id,
      view_id: "v2",
      files: [
        { path: "hide-platform/src/path.rs", status: "modified", added: 6, removed: 2, binary: false },
        { path: "docs/new.md", status: "added", added: 7, removed: 0, binary: false },
        { path: "src/fresh.ts", status: "untracked", added: null, removed: null, binary: false },
        { path: "assets/logo.png", status: "modified", added: null, removed: null, binary: true },
      ],
      count: 4,
      added: 13,
      removed: 2,
    });
    const body = container.querySelector('[data-phone-look-state="changes"]')!;
    expect(container.querySelector("[data-phone-look-files]")!.getAttribute("data-phone-look-files")).toBe("4");
    const row = (path: string) => body.querySelector(`[data-phone-look-file="${path}"]`)!.textContent ?? "";
    expect(row("hide-platform/src/path.rs")).toContain("hide-platform/src");
    expect(row("docs/new.md")).toContain("New file");
    // A file Git does not track yet shows no number, as on the desktop, and is no binary (B14).
    expect(row("src/fresh.ts")).toContain("New file");
    expect(row("src/fresh.ts")).not.toMatch(/Binary|\+0/);
    expect(row("assets/logo.png")).toContain("Binary");
    // A computer from before the lines: no file folds, and one line says what would bring them.
    expect(body.querySelector("[data-phone-look-fold]")).toBeNull();
    expect(body.querySelector("[data-phone-look-code-on-mac]")!.textContent).toContain("Update Hide on the computer");
    expect(last("look_seen")).toMatchObject({ view_id: "v2" });

    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v2"]');
    await serve({ type: "look_changes", request_id: last("look_open").request_id as string, view_id: "v2", files: [], count: 0, added: 0, removed: 0 });
    expect(container.querySelector("[data-phone-look-empty]")!.textContent).toContain("Nothing has changed");
  } finally {
    await unmount();
  }
});

/** The change list on screen as the store holds it, with the lines asked of its files. */
async function changesOnScreen() {
  const { lookOn } = await import("./store");
  const content = lookOn()!.look!.content;
  if (content.state !== "changes") throw new Error(`the View is ${content.state}`);
  return content;
}

const LIST = (request_id: string): ServerFrame => ({
  type: "look_changes", request_id, view_id: "v2", count: 3, added: 2, removed: 0,
  files: ["a.ts", "b.ts", "logo.png"].map((path) => ({ path, status: "modified", added: 1, removed: 0, binary: false })),
});
const HUNK = "@@ -1,0 +1,1 @@\n+one\n";

it("asks for changed files' lines one at a time by their place in the list, and keeps each beside the list", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  const asked = () => socket.sent.filter((message) => message.type === "look_code");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    const list = last("look_open").request_id as string;
    await serve(LIST(list));
    // The first file stands open, so its lines are asked for as the list comes (frame ②).
    await act(async () => { openLookFile(1); openLookFile(0); openLookFile(2); openLookFile(7); });
    // The computer sends one read at a time, so the others wait; a place outside the list asks nothing.
    expect(asked()).toHaveLength(1);
    expect(asked()[0]).toEqual({ type: "look_code", request_id: expect.any(String), device_id: "local", pane_id: "w1:p1", view_id: "v2", list, file: 0 });
    const answer = async (hunks: string) => {
      const request_id = last("look_code").request_id as string;
      const size = hunks.length;
      await serve({ type: "look_head", request_id, view_id: "v2", mode: "diff", size, total: size, truncated: false, chunks: 1 });
      await serve({ type: "look_chunk", request_id, seq: 0, data: base64(hunks) });
      await serve({ type: "look_end", request_id, view_id: "v2" });
    };
    await answer(HUNK);
    expect((await changesOnScreen()).code[0]).toMatchObject({ state: "code", lines: [{ kind: "hunk" }, { kind: "added", newLine: 1 }] });
    expect(asked().map((message) => message.file)).toEqual([0, 1]);
    await answer(HUNK);
    await serve({ type: "look_result", request_id: last("look_code").request_id as string, view_id: "v2", state: "binary" });
    expect((await changesOnScreen()).code[2]).toEqual({ state: "binary" });
    // What is held is not asked again.
    await act(async () => { openLookFile(0); openLookFile(2); });
    expect(asked()).toHaveLength(3);
    expect(socket.sent.filter((message) => message.type === "look_open")).toHaveLength(1);
  } finally {
    await unmount();
  }
});

it("goes on to the next file when one's lines arrive broken", async () => {
  const { serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    await serve(LIST(last("look_open").request_id as string));
    await act(async () => { openLookFile(0); openLookFile(1); openLookFile(2); });
    const head = (over: { size: number; chunks: number }): ServerFrame => ({ type: "look_head", request_id: last("look_code").request_id as string, view_id: "v2", mode: "diff", total: over.size, truncated: false, ...over });
    // A head that contradicts itself, then a chunk out of order: no end follows either.
    await serve(head({ size: 5, chunks: 0 }));
    expect(last("look_code")).toMatchObject({ file: 1 });
    await serve(head({ size: 5, chunks: 1 }));
    await serve({ type: "look_chunk", request_id: last("look_code").request_id as string, seq: 3, data: base64("abc") });
    expect(last("look_code")).toMatchObject({ file: 2 });
    expect((await changesOnScreen()).code).toEqual({ 0: { state: "failed" }, 1: { state: "failed" }, 2: { state: "loading" } });
  } finally {
    await unmount();
  }
});

it("reads the list again when the computer no longer holds it, and fails only the lines a lost connection cut off", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    const first = last("look_open").request_id as string;
    await serve(LIST(first));
    await act(async () => openLookFile(0));
    await serve({ type: "look_result", request_id: last("look_code").request_id as string, view_id: "v2", state: "list_changed" });
    const second = last("look_open").request_id as string;
    expect(second).not.toBe(first);
    await serve(LIST(second));
    await act(async () => openLookFile(0));
    expect(last("look_code")).toMatchObject({ list: second, file: 0 });
    socket.readyState = 3;
    await act(async () => socket.onclose?.());
    const held = await changesOnScreen();
    expect(held.files).toHaveLength(3);
    expect(held.code).toEqual({ 0: { state: "failed" } });
  } finally {
    await unmount();
  }
});

it("asks an older computer, whose hello names no lines, for none, and keeps the usage only a newer one sends", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  const { usePhone } = await import("./store");
  try {
    await press('[data-phone-look="v2"]');
    await serve(LIST(last("look_open").request_id as string));
    await act(async () => openLookFile(0));
    expect(socket.sent.some((message) => message.type === "look_code")).toBe(false);
    expect((await changesOnScreen()).code).toEqual({});
    expect(usePhone.getState().usage).toBeNull();
    const usage = { preferences: { pinned: [{ agent: "claude", window: "weekly" as const }], hidden: [] }, agents: [{ agent: "claude", limits: { state: "loading" as const } }] };
    await serve({ type: "usage", ...usage });
    expect(usePhone.getState().usage).toEqual(usage);
  } finally {
    await unmount();
  }
});

it("says a View is not open any more, and a failed read starts over under a new request with 다시", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state: "closed" });
    expect(container.querySelector('[data-phone-look-state="closed"]')!.textContent).toBe("This result was closed on the computer");
    // Closed is closed: reading it again cannot open it.
    expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
    // Nothing was shown, so nothing is seen.
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);

    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v3"]');
    const first = last("look_open").request_id as string;
    await serve({ type: "look_result", request_id: first, view_id: "v3", state: "failed" });
    // Away from the Mac there is nothing to ask again: 다시 waits for the connection.
    const { patch } = await import("./store");
    await act(async () => patch({ connected: false, away: "reconnecting" }));
    expect(container.querySelector<HTMLButtonElement>("[data-phone-look-retry]")!.disabled).toBe(true);
    await act(async () => patch({ connected: true }));
    await press("[data-phone-look-retry]");
    const retried = last("look_open");
    expect(retried.view_id).toBe("v3");
    expect(retried.request_id).not.toBe(first);
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("over 볼 것 and a View, an agent that left the list is said to be no longer listed, quietly, its View still reads, and the terminal keeps its words", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    // The agent ended: the list no longer holds it, while its Views stay open on the computer.
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
    const line = () => container.querySelector<HTMLElement>('[role="status"][data-phone-rows-state]');
    expect(line()!.textContent).toBe("This agent is no longer in the list. Replies can't be sent.");
    expect(line()!.dataset.phoneAgentUnlisted).toBe("true");
    expect(line()!.className).toContain("text-muted-foreground");

    await press('[data-phone-look="v1"]');
    const request_id = last("look_open").request_id as string;
    const text = "본문이에요.";
    await serve({ type: "look_head", request_id, view_id: "v1", mode: "text", size: Buffer.byteLength(text), total: Buffer.byteLength(text), truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: base64(text) });
    await serve({ type: "look_end", request_id, view_id: "v1" });
    expect(container.querySelector('[data-phone-look-state="text"]')!.textContent).toContain(text);
    expect(line()!.textContent).toBe("This agent is no longer in the list. Replies can't be sent.");
    expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.disabled).toBe(true);

    // The terminal says what became of the terminal.
    await press('[data-phone-back="looks"]');
    await act(async () => container.querySelector<HTMLElement>('[data-phone-view="terminal"]')!.click());
    expect(container.querySelector("[data-phone-scrollback]")).not.toBeNull();
    expect(line()!.textContent).toBe("This pane is no longer open.");
    expect(line()!.dataset.phoneAgentUnlisted).toBeUndefined();
  } finally {
    await unmount();
  }
});

it("says a computer turned a read away with nothing to retry, and that updating it helps only an older one's gone agent", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    for (const [state, update] of [["gone", true], ["refused", false]] as const) {
      await press('[data-phone-look="v1"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state });
      const body = container.querySelector('[data-phone-look-state="refused"]')!;
      expect(body.querySelector('[role="status"]')!.textContent).toBe("This computer won't open it on the phone");
      expect(body.textContent!.includes("Update Hide on the computer to open it on the phone")).toBe(update);
      expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
      await press('[data-phone-back="looks"]');
    }
    // Nothing of it was drawn, so it stays unseen.
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);
  } finally {
    await unmount();
  }
});

it("names what the phone cannot show: a page's address, a binary, an image past its cap, an unreachable device", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const answer = async (id: string, state: ServerFrame & { type: "look_result" }) => {
      await press(`[data-phone-look="${id}"]`);
      await serve({ ...state, request_id: last("look_open").request_id as string });
    };
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    await answer("v1", { type: "look_result", request_id: "", view_id: "v1", state: "other" });
    expect(container.querySelector('[data-phone-look-state="other"]')!.textContent).toContain("Open it on your Mac");
    // A PDF or an image past its cap was opened and its name drawn: it is seen too (B24, D-15).
    expect(seen()).toEqual(["v1"]);
    await press('[data-phone-back="looks"]');
    await answer("v3", { type: "look_result", request_id: "", view_id: "v3", state: "too_large" });
    expect(container.querySelector('[data-phone-look-state="too_large"]')!.textContent).toContain("See it on your Mac");
    expect(seen()).toEqual(["v1", "v3"]);
    await press('[data-phone-back="looks"]');
    await answer("v2", { type: "look_result", request_id: "", view_id: "v2", state: "device_unreachable" });
    expect(container.querySelector('[data-phone-look-state="device_unreachable"]')!.textContent).toContain("isn't connected");
    // Nothing of it was drawn, so it stays unseen.
    expect(seen()).toEqual(["v1", "v3"]);
  } finally {
    await unmount();
  }
});

it("says why a file outside the project cannot be read, with nothing to retry, and seen only once its reason is all there is (Doop 10, 12)", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    const reasons = [
      ["grant_expired", "Hide can't open this file anymore", "Open it again on the Mac to see it here"],
      ["file_replaced", "This file was replaced", "It became a link or a folder after the agent opened it"],
      ["no_window", "Open Hide on the computer to see it", "The Hide app there has to read this file for the phone"],
    ] as const;
    for (const [state, title, reason] of reasons) {
      await press('[data-phone-look="v1"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state });
      const body = container.querySelector(`[data-phone-look-state="${state}"]`)!;
      expect(body.querySelector('[role="status"]')!.textContent).toBe(title);
      expect(body.textContent).toContain(reason);
      expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
      await press('[data-phone-back="looks"]');
    }
    // With no desktop app the file may be read later, so it is not seen yet; the other two are.
    expect(seen()).toEqual(["v1", "v1"]);
  } finally {
    await unmount();
  }
});

it("says why a page's screen cannot be taken when the operator can act on it: no desktop app, another computer, a page the app has not drawn", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    for (const [reason, words] of [
      ["no_window", "The Hide app isn't open on the Mac"],
      ["window_elsewhere", "It's on another computer's screen"],
      ["not_drawn", "Show this page on the Mac once to see it here"],
      // A reason a later computer sends that this bundle does not know is the plain sentence.
      ["a_later_reason", "The screen can't be fetched right now"],
    ] as const) {
      // The first answer is to opening the page, each later one to a refresh.
      await press(container.querySelector("[data-phone-look-refresh]") ? "[data-phone-look-refresh]" : '[data-phone-look="v4"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/", reason: reason as "no_window" });
      const body = container.querySelector('[data-phone-look-state="page"]')!;
      expect(body.querySelector("[data-phone-look-address]")!.textContent).toBe("http://localhost:5173/");
      expect(body.querySelector('[role="status"]')!.textContent).toBe(words);
      // A page with a reason has nothing drawn yet that the Mac could not give later, so it stays unseen; the plain sentence is seen, as before.
      expect(seen()).toEqual(reason === "a_later_reason" ? ["v4"] : []);
    }
  } finally {
    await unmount();
  }
});

// A JPEG's first bytes, which is all the phone reads to know what an image is.
const JPEG = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4]).toString("base64");

it("draws a page's screenshot with its address, the device and its age, and a refresh takes it again while the old one stays (B20)", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v4"]');
    const first = last("look_open");
    // The page is asked for by its View id alone (D-16), like any other View.
    expect(Object.keys(first).sort()).toEqual(["device_id", "pane_id", "request_id", "type", "view_id"]);
    const taken = Date.now() - 20_000;
    await serve({ type: "look_head", request_id: first.request_id as string, view_id: "v4", mode: "page", size: 8, total: 8, truncated: false, chunks: 1, url: "http://localhost:5173/", taken_at: taken, taken_by: "local" });
    await serve({ type: "look_chunk", request_id: first.request_id as string, seq: 0, data: JPEG });
    await serve({ type: "look_end", request_id: first.request_id as string, view_id: "v4" });

    const body = container.querySelector('[data-phone-look-state="shot"]')!;
    expect(body.querySelector('[data-phone-look-address]')!.textContent).toBe("http://localhost:5173/");
    expect(body.querySelector<HTMLImageElement>("[data-phone-look-shot]")!.src).toMatch(/^data:image\/jpeg;base64,/);
    // `local` is the paired Mac, called by the name it announced.
    expect(body.querySelector("[data-phone-look-taken]")!.textContent).toMatch(/^Taken on Mac · \d+s ago$/);
    expect(last("look_seen")).toMatchObject({ view_id: "v4" });

    // Refresh asks again under a new request; the screen on view stays until the answer comes.
    await press("[data-phone-look-refresh]");
    const again = last("look_open");
    expect(again.view_id).toBe("v4");
    expect(again.request_id).not.toBe(first.request_id);
    expect(container.querySelector("[data-phone-look-shot]")).not.toBeNull();
    expect(container.querySelector<HTMLButtonElement>("[data-phone-look-refresh]")!.disabled).toBe(true);
    // A late frame of the first request changes nothing.
    await serve({ type: "look_result", request_id: first.request_id as string, view_id: "v4", state: "failed" });
    expect(container.querySelector("[data-phone-look-shot]")).not.toBeNull();

    await serve({ type: "look_result", request_id: again.request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/" });
    expect(container.querySelector("[data-phone-look-shot]")).toBeNull();
    expect(socket.sent.filter((message) => message.type === "look_open")).toHaveLength(2);
  } finally {
    await unmount();
  }
});

it("says a page's screen cannot be taken with its address alone, keeps refresh pressable, and holds it back without a connection (B21, B45)", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v4"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/" });
    const body = container.querySelector('[data-phone-look-state="page"]')!;
    expect(body.querySelector("[data-phone-look-address]")!.textContent).toBe("http://localhost:5173/");
    expect(body.textContent).toContain("The screen can't be fetched right now");
    expect(container.querySelector("[data-phone-look-shot]")).toBeNull();
    const refresh = () => container.querySelector<HTMLButtonElement>("[data-phone-look-refresh]")!;
    expect(refresh().disabled).toBe(false);

    const { patch } = await import("./store");
    await act(async () => patch({ connected: false, away: "reconnecting" }));
    expect(refresh().disabled).toBe(true);
    await act(async () => patch({ connected: true }));

    // It can be taken the next time: the same button asks again.
    await press("[data-phone-look-refresh]");
    expect(last("look_open").view_id).toBe("v4");
  } finally {
    await unmount();
  }
});

it("draws an HTML file in a sandboxed frame of its own, handing it the document only once that frame says it is ready", async () => {
  const html: LookRow = { id: "v5", kind: "html", name: "mockup.html", unseen: true, at: Date.now() - 10_000 };
  const { container, serve, last, press, unmount } = await openLooks([...ROWS, html]);
  try {
    expect(container.querySelector('[data-phone-look="v5"]')!.textContent).toContain("HTML page");
    await press('[data-phone-look="v5"]');
    const request = last("look_open").request_id as string;
    const page = '<!doctype html><h1>안녕</h1><img src="data:image/png;base64,AAAA">';
    const bytes = new TextEncoder().encode(page);
    await serve({ type: "look_head", request_id: request, view_id: "v5", mode: "html", size: bytes.length, total: bytes.length, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: request, seq: 0, data: Buffer.from(bytes).toString("base64") });
    await serve({ type: "look_end", request_id: request, view_id: "v5" });

    // A frame has a window only in a document.
    document.body.append(container);
    const frame = container.querySelector<HTMLIFrameElement>('[data-phone-look-state="html"] iframe[data-phone-look-html]')!;
    // Scripts run, but in an origin of their own: no allow-same-origin, no top navigation, no popups.
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("src")).toBe("look-frame.html");
    expect(frame.title).toBe("mockup.html");
    const handed = vi.spyOn(frame.contentWindow!, "postMessage");
    // Another window saying it is ready gets nothing, and neither does the frame saying anything else.
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hide-look-ready", source: window })));
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hello", source: frame.contentWindow })));
    expect(handed).not.toHaveBeenCalled();
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hide-look-ready", source: frame.contentWindow })));
    expect(handed).toHaveBeenCalledExactlyOnceWith({ type: "hide-look-document", html: page }, "*");
    expect(last("look_seen")).toMatchObject({ view_id: "v5" });
  } finally {
    container.remove();
    await unmount();
  }
});

it("says an HTML file too large to fold in is a page to see on the Mac", async () => {
  const html: LookRow = { id: "v5", kind: "html", name: "mockup.html", unseen: true, at: Date.now() - 10_000 };
  const { container, serve, last, press, unmount } = await openLooks([...ROWS, html]);
  try {
    await press('[data-phone-look="v5"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v5", state: "too_large" });
    expect(container.querySelector('[data-phone-look-state="too_large"]')!.textContent).toContain("The page is large. See it on your Mac.");
  } finally {
    await unmount();
  }
});

// mission-135 tray-phone: the conversation is the desktop's, tray included. Over the reply bar stand the questions its session
// put to the operator (× only on a computer that takes it), the Views not looked at yet, a press opening one full screen on 볼 것,
// and what it still runs, a running child opening that child's detail; a computer that sends none of it draws no tray.
describe("the tray over the conversation's reply bar", () => {
  beforeEach(() => {
    watchResizes();
    layOutConversation();
  });
  afterEach(() => vi.restoreAllMocks());

  const turn = { phase: "working" as const, started_at_unix_ms: Date.now() - 90_000, left: { background: 0, children: 0, subagents: 0 } };
  const child: PhoneAgent = { ...AGENT, pane_id: "w1:p2", root_pane_id: "w1:p1", group: "working", mark: "going", title: "테스트 돌리기", status_code: "working", turn };
  const asking: PhoneAgent = { ...AGENT, open_asks: [{ id: "q1", text: "배포 전에 테스트를 다시 돌릴까요?", at_unix_ms: Date.now() - 30_000 }], children_working: 1, children: [child] };
  const conversation = { type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, messages: [{ id: 1, who: "agent", text: "배포 전에 테스트를 다시 돌릴까요?", truncated: false, at_ms: Date.now() - 30_000 }] } satisfies ServerFrame;

  it("lists the questions, the Views to look at and what still runs, and opens each where the desktop's row goes", async () => {
    const { container, serve, last, press, unmount } = await openLooks();
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      await act(async () => container.querySelector<HTMLElement>('[data-phone-view="conversation"]')!.click());
      const tray = () => container.querySelector<HTMLElement>("[data-phone-over-box] [data-desk-thread-asks]")!;
      expect(tray().querySelector("[data-desk-thread-ask-words]")!.textContent).toBe("배포 전에 테스트를 다시 돌릴까요?");
      expect(tray().querySelector("[data-desk-thread-ask-dismiss]")).toBeNull();
      expect(tray().querySelector("[data-tray-views]")!.getAttribute("data-tray-views")).toBe("2");
      expect(tray().querySelector('[data-running-kind="session"]')!.textContent).toContain("테스트 돌리기");
      // A View pressed in the tray opens full screen on 볼 것, asked by its id alone.
      await press("[data-phone-over-box] [data-tray-views-head]");
      await press('[data-phone-over-box] [data-desk-view-row="v1"]');
      expect(last("look_open")).toMatchObject({ pane_id: "w1:p1", view_id: "v1" });
      expect(container.querySelector("[data-phone-viewing]")!.getAttribute("data-phone-viewing")).toBe("NOTES.md");
    } finally {
      await unmount();
    }
  });

  it("answers a question from the reply bar and puts one away, on a computer that takes it", async () => {
    const { container, serve, last, press, unmount } = await openLooks([]);
    try {
      // A form sends only in the document.
      document.body.append(container);
      await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", answer: true, session_ask_fold: true });
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      await press("[data-phone-over-box] [data-desk-thread-ask-answer]");
      expect(container.querySelector("footer [data-answer-band]")!.textContent).toContain("배포 전에 테스트를 다시 돌릴까요?");
      const field = container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
      // The press gives the field the keyboard in the page's next frame.
      await act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
      expect(document.activeElement).toBe(field);
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "Yes");
        field.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await press("[data-phone-send]");
      expect(last("input")).toMatchObject({ pane_id: "w1:p1", text: "> [Replied to a question] 배포 전에 테스트를 다시 돌릴까요?\n\nYes" });
      // The tray stands folded to its line; `×` is in the tray a press opened.
      await act(async () => field.blur());
      await openOverBox(container);
      await press("[data-phone-over-box] [data-desk-thread-ask-dismiss]");
      expect(last("session_ask_fold")).toEqual({ type: "session_ask_fold", device_id: "local", pane_id: "w1:p1", id: "q1", status: "dismissed" });
      expect(container.querySelector("footer [data-answer-band]")).toBeNull();
    } finally {
      container.remove();
      await unmount();
    }
  });

  it("opens a running child's detail from the tray", async () => {
    const { serve, last, press, unmount } = await openLooks([]);
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      await press('[data-phone-over-box] [data-running-kind="session"]');
      expect(last("open")).toMatchObject({ device_id: "local", pane_id: "w1:p2" });
    } finally {
      await unmount();
    }
  });

  // Review round 1, F2: past the phone's 300 messages no page before is read, and the line says the cap.
  it("says the 300-message cap at the conversation's top and reads no page before it", async () => {
    // A phone's screen, which draws the rows it reaches: jsdom takes seconds over all 300.
    layOutConversation({ viewport: 800 });
    const { container, serve, unmount } = await openLooks([]);
    try {
      const messages = Array.from({ length: 300 }, (_, at) => ({ id: at + 10, who: "agent" as const, text: `turn ${at}`, truncated: false, at_ms: Date.now() - (300 - at) * 1_000 }));
      await serve({ ...conversation, messages, before: 9 });
      expect(container.querySelector("[data-phone-message-limit]")?.textContent).toBe("You can view the latest 300 messages");
      expect(container.querySelector("[data-phone-conversation]")!.getAttribute("data-phone-older")).toBe("capped");
    } finally {
      await unmount();
    }
  });

  it("keeps the tray and the reply field where they are while a reply is written", async () => {
    const { container, serve, unmount } = await openLooks([]);
    document.body.appendChild(container);
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      expect(container.querySelector("[data-phone-over-box] [data-desk-thread-asks]")).not.toBeNull();
      const input = container.querySelector<HTMLInputElement>("[data-phone-reply]")!;
      await act(async () => { input.focus(); });
      expect(container.querySelector("[data-phone-over-box] [data-desk-thread-asks]")).not.toBeNull();
      // The bar is never drawn anew: a conversation that turns out to be none, and one that comes again, keep the cursor in it.
      await serve({ type: "conversation", device_id: "local", pane_id: "w1:p1", state: "none" });
      expect([document.activeElement, container.querySelector("[data-phone-over-box] [data-desk-thread-asks]")]).toEqual([input, null]);
      await serve(conversation);
      expect([document.activeElement, container.querySelector("[data-phone-over-box] [data-desk-thread-asks]") !== null]).toEqual([input, true]);
    } finally {
      await unmount();
      container.remove();
    }
  });

  it("draws no tray for a computer that sends no question, no View and nothing running", async () => {
    const { container, serve, unmount } = await openLooks([]);
    try {
      await serve(conversation);
      expect(container.querySelector("[data-phone-conversation]")).not.toBeNull();
      expect(container.querySelector("[data-desk-thread-asks]")).toBeNull();
    } finally {
      await unmount();
    }
  });
});

// mission-177: one viewer wherever a View is pressed, and what the phone keeps of it.
describe("a result pressed in the conversation", () => {
  beforeEach(() => {
    watchResizes();
    layOutConversation();
  });
  afterEach(() => vi.restoreAllMocks());

  const OPENED: LookRow[] = [
    { id: "o1", kind: "changes", name: "cart.ts", unseen: true, at: Date.now() - 1_000 },
    { id: "o2", kind: "doc", name: "quote.md", unseen: true, at: Date.now() - 2_000, outside: true },
    { id: "o3", kind: "page", name: "Payments guide", unseen: true, at: Date.now() - 3_000, url: "https://docs.example.com/start", public: true },
    { id: "o4", kind: "doc", name: "older.md", unseen: false, at: Date.now() - 9_000 },
  ];
  const at = Date.now() - 60_000;
  const words = (id: number, who: "user" | "agent", text: string) => ({ id, update: { sessionUpdate: `${who}_message_chunk` as const, content: { type: "text" as const, text }, messageId: `m${id}`, _meta: { hide: { at_ms: at + id } } } });
  const opens = (id: number, view: string) => ({ id, update: { sessionUpdate: "tool_call" as const, toolCallId: `open-${view}`, title: "", kind: "execute" as const, status: "completed" as const } });
  /** A turn that opened a change, a file and a page before its last words, and one since closed; the second turn opened nothing. */
  const TURNS = {
    type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, sessions: {},
    updates: [words(1, "user", "고쳐 줘"), opens(2, "o1"), opens(3, "o2"), opens(4, "gone"), words(5, "agent", "고쳤어요."), opens(6, "o3"), words(7, "user", "고마워"), words(8, "agent", "천만에요.")],
    parts: Object.fromEntries(["o1", "o2", "o3", "gone"].map((id) => [`open-${id}`, { kind: "view", view: id === "o1" ? "diff" : "file", target: id, view_id: id }])),
  } as ServerFrame;

  async function openTurns() {
    const phone = await openLooks(OPENED);
    await phone.serve(TURNS);
    await act(async () => phone.container.querySelector<HTMLElement>('[data-phone-view="conversation"]')!.click());
    return phone;
  }

  it("stands under the words of the turn that opened it, each as 볼 것 lists it, and one closed since has no row", async () => {
    const { container, serve, unmount } = await openTurns();
    try {
      const rows = () => [...container.querySelectorAll("[data-phone-turn-look]")].map((row) => row.getAttribute("data-phone-turn-look"));
      expect(rows()).toEqual(["o1", "o2", "o3"]);
      const drawn = [...container.querySelectorAll<HTMLElement>("[data-thread-row]")].map((row) => row.querySelector("[data-phone-turn-looks]") ? "looks" : row.textContent);
      const said = drawn.findIndex((text) => text?.includes("고쳤어요."));
      expect(drawn[said + 1]).toBe("looks");
      expect(container.querySelector('[data-phone-turn-look="o2"]')!.getAttribute("aria-label")).toBe("Not seen, quote.md, Document · Outside the project");
      // The desktop closes one: it leaves the conversation as it leaves the list.
      await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: OPENED.filter((row) => row.id !== "o1"), omitted: 0 });
      expect(rows()).toEqual(["o2", "o3"]);
    } finally {
      await unmount();
    }
  });

  it("opens the viewer, pages through the rows in the order they stand with the ends off, and goes back to the conversation", async () => {
    const { container, last, press, serve, unmount } = await openTurns();
    // The list has the newest first, so the turn's first row is its last not seen.
    const newestFirst = ["o3", "o2", "o1", "o4"].map((id) => OPENED.find((row) => row.id === id)!);
    try {
      await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: newestFirst, omitted: 0 });
      const pager = () => container.querySelector("[data-phone-look-pager]")!.getAttribute("data-phone-look-pager");
      const off = (which: string) => container.querySelector<HTMLButtonElement>(`[data-phone-look-page="${which}"]`)!.disabled;
      await press('[data-phone-turn-look="o1"]');
      expect(last("look_open")).toMatchObject({ view_id: "o1" });
      expect([pager(), off("previous"), off("next")]).toEqual(["1/4", true, false]);
      await press('[data-phone-look-page="next"]');
      expect(last("look_open")).toMatchObject({ view_id: "o2" });
      // It is seen now, which moves it in the list and not under the reader.
      await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: newestFirst.map((row) => (row.id === "o2" ? { ...row, unseen: false } : row)), omitted: 0 });
      expect(pager()).toBe("2/4");
      // A page of the internet reached by paging waits for a press, and the computer is not asked for its picture.
      await press('[data-phone-look-page="next"]');
      expect(last("look_open")).toMatchObject({ view_id: "o2" });
      expect(container.querySelector('[data-phone-look-state="web"]')!.textContent).toContain("https://docs.example.com/start");
      await press('[data-phone-look-page="next"]');
      // One no turn on screen shows comes after them.
      expect(last("look_open")).toMatchObject({ view_id: "o4" });
      expect([pager(), off("previous"), off("next")]).toEqual(["4/4", false, true]);
      await press('[data-phone-back="conversation"]');
      expect(container.querySelector("[data-phone-viewing]")).toBeNull();
      expect(container.querySelector("[data-phone-conversation]")).not.toBeNull();
    } finally {
      await unmount();
    }
  });

  it("opens a page of the internet outside at once, seen, with no viewer over the conversation", async () => {
    const clicked: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) { clicked.push(this.href); });
    const { container, socket, last, press, unmount } = await openTurns();
    try {
      await press('[data-phone-turn-look="o3"]');
      expect(clicked).toEqual(["https://docs.example.com/start"]);
      expect(last("look_seen")).toMatchObject({ view_id: "o3" });
      expect(socket.sent.some((message) => message.type === "look_open")).toBe(false);
      expect(container.querySelector("[data-phone-viewing]")).toBeNull();
    } finally {
      await unmount();
    }
  });
});

it("draws no pager for an agent's only View", async () => {
  const { container, press, unmount } = await openLooks([ROWS[0]!]);
  try {
    await press('[data-phone-look="v1"]');
    expect(container.querySelector("[data-phone-viewing]")).not.toBeNull();
    expect(container.querySelector("[data-phone-look-pager]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("unfolds the file the View was opened on and no other, names it after what the View is, and unfolds none once it is not in the change", async () => {
  const { container, serve, last, press, unmount } = await openLooks([{ id: "v2", kind: "changes", name: "discount.ts", unseen: true, at: 1 }]);
  const list = (opened: number | null): ServerFrame => ({
    type: "look_changes", request_id: last("look_open").request_id as string, view_id: "v2", count: 3, added: 2, removed: 0, opened,
    files: [
      { path: "assets/menu.png", status: "modified", added: null, removed: null, binary: true },
      { path: "src/cart.ts", status: "modified", added: 1, removed: 0, binary: false },
      { path: "src/checkout/discount.ts", status: "modified", added: 1, removed: 0, binary: false },
    ],
  });
  const open = () => [...container.querySelectorAll('[data-phone-look-fold][aria-expanded="true"]')].map((fold) => fold.closest("[data-phone-look-file]")!.getAttribute("data-phone-look-file"));
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    await serve(list(2));
    expect(open()).toEqual(["src/checkout/discount.ts"]);
    expect(last("look_code")).toMatchObject({ file: 2 });
    expect(container.querySelector("[data-phone-viewing] h1")!.textContent).toBe("Changed code · discount.ts");
    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v2"]');
    await serve(list(null));
    expect(open()).toEqual([]);
  } finally {
    await unmount();
  }
});

it("folds each changed file, the first open when the computer names none, with its numbered lines, and names the lines between two changes", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    await serve(LIST(last("look_open").request_id as string));
    const hunks = "@@ -18,2 +18,3 @@\n total\n-old\n+new\n+more\n@@ -32,1 +33,1 @@\n-label\n+won\n";
    const request_id = last("look_code").request_id as string;
    await serve({ type: "look_head", request_id, view_id: "v2", mode: "diff", size: hunks.length, total: hunks.length, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: base64(hunks) });
    await serve({ type: "look_end", request_id, view_id: "v2" });
    const file = (path: string) => container.querySelector(`[data-phone-look-file="${path}"]`)!;
    const lines = [...file("a.ts").querySelectorAll<HTMLElement>("[data-phone-look-line], [data-phone-look-gap]")].map((line) => line.dataset.phoneLookLine ?? `gap ${line.dataset.phoneLookGap}`);
    expect(lines).toEqual(["context", "removed", "added", "added", "gap 12", "removed", "added"]);
    expect(file("a.ts").textContent).toContain("12 unchanged lines");
    const fold = (path: string) => file(path).querySelector<HTMLElement>("[data-phone-look-fold]")!;
    expect([fold("a.ts"), fold("b.ts")].map((button) => button.getAttribute("aria-expanded"))).toEqual(["true", "false"]);
    await act(async () => { fold("a.ts").click(); fold("b.ts").click(); });
    expect(file("a.ts").querySelector("[data-phone-look-lines]")).toBeNull();
    expect(last("look_code")).toMatchObject({ file: 1 });
  } finally {
    await unmount();
  }
});

it("says when the day's share opens again, in the phone's own clock, with nothing to retry and the reply still there", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v3"]');
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    tomorrow.setHours(9, 0, 0, 0);
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v3", state: "budget_spent", opens_at: tomorrow.getTime() });
    const body = container.querySelector('[data-phone-look-state="budget_spent"]')!;
    expect(body.textContent).toMatch(/You've used today's share.*opens again tomorrow at 9:00\sAM\..*keep talking/);
    expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
    expect(container.querySelector("[data-phone-reply]")).not.toBeNull();
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);
  } finally {
    await unmount();
  }
});

describe("a View this phone kept", () => {
  const DOC = "# Kept words";
  /** Opens v1 to its words over `serve`, on a phone let in with a credential, so it is kept. */
  async function kept() {
    const phone = await openLooks();
    await phone.serve({ type: "paired", credential: "phone-credential", phone_id: "phone-a", name: "Phone" });
    const { listKept } = await import("./keptStore");
    const { pageQr } = await import("./testPage");
    const by = { room: pageQr().room, credential: "phone-credential" };
    const read = async (text = DOC) => {
      const request_id = phone.last("look_open").request_id as string;
      await phone.serve({ type: "look_head", request_id, view_id: "v1", mode: "markdown", size: text.length, total: text.length, truncated: false, chunks: 1 });
      await phone.serve({ type: "look_chunk", request_id, seq: 0, data: base64(text) });
      await phone.serve({ type: "look_end", request_id, view_id: "v1" });
    };
    await phone.press('[data-phone-look="v1"]');
    await read();
    await vi.waitFor(async () => expect(await listKept(by)).toHaveLength(1));
    await phone.press('[data-phone-back="looks"]');
    const body = () => phone.container.querySelector('[data-phone-look-state="markdown"]')?.textContent ?? null;
    const copy = () => phone.container.querySelector("[data-phone-look-copy]")?.getAttribute("data-phone-look-copy") ?? null;
    /** Another storage turn, in which the phone reads what it kept. */
    const settle = (check: () => void) => vi.waitFor(async () => { await act(async () => { await new Promise((done) => setTimeout(done, 5)); }); check(); });
    return { ...phone, by, read, body, copy, settle, listKept };
  }

  it("shows at once while the computer sends it anew, which then takes its place", async () => {
    const { press, read, body, copy, settle, last, unmount } = await kept();
    try {
      await press('[data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      // Being renewed is no news, so no line says the copy is old.
      expect(copy()).toBeNull();
      expect(last("look_open")).toMatchObject({ view_id: "v1" });
      await read("# Newer words");
      expect(body()).toBe("Newer words");
    } finally {
      await unmount();
    }
  });

  it("opens with no connection, saying when it came, and is read anew once connected", async () => {
    const { container, press, body, copy, settle, socket, unmount } = await kept();
    const { patch, usePhone } = await import("./store");
    try {
      await act(async () => patch({ connected: false, away: "unreachable" }));
      const asked = socket.sent.length;
      await press('[data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      expect(copy()).toBe("kept");
      expect(container.querySelector("[data-phone-look-copy]")!.textContent).toMatch(/received \d+\D* ago$/);
      expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.placeholder).toBe("You can reply once connected");
      expect(socket.sent).toHaveLength(asked);
      // One never opened has nothing to show here.
      await press('[data-phone-look-page="next"]');
      await settle(() => expect(container.querySelector('[data-phone-look-state="failed"]')).not.toBeNull());
      await press('[data-phone-look-page="previous"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await act(async () => socket.onmessage?.({ data: JSON.stringify({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" }) }));
      expect(socket.sent.at(-1)).toMatchObject({ type: "look_open", view_id: "v1" });
      expect(usePhone.getState().detail!.look).toMatchObject({ refreshing: true });
    } finally {
      await unmount();
    }
  });

  it.each([
    ["does not say which file it was opened on", ["menu.png", "cart.ts", "discount.ts"], undefined, ["menu.png"]],
    ["was read before the file changed", ["menu.png", "cart.ts"], null, []],
    ["is empty", [], null, []],
  ])("unfolds the opened file of the newer list over a change list that %s, and keeps what the reader pressed", async (_, before, opened, unfolded) => {
    const { container, press, serve, last, settle, by, unmount } = await kept();
    const { keepLook } = await import("./keptStore");
    const files = (names: readonly string[]) => names.map((path) => ({ path, status: "modified" as const, added: 1, removed: 0, binary: false }));
    const open = () => [...container.querySelectorAll('[data-phone-look-fold][aria-expanded="true"]')].map((fold) => fold.closest("[data-phone-look-file]")!.getAttribute("data-phone-look-file"));
    try {
      await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
      const row = ROWS.find((one) => one.id === "v2")!;
      await keepLook(by, { scope: { device_id: "local", pane_id: "w1:p1" }, row, content: { state: "changes", list: "old", files: files(before), ...(opened === undefined ? {} : { opened }), count: before.length, added: 0, removed: 0, code: {} }, at: Date.now() });
      await press('[data-phone-look="v2"]');
      await settle(() => expect(container.querySelector('[data-phone-look-state="changes"]')).not.toBeNull());
      expect(open()).toEqual(unfolded);
      const fold = before.includes("cart.ts");
      if (fold) await press('[data-phone-look-file="cart.ts"] [data-phone-look-fold]');
      await serve({ type: "look_changes", request_id: last("look_open").request_id as string, view_id: "v2", files: files(["menu.png", "cart.ts", "discount.ts"]), opened: 2, count: 3, added: 3, removed: 0 });
      expect(open()).toEqual(fold ? ["cart.ts", "discount.ts"] : ["discount.ts"]);
      expect((await changesOnScreen()).code[2]).toEqual({ state: "loading" });
    } finally {
      await unmount();
    }
  });

  it("stays under an answer that brings nothing newer, and goes with one that says the View is gone", async () => {
    const { container, press, serve, last, body, copy, settle, by, listKept, unmount } = await kept();
    try {
      await press('[data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state: "budget_spent", opens_at: Date.now() + 1 });
      expect([body(), copy()]).toEqual(["Kept words", "kept"]);
      await press('[data-phone-back="looks"]');
      await press('[data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state: "closed" });
      expect(container.querySelector('[data-phone-look-state="closed"]')).not.toBeNull();
      await vi.waitFor(async () => expect(await listKept(by)).toEqual([]));
    } finally {
      await unmount();
    }
  });

  it("asks the computer that came back while the copy was being read", async () => {
    const { body, settle, last, socket, unmount } = await kept();
    const { patch } = await import("./store");
    try {
      await act(async () => patch({ connected: false, away: "unreachable" }));
      const before = last("look_open").request_id;
      await act(async () => {
        const row = ROWS[0]!;
        const { openLook } = await import("./connection");
        openLook(row);
        // Back before the phone's own storage answers.
        patch({ connected: true });
      });
      await settle(() => expect(body()).toBe("Kept words"));
      expect(last("look_open").request_id).not.toBe(before);
      expect(socket.sent.at(-1)).toMatchObject({ type: "look_open", view_id: "v1" });
    } finally {
      await unmount();
    }
  });

  it("drops the copy of a View that is now something the phone draws none of", async () => {
    const { press, serve, last, body, settle, by, listKept, unmount } = await kept();
    try {
      await press('[data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state: "too_large" });
      expect(body()).toBeNull();
      await vi.waitFor(async () => expect(await listKept(by)).toEqual([]));
    } finally {
      await unmount();
    }
  });

  it("asks for no lines by a kept list the computer no longer holds, and reads the list anew on 다시", async () => {
    const { container, serve, last, press, settle, socket, unmount } = await kept();
    try {
      await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
      const open = async () => {
        await press('[data-phone-look="v2"]');
        return last("look_open").request_id as string;
      };
      await serve(LIST(await open()));
      await serve({ type: "look_result", request_id: last("look_code").request_id as string, view_id: "v2", state: "failed" });
      await press('[data-phone-back="looks"]');
      const asked = () => socket.sent.filter((message) => message.type === "look_code").length;
      const before = asked();
      const again = await open();
      await settle(() => expect(container.querySelector('[data-phone-look-state="changes"]')).not.toBeNull());
      await serve({ type: "look_result", request_id: again, view_id: "v2", state: "failed" });
      expect(container.querySelector('[data-phone-look-lines="failed"]')).not.toBeNull();
      expect(asked()).toBe(before);
      await press("[data-phone-look-lines-retry]");
      expect(last("look_open").request_id).not.toBe(again);
      await serve(LIST(last("look_open").request_id as string));
      expect(last("look_code")).toMatchObject({ list: last("look_open").request_id, file: 0 });
    } finally {
      await unmount();
    }
  });

  it("is listed when the app opens with its computer out of reach, opens from there, and goes when the computer lets this phone go", async () => {
    const { container, press, body, settle, serve, by, listKept, unmount } = await kept();
    const { patch } = await import("./store");
    try {
      await act(async () => patch({ detail: null, groups: null, connected: false, away: "unreachable", installHint: false }));
      await settle(() => expect(container.querySelector("[data-phone-kept-looks]")).not.toBeNull());
      await press('[data-phone-kept-looks] [data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await press('[data-phone-back="kept"]');
      expect(container.querySelector("[data-phone-kept-look]")).toBeNull();
      // Let go while one is open: the screen empties with the store, a sent file's viewer with it.
      await press('[data-phone-kept-looks] [data-phone-look="v1"]');
      await settle(() => expect(body()).toBe("Kept words"));
      await act(async () => patch({ sentLook: { name: "sent.md", stored: "s", picture: false, content: { state: "text", markdown: false, text: "Sent words", truncated: false } } }));
      await serve({ type: "refused", reason: "revoked" } as ServerFrame);
      expect(container.textContent).not.toMatch(/Kept words|NOTES\.md|Sent words/);
      await vi.waitFor(async () => expect(await listKept(by)).toEqual([]));
    } finally {
      await unmount();
    }
  });
});
